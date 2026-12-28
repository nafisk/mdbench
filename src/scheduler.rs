//! Choose runnable work without changing its stable result position.
use crate::policy::{
    Resources,
    ledger::{Error, Phase},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone)]
pub struct Job {
    pub position: usize,
    pub case: String,
    pub condition: usize,
    pub phase: Phase,
    pub provider: String,
    pub resources: Resources,
    pub maximum: u64,
    pub ready_at: u64,
}

pub struct Limits {
    pub workers: usize,
    pub workspaces: usize,
    pub execution: usize,
    pub judging: usize,
    pub providers: BTreeMap<String, usize>,
    pub aggregate: Resources,
    pub available_budget: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Start(usize),
    Completion,
    WakeAt(u64),
    Blocked(&'static str),
    Done,
}

#[derive(Default)]
pub struct Scheduler {
    planned: bool,
    pending: VecDeque<Job>,
    positions: BTreeSet<usize>,
    active: BTreeMap<usize, Job>,
    backoff: BTreeMap<String, u64>,
    last: Option<(String, usize)>,
}

impl Scheduler {
    pub(crate) fn for_plan(planned: bool) -> Self {
        Self {
            planned,
            ..Self::default()
        }
    }

    pub fn enqueue(&mut self, job: Job) -> bool {
        if !self.positions.insert(job.position) {
            return false;
        }
        self.pending.push_back(job);
        true
    }

    pub fn back_off(&mut self, provider: &str, until: u64) {
        let time = self.backoff.entry(provider.to_owned()).or_default();
        *time = (*time).max(until);
    }

    pub fn finish(&mut self, position: usize) -> Option<Job> {
        let finished = self.active.remove(&position)?;
        self.positions.remove(&position);
        Some(finished)
    }
    pub fn running(&self) -> usize {
        self.active.len()
    }

    pub fn next(&mut self, limits: &Limits, now: u64) -> Next {
        if self.pending.is_empty() {
            return if self.active.is_empty() {
                Next::Done
            } else {
                Next::Completion
            };
        }
        if self.active.len() >= limits.workers.min(limits.workspaces) {
            return if self.active.is_empty() {
                Next::Blocked("workspace")
            } else {
                Next::Completion
            };
        }
        let mut remaining = limits.aggregate.clone();
        let mut budget = limits.available_budget;
        let mut executing = 0;
        let mut judging = 0;
        let mut providers = BTreeMap::new();
        for job in self.active.values() {
            if remaining.consume(&job.resources).is_err() {
                return Next::Completion;
            }
            let Some(next) = budget.checked_sub(job.maximum) else {
                return Next::Completion;
            };
            budget = next;
            match job.phase {
                Phase::Execution => executing += 1,
                Phase::Judging => judging += 1,
            }
            *providers.entry(job.provider.as_str()).or_insert(0usize) += 1;
        }

        let mut wake = None;
        let mut blocked = "provider";
        let mut best = None;
        for (i, job) in self.pending.iter().enumerate() {
            if providers.get(job.provider.as_str()).copied().unwrap_or(0)
                >= limits.providers.get(&job.provider).copied().unwrap_or(0)
            {
                continue;
            }
            if match job.phase {
                Phase::Execution => executing >= limits.execution,
                Phase::Judging => judging >= limits.judging,
            } {
                blocked = "stage";
                continue;
            }
            if budget < job.maximum {
                blocked = "budget";
                continue;
            }
            if let Err(Error::Bound(which)) = remaining.clone().consume(&job.resources) {
                blocked = which;
                continue;
            }
            let ready_at = job
                .ready_at
                .max(self.backoff.get(&job.provider).copied().unwrap_or(0));
            if ready_at > now {
                wake = Some(wake.map_or(ready_at, |t: u64| t.min(ready_at)));
                continue;
            }
            // A comparison already has a randomized, balanced queue.
            if self.planned {
                best = Some(((false, false), i));
                break;
            }
            let rank = self
                .last
                .as_ref()
                .map_or((false, false), |(case, condition)| {
                    (*case == job.case, *condition == job.condition)
                });
            if best.is_none_or(|(prior, _)| rank < prior) {
                best = Some((rank, i));
            }
            if rank == (false, false) {
                break;
            }
        }
        if let Some((_, index)) = best {
            let selected = self.pending.remove(index).expect("inspected queue entry");
            let position = selected.position;
            self.last = Some((selected.case.clone(), selected.condition));
            self.active.insert(position, selected);
            Next::Start(position)
        } else if let Some(t) = wake {
            Next::WakeAt(t)
        } else if self.active.is_empty() {
            Next::Blocked(blocked)
        } else {
            Next::Completion
        }
    }
}

/// Randomize the condition permutation, then rotate the lead. In every
/// complete block each condition occupies every position exactly once.
pub(crate) fn permutation(seed: crate::identity::Digest, count: usize) -> Vec<usize> {
    use crate::identity::Digest;
    let mut order: Vec<_> = (0..count).collect();
    order.sort_by_cached_key(|&i| Digest::list(&[seed, Digest::integer(i as i128)]));
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{identity::Digest, policy::Settings};
    #[test]
    fn fixed_seed_preserves_dispatch_across_occupancy_and_reverse_completions() {
        let simulate = |workers, jobs| {
            let order = permutation(Digest::text("fixed"), 3);
            let settings = Settings::default();
            let caps = Limits {
                workers,
                workspaces: workers,
                execution: workers,
                judging: workers,
                providers: [("local".into(), workers)].into(),
                aggregate: settings.aggregate,
                available_budget: 0,
            };
            let mut queue = Scheduler::for_plan(true);
            for position in 0..jobs {
                assert!(queue.enqueue(Job {
                    position,
                    case: format!("case-{}", position / 3),
                    condition: order[(position / 3 + position % 3) % 3],
                    phase: Phase::Execution,
                    provider: "local".into(),
                    resources: settings.execution.resources.clone(),
                    maximum: 0,
                    ready_at: 0
                }));
            }
            let mut active = vec![];
            let mut started = vec![];
            loop {
                match queue.next(&caps, 0) {
                    Next::Start(i) => {
                        let job = &queue.active[&i];
                        started.push((job.case.clone(), job.condition));
                        active.push(i);
                    }
                    Next::Completion => {
                        // Hold the first batch open until all available slots are occupied.
                        if started.len() == active.len() {
                            assert_eq!(queue.running(), workers);
                        }
                        queue.finish(active.pop().unwrap()).unwrap();
                    }
                    Next::Done => return started,
                    other => panic!("unexpected {other:?}"),
                }
            }
        };
        let single = simulate(1, 30);
        assert_eq!(
            single[..3].iter().map(|(_, c)| *c).collect::<Vec<_>>(),
            [2, 0, 1]
        );
        assert_eq!(single, simulate(4, 30));
        assert_eq!(single[..8], simulate(2, 8));
        for group in single.as_chunks::<3>().0 {
            assert_eq!(
                group.iter().map(|(_, c)| *c).collect::<BTreeSet<_>>().len(),
                3
            );
        }
    }
}

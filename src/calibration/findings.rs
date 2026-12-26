use super::*;
use crate::{
    plan::review::Review,
    report::{Problem, Result, inert},
    run::RunView,
    store::{self, Store},
};
use std::fmt::Write;

#[derive(Serialize, Debug, PartialEq)]
pub struct Counts {
    pub hits: usize,
    pub observed: usize,
    pub planned: usize,
    pub wilson_95: Option<[f64; 2]>,
}

impl Counts {
    fn from_values(target: Target, values: impl Iterator<Item = Option<Fraction>>) -> Self {
        let mut c = Self {
            hits: 0,
            observed: 0,
            planned: 0,
            wilson_95: None,
        };
        for value in values {
            c.planned += 1;
            if let Some(hit) = value.and_then(|v| target.hit(v)) {
                c.observed += 1;
                c.hits += usize::from(hit);
            }
        }
        c
    }
    fn valid(&self) -> bool {
        self.planned == REPETITIONS.get() && self.observed == self.planned
    }

    // Wilson score bounds for one condition's hit probability, not a treatment effect.
    fn interval(&self) -> [f64; 2] {
        let z = 1.959963984540054;
        let n = self.observed as f64;
        let p = self.hits as f64 / n;
        let scale = 1.0 + z * z / n;
        let center = (p + z * z / (2.0 * n)) / scale;
        let radius = z * ((p * (1.0 - p) + z * z / (4.0 * n)) / n).sqrt() / scale;
        [(center - radius).max(0.), (center + radius).min(1.)]
    }
    fn text(&self) -> String {
        let mut count = format!("{}/{}", self.hits, self.observed);
        if self.observed != self.planned {
            write!(count, " ({} missing)", self.planned - self.observed).unwrap();
        }
        if let Some([l, h]) = self.wilson_95 {
            write!(count, " [{:.0}%–{:.0}%]", l * 100., h * 100.).unwrap();
        }
        count
    }
}

#[derive(Serialize, Debug)]
pub struct Finding {
    pub case: String,
    pub with_skill: Counts,
    pub without_skill: Counts,
    pub status: &'static str,
    pub flag: Option<&'static str>,
}

fn finding(case: String, mut with: Counts, mut without: Counts, independent: bool) -> Finding {
    let valid = independent && with.valid() && without.valid();
    let mut flag = None;
    if valid {
        with.wilson_95 = Some(with.interval());
        without.wilson_95 = Some(without.interval());
        if without.hits >= 4 {
            flag = Some("possible ceiling");
        } else if without.hits == 0 && with.hits == 0 {
            flag = Some("review solvability and grading");
        }
    }
    Finding {
        case,
        with_skill: with,
        without_skill: without,
        status: if valid { "measured" } else { "inconclusive" },
        flag,
    }
}

#[derive(Serialize)]
struct Conditions<'a> {
    suite: Digest,
    model: &'a str,
    settings: Digest,
    environment: Digest,
    skill: Digest,
    grading: Digest,
    policy: &'a Pilot,
}

impl Conditions<'_> {
    fn key(&self) -> store::Result<Digest> {
        Ok(Digest::document(store::encode(self)?.as_bytes()))
    }
}

fn key(review: &Review, skill: Digest, policy: &Pilot) -> store::Result<Digest> {
    Conditions {
        suite: review.candidate.suite(),
        model: &review.settings.execution.model,
        settings: Digest::document(store::encode(&review.settings)?.as_bytes()),
        environment: Digest::document(store::encode(&review.capabilities)?.as_bytes()),
        skill,
        grading: review.grading_policy()?,
        policy,
    }
    .key()
}

#[derive(Serialize)]
pub struct Evidence {
    pub group: Digest,
    pub with_skill: ActivityId,
    pub without_skill: ActivityId,
    pub number: i64,
    pub plan: Digest,
    pub skill: Digest,
    pub conditions: Digest,
    pub policy: Pilot,
    pub cases: Vec<Finding>,
}

#[derive(Serialize)]
pub struct History {
    pub run: ActivityId,
    pub status: &'static str,
    pub matching: Vec<Evidence>,
    pub other_runs: Vec<ActivityId>,
    pub unavailable: usize,
    pub requires_human_review: bool,
}

impl History {
    pub fn text(&self) -> String {
        let mut body = format!("Calibration · {}\n", self.status);
        for e in &self.matching {
            let target = match e.policy.target {
                Target::ScoreAtLeastEight => "≥8/10",
                Target::BinarySuccess => "success = 1",
            };
            writeln!(body, "\nPilot #{} · {target}", e.number).unwrap();
            if !e.policy.independent {
                body.push_str("Recorded samples · independence unverified\n");
            }
            body.push_str("Target hits   with / without skill\n");
            for c in &e.cases {
                writeln!(
                    body,
                    "{}  {}  {}  {}",
                    inert(&c.case),
                    c.with_skill.text(),
                    c.without_skill.text(),
                    c.flag.unwrap_or(c.status)
                )
                .unwrap();
            }
        }
        if !self.other_runs.is_empty() {
            body.push_str("\nDifferent conditions · open original pilots\n");
            for id in &self.other_runs {
                writeln!(body, "{id}").unwrap();
            }
        }
        if self.unavailable > 0 {
            writeln!(body, "{} unavailable records", self.unavailable).unwrap();
        }
        body.push_str("\n95% Wilson intervals describe one condition on one test. Missing or dependent trials receive no interval or flag.\nRegression promotion needs human review and a new revision with a fresh baseline.");
        body
    }
}

impl Store {
    pub fn pilot_runs(&self) -> store::Result<std::collections::HashSet<ActivityId>> {
        if self.schema()? < 21 {
            return Ok(Default::default());
        }
        let mut stmt=self.db.prepare("SELECT run_id FROM launch_runs JOIN comparison_groups USING(request_id) WHERE algorithm=?1")?;
        Ok(stmt
            .query_map([ORDER], |r| r.get::<_, String>(0))?
            .filter_map(|r| r.ok()?.parse().ok())
            .collect())
    }
    // Reconstruct from immutable execution grades. Later grade sets never replace a pilot.
    pub fn pilot_history(&self, run: ActivityId) -> Result<History> {
        let _tx = self
            .db
            .is_autocommit()
            .then(|| self.db.unchecked_transaction())
            .transpose()?;
        let current = self.inspect(run, None)?;
        let review = self.review(current.plan)?;
        let target = Target::for_policy(review.candidate.policy())
            .ok_or_else(|| Problem::invalid("target", "No declared calibration target."))?;
        let policy = review
            .pilot
            .clone()
            .unwrap_or_else(|| Pilot::recorded(target));
        let skill = match current.run.skill {
            Some(pin) => Some(pin),
            None if review.pilot.is_some() => match review.candidate.conditions().first() {
                Some(Condition::Skill(pin)) => Some(*pin),
                _ => None,
            },
            _ => None,
        };
        let expected = skill.map(|s| key(&review, s, &policy)).transpose()?;
        let mut history = History {
            run,
            status: "unmeasured",
            matching: vec![],
            other_runs: vec![],
            unavailable: 0,
            requires_human_review: true,
        };
        let mut stmt=self.db.prepare("SELECT g.request_id,l.run_id FROM comparison_groups g JOIN launch_runs l USING(request_id)
            JOIN history h USING(run_id) WHERE l.position=0 AND g.algorithm=?1 AND h.title=?2 ORDER BY h.number DESC")?;
        let mut rows = stmt.query(rusqlite::params![ORDER, current.run.title])?;
        while let Some(row) = rows.next()? {
            let Ok(id) = row.get::<_, String>(1)?.parse::<ActivityId>() else {
                history.unavailable += 1;
                continue;
            };
            let result = self.pilot_evidence(id);
            let Ok(e) = result else {
                history.unavailable += 1;
                continue;
            };
            if e.group.to_string() != row.get::<_, String>(0)? {
                history.unavailable += 1;
                continue;
            }
            if Some(e.conditions) != expected {
                history.other_runs.push(id);
                continue;
            }
            history.matching.push(e);
        }
        if let Some(latest) = history.matching.first() {
            history.status = if latest.cases.iter().all(|c| c.status == "measured") {
                "measured"
            } else {
                "inconclusive"
            };
        }
        Ok(history)
    }

    fn pilot_evidence(&self, id: ActivityId) -> Result<Evidence> {
        let a = self.inspect(id, None)?;
        let review = self.review(a.plan)?;
        let policy = review.pilot.as_ref().ok_or(store::Error::Corrupt)?;
        let skill = a.run.skill.ok_or(store::Error::Corrupt)?;
        let group = self.comparison_schedule(id)?.ok_or(store::Error::Corrupt)?;
        let runs = self.conditions(id)?;
        let [first, other] = runs.as_slice() else {
            return Err(store::Error::Corrupt.into());
        };
        let b = self.inspect(*other, None)?;
        if *first != id
            || a.plan != b.plan
            || b.run.skill.is_some()
            || a.cases.len() != b.cases.len()
            || a.grading_policy != b.grading_policy
            || group.planned.len() != review.candidate.slots()
        {
            return Err(store::Error::Corrupt.into());
        }
        let counts = |v: &RunView, i: usize| {
            Counts::from_values(
                policy.target,
                v.cases[i]
                    .trials
                    .iter()
                    .map(|t| t.score.and_then(|score| Fraction::new(score.into(), 1))),
            )
        };
        let independent = policy.independent
            && !a.run.simulated
            && !b.run.simulated
            && a.status == "complete"
            && b.status == "complete";
        let mut cases = vec![];
        for (i, c) in a.cases.iter().enumerate() {
            if c.id != b.cases[i].id {
                return Err(store::Error::Corrupt.into());
            }
            cases.push(finding(
                c.id.clone(),
                counts(&a, i),
                counts(&b, i),
                independent,
            ));
        }
        Ok(Evidence {
            group: group.group,
            with_skill: id,
            without_skill: *other,
            number: a.number,
            plan: a.plan,
            skill,
            conditions: key(&review, skill, policy)?,
            policy: policy.clone(),
            cases,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(hits: usize, n: usize) -> Counts {
        Counts::from_values(
            Target::BinarySuccess,
            (0..5).map(|i| {
                if i < n {
                    Fraction::new(i64::from(i < hits), 1)
                } else {
                    None
                }
            }),
        )
    }

    #[test]
    fn independent_thresholds_and_wilson_are_case_specific() {
        let pair = |a, b| finding("test".into(), count(a, 5), count(b, 5), true);
        assert_eq!(pair(4, 3).flag, None);
        let four = pair(3, 4);
        assert_eq!(four.flag, Some("possible ceiling"));
        let [lo, hi] = four.without_skill.wilson_95.unwrap();
        assert!((lo - 0.375535).abs() < 0.00001 && (hi - 0.963776).abs() < 0.00001);
        assert_eq!(pair(0, 0).flag, Some("review solvability and grading"));
        for (valid, independent) in [(4, true), (5, false)] {
            let f = finding("test".into(), count(0, valid), count(5, 5), independent);
            assert!(
                f.flag.is_none()
                    && f.with_skill.wilson_95.is_none()
                    && f.without_skill.wilson_95.is_none()
            );
            assert_eq!(f.status, "inconclusive");
        }
    }

    #[test]
    fn a_changed_condition_cannot_inherit_a_measurement() {
        let old = Digest::text("original");
        let new = Digest::text("changed");
        let policy = Pilot::recorded(Target::ScoreAtLeastEight);
        let mut changed = policy.clone();
        changed.version += 1;
        let original = || Conditions {
            suite: old,
            model: "model-a",
            settings: old,
            environment: old,
            skill: old,
            grading: old,
            policy: &policy,
        };
        let saved = original().key().unwrap();
        for variant in [
            Conditions {
                suite: new,
                ..original()
            },
            Conditions {
                model: "model-b",
                ..original()
            },
            Conditions {
                environment: new,
                ..original()
            },
            Conditions {
                skill: new,
                ..original()
            },
            Conditions {
                grading: new,
                ..original()
            },
            Conditions {
                policy: &changed,
                ..original()
            },
        ] {
            assert_ne!(variant.key().unwrap(), saved);
            assert_eq!(original().key().unwrap(), saved);
        }
    }
}

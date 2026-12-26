//! Regrading owns a judging request. It never takes over the execution run.
use super::*;
use crate::{
    evidence::Kind,
    judge::Findings,
    pack::{Manifest, Pack},
    plan::review::Review,
    policy::Settings,
    verify::{self, Observations},
};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Regrade {
    pub run: ActivityId,
    pub source: Digest,
    pub policy: Digest,
    pub id: Digest,
    pub reverify: bool,
}

fn hash(data: &impl Serialize) -> store::Result<Digest> {
    Ok(Digest::document(store::encode(data)?.as_bytes()))
}

impl Review {
    pub fn grading_policy(&self) -> store::Result<Digest> {
        // Recorded-v1 fixes the instructions, sampling (none), rating schema,
        // verifier and point allocation. Neither retries nor prices are votes.
        let checks: BTreeMap<_, _> = self
            .candidate
            .members()
            .iter()
            .map(|m| (&m.id, m.revision))
            .collect();
        let judge = self
            .settings
            .judge
            .as_ref()
            .map(|j| (&j.recipient, &j.agent, &j.model));
        hash(&(
            "grading/v1",
            checks,
            &self.capabilities.verifier,
            judge,
            self.settings
                .projection
                .as_ref()
                .map(|p| (&p.producer, &p.fields, &p.redaction)),
            self.candidate.policy(),
        ))
    }
}

struct Slot {
    case: String,
    repetition: usize,
    evidence: Digest,
    findings: Findings,
}

impl Store {
    // A previously authenticated manifest suffices for saved checks. Older
    // plans without that pin need a full asset check to establish it.
    pub(crate) fn grading_manifest(&self, review: &Review) -> store::Result<Manifest> {
        let source = review.candidate.source().revision;
        let body: String = self.db.query_row(
            "SELECT manifest FROM pack_revisions WHERE revision=?1",
            [source.to_string()],
            |r| r.get(0),
        )?;
        let expected = match review.grading_manifest {
            Some(id) => id,
            None => hash(self.pinned_pack(source, None)?.manifest())?,
        };
        if Digest::document(body.as_bytes()) != expected {
            return Err(store::Error::Corrupt);
        }
        store::decode(&body)
    }

    fn grade_inputs(
        &self,
        view: RunView,
        review: &Review,
        reverify: bool,
        approved: bool,
    ) -> Result<Vec<Slot>> {
        if view.status != "complete" || !view.trials.complete() {
            return Err(Problem::invalid(
                "incomplete",
                "Finish the original run before regrading.",
            ));
        }
        let manifest = self.grading_manifest(review)?;
        let pack = if reverify {
            Some(self.pinned_pack(review.candidate.source().revision,None).map_err(|_|Problem::invalid(
                "verifier_assets","Restore the pinned starter, environment and verifier assets or omit --reverify."))?)
        } else {
            None
        };
        let mut slots = Vec::new();
        for row in view.cases {
            let case = manifest
                .cases
                .iter()
                .find(|c| c.id == row.id)
                .ok_or(store::Error::Corrupt)?;
            for trial in row.trials {
                let missing = |what: &str| {
                    Problem::invalid(
                        "evidence",
                        format!(
                            "{} trial {} needs the original {what}.",
                            row.id, trial.repetition
                        ),
                    )
                };
                let mut out = trial
                    .attempts
                    .into_iter()
                    .last()
                    .and_then(|a| a.outcome)
                    .ok_or_else(|| missing("answer"))?;
                let patch = self
                    .required(out.scope, out.answer, Kind::Patch)
                    .map_err(|_| missing("patch"))?;
                let raw = self
                    .required(
                        out.scope,
                        out.evidence.ok_or_else(|| missing("observation"))?,
                        Kind::Observation,
                    )
                    .map_err(|_| missing("observation"))?;
                let grade = out.grade.take().ok_or_else(|| missing("grade"))?;
                let decisions = if review.judged.contains(&row.id) {
                    let saved = self
                        .deferred_findings(out.scope.job, trial.trial)
                        .ok()
                        .flatten()
                        .filter(|f| f.outcome == out)
                        .ok_or_else(|| missing("verifier findings"))?;
                    saved.decisions
                } else {
                    // Reapply the rubric to saved counts, never copy a prior score.
                    let mut counts = grade.checks.clone();
                    for d in &mut counts {
                        d.points = 0;
                        d.locked = false;
                        d.explanation = None;
                    }
                    if verify::apply(case, counts.clone(), &BTreeMap::new()) != Some(grade) {
                        return Err(missing("deterministic findings"));
                    }
                    counts
                };
                if approved && let Some(pack) = &pack {
                    replay(pack, case, &patch, &raw, &decisions)
                        .ok_or_else(|| missing("recorded verifier inputs"))?;
                }
                let findings = Findings {
                    outcome: out,
                    decisions,
                };
                slots.push(Slot {
                    case: row.id.clone(),
                    repetition: trial.repetition,
                    evidence: hash(&findings)?,
                    findings,
                });
            }
        }
        Ok(slots)
    }

    /// Repeat the same evidence and policy checks for preview and admission.
    pub fn preview_regrade(
        &self,
        run: ActivityId,
        settings: Settings,
        reverify: bool,
    ) -> Result<Review> {
        let _snapshot = self
            .db
            .is_autocommit()
            .then(|| self.db.unchecked_transaction())
            .transpose()?;
        let view = self.inspect(run, None)?;
        let source = view.plan;
        let mut review = self.review(source)?;
        let original = review.grading_policy()?;
        let slots = self.grade_inputs(view, &review, reverify, false)?;
        if settings.execution != review.settings.execution
            || settings.aggregate != review.settings.aggregate
            || review.judged.is_empty()
            || settings.budget != 0
            || settings.privileges != review.settings.privileges
        {
            return Err(Problem::invalid(
                "settings",
                "Change only the recorded judge and its matching projection on a judged run.",
            ));
        }
        let mut estimate = settings
            .estimate(&review.candidate, review.judged.len())
            .map_err(|_| {
                Problem::invalid("settings", "Check the judge model and matching projection.")
            })?;
        estimate.execution_attempts = 0;
        estimate.judge_attempts /= review.candidate.conditions().len();
        review.estimate = estimate;
        review.settings = settings;
        if !runtime::supports(&review) {
            return Err(Problem::invalid(
                "judge",
                "Select a supported recorded judge.",
            ));
        }
        let policy = review.grading_policy()?;
        if policy == original {
            return Err(Problem::invalid(
                "unchanged",
                "The original already uses this grading policy. Use show RUN.",
            ));
        }
        let id = set_id(run, policy, &slots)?;
        review.pilot = None;
        review.regrade = Some(Regrade {
            source,
            run,
            id,
            policy,
            reverify,
        });
        review.parent = Some(run);
        // Keep the original input root excluded from operator policy storage.
        review.files.clear();
        let draft = self.draft(review.draft, Some(review.candidate.draft_revision()))?;
        review.comparison = Some(crate::compare::Controls::freeze(&review, &draft)?);
        Ok(review)
    }

    pub fn plan_regrade(
        &self,
        run: ActivityId,
        settings: Settings,
        reverify: bool,
    ) -> Result<Digest> {
        let tx = self.admission()?;
        let review = self.preview_regrade(run, settings, reverify)?;
        let plan = review.id()?;
        tx.execute(
            "INSERT INTO review_plans VALUES(?1,?2,?3,?4) ON CONFLICT DO NOTHING",
            params![
                plan.to_string(),
                review.draft.to_string(),
                review.candidate.draft_revision() as i64,
                store::encode(&review)?
            ],
        )?;
        tx.commit()?;
        Ok(plan)
    }

    pub(crate) fn regrade_owner(&self, r: &Request, spec: &Regrade) -> store::Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS(
            SELECT 1 FROM requests q JOIN grade_sets s ON s.id=?1
            JOIN grade_slots m ON m.grade_set=s.id JOIN trial_bindings t ON t.trial=m.trial
            JOIN run_bindings b ON b.run_id=t.run_id
            WHERE q.status='active' AND q.owner=?2 AND q.grant_id=?3 AND q.principal=?4 AND q.plan=?5
            AND b.run_id=s.run_id AND b.run_id=?6 AND b.condition=?7 AND b.plan=?8
            AND t.case_id=?9 AND t.repetition=?10 AND s.policy=?11)",
            params![spec.id.to_string(),r.owner.to_string(),r.grant.to_string(),principal(),r.plan.to_string(),
                r.run.to_string(),r.condition as i64,spec.source.to_string(),r.case,r.repetition as i64,spec.policy.to_string()],
            |row|row.get(0))?)
    }

    pub(crate) fn check_regrade_input(&self, spec: &Regrade, id: ActivityId) -> store::Result<()> {
        let (trial,job,pin):(String,String,String)=self.db.query_row(
            "SELECT m.trial,m.job,m.evidence FROM grade_slots m JOIN judge_inputs i ON i.source_job=m.job
             WHERE m.grade_set=?1 AND i.job=?2",params![spec.id.to_string(),id.to_string()],
            |row|Ok((row.get(0)?,row.get(1)?,row.get(2)?)))?;
        let findings = self
            .deferred_findings(
                job.parse().map_err(|_| store::Error::Corrupt)?,
                trial.parse().map_err(|_| store::Error::Corrupt)?,
            )
            .ok()
            .flatten()
            .ok_or(store::Error::Corrupt)?;
        if pin != hash(&findings)?.to_string() {
            return Err(store::Error::Corrupt);
        }
        Ok(())
    }
}

fn replay(
    pack: &Pack,
    case: &crate::pack::Case,
    patch: &str,
    raw: &str,
    expected: &[verify::Decision],
) -> Option<()> {
    let data: Observations = serde_json::from_str(raw).ok()?;
    let recording = pack.recording(&case.id).ok()?;
    (data.answer == Digest::bytes(patch.as_bytes())
        && verify::findings(case, &recording, &data)? == expected)
        .then_some(())
}

fn set_id(run: ActivityId, policy: Digest, slots: &[Slot]) -> store::Result<Digest> {
    hash(&(
        "grade-set/v1",
        run,
        policy,
        slots.iter().map(|s| s.evidence).collect::<Vec<_>>(),
    ))
}

impl Store {
    pub(super) fn regrade(
        &mut self,
        launch: &Launch<'_>,
        key: Digest,
        control: Control<'_>,
        spec: &Regrade,
    ) -> Result<Receipt> {
        let payload = hash(&("regrade/v1", launch))?.to_string();
        let _guard = recovery::grade_lock(&self.db, spec.id)?;
        let tx = self.admission()?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT payload FROM requests WHERE id=?1 AND principal=?2",
                params![key.to_string(), principal()],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(previous) = existing {
            if previous != payload {
                return Err(Problem::invalid(
                    "conflict",
                    "Request ID already used with different inputs.",
                ));
            }
            return self.receipt(key);
        }
        // A previous process might have died after claiming this policy.
        // Take over only with both liveness locks and matching installation.
        let abandoned: Option<(String, String)> = tx
            .query_row(
                "SELECT id,owner FROM requests WHERE plan=?1 AND status='active'",
                [launch.plan.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((prior, owner)) = abandoned {
            let _lock = self.abandoned_lock(
                prior.parse().map_err(|_| store::Error::Corrupt)?,
                launch.plan,
                false,
            )?;
            interrupt_owner(&tx, &owner, "Grading coordinator interrupted.", false)?;
        }
        let owner = activity()?;
        let condition: i64 = tx.query_row(
            "SELECT condition FROM run_bindings WHERE run_id=?1 AND plan=?2",
            params![spec.run.to_string(), spec.source.to_string()],
            |r| r.get(0),
        )?;
        let mut request = Request {
            plan: launch.plan,
            approval: launch.approval,
            grant: launch.grant,
            owner,
            run: spec.run,
            condition: usize::try_from(condition).map_err(|_| store::Error::Corrupt)?,
            case: String::new(),
            repetition: 1,
            phase: Phase::Judging,
            key: activity()?,
        };
        let now = ledger::now()?;
        let scope = self.authority(&request)?;
        let review = self.check_review(launch.plan, launch.approval, &scope, now)?;
        let view = self.inspect(spec.run, None)?;
        if !runtime::supports(&review)
            || view.plan != spec.source
            || review.grading_policy()? != spec.policy
        {
            return Err(store::Error::Corrupt.into());
        }
        let slots = self.grade_inputs(view, &review, spec.reverify, true)?;
        if set_id(spec.run, spec.policy, &slots)? != spec.id {
            return Err(Problem::invalid(
                "evidence",
                "Saved findings changed since review.",
            ));
        }
        let manifest = self.grading_manifest(&review)?;
        if control.cancelled() || control.expired(review.settings.aggregate.seconds) {
            return Err(Problem::invalid(
                "interrupted",
                "Grading stopped before admission.",
            ));
        }
        let id = spec.id.to_string();
        tx.execute(
            "INSERT INTO grade_sets VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO NOTHING",
            params![
                id,
                spec.run.to_string(),
                spec.policy.to_string(),
                launch.plan.to_string()
            ],
        )?;
        tx.execute(
            "INSERT INTO requests VALUES(?1,?2,?3,?4,?5,?6,?7,'active',NULL)",
            params![
                key.to_string(),
                principal(),
                payload,
                launch.plan.to_string(),
                launch.grant.to_string(),
                owner.to_string(),
                now
            ],
        )?;
        let _owner = self.register_owner(&tx, launch.plan, &key.to_string(), owner)?;
        let mut pending = vec![];
        for slot in slots {
            let mut out = slot.findings.outcome;
            let job = out.scope.job.to_string();
            tx.execute(
                "INSERT INTO grade_slots VALUES(?1,?2,?3,?4) ON CONFLICT DO NOTHING",
                params![
                    id,
                    out.scope.trial.to_string(),
                    job,
                    slot.evidence.to_string()
                ],
            )?;
            let graded: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM revised_grades WHERE grade_set=?1 AND job=?2)",
                params![id, job],
                |r| r.get(0),
            )?;
            if graded {
                continue;
            }
            if review.judged.contains(&slot.case) {
                pending.push((
                    slot.case,
                    slot.repetition,
                    Findings {
                        outcome: out,
                        decisions: slot.findings.decisions,
                    },
                ));
            } else {
                let case = manifest
                    .cases
                    .iter()
                    .find(|c| c.id == slot.case)
                    .ok_or(store::Error::Corrupt)?;
                out.grade = Some(
                    verify::apply(case, slot.findings.decisions, &BTreeMap::new())
                        .ok_or(store::Error::Corrupt)?,
                );
                tx.execute(
                    "INSERT INTO revised_grades VALUES(?1,?2,NULL,?3,?4)",
                    params![id, job, store::encode(&out)?, hash(&out)?.to_string()],
                )?;
            }
        }
        store::commit_authority(tx)?;
        let mut reason = None;
        for (case, repetition, findings) in pending {
            if control.cancelled() || control.expired(review.settings.aggregate.seconds) {
                reason = Some("Grading stopped before dispatch.");
                break;
            }
            request.case = case;
            request.repetition = repetition;
            match self.judge_saved(&request, findings, control) {
                Ok(out) if out.grade.is_some() => continue,
                Err(runtime::Error::Admission(ledger::Error::JudgeLimit)) => {
                    reason =
                        Some("Judge allowance exhausted. Use a fresh grant to finish this set.")
                }
                _ => {
                    reason =
                        Some("Grading incomplete. Inspect the saved evidence and judge attempt.")
                }
            }
            break;
        }
        let tx = self.immediate()?;
        stop::release_unfinished(&tx, &owner.to_string())?;
        let status = if control.cancelled() {
            "cancelled"
        } else if reason.is_some() {
            "partial"
        } else {
            "complete"
        };
        tx.execute(
            "UPDATE requests SET status=?1,reason=?2 WHERE id=?3 AND status='active'",
            params![status, reason, key.to_string()],
        )?;
        store::commit_authority(tx)?;
        self.receipt(key)
    }
}

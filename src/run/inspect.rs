//! Inspect saved trials without loading an installed pack, runner or provider.
use super::*;
use crate::{
    draft::Draft,
    evidence::{Audience, Scope, View},
    metrics::Coverage,
    results::{self, Case, Trial, Unavailable},
    runtime::Outcome,
};
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct TrialView {
    pub trial: ActivityId,
    pub repetition: usize,
    pub attempts: Vec<AttemptView>,
    pub judging: Vec<JudgeAttempt>,
    pub score: Option<u8>,
    pub reason: Option<&'static str>,
}
#[derive(Serialize)]
pub struct JudgeAttempt {
    pub job: ActivityId,
    pub state: String,
    pub reason: Option<&'static str>,
}

#[derive(Serialize)]
pub struct AttemptView {
    pub job: ActivityId,
    pub state: String,
    pub outcome: Option<Outcome>,
    pub output: Option<View>,
    pub answer_saved: bool,
}
#[derive(Serialize)]
pub struct TestView {
    pub id: String,
    pub title: String,
    pub average: Option<String>,
    pub trials: Vec<TrialView>,
}
#[derive(Serialize)]
pub struct Provenance {
    pub schema_version: Option<i64>,
    pub app_version: Option<String>,
    pub skill_available: bool,
    pub observed_use: String,
}

#[derive(Serialize)]
pub struct RunView {
    pub provenance: Provenance,
    pub run: Run,
    pub number: i64,
    pub plan: Digest,
    pub grade_set: Option<Digest>,
    pub grading_policy: Digest,
    pub policy: crate::metrics::Policy,
    pub measurements: Vec<crate::metrics::Measurement>,
    pub status: String,
    pub reason: Option<String>,
    pub cases: Vec<TestView>,
    pub average: Option<String>,
    pub tests: Coverage,
    pub trials: Coverage,
    #[serde(skip)]
    pub draft: Draft,
}

fn parse<T: std::str::FromStr>(s: String) -> store::Result<T> {
    s.parse().map_err(|_| store::Error::Corrupt)
}

impl Store {
    pub fn grade_sets(&self, run: ActivityId) -> Result<Vec<Digest>> {
        if self.schema()? < 19 {
            return Ok(vec![]);
        }
        self.db
            .prepare("SELECT id FROM grade_sets WHERE run_id=?1 ORDER BY rowid")?
            .query_map([run.to_string()], |row| row.get::<_, String>(0))?
            .map(|r| parse(r?).map_err(Into::into))
            .collect()
    }

    /// Only siblings frozen by the same planned launch are conditions.
    pub fn conditions(&self, run: ActivityId) -> Result<Vec<ActivityId>> {
        if self.schema()? < 21 {
            return Ok(vec![]);
        }
        self.db
            .prepare(
                "SELECT l.run_id FROM launch_runs mine
            JOIN comparison_groups g ON mine.request_id=g.request_id
            JOIN launch_runs l ON l.request_id=g.request_id
            WHERE mine.run_id=?1 ORDER BY l.position",
            )?
            .query_map([run.to_string()], |row| row.get::<_, String>(0))?
            .map(|r| parse(r?).map_err(Into::into))
            .collect()
    }

    pub fn resolve_run(&self, name: &str) -> Result<ActivityId> {
        if let Ok(id) = name.parse() {
            return Ok(id);
        }
        let number = name
            .parse::<i64>()
            .map_err(|_| Problem::invalid("run", "Choose a run ID or history number."))?;
        let key: String = self.db.query_row(
            if self.schema()? >= 26 {
                "SELECT run_id FROM all_history WHERE number=?1"
            } else {
                "SELECT run_id FROM history WHERE number=?1"
            },
            [number],
            |r| r.get(0),
        )?;
        Ok(parse(key)?)
    }

    fn judging(
        &self,
        trial: ActivityId,
        policy: Digest,
        original: Option<Digest>,
    ) -> store::Result<Vec<JudgeAttempt>> {
        let mut stmt=self.db.prepare(
            "SELECT a.id,a.state,r.disposition FROM stage_attempts a
             JOIN judge_inputs i ON i.job=a.id JOIN trial_outputs o ON o.job=i.source_job
             JOIN stage_grants g ON g.id=a.grant_id LEFT JOIN attempt_receipts r ON r.job=a.id
             WHERE o.trial=?1 AND ((?3 IS NULL AND a.grading_policy=?2) OR g.plan=?3) ORDER BY a.ordinal")?;
        let mut rows = stmt.query(params![
            trial.to_string(),
            policy.to_string(),
            original.map(|id| id.to_string())
        ])?;
        let mut list = Vec::new();
        while let Some(row) = rows.next()? {
            let state: String = row.get(1)?;
            let disposition: Option<String> = row.get(2)?;
            let reason = match (state.as_str(), disposition.as_deref()) {
                ("failed", Some("\"limit\"")) => Some("Judge output limit exceeded"),
                ("failed", Some("\"malformed\"")) => Some("Judge returned an invalid rating"),
                ("failed", _) => Some("Judge attempt ended without a grade"),
                ("released", _) => {
                    Some("Judge input was not sent. Check disclosure limits and permission.")
                }
                ("unresolved", _) => Some("Judge delivery unconfirmed"),
                _ => None,
            };
            list.push(JudgeAttempt {
                job: parse(row.get(0)?)?,
                state,
                reason,
            });
        }
        Ok(list)
    }

    fn attempts(
        &self,
        trial: ActivityId,
        detail: bool,
        set: Option<Digest>,
    ) -> store::Result<Vec<AttemptView>> {
        let grades = if set.is_some() {
            "revised_grades g ON g.job=o.job AND g.grade_set=?2"
        } else {
            "trial_grades g ON g.job=o.job AND ?2 IS NULL"
        };
        let mut stmt = self.db.prepare(&format!(
            "SELECT a.id,a.state,o.answer,g.result,g.digest FROM trial_bindings t
             JOIN stage_attempts a USING(run_id,case_id,repetition)
             LEFT JOIN trial_outputs o ON o.job=a.id AND o.trial=t.trial
             LEFT JOIN {grades} WHERE t.trial=?1 AND a.stage='execution' ORDER BY a.ordinal"
        ))?;
        let mut rows = stmt.query(params![trial.to_string(), set.map(|s| s.to_string())])?;
        let mut attempts = vec![];
        while let Some(row) = rows.next()? {
            let job = parse(row.get(0)?)?;
            let state: String = row.get(1)?;
            let scope = Scope { job, trial };
            let answer: Option<Digest> = row.get::<_, Option<String>>(2)?.map(parse).transpose()?;
            let outcome = if let Some(body) = row.get::<_, Option<String>>(3)? {
                let digest: String = row.get(4)?;
                let outcome: Outcome = store::decode(&body)?;
                if digest != Digest::document(body.as_bytes()).to_string()
                    || outcome.scope != scope
                    || Some(outcome.answer) != answer
                    || !outcome.simulated
                    || outcome
                        .grade
                        .as_ref()
                        .is_some_and(|g| !g.simulated || g.score > 10)
                {
                    return Err(store::Error::Corrupt);
                }
                Some(outcome)
            } else {
                None
            };
            let output = if detail {
                answer
                    .map(|id| {
                        self.view_artifact(scope, id, Audience::Reviewer, input::FILE_LIMIT)
                            .map_err(|_| store::Error::Corrupt)
                    })
                    .transpose()?
            } else {
                None
            };
            attempts.push(AttemptView {
                answer_saved: answer.is_some(),
                job,
                state,
                outcome,
                output,
            });
        }
        Ok(attempts)
    }

    pub fn inspect(&self, id: ActivityId, focus: Option<(usize, usize)>) -> Result<RunView> {
        self.inspect_set(id, focus, None)
    }

    pub fn inspect_set(
        &self,
        id: ActivityId,
        focus: Option<(usize, usize)>,
        set: Option<Digest>,
    ) -> Result<RunView> {
        let _snapshot = self
            .db
            .is_autocommit()
            .then(|| self.db.unchecked_transaction())
            .transpose()?;
        if self.is_import(id)? {
            return Err(Problem::invalid(
                "imported",
                "Imported reports have no runnable inputs or private answers. Inspect the saved report with show.",
            ));
        }
        let record = self.get(id)?;
        let run = record.run;
        let key = id.to_string();
        let (number, plan, status, reason): (i64, String, String, Option<String>) =
            self.db.query_row(
                "SELECT h.number,q.plan,q.status,q.reason FROM current_runs l
             JOIN history h USING(run_id) JOIN request_state q ON q.id=l.request_id WHERE l.run_id=?1",
                [&key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
        if let Some(reason) = &reason {
            input::check_text(reason)?;
        }
        let plan = parse(plan)?;
        let provenance=if self.schema()? < 20 {None}else{self.db.query_row(
            "SELECT schema_version,app_version,skill_available,observed_use FROM run_provenance WHERE run_id=?1",
            [&key],|r|Ok(Provenance{schema_version:r.get(0)?,app_version:r.get(1)?,skill_available:r.get(2)?,observed_use:r.get(3)?})).optional()?}
            .unwrap_or_else(||Provenance{schema_version:None,app_version:None,skill_available:run.skill.is_some(),observed_use:"unknown".into()});
        if provenance.skill_available != run.skill.is_some()
            || (run.simulated && provenance.observed_use == "verified")
        {
            return Err(store::Error::Corrupt.into());
        }
        let review = self.review(plan)?;
        let grading_policy = if let Some(selected) = set {
            let (derived, policy): (String, String) = self
                .db
                .query_row(
                    "SELECT plan,policy FROM grade_sets WHERE run_id=?1 AND id=?2",
                    params![key, selected.to_string()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
                .ok_or_else(|| {
                    Problem::invalid("grade_set", "Select a grade set belonging to this run.")
                })?;
            let saved = self.review(parse(derived)?)?;
            let p = saved.grading_policy()?;
            if p.to_string() != policy
                || !saved.regrade.is_some_and(|s| {
                    s.id == selected && s.source == plan && s.run == id && s.policy == p
                })
            {
                return Err(store::Error::Corrupt.into());
            }
            p
        } else {
            review.grading_policy()?
        };
        let draft = self.draft(review.draft, Some(review.candidate.draft_revision()))?;
        if review.candidate.suite() != run.suite
            || Digest::document(store::encode(&draft)?.as_bytes()) != review.draft_digest
        {
            return Err(store::Error::Corrupt.into());
        }
        let repetitions = review.candidate.repetitions();
        if focus.is_some_and(|(n, r)| {
            !(1..=draft.rows().len()).contains(&n) || !(1..=repetitions).contains(&r)
        }) {
            return Err(Problem::invalid(
                "trial",
                "Choose a listed case and repetition, starting at one.",
            ));
        }
        let mut slots = BTreeMap::new();
        let mut stmt = self
            .db
            .prepare("SELECT case_id,repetition,trial FROM trial_bindings WHERE run_id=?1")?;
        let mut rows = stmt.query([key])?;
        while let Some(row) = rows.next()? {
            slots.insert(
                (row.get::<_, String>(0)?, row.get::<_, i64>(1)?),
                parse(row.get(2)?)?,
            );
        }
        let mut cases = vec![];
        let mut metrics = vec![];
        for (i, item) in draft.rows().iter().enumerate() {
            let mut trials = vec![];
            let mut values = vec![];
            for repetition in 1..=repetitions {
                let trial = slots
                    .remove(&(item.id.clone(), repetition as i64))
                    .ok_or(store::Error::Corrupt)?;
                let attempts = self.attempts(trial, focus == Some((i + 1, repetition)), set)?;
                let judging = self.judging(trial, grading_policy, set.is_none().then_some(plan))?;
                let last = attempts.last();
                let outcome = last.and_then(|a| a.outcome.as_ref());
                let score = outcome.and_then(|o| o.grade.as_ref()).map(|g| g.score);
                let reason = if score.is_some() {
                    None
                } else if let Some(reason) = judging.last().and_then(|j| j.reason) {
                    Some(reason)
                } else if set.is_some() {
                    Some("Missing grade in this set")
                } else {
                    Some(match outcome.map(|o| o.capture) {
                        Some(crate::evidence::State::Missing) => "Missing answer",
                        Some(crate::evidence::State::Redacted) => "Sensitive answer omitted",
                        Some(crate::evidence::State::Truncated) => "Output limit exceeded",
                        Some(_) => match outcome.and_then(|o| o.observation) {
                            Some(crate::evidence::State::Truncated) => {
                                "Verifier output limit exceeded"
                            }
                            Some(crate::evidence::State::Redacted) => {
                                "Sensitive verifier output omitted"
                            }
                            _ => "Required grading evidence unavailable",
                        },
                        None if last.is_some_and(|a| a.answer_saved) => {
                            "Answer saved, grading incomplete"
                        }
                        None if last.is_some_and(|a| a.state == "unresolved") => {
                            "Delivery unconfirmed"
                        }
                        None if last.is_some() => "Attempt incomplete",
                        None => "Pending",
                    })
                };
                trials.push(TrialView {
                    trial,
                    repetition,
                    attempts,
                    judging,
                    score,
                    reason,
                });
                values.push(Trial {
                    answer: None,
                    explanations: vec![],
                    grade: score.ok_or(Unavailable::Pending),
                });
            }
            metrics.push(Case {
                title: item.title.clone(),
                trials: values,
            });
            cases.push(TestView {
                id: item.id.clone(),
                title: item.title.clone(),
                average: None,
                trials,
            });
        }
        if !slots.is_empty() {
            return Err(store::Error::Corrupt.into());
        }
        let card = results::summarize(&metrics, |s| *s);
        for (case, row) in cases.iter_mut().zip(&card.rows) {
            case.average = row.average.as_ref().map(|x| results::display(Some(x)));
        }
        Ok(RunView {
            provenance,
            run,
            number,
            plan,
            grade_set: set,
            grading_policy,
            policy: review.candidate.policy().clone(),
            measurements: record.measurements,
            status: if set.is_some() && !card.trials.complete() {
                "partial".into()
            } else {
                status
            },
            reason,
            cases,
            average: card.average.as_ref().map(|x| results::display(Some(x))),
            tests: card.tests,
            trials: card.trials,
            draft,
        })
    }
}

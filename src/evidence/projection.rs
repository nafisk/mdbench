//! The recipient gets only the encoded payload. Audit identifiers stay local.
use super::*;
use crate::{
    pack::{CheckKind, Deliverable},
    policy::{
        Field, Projection,
        ledger::{self, Phase, Request},
    },
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub struct JudgePacket {
    pub digest: Digest,
    pub source: Scope,
    pub answer: Digest,
    payload: String,
}

impl JudgePacket {
    pub fn payload(&self) -> &str {
        &self.payload
    }
}

impl Store {
    /// Only release the bytes after the grant, receipt binding and disclosure
    /// digest have committed under the same handoff decision.
    pub fn judge_packet(
        &mut self,
        request: &Request,
        job: ActivityId,
        destination: &Projection,
    ) -> Result<JudgePacket> {
        let result = self.prepare_packet(request, job, destination);
        if result.is_err() {
            let tx = self.write()?;
            let released = tx.execute(
                "UPDATE stage_attempts SET state='released',charged=0
                 WHERE id=?1 AND request_key=?2 AND owner=?3 AND grant_id=?4 AND run_id=?5
                 AND case_id=?6 AND repetition=?7 AND stage='judging' AND state='reserved'",
                params![
                    job.to_string(),
                    request.key.to_string(),
                    request.owner.to_string(),
                    request.grant.to_string(),
                    request.run.to_string(),
                    request.case,
                    request.repetition as i64
                ],
            )?;
            if released > 0 {
                store::commit_authority(tx)?;
            }
        }
        result
    }

    fn prepare_packet(
        &self,
        request: &Request,
        job: ActivityId,
        destination: &Projection,
    ) -> Result<JudgePacket> {
        if request.phase != Phase::Judging {
            return Err(Error::Restricted);
        }
        let tx = self.immediate()?;
        let review = self
            .authorize_stage(request, None, ledger::now().map_err(|_| Error::Restricted)?)
            .map_err(|_| Error::Restricted)?;
        if let Some(spec) = &review.regrade {
            self.check_regrade_input(spec, job)?;
        }
        let settings = &review.settings;
        let policy = settings.projection.as_ref().ok_or(Error::Restricted)?;
        let judge = settings.judge.as_ref().ok_or(Error::Restricted)?;
        if destination != policy
            || policy.producer != "execution"
            || policy.redaction != "public-v1"
            || policy.recipient != judge.recipient
            || policy.model != judge.model
        {
            return Err(Error::Restricted);
        }
        let id = job.to_string();
        let (source_job,trial,answer):(String,String,String)=tx.query_row(
            "SELECT i.source_job,o.trial,i.answer FROM judge_inputs i
             JOIN stage_attempts j ON j.id=i.job JOIN stage_attempts e ON e.id=i.source_job
             JOIN trial_outputs o ON o.job=e.id AND o.answer=i.answer
             JOIN trial_bindings t ON t.trial=o.trial AND t.run_id=e.run_id AND t.repetition=e.repetition AND t.case_id=e.case_id
             WHERE j.id=?1 AND j.owner=?2 AND j.request_key=?3 AND j.grant_id=?4 AND j.run_id=?5
             AND j.case_id=?6 AND j.repetition=?7 AND j.stage='judging' AND j.state='reserved'
             AND e.stage='execution' AND (e.state='completed' OR (e.state='failed' AND e.charged=0 AND EXISTS(SELECT 1 FROM trial_findings f WHERE f.job=e.id))) AND e.run_id=j.run_id
             AND e.case_id=j.case_id AND e.repetition=j.repetition",
             params![id,request.owner.to_string(),request.key.to_string(),request.grant.to_string(),
                 request.run.to_string(),request.case,request.repetition as i64],
             |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        let scope = Scope {
            job: source_job.parse().map_err(|_| Error::WrongScope)?,
            trial: trial.parse().map_err(|_| Error::WrongScope)?,
        };
        let answer = answer.parse().map_err(|_| Error::Changed)?;
        let manifest = self.grading_manifest(&review)?;
        let case = manifest
            .cases
            .iter()
            .find(|c| c.id == request.case)
            .ok_or(Error::WrongScope)?;
        let (required, kind) = match case.deliverable {
            Deliverable::Patch => (Field::Patch, Kind::Patch),
            Deliverable::Text | Deliverable::Document => (Field::Answer, Kind::Answer),
        };
        if !policy.fields.contains(&required) {
            return Err(Error::Restricted);
        }
        let mut fields = BTreeMap::<Field, Value>::new();
        for field in &policy.fields {
            let value = match field {
                Field::Answer | Field::Patch if *field == required => {
                    Value::String(self.required(scope, answer, kind)?)
                }
                Field::Answer | Field::Patch => return Err(Error::WrongKind),
                Field::PublicChecks => Value::Array(
                    case.checks
                        .iter()
                        .filter(|c| matches!(c.kind, CheckKind::Judged | CheckKind::Combined))
                        .map(|c| json!({"id":c.id,"criterion":c.description}))
                        .collect(),
                ),
                Field::VerifierSummary => {
                    let summary: String = tx.query_row(
                        "SELECT summary FROM verification_summaries WHERE source_job=?1",
                        [&source_job],
                        |r| r.get(0),
                    )?;
                    let item =
                        self.verified(scope, summary.parse().map_err(|_| Error::Changed)?)?;
                    if item.header.kind != Kind::Summary || item.header.audience != Audience::Public
                    {
                        return Err(Error::Restricted);
                    }
                    Value::String(item.body.ok_or(Error::Incomplete(item.header.state))?)
                }
            };
            fields.insert(*field, value);
        }
        let payload = store::encode(&fields)?;
        if payload.len() as u64 > policy.bytes {
            return Err(Error::Incomplete(State::Truncated));
        }
        let digest = Digest::document(payload.as_bytes());
        let policy_id = Digest::document(store::encode(policy)?.as_bytes());
        tx.execute(
            "INSERT INTO judge_projections VALUES(?1,?2,?3,?4)",
            params![
                id,
                policy_id.to_string(),
                digest.to_string(),
                payload.len() as i64
            ],
        )?;
        let now = ledger::now().map_err(|_| Error::Restricted)?;
        self.authority(request)
            .and_then(|s| {
                s.check(request.approval, request.plan, settings.budget, now)
                    .map_err(ledger::Error::Permission)
            })
            .map_err(|_| Error::Restricted)?;
        if tx.execute("UPDATE stage_attempts SET state='sent' WHERE id=?1 AND state='reserved' AND reserved_at>?2",
            params![id,now.saturating_sub(i64::try_from(judge.resources.seconds).unwrap_or(i64::MAX))])?!=1{
            return Err(Error::Restricted)
        }
        store::commit_authority(tx)?;
        Ok(JudgePacket {
            digest,
            source: scope,
            answer,
            payload,
        })
    }
}

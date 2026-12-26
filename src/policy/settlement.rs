//! Separate acceptance of an outcome from accounting for a final provider receipt.
use super::ledger::{self, Error, Request};
use crate::{
    evidence::{Kind, Scope},
    identity::{ActivityId, Digest},
    store::{self, Store},
};
use rusqlite::{OptionalExtension, Transaction, params};
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    Accepted(Digest),
    Malformed,
    Missing,
    Limit,
    Transient,
    NotDelivered,
    Cancelled,
}

/// Only a trusted adapter's final receipt is eligible for settlement.
#[derive(Clone, Copy, Serialize)]
pub(crate) struct Settlement {
    pub job: ActivityId,
    pub owner: ActivityId,
    pub receipt: Digest,
    pub charge: u64,
    pub disposition: Disposition,
}

pub(crate) fn settle(tx: &Transaction<'_>, event: Settlement) -> Result<(), Error> {
    let job = event.job.to_string();
    let digest = Digest::document(store::encode(&event)?.as_bytes()).to_string();
    let receipt = event.receipt.to_string();
    let previous = tx
        .query_row(
            "SELECT digest FROM attempt_receipts WHERE job=?1 OR receipt=?2",
            params![job, receipt],
            |r| r.get::<_, String>(0),
        )
        .optional()?;
    if let Some(prior) = previous {
        return if prior == digest {
            Ok(())
        } else {
            Err(Error::Receipt)
        };
    }
    let (state, maximum, ordinal, has_output): (String, i64, i64, bool) = tx.query_row(
        "SELECT state,maximum,ordinal,EXISTS(SELECT 1 FROM trial_outputs WHERE job=?1)
         FROM stage_attempts WHERE id=?1 AND owner=?2",
        params![job, event.owner.to_string()],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let charge = i64::try_from(event.charge).map_err(|_| Error::Receipt)?;
    if !matches!(state.as_str(), "sent" | "unresolved") || charge > maximum {
        return Err(Error::Receipt);
    }
    let (next, retry_at) = match event.disposition {
        Disposition::Accepted(_) => ("completed", None),
        Disposition::NotDelivered if charge != 0 || has_output => return Err(Error::Receipt),
        Disposition::NotDelivered | Disposition::Transient if !has_output => {
            let delay = 1_i64 << (ordinal - 1).clamp(0, 6);
            ("retryable", Some(ledger::now()?.saturating_add(delay)))
        }
        _ => ("failed", None),
    };
    tx.execute(
        "INSERT INTO attempt_receipts VALUES(?1,?2,?3,?4,?5)",
        params![
            job,
            receipt,
            digest,
            store::encode(&event.disposition)?,
            retry_at
        ],
    )?;
    tx.execute(
        "UPDATE stage_attempts SET state=?1,charged=?2 WHERE id=?3",
        params![next, charge, job],
    )?;
    Ok(())
}

impl Store {
    /// Delivery is unknown. Keep the maximum charge and the logical stage reserved.
    pub fn uncertain(&mut self, job: ActivityId, owner: ActivityId) -> Result<(), Error> {
        let tx = self.write()?;
        if tx.execute(
            "UPDATE stage_attempts SET state='unresolved'
            WHERE id=?1 AND owner=?2 AND state IN ('sent','unresolved')",
            params![job.to_string(), owner.to_string()],
        )? != 1
        {
            return Err(Error::Receipt);
        }
        store::commit_authority(tx)?;
        Ok(())
    }

    pub(crate) fn bind_judge_input(
        &self,
        request: &Request,
        id: ActivityId,
        policy: &str,
    ) -> Result<(), Error> {
        let run = request.run.to_string();
        let repetition = i64::try_from(request.repetition).map_err(|_| Error::InvalidSlot)?;
        let (source,trial,answer):(String,String,String)=self.db.query_row(
            "SELECT a.id,o.trial,o.answer FROM stage_attempts a
             JOIN trial_outputs o ON a.id=o.job JOIN trial_bindings t ON t.trial=o.trial
             WHERE a.run_id=?1 AND a.case_id=?2 AND a.repetition=?3 AND a.stage='execution'
               AND (a.state='completed' OR (a.state='failed' AND a.charged=0 AND EXISTS(SELECT 1 FROM trial_findings f WHERE f.job=a.id))) AND t.run_id=a.run_id AND t.case_id=a.case_id AND t.repetition=a.repetition",
            params![run,request.case,repetition],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))
            .optional()?.ok_or(Error::MissingAnswer)?;
        let scope = Scope {
            job: source.parse().map_err(|_| Error::MissingAnswer)?,
            trial: trial.parse().map_err(|_| Error::MissingAnswer)?,
        };
        let pin = answer.parse().map_err(|_| Error::MissingAnswer)?;
        if self.required(scope, pin, Kind::Patch).is_err()
            && self.required(scope, pin, Kind::Answer).is_err()
        {
            return Err(Error::MissingAnswer);
        }
        let changed: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM stage_attempts a JOIN judge_inputs i ON i.job=a.id
                WHERE run_id=?1 AND case_id=?2 AND repetition=?3 AND grading_policy=?4
                AND (i.source_job!=?5 OR i.answer!=?6))",
            params![run, request.case, repetition, policy, source, answer],
            |r| r.get(0),
        )?;
        if changed {
            return Err(Error::MissingAnswer);
        }
        self.db.execute(
            "INSERT INTO judge_inputs VALUES(?1,?2,?3)",
            params![id.to_string(), source, answer],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;

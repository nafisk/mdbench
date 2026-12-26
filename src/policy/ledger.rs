//! Admission is a durable reservation. It does not send anything to a provider.
use super::{Denial, Resources, Scope};
use crate::{
    identity::{ActivityId, Digest},
    input::Root,
    plan::review::{self, Review},
    store::{self, Store},
};
use rusqlite::{OptionalExtension, params};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Execution,
    Judging,
}
impl Phase {
    fn name(self) -> &'static str {
        match self {
            Self::Execution => "execution",
            Self::Judging => "judging",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Request {
    pub plan: Digest,
    pub approval: Digest,
    pub grant: ActivityId,
    pub run: ActivityId,
    pub condition: usize,
    pub case: String,
    pub repetition: usize,
    pub phase: Phase,
    pub owner: ActivityId,
    pub key: ActivityId,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Reservation {
    pub id: ActivityId,
    pub ordinal: i64,
    pub maximum: u64,
    pub resources: Resources,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Store(store::Error),
    Review(review::Error),
    Permission(Denial),
    Bound(&'static str),
    UnknownTariff,
    Claimed,
    InvalidSlot,
    MissingGrant,
    Exhausted,
    Backoff(i64),
    Receipt,
    MissingAnswer,
    JudgeLimit,
}
type Result<T> = std::result::Result<T, Error>;
impl From<store::Error> for Error {
    fn from(e: store::Error) -> Self {
        Self::Store(e)
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Store(e.into())
    }
}
impl From<review::Error> for Error {
    fn from(e: review::Error) -> Self {
        Self::Review(e)
    }
}

pub(crate) fn now() -> Result<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .ok_or(Error::Permission(Denial::Expired))
}

impl Resources {
    pub fn consume(&mut self, used: &Self) -> Result<()> {
        macro_rules! take {
            ($field:ident) => {
                self.$field
                    .checked_sub(used.$field)
                    .ok_or(Error::Bound(stringify!($field)))?
            };
        }
        *self = Self {
            seconds: take!(seconds),
            memory_bytes: take!(memory_bytes),
            processes: take!(processes),
            storage_bytes: take!(storage_bytes),
            output_bytes: take!(output_bytes),
        };
        Ok(())
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Charges {
    pub confirmed: u64,
    pub active: u64,
    pub unresolved: u64,
}
impl Charges {
    fn record(&mut self, state: &str, amount: u64) -> Result<()> {
        let bucket = match state {
            "unresolved" => &mut self.unresolved,
            "reserved" | "sent" => &mut self.active,
            _ => &mut self.confirmed,
        };
        *bucket = bucket
            .checked_add(amount)
            .ok_or(Error::Permission(Denial::Overflow))?;
        Ok(())
    }
    fn check(&self, cap: u64, proposed: u64) -> Result<()> {
        [self.confirmed, self.active, self.unresolved, proposed]
            .into_iter()
            .try_fold(cap, u64::checked_sub)
            .ok_or(Error::Permission(Denial::InsufficientBudget))?;
        Ok(())
    }
}

impl Store {
    pub(crate) fn authority(&self, request: &Request) -> Result<Scope> {
        if super::grant::untrusted_job() {
            return Err(Error::Permission(Denial::InvalidScope));
        }
        let (plan, expires_at, revoked, ceiling, permitted): (String, i64, bool, i64, bool) = self
            .db
            .query_row(
                "SELECT plan,expires,revoked,ceiling,
                principal=?2 AND CASE ?3 WHEN 'execution' THEN execution WHEN 'judging' THEN judging ELSE 0 END
             FROM stage_grants WHERE id=?1 AND partition=?4",
                params![
                    request.grant.to_string(),
                    i64::from(rustix::process::geteuid().as_raw()),
                    request.phase.name(),
                    self.partition()?.to_string()
                ],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?
            .ok_or(Error::MissingGrant)?;
        if !permitted {
            return Err(Error::Permission(Denial::InvalidScope));
        }
        Ok(Scope {
            plan: plan.parse().map_err(|_| store::Error::Corrupt)?,
            expires_at,
            revoked,
            ceiling: u64::try_from(ceiling).map_err(|_| store::Error::Corrupt)?,
        })
    }

    fn usage(&self, plan: Digest, mut capacity: Option<&mut Resources>) -> Result<Charges> {
        let mut costs = Charges::default();
        let mut statement = self.db.prepare(
            "SELECT a.state,coalesce(a.charged,a.maximum),a.resources FROM stage_attempts a
             JOIN stage_grants g ON g.id=a.grant_id WHERE g.plan=?1",
        )?;
        let mut rows = statement.query([plan.to_string()])?;
        while let Some(row) = rows.next()? {
            let state: String = row.get(0)?;
            let amount: i64 = row.get(1)?;
            costs.record(
                &state,
                u64::try_from(amount).map_err(|_| store::Error::Corrupt)?,
            )?;
            if let Some(remaining) = capacity.as_deref_mut()
                && matches!(state.as_str(), "reserved" | "sent" | "unresolved")
            {
                let used: Resources = store::decode(&row.get::<_, String>(2)?)?;
                if !used.valid() {
                    return Err(store::Error::Corrupt.into());
                }
                remaining.consume(&used)?;
            }
        }
        Ok(costs)
    }
    pub fn charges(&self, plan: Digest) -> Result<Charges> {
        self.usage(plan, None)
    }

    pub(crate) fn authorize_stage(
        &self,
        request: &Request,
        local: Option<&Root>,
        time: i64,
    ) -> Result<Review> {
        let scope = self.authority(request)?;
        let frozen:bool=self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM run_bindings WHERE run_id=?1 AND plan=?2 AND condition=?3)",
            params![request.run.to_string(),request.plan.to_string(),request.condition as i64],|r|r.get(0))?;
        let review =
            self.check_revision(request.plan, request.approval, &scope, time, local, frozen)?;
        if review.pilot.is_some() && !crate::runtime::supports(&review) {
            return Err(Error::InvalidSlot);
        }
        if let Some(spec) = &review.regrade {
            if request.phase != Phase::Judging
                || request.run != spec.run
                || !self.regrade_owner(request, spec)?
            {
                return Err(Error::InvalidSlot);
            }
        } else {
            self.check_owner(request)?;
        }
        let c = &review.candidate;
        if request.condition >= c.conditions().len()
            || !(1..=c.repetitions()).contains(&request.repetition)
            || !c.members().iter().any(|m| m.id == request.case)
            || (request.phase == Phase::Judging && !review.judged.contains(&request.case))
        {
            return Err(Error::InvalidSlot);
        }
        Ok(review)
    }

    pub fn reserve(&mut self, request: &Request, local: Option<&Root>) -> Result<Reservation> {
        let tx = self.admission()?;
        let time = now()?;
        let review = self.authorize_stage(request, local, time)?;
        let settings = &review.settings;
        let (stage, policy) = match request.phase {
            Phase::Execution => (&settings.execution, String::new()),
            Phase::Judging => {
                let judge = settings.judge.as_ref().ok_or(Error::InvalidSlot)?;
                (judge, review.grading_policy()?.to_string())
            }
        };
        // Even a pre-existing grant cannot reserve work for an unqualified
        // client. Synthetic ledger tests use the recorded identity with
        // artificial costs. Issuance and dispatch separately require zero cost.
        if !review.candidate.simulated()
            || !settings.privileges.is_empty()
            || !crate::runtime::recorded_identity(&settings.execution)
            || settings
                .judge
                .as_ref()
                .is_some_and(|s| !crate::judge::recorded_identity(s))
        {
            return Err(Error::Permission(Denial::InvalidScope));
        }
        if request.phase == Phase::Judging {
            let exhausted:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM judgment_limits l WHERE grant_id=?1 AND maximum<=
                (SELECT count(*) FROM stage_attempts a WHERE a.grant_id=l.grant_id AND stage='judging' AND state!='released'))",
                [request.grant.to_string()],|r|r.get(0))?;
            if exhausted {
                return Err(Error::JudgeLimit);
            }
        }
        let maximum = stage.max_cost.ok_or(Error::UnknownTariff)?;
        let run = request.run.to_string();
        let plan = review
            .regrade
            .as_ref()
            .map_or(request.plan, |r| r.source)
            .to_string();
        let key = request.key.to_string();
        let repetition = i64::try_from(request.repetition).map_err(|_| Error::InvalidSlot)?;
        let condition = i64::try_from(request.condition).map_err(|_| Error::InvalidSlot)?;
        tx.execute(
            "INSERT INTO run_bindings VALUES(?1,?2,?3) ON CONFLICT DO NOTHING",
            params![run, plan, condition],
        )?;
        let bound: bool = tx.query_row(
            "SELECT plan=?2 AND condition=?3 FROM run_bindings WHERE run_id=?1",
            params![run, plan, condition],
            |r| r.get(0),
        )?;
        if !bound {
            return Err(Error::InvalidSlot);
        }
        let phase = request.phase.name();
        let (previous, blocked, spent): (i64, i64, i64) = tx.query_row(
            "SELECT count(*),count(*) FILTER(WHERE state NOT IN ('released','retryable')),
             count(*) FILTER(WHERE state='retryable') FROM stage_attempts
             WHERE run_id=?1 AND case_id=?2 AND repetition=?3 AND stage=?4 AND grading_policy=?5",
            params![run, request.case, repetition, phase, policy],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        if blocked != 0
            || tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM stage_attempts WHERE request_key=?1)",
                [&key],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Err(Error::Claimed);
        }
        if spent > i64::from(stage.retries) {
            return Err(Error::Exhausted);
        }
        if spent > 0 {
            let until:Option<i64>=tx.query_row(
                "SELECT max(retry_at) FROM stage_attempts a JOIN attempt_receipts r ON r.job=a.id
                 WHERE run_id=?1 AND case_id=?2 AND repetition=?3 AND stage=?4 AND grading_policy=?5",
                params![run,request.case,repetition,phase,policy],|r|r.get(0))?;
            let until = until.ok_or(Error::Receipt)?;
            if time < until {
                return Err(Error::Backoff(until));
            }
        }
        let mut capacity = settings.aggregate.clone();
        let costs = self.usage(request.plan, Some(&mut capacity))?;
        costs.check(settings.budget, maximum)?;
        capacity.consume(&stage.resources)?;
        let id = ActivityId::new().map_err(|_| store::Error::Io)?;
        let ordinal = previous.checked_add(1).ok_or(Error::Exhausted)?;
        let limit = i64::try_from(maximum).map_err(|_| Error::Permission(Denial::Overflow))?;
        let resources = store::encode(&stage.resources)?;
        let scope = self.authority(request)?;
        scope
            .check(request.approval, request.plan, settings.budget, now()?)
            .map_err(Error::Permission)?;
        tx.execute(
            "INSERT INTO stage_attempts(id,run_id,case_id,repetition,stage,grading_policy,ordinal,
            grant_id,owner,request_key,reserved_at,resources,maximum,state)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,'reserved')",
            params![
                id.to_string(),
                run,
                request.case,
                repetition,
                phase,
                policy,
                ordinal,
                request.grant.to_string(),
                request.owner.to_string(),
                key,
                time,
                resources,
                limit
            ],
        )?;
        tx.execute(
            "INSERT INTO runtime_handles SELECT ?1,owner,?2,?3 FROM coordinators WHERE owner=?4",
            params![
                id.to_string(),
                format!("mdbench-{}-{id}", request.owner),
                key,
                request.owner.to_string()
            ],
        )?;
        if request.phase == Phase::Judging {
            self.bind_judge_input(request, id, &policy)?;
            if let Some(spec) = &review.regrade {
                self.check_regrade_input(spec, id)?;
            }
        }
        store::commit_authority(tx)?;
        Ok(Reservation {
            id,
            ordinal,
            maximum,
            resources: stage.resources.clone(),
        })
    }
}

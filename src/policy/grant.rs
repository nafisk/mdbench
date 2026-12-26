//! Local, offline authority for one exact plan. A policy can only narrow that plan.
use super::{Scope, ledger};
use crate::{
    identity::{ActivityId, Digest},
    plan::review::Review,
    store::{self, Store},
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, env, fs, os::unix::fs::MetadataExt};

pub(crate) fn untrusted_job() -> bool {
    [
        "CI",
        "GITHUB_ACTIONS",
        "GITLAB_CI",
        "BUILDKITE",
        "JENKINS_URL",
        "CIRCLECI",
        "TF_BUILD",
    ]
    .iter()
    .any(|s| env::var_os(s).is_some())
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub schema: u32,
    pub principal: u32,
    pub partition: Digest,
    pub plan: Digest,
    pub input_roots: Vec<Digest>,
    pub stages: Vec<String>,
    pub recipients: Vec<String>,
    pub ceiling: u64,
    pub expires: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_judgments: Option<u32>,
}

impl Store {
    /// Disjoint database copies must not inherit execution authority.
    pub fn partition(&self) -> store::Result<Digest> {
        let meta = fs::symlink_metadata(self.db.path().ok_or(store::Error::UnsafeLocation)?)?;
        let installation: String = self.db.query_row(
            "SELECT installation FROM authority_generation WHERE singleton=1",
            [],
            |row| row.get(0),
        )?;
        if installation.parse::<ActivityId>().is_err() || !meta.is_file() || meta.nlink() != 1 {
            return Err(store::Error::UnsafeLocation);
        }
        Ok(Digest::record(
            "host-partition/v2",
            &BTreeMap::from([
                ("installation".into(), Digest::text(&installation)),
                ("device".into(), Digest::integer(meta.dev().into())),
                ("database".into(), Digest::integer(meta.ino().into())),
            ]),
        ))
    }

    pub(crate) fn grant_policy(&self, plan: Digest, review: &Review) -> store::Result<Policy> {
        Ok(Policy {
            schema: 1,
            principal: rustix::process::geteuid().as_raw(),
            plan,
            partition: self.partition()?,
            input_roots: review
                .input_root
                .into_iter()
                .chain(review.condition_roots.values().copied().flatten())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
            stages: if review.pilot.is_some() {
                let mut stages = vec!["pilot".into(), "execution".into()];
                if review.settings.judge.is_some() {
                    stages.push("judging".into());
                }
                stages
            } else if review.regrade.is_some() {
                vec!["judging".into()]
            } else if review.settings.judge.is_some() {
                vec!["execution".into(), "judging".into()]
            } else {
                vec!["execution".into()]
            },
            max_judgments: review
                .settings
                .judge
                .as_ref()
                .map(|_| u32::try_from(review.estimate.judge_attempts))
                .transpose()
                .map_err(|_| store::Error::TooLarge)?,
            recipients: {
                let mut recipients = std::collections::BTreeSet::new();
                if review.regrade.is_none() {
                    recipients.insert(review.settings.execution.recipient.clone());
                }
                if let Some(j) = &review.settings.judge {
                    recipients.insert(j.recipient.clone());
                }
                recipients.into_iter().collect()
            },
            ceiling: review.settings.budget,
            expires: 0,
        })
    }

    pub(crate) fn apply_grant(&mut self, policy: Policy) -> store::Result<ActivityId> {
        let tx = self.immediate()?;
        let denied = store::Error::UnsafeData;
        let now = ledger::now().map_err(|_| store::Error::UnsafeData)?;
        if let Some(plan) = self.author_plan(policy.plan)? {
            let mut expected = self.author_policy(&plan)?;
            expected.expires = policy.expires;
            if untrusted_job() || policy != expected || policy.expires <= now {
                return Err(denied);
            }
            let id = ActivityId::new()?;
            tx.execute("INSERT INTO stage_grants(id,plan,principal,expires,ceiling,execution,judging,partition)
                VALUES(?1,?2,?3,?4,0,0,0,?5)",params![id.to_string(),policy.plan.to_string(),i64::from(policy.principal),policy.expires,policy.partition.to_string()])?;
            store::commit_authority(tx)?;
            return Ok(id);
        }
        let scope = Scope {
            plan: policy.plan,
            expires_at: policy.expires,
            revoked: false,
            ceiling: policy.ceiling,
        };
        let review = self
            .check_review(policy.plan, policy.plan, &scope, now)
            .map_err(|_| store::Error::UnsafeData)?;
        let mut expected = self.grant_policy(policy.plan, &review)?;
        expected.expires = policy.expires;
        if let (Some(limit), Some(allowed)) = (policy.max_judgments, expected.max_judgments)
            && limit <= allowed
        {
            expected.max_judgments = Some(limit);
        }
        if untrusted_job()
            || review.schema != 2
            || policy != expected
            || policy.ceiling != 0
            || !crate::runtime::supports(&review)
        {
            return Err(denied);
        }
        let id = ActivityId::new()?;
        tx.execute(
            "INSERT INTO stage_grants(id,plan,principal,expires,ceiling,execution,judging,partition)
             VALUES(?1,?2,?3,?4,0,?7,?6,?5)",
            params![id.to_string(),policy.plan.to_string(),i64::from(policy.principal),
                policy.expires,policy.partition.to_string(),policy.max_judgments.is_some(),review.regrade.is_none()])?;
        if let Some(limit) = policy.max_judgments {
            tx.execute(
                "INSERT INTO judgment_limits VALUES(?1,?2)",
                params![id.to_string(), limit],
            )?;
        }
        store::commit_authority(tx)?;
        Ok(id)
    }

    pub(crate) fn revoke_grant(&mut self, id: ActivityId) -> store::Result<()> {
        if untrusted_job() {
            return Err(store::Error::UnsafeLocation);
        }
        let partition = self.partition()?;
        let tx = self.write()?;
        if tx.execute(
            "UPDATE stage_grants SET revoked=1 WHERE id=?1 AND principal=?2 AND partition=?3",
            params![
                id.to_string(),
                i64::from(rustix::process::geteuid().as_raw()),
                partition.to_string()
            ],
        )? != 1
        {
            return Err(store::Error::Missing);
        }
        let owners = tx
            .prepare("SELECT owner FROM requests WHERE status='active' AND grant_id=?1")?
            .query_map([id.to_string()], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for owner in owners {
            crate::run::interrupt_owner(&tx, &owner, "Grant revoked.", false)?;
        }
        tx.execute("UPDATE stage_attempts SET state='released',charged=0 WHERE grant_id=?1 AND state='reserved'",
            [id.to_string()])?;
        store::commit_authority(tx)?;
        Ok(())
    }
}

/// A terminal can offer local simulation only. The policy is generated from the
/// persisted plan, never supplied by the skill, pack or terminal editor.
#[cfg(feature = "tui")]
pub struct Consent {
    policy: Policy,
    existing: Option<ActivityId>,
}

#[cfg(feature = "tui")]
impl Consent {
    pub fn scope(&self) -> &Policy {
        &self.policy
    }
    pub fn existing(&self) -> Option<ActivityId> {
        self.existing
    }

    pub fn approve(self, db: &mut Store, reviewed: Digest) -> store::Result<ActivityId> {
        use std::io::{self, IsTerminal};
        if self.policy.plan != reviewed
            || untrusted_job()
            || !io::stdin().is_terminal()
            || !io::stdout().is_terminal()
        {
            return Err(store::Error::UnsafeLocation);
        }
        if let Some(id) = self.existing {
            return Ok(id);
        }
        db.apply_grant(self.policy)
    }
}

#[cfg(feature = "tui")]
impl Store {
    pub fn simulation_consent(&self, plan: Digest) -> store::Result<Consent> {
        use rusqlite::OptionalExtension;
        let denied = store::Error::UnsafeData;
        if let Some(draft) = self.author_plan(plan)? {
            if untrusted_job() {
                return Err(denied);
            }
            let mut policy = self.author_policy(&draft)?;
            self.check_input_location(&policy)?;
            policy.expires = ledger::now()
                .map_err(|_| store::Error::UnsafeData)?
                .checked_add(3600)
                .ok_or(denied)?;
            return Ok(Consent {
                policy,
                existing: None,
            });
        }
        let review = self.review(plan).map_err(|_| store::Error::Corrupt)?;
        if untrusted_job()
            || review.regrade.as_ref().is_some_and(|g| {
                g.reverify
                    || review.estimate.execution_attempts != 0
                    || review.settings.judge.is_none()
            })
            || review.settings.budget != 0
            || !crate::runtime::supports(&review)
        {
            return Err(denied);
        }
        let mut policy = self.grant_policy(plan, &review)?;
        let now = ledger::now().map_err(|_| store::Error::UnsafeData)?;
        policy.expires = now.checked_add(3600).ok_or(store::Error::UnsafeData)?;
        let scope = Scope {
            plan,
            expires_at: policy.expires,
            ceiling: 0,
            revoked: false,
        };
        self.check_review(plan, plan, &scope, now)
            .map_err(|_| store::Error::UnsafeData)?;
        self.check_input_location(&policy)?;
        if review.pilot.is_some() {
            return Ok(Consent {
                policy,
                existing: None,
            });
        }
        let prior:Option<(String,i64)>=self.db.query_row(
            "SELECT g.id,g.expires FROM stage_grants g LEFT JOIN judgment_limits j ON j.grant_id=g.id
             WHERE g.plan=?1 AND g.principal=?2 AND g.partition=?3 AND g.expires>?4
             AND g.ceiling=0 AND g.revoked=0 AND g.execution=?7 AND g.judging=?5
             AND (?5=0 OR j.maximum>=?6+(SELECT count(*) FROM stage_attempts a
                WHERE a.grant_id=g.id AND a.stage='judging' AND a.state!='released'))
             ORDER BY g.expires DESC,g.id LIMIT 1",
             params![plan.to_string(),i64::from(policy.principal),policy.partition.to_string(),now,
                policy.max_judgments.is_some(),policy.max_judgments.unwrap_or(0),review.regrade.is_none()],
             |row|Ok((row.get(0)?,row.get(1)?))).optional()?;
        let existing = if let Some((id, expires)) = prior {
            policy.expires = expires;
            Some(id.parse().map_err(|_| store::Error::Corrupt)?)
        } else {
            None
        };
        Ok(Consent { policy, existing })
    }
    fn check_input_location(&self, policy: &Policy) -> store::Result<()> {
        let path = std::path::Path::new(self.db.path().ok_or(store::Error::UnsafeLocation)?);
        for dir in path
            .ancestors()
            .skip(1)
            .take_while(|p| p.parent().is_some())
        {
            let root = crate::input::Root::open(dir).map_err(|_| store::Error::UnsafeLocation)?;
            if policy
                .input_roots
                .contains(&root.identity().map_err(|_| store::Error::UnsafeLocation)?)
            {
                return Err(store::Error::UnsafeLocation);
            }
        }
        Ok(())
    }
}

//! Draft operations share the request namespace, locks and grant authority with trials.
use super::*;
use crate::{
    draft::Custom,
    identity::ActivityId,
    input::Snapshot,
    pack::Pack,
    policy::{
        grant::{self, Policy},
        ledger,
    },
    report::{Problem, Result},
    run::{self, Launch, Receipt},
    store::Store,
};
use rusqlite::{OptionalExtension, params};
use std::{
    fs::File,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub position: u32,
    pub version: i64,
    pub case: String,
    pub origin: Digest,
    pub content: Option<Digest>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthorPlan {
    pub draft: ActivityId,
    pub revision: i64,
    pub provenance: Provenance,
    pub source: Digest,
    pub skill: Digest,
    pub input_root: Option<Digest>,
    pub tasks: Vec<Task>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validation: Option<crate::validate::Preview>,
}

impl AuthorPlan {
    pub fn stage(&self) -> &'static str {
        if self.validation.is_some() {
            "validation"
        } else {
            "authoring"
        }
    }
    pub fn id(&self) -> store::Result<Digest> {
        Ok(Digest::document(
            store::encode(&("authoring/v1", self))?.as_bytes(),
        ))
    }
}

#[derive(Serialize)]
pub struct Slot {
    pub task: Task,
    pub item: Option<Custom>,
    pub validation: Option<Digest>,
    pub proposal: Option<Custom>,
    pub claim: Option<Digest>,
}

#[derive(Serialize)]
pub struct AuthorDraft {
    pub id: ActivityId,
    pub original: Digest,
    pub revision: i64,
    pub slots: Vec<Slot>,
}

fn denied() -> Problem {
    Problem::invalid(
        "draft",
        "Review the current draft, outstanding deliveries, recorded source and grant.",
    )
}
fn parse<T: std::str::FromStr>(s: String) -> Result<T> {
    s.parse().map_err(|_| store::Error::Corrupt.into())
}
fn pin(item: &Custom) -> store::Result<Digest> {
    Ok(Digest::document(store::encode(item)?.as_bytes()))
}

impl Store {
    pub fn author_plan(&self, id: Digest) -> store::Result<Option<AuthorPlan>> {
        if self.schema()? < 22 {
            return Ok(None);
        }
        let body: Option<String> = self
            .db
            .query_row(
                "SELECT document FROM author_plans JOIN review_plans USING(id) WHERE id=?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        let Some(body) = body else { return Ok(None) };
        let p: AuthorPlan = store::decode(&body)?;
        if p.id()? != id
            || p.provenance.profile != Profile::default()
            || p.provenance
                != p.provenance
                    .profile
                    .capture(p.provenance.operation, p.provenance.informed_by)?
            || p.tasks.is_empty()
            || (p.validation.is_some()
                && (p.revision < 1
                    || p.validation
                        != Some(crate::validate::Preview::recorded(
                            &p.tasks,
                            &p.provenance.profile.validation,
                        )?)))
            || !recorded::supported(p.source)
        {
            return Err(store::Error::Corrupt);
        }
        Ok(Some(p))
    }

    pub fn author_draft(&self, id: ActivityId) -> Result<AuthorDraft> {
        let _view = self
            .db
            .is_autocommit()
            .then(|| self.db.unchecked_transaction())
            .transpose()?;
        let (original, revision): (String, i64) = self.db.query_row(
            "SELECT original,revision FROM author_drafts WHERE id=?1",
            [id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let mut query=self.db.prepare("SELECT position,version,case_id,origin,item,digest,validation,proposal,claim FROM author_slots WHERE draft=?1 ORDER BY position")?;
        let mut rows = query.query([id.to_string()])?;
        let mut slots = vec![];
        while let Some(row) = rows.next()? {
            let opt = |n: usize| -> Result<Option<Digest>> {
                row.get::<_, Option<String>>(n)?.map(parse).transpose()
            };
            let text = |n: usize| -> Result<Option<Custom>> {
                Ok(row
                    .get::<_, Option<String>>(n)?
                    .as_deref()
                    .map(store::decode)
                    .transpose()?)
            };
            let task = Task {
                position: row.get(0)?,
                version: row.get(1)?,
                case: row.get(2)?,
                origin: parse(row.get(3)?)?,
                content: opt(5)?,
            };
            let item = text(4)?;
            if task.position as usize != slots.len() + 1
                || item.as_ref().map(pin).transpose()? != task.content
            {
                return Err(store::Error::Corrupt.into());
            }
            slots.push(Slot {
                task,
                item,
                validation: opt(6)?,
                proposal: text(7)?,
                claim: opt(8)?,
            });
        }
        Ok(AuthorDraft {
            id,
            revision,
            original: parse(original)?,
            slots,
        })
    }

    fn save_author_plan(&self, plan: AuthorPlan) -> Result<Digest> {
        if plan.tasks.is_empty() {
            return Err(Problem::invalid("draft", "No eligible draft slots remain."));
        }
        let id = plan.id()?;
        if self.author_plan(id)?.is_some() {
            return Ok(id);
        }
        // Keep the exact source selection in the common review ledger so
        // quarantine can find active draft owners through the same case pins.
        let pack = self.pinned_pack(plan.source, None)?;
        let setup = crate::draft::Setup {
            count: plan.tasks.len(),
            source: Some(pack.manifest().source.clone()),
            ..Default::default()
        };
        let draft = crate::draft::Draft::select(&[&pack], setup, |p, c| {
            plan.tasks
                .iter()
                .any(|t| t.case == c.id && Some(t.origin) == p.case_revision(&c.id))
        })
        .map_err(|_| denied())?;
        let selection = ActivityId::new().map_err(|_| store::Error::Io)?.to_string();
        let body = store::encode(&draft)?;
        self.db.execute(
            "INSERT INTO drafts VALUES(?1,?2,?3,?4)",
            params![
                selection,
                draft.revision() as i64,
                Digest::document(body.as_bytes()).to_string(),
                body
            ],
        )?;
        self.db.execute(
            "INSERT INTO review_plans VALUES(?1,?2,?3,?4)",
            params![
                id.to_string(),
                selection,
                draft.revision() as i64,
                store::encode(&plan)?
            ],
        )?;
        self.db
            .execute("INSERT INTO author_plans VALUES(?1)", [id.to_string()])?;
        Ok(id)
    }

    pub fn plan_author(&self, pack: &Pack, skill: &Snapshot, count: usize) -> Result<Digest> {
        let tx = self.immediate()?;
        let draft = ActivityId::new().map_err(|_| store::Error::Io)?;
        let tasks = self.new_slots(pack, 0, count)?;
        let skill_id = skill.digest("instruction");
        let plan = AuthorPlan {
            draft,
            revision: 0,
            provenance: Profile::default().capture(Operation::Create, None)?,
            source: pack.revision(),
            skill: skill_id,
            input_root: skill.input_root,
            tasks,
            validation: None,
        };
        let id = self.save_author_plan(plan)?;
        for (name, body) in std::iter::once(("SKILL.md", skill.markdown()))
            .chain(skill.files().iter().map(|(k, v)| (k.as_str(), v.as_str())))
        {
            tx.execute(
                "INSERT INTO author_inputs VALUES(?1,?2,?3)",
                params![draft.to_string(), name, body],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }

    pub fn author_skill(&self, plan: &AuthorPlan) -> Result<Snapshot> {
        let files = self
            .db
            .prepare("SELECT name,body FROM author_inputs WHERE draft=?1")?
            .query_map([plan.draft.to_string()], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let snapshot = Snapshot::restored(files, plan.input_root)?;
        if snapshot.digest("instruction") != plan.skill {
            return Err(store::Error::Corrupt.into());
        }
        Ok(snapshot)
    }

    fn new_slots(&self, pack: &Pack, skip: usize, count: usize) -> Result<Vec<Task>> {
        let max = pack.manifest().cases.len();
        if !recorded::supported(pack.revision()) || count <= skip || count > max {
            return Err(Problem::invalid(
                "count",
                format!("Choose a larger positive total within the {max} distinct recorded cases."),
            ));
        }
        pack.manifest()
            .cases
            .iter()
            .take(count)
            .enumerate()
            .skip(skip)
            .map(|(i, c)| {
                let origin = pack.case_revision(&c.id).ok_or_else(denied)?;
                if !self.case_notices(origin)?.is_empty() {
                    return Err(denied());
                }
                Ok(Task {
                    position: (i + 1) as u32,
                    case: c.id.clone(),
                    version: 0,
                    content: None,
                    origin,
                })
            })
            .collect()
    }

    pub fn plan_author_change(
        &self,
        id: ActivityId,
        op: Operation,
        position_or_total: usize,
    ) -> Result<Digest> {
        let tx = self.immediate()?;
        let d = self.author_draft(id)?;
        if d.slots.iter().any(|s| s.claim.is_some()) {
            return Err(denied());
        }
        let mut plan = self.author_plan(d.original)?.ok_or_else(denied)?;
        plan.revision = d.revision;
        plan.tasks = match op {
            Operation::Create => d
                .slots
                .iter()
                .filter(|s| s.item.is_none())
                .map(|s| s.task.clone())
                .collect(),
            Operation::Extend => self.new_slots(
                &self.pinned_pack(plan.source, None)?,
                d.slots.len(),
                position_or_total,
            )?,
            Operation::Repair | Operation::ProposeChecks => {
                let slot = d
                    .slots
                    .iter()
                    .find(|s| s.task.position as usize == position_or_total && s.item.is_some())
                    .ok_or_else(denied)?;
                vec![slot.task.clone()]
            }
        };
        plan.provenance = plan
            .provenance
            .profile
            .capture(op, plan.provenance.informed_by)?;
        let plan = self.save_author_plan(plan)?;
        tx.commit()?;
        Ok(plan)
    }

    pub fn edit_author_slot(
        &self,
        id: ActivityId,
        revision: i64,
        position: u32,
        item: &Custom,
    ) -> Result<()> {
        item.validate().map_err(|_| denied())?;
        let tx = self.immediate()?;
        let d = self.author_draft(id)?;
        if d.revision != revision {
            return Err(denied());
        }
        let slot = d
            .slots
            .iter()
            .find(|s| s.task.position == position)
            .ok_or_else(denied)?;
        if slot.item.as_ref() == Some(item) {
            return Ok(());
        }
        tx.execute("UPDATE author_slots SET item=?3,digest=?4,version=version+1,validation=NULL,proposal=NULL WHERE draft=?1 AND position=?2",
            params![id.to_string(),position,store::encode(item)?,pin(item)?.to_string()])?;
        self.bump_author(id)?;
        store::commit_authority(tx)?;
        Ok(())
    }

    fn bump_author(&self, id: ActivityId) -> Result<()> {
        self.db.execute(
            "UPDATE author_drafts SET revision=revision+1,updated=?2 WHERE id=?1",
            params![id.to_string(), ledger::now()?],
        )?;
        Ok(())
    }

    pub(crate) fn author_policy(&self, plan: &AuthorPlan) -> store::Result<Policy> {
        Ok(Policy {
            schema: 1,
            principal: rustix::process::geteuid().as_raw(),
            partition: self.partition()?,
            plan: plan.id()?,
            input_roots: plan.input_root.into_iter().collect(),
            stages: vec![plan.stage().into()],
            recipients: vec!["local".into()],
            ceiling: 0,
            expires: 0,
            max_judgments: None,
        })
    }
}

mod dispatch;
#[cfg(test)]
mod tests;
mod validation;

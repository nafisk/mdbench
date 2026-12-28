use super::{dispatch::Batch, *};
use crate::validate::{self, Preview};

impl Store {
    /// This preview neither creates an evaluation nor attaches a candidate.
    pub fn plan_validation(&self, id: ActivityId) -> Result<Digest> {
        let tx = self.immediate()?;
        let d = self.author_draft(id)?;
        if d.slots.iter().any(|s| s.claim.is_some()) {
            return Err(denied());
        }
        let mut plan = self.author_plan(d.original)?.ok_or_else(denied)?;
        plan.revision = d.revision;
        plan.tasks = d
            .slots
            .into_iter()
            .filter(|s| {
                s.proposal.is_none()
                    && s.validation.is_none()
                    && s.item.as_ref().is_some_and(|i| !i.checks.is_empty())
            })
            .map(|s| s.task)
            .collect();
        plan.validation = Some(Preview::recorded(
            &plan.tasks,
            &plan.provenance.profile.validation,
        )?);
        let id = self.save_author_plan(plan)?;
        tx.commit()?;
        Ok(id)
    }

    pub(super) fn validate_slot(
        &self,
        b: &Batch,
        task: &Task,
        pack: &Pack,
        recorded: Digest,
        policy: Digest,
    ) -> Result<bool> {
        let controls = validate::controls(pack, task, task.content == Some(recorded))?;
        let draft = b.plan.draft.to_string();
        let request = b.request.to_string();
        let tx = self.immediate()?;
        let grant:String=tx.query_row("SELECT grant_id FROM requests r JOIN draft_attempts a ON a.request_id=r.id
            JOIN author_slots s ON s.claim=r.id WHERE r.id=?1 AND r.status='active' AND a.stage='validation'
            AND a.state='sent' AND s.draft=?2 AND s.position=?3 AND s.version=?4 AND s.digest=?5",
            params![request,draft,task.position,task.version,task.content.ok_or_else(denied)?.to_string()],|r|r.get(0))?;
        self.authorize_draft(b.plan.id()?, parse(grant)?)?;
        if !self.case_notices(task.origin)?.is_empty() {
            return Err(denied());
        }
        let proof = if controls.iter().all(|c| c.matches_recording) {
            Some(validate::code::check(pack, &task.case).ok_or_else(denied)?)
        } else {
            None
        };
        let mut outcomes = vec![];
        for c in &controls {
            let key = params![
                draft,
                task.position,
                c.role,
                c.subject.to_string(),
                policy.to_string()
            ];
            let fresh = tx.execute(
                "INSERT INTO draft_controls VALUES(?1,?2,?3,?4,?5,'validation',?6,?7,NULL)
                ON CONFLICT DO NOTHING",
                params![
                    draft,
                    task.position,
                    c.role,
                    c.subject.to_string(),
                    policy.to_string(),
                    request,
                    c.expected()
                ],
            )?;
            let observed = if fresh == 1 {
                // No external work here. Rollback removes an unfinished local claim.
                let result = match &proof {
                    Some(proof) => proof.get(&c.role).ok_or_else(denied)?.observed(),
                    None => "unverified",
                };
                tx.execute("UPDATE draft_controls SET observed=?1 WHERE request_id=?2 AND position=?3 AND control=?4 AND observed IS NULL",
                    params![result,request,task.position,c.role])?;
                result.to_owned()
            } else {
                let (expected,observed):(String,String)=tx.query_row("SELECT expected,observed FROM draft_controls
                    WHERE draft=?1 AND position=?2 AND control=?3 AND subject=?4 AND policy=?5 AND stage='validation'",key,|r|Ok((r.get(0)?,r.get(1)?)))?;
                if expected != c.expected() {
                    return Err(store::Error::Corrupt.into());
                }
                observed
            };
            outcomes.push((&c.role, c.expected(), observed));
        }
        let agreed = proof.is_some()
            && outcomes.len() == 5
            && outcomes
                .iter()
                .all(|(_, expected, observed)| expected == observed);
        let document = store::encode(&(
            "validation/v2",
            &proof,
            b.plan.draft,
            task.position,
            task.origin,
            task.content,
            policy,
            outcomes,
        ))?;
        let receipt = Digest::document(document.as_bytes());
        tx.execute(
            "INSERT INTO validation_evidence VALUES(?1,?2) ON CONFLICT DO NOTHING",
            params![receipt.to_string(), document],
        )?;
        if tx.execute("UPDATE author_slots SET claim=NULL,validation=?1 WHERE draft=?2 AND position=?3 AND claim=?4 AND version=?5",
            params![agreed.then(||receipt.to_string()),draft,task.position,request,task.version])?!=1{return Err(denied())}
        self.bump_author(b.plan.draft)?;
        store::commit_authority(tx)?;
        Ok(agreed)
    }
}

impl Store {
    /// Apply only reviewed check fields. Neither accepting nor dismissing a
    /// suggestion runs a check or replaces the assignment being edited.
    pub fn review_proposal(
        &self,
        id: ActivityId,
        revision: i64,
        position: u32,
        accept: bool,
    ) -> Result<()> {
        let tx = self.immediate()?;
        let draft = self.author_draft(id)?;
        if draft.revision != revision {
            return Err(denied());
        }
        let slot = draft
            .slots
            .into_iter()
            .find(|s| s.task.position == position && s.claim.is_none())
            .ok_or_else(denied)?;
        let proposed = slot.proposal.ok_or_else(denied)?;
        let mut item = slot.item.ok_or_else(denied)?;
        if accept {
            let original = self.author_plan(draft.original)?.ok_or_else(denied)?;
            let pack = self.pinned_pack(original.source, None)?;
            if proposed != recorded::case(&pack, &slot.task.case, &mut BTreeSet::new())?
                || proposed.assignment != item.assignment
                || proposed.setup != item.setup
                || proposed.expected != item.expected
            {
                return Err(Problem::invalid(
                    "proposal",
                    "The supplied examples do not cover the edited assignment. Review its checks separately.",
                ));
            }
            item.checks = proposed.checks;
            item.improvements = proposed.improvements;
        }
        let digest = store::digest(&item)?.to_string();
        if tx.execute(
            "UPDATE author_slots SET proposal=NULL,version=version+1,item=?1,digest=?2,
                validation=CASE WHEN digest=?2 THEN validation END
                WHERE draft=?3 AND position=?4 AND version=?5 AND claim IS NULL",
            params![
                store::encode(&item)?,
                digest,
                id.to_string(),
                position,
                slot.task.version
            ],
        )? != 1
        {
            return Err(denied());
        }
        self.bump_author(id)?;
        store::commit_authority(tx)?;
        Ok(())
    }
}

impl Slot {
    pub fn status(&self) -> &'static str {
        if self.claim.is_some() {
            "Pending"
        } else if self.proposal.is_some() {
            "Review checks"
        } else if self.validation.is_some() {
            "Ready"
        } else if self.item.is_none() {
            "Missing"
        } else if self.item.as_ref().is_some_and(|s| s.checks.is_empty()) {
            "Needs checks"
        } else {
            "Needs validation"
        }
    }
}

impl Store {
    pub fn validation_issue(&self, id: ActivityId, slot: &Slot) -> Result<Option<&'static str>> {
        if slot.validation.is_some() || slot.task.content.is_none() || self.schema()? < 23 {
            return Ok(None);
        }
        let task = &slot.task;
        let subject = validate::subject(task)?;
        let policy = Preview::recorded(std::slice::from_ref(task), "controls-v1")?.policy;
        let conflict: bool = self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM draft_controls WHERE draft=?1 AND position=?2
             AND subject=?3 AND policy=?4 AND stage='validation' AND observed!=expected)",
            params![
                id.to_string(),
                task.position,
                subject.to_string(),
                policy.to_string()
            ],
            |r| r.get(0),
        )?;
        Ok(conflict
            .then_some("No matching recorded evidence. Repair this test or keep it in draft."))
    }
}

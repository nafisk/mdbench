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
                s.validation.is_none() && s.item.as_ref().is_some_and(|i| !i.checks.is_empty())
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

use super::*;

pub(super) struct Batch {
    pub request: Digest,
    pub plan: AuthorPlan,
    _lock: File,
}

impl Store {
    pub(super) fn authorize_draft(&self, id: Digest, grant: ActivityId) -> Result<()> {
        if grant::untrusted_job() || !self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM stage_grants WHERE id=?1 AND plan=?2 AND principal=?3
               AND partition=?4 AND expires>?5 AND ceiling=0 AND execution=0 AND judging=0 AND revoked=0)",
            params![grant.to_string(),id.to_string(),run::principal(),self.partition()?.to_string(),ledger::now()?],
            |row|row.get::<_,bool>(0))? {return Err(denied())}
        Ok(())
    }

    pub(super) fn reserve_draft(&self, launch: &Launch<'_>) -> Result<Option<Batch>> {
        let request = run::request_id(launch.key)?;
        let key = request.to_string();
        let payload =
            Digest::document(store::encode(&("draft/v1", launch))?.as_bytes()).to_string();
        let tx = self.admission()?;
        let prior: Option<String> = tx
            .query_row(
                "SELECT payload FROM requests WHERE id=?1 AND principal=?2",
                params![key, run::principal()],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(existing) = prior {
            if existing != payload {
                return Err(denied());
            }
            return Ok(None);
        }
        let plan = self.author_plan(launch.plan)?.ok_or_else(denied)?;
        if launch.approval != launch.plan || plan.validation.as_ref().is_some_and(|v| !v.current())
        {
            return Err(denied());
        }
        self.authorize_draft(launch.plan, launch.grant)?;
        let draft = plan.draft.to_string();
        let now = ledger::now()?;
        if plan.revision == 0 {
            if plan.provenance.operation != Operation::Create
                || tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM author_drafts WHERE id=?1)",
                    [&draft],
                    |r| r.get::<_, bool>(0),
                )?
            {
                return Err(denied());
            }
            tx.execute(
                "INSERT INTO author_drafts VALUES(?1,?2,1,?3)",
                params![draft, launch.plan.to_string(), now],
            )?;
        } else if self.author_draft(plan.draft)?.revision != plan.revision
            || self.pending_author_request(plan.draft)?.is_some()
        {
            return Err(denied());
        }
        let owner = ActivityId::new().map_err(|_| store::Error::Io)?;
        tx.execute(
            "INSERT INTO requests VALUES(?1,?2,?3,?4,?5,?6,?7,'active',NULL)",
            params![
                key,
                run::principal(),
                payload,
                launch.plan.to_string(),
                launch.grant.to_string(),
                owner.to_string(),
                now
            ],
        )?;
        let lock = self.register_owner(&tx, launch.plan, &key, owner)?;
        tx.execute(
            "INSERT INTO draft_attempts VALUES(?1,?2,?3,'reserved',0,NULL)",
            params![key, draft, plan.stage()],
        )?;
        for task in &plan.tasks {
            if !self.case_notices(task.origin)?.is_empty() {
                return Err(denied());
            }
            if plan.revision == 0 || plan.provenance.operation == Operation::Extend {
                tx.execute("INSERT INTO author_slots(draft,position,version,case_id,origin) VALUES(?1,?2,0,?3,?4)",
                    params![draft,task.position,task.case,task.origin.to_string()])?;
            }
            if tx.execute("UPDATE author_slots SET claim=?1 WHERE draft=?2 AND position=?3 AND version=?4 AND case_id=?5
                AND origin=?6 AND digest IS ?7 AND claim IS NULL",
                params![key,draft,task.position,task.version,task.case,task.origin.to_string(),task.content.map(|d|d.to_string())])?!=1{return Err(denied())}
        }
        self.bump_author(plan.draft)?;
        store::commit_authority(tx)?;
        Ok(Some(Batch {
            request,
            plan,
            _lock: lock,
        }))
    }

    pub(super) fn handoff_draft(&self, b: &Batch) -> Result<()> {
        let tx = self.immediate()?;
        let key = b.request.to_string();
        let grant: String = tx.query_row(
            "SELECT grant_id FROM requests WHERE id=?1 AND status='active'",
            [&key],
            |r| r.get(0),
        )?;
        self.authorize_draft(b.plan.id()?, parse(grant)?)?;
        for task in &b.plan.tasks {
            if !self.case_notices(task.origin)?.is_empty() {
                return Err(denied());
            }
        }
        if tx.execute(
            "UPDATE draft_attempts SET state='sent' WHERE request_id=?1 AND state='reserved'",
            [&key],
        )? != 1
        {
            return Err(denied());
        }
        store::commit_authority(tx)?;
        Ok(())
    }

    pub(super) fn publish_item(&self, b: &Batch, task: &Task, item: &Custom) -> Result<()> {
        let tx = self.immediate()?;
        let key = b.request.to_string();
        if !self.case_notices(task.origin)?.is_empty() {
            return Err(denied());
        }
        let proposal = b.plan.provenance.operation == Operation::ProposeChecks;
        let digest = store::digest(item)?.to_string();
        let changed = tx.execute(
            "UPDATE author_slots SET version=version+1,claim=NULL,
            item=CASE WHEN ?5 THEN item ELSE ?6 END, digest=CASE WHEN ?5 THEN digest ELSE ?7 END,
            proposal=CASE WHEN ?5 THEN ?6 END, validation=CASE WHEN ?5 THEN validation END
            WHERE draft=?1 AND position=?2 AND version=?3 AND claim=?4
            AND EXISTS(SELECT 1 FROM draft_attempts WHERE request_id=?4 AND state='sent' AND stage='authoring')",
            params![
                b.plan.draft.to_string(),
                task.position,
                task.version,
                key,
                proposal,
                store::encode(item)?,
                digest
            ],
        )?;
        if changed != 1 {
            return Err(denied());
        }
        tx.execute(
            "INSERT INTO author_publications VALUES(?1,?2,?3,?4)",
            params![key, task.position, task.version + 1, digest],
        )?;
        self.bump_author(b.plan.draft)?;
        store::commit_authority(tx)?;
        Ok(())
    }

    /// Only the local recorded adapter can acknowledge that no more items will arrive.
    pub(super) fn finish_batch(&self, b: &Batch, status: &str) -> Result<Receipt> {
        let tx = self.immediate()?;
        let key = b.request.to_string();
        tx.execute("UPDATE draft_attempts SET state=CASE WHEN state='reserved' THEN 'released' ELSE 'completed' END,charged=0
            WHERE request_id=?1 AND state IN ('reserved','sent')",[&key])?;
        tx.execute("UPDATE author_slots SET claim=NULL WHERE claim=?1 AND EXISTS
            (SELECT 1 FROM draft_attempts WHERE request_id=?1 AND state IN ('completed','released'))",[&key])?;
        tx.execute("UPDATE requests SET status=?2,reason=CASE WHEN ?2!='complete' THEN 'Review saved draft items.' END
            WHERE id=?1 AND status='active'",params![key,status])?;
        store::commit_authority(tx)?;
        self.receipt(b.request)
    }

    pub fn run_author(&self, launch: &Launch<'_>, stop: &AtomicBool) -> Result<Receipt> {
        let Some(b) = self.reserve_draft(launch)? else {
            return self.lookup(launch.key);
        };
        let result = (|| {
            if stop.load(Ordering::Acquire) {
                return Ok("cancelled");
            }
            let pack = self.pinned_pack(b.plan.source, None)?;
            self.handoff_draft(&b)?;
            let mut seen = BTreeSet::new();
            let mut complete = true;
            for task in &b.plan.tasks {
                if stop.load(Ordering::Acquire) {
                    return Ok("cancelled");
                }
                if pack.case_revision(&task.case) != Some(task.origin) {
                    return Err(denied());
                }
                let item = recorded::case(&pack, &task.case, &mut seen)?;
                if let Some(preview) = &b.plan.validation {
                    complete &=
                        self.validate_slot(&b, task, &pack, store::digest(&item)?, preview.policy)?;
                } else {
                    self.publish_item(&b, task, &item)?;
                }
            }
            Ok(if complete { "complete" } else { "partial" })
        })();
        match result {
            Ok(status) => self.finish_batch(&b, status),
            Err(_) => self.finish_batch(&b, "partial"),
        }
    }

    /// Inspect a dead local coordinator without reissuing a batch. No remote
    /// adapter is eligible for this proof of finality.
    pub fn reconcile_author(&self, request: Digest) -> Result<Receipt> {
        let tx = self.immediate()?;
        self.settle_draft(&tx, request)?;
        store::commit_authority(tx)?;
        self.receipt(request)
    }

    fn settle_draft(&self, tx: &rusqlite::Transaction<'_>, request: Digest) -> Result<()> {
        let prior = self.receipt(request)?;
        let plan = self.author_plan(prior.plan)?.ok_or_else(denied)?;
        let _lock = self.abandoned_lock(request, prior.plan, true)?;
        let key = request.to_string();
        let state: String = tx.query_row(
            "SELECT state FROM draft_attempts WHERE request_id=?1 AND draft=?2",
            params![key, plan.draft.to_string()],
            |r| r.get(0),
        )?;
        if matches!(state.as_str(), "reserved" | "sent" | "unresolved") {
            tx.execute("UPDATE draft_attempts SET state=CASE WHEN state='reserved' THEN 'released' ELSE 'completed' END,charged=0 WHERE request_id=?1",[&key])?;
            tx.execute("UPDATE author_slots SET claim=NULL WHERE claim=?1", [&key])?;
            tx.execute("UPDATE requests SET status='partial',reason='Recovered local draft.' WHERE id=?1 AND status='active'",[&key])?;
        } else {
            return Err(denied());
        }
        Ok(())
    }

    pub fn pending_author_request(&self, id: ActivityId) -> Result<Option<Digest>> {
        let q = self
            .db
            .query_row(
                "SELECT request_id FROM draft_attempts WHERE draft=?1
            AND state IN ('reserved','sent','unresolved')",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        q.map(parse).transpose()
    }

    pub fn plan_author_recovery(&self, id: ActivityId) -> Result<Digest> {
        let tx = self.immediate()?;
        let q = self.pending_author_request(id)?.ok_or_else(denied)?;
        let token = Digest::list(&[Digest::text("draft-recovery/v1"), q]);
        self.receipt(q)?;
        tx.execute(
            "INSERT INTO draft_recoveries VALUES(?1,?2) ON CONFLICT DO NOTHING",
            params![token.to_string(), q.to_string()],
        )?;
        tx.commit()?;
        Ok(token)
    }

    pub fn recovery_target(&self, token: Digest) -> Result<Option<Digest>> {
        if self.schema()? < 25 {
            return Ok(None);
        }
        let target = self
            .db
            .query_row(
                "SELECT request_id FROM draft_recoveries WHERE id=?1",
                [token.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        let q = target.map(parse).transpose()?;
        if q.is_some_and(|request| {
            Digest::list(&[Digest::text("draft-recovery/v1"), request]) != token
        }) {
            return Err(denied());
        }
        Ok(q)
    }

    pub fn run_author_recovery(&self, approved: Digest, key: &str) -> Result<Receipt> {
        let tx = self.immediate()?;
        let target = self.recovery_target(approved)?.ok_or_else(denied)?;
        let id = run::request_id(key)?;
        let prior: Option<String> = tx
            .query_row(
                "SELECT payload FROM requests WHERE id=?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(prior) = prior {
            if prior != approved.to_string() {
                return Err(denied());
            }
            return self.receipt(id);
        }
        self.settle_draft(&tx, target)?;
        let owner = ActivityId::new().map_err(|_| store::Error::Io)?;
        tx.execute(
            "INSERT INTO requests SELECT ?1,principal,?2,plan,grant_id,?3,?4,'complete',NULL
            FROM requests WHERE id=?5",
            params![
                id.to_string(),
                approved.to_string(),
                owner.to_string(),
                ledger::now()?,
                target.to_string()
            ],
        )?;
        store::commit_authority(tx)?;
        self.receipt(id)
    }
}

use super::*;

impl Recovery {
    fn operation(&self, check_only: bool) -> Result<Digest> {
        if !check_only {
            return self.approval();
        }
        Ok(Digest::document(
            store::encode(&("reconcile/v1", self))?.as_bytes(),
        ))
    }
    pub fn remedy(&self) -> &'static str {
        match self.status.as_str() {
            "active" => {
                "Inspect the active request. Reconcile only after its coordinator has stopped."
            }
            _ if !self.pending.is_empty() => {
                "Check saved receipts. Unconfirmed deliveries remain reserved."
            }
            "closed" => "Closed with saved results. Start a linked run for new work.",
            "complete" => "All work finished.",
            _ if self.remaining.is_empty() => {
                "No safe stages remain. Close this run or start a linked run."
            }
            _ => "Review the remaining work with plan --continue and use a fresh request key.",
        }
    }
}

impl Store {
    pub fn close_run(&self, run: ActivityId) -> Result<Recovery> {
        self.close_reviewed(run, None)
    }

    /// A UI confirmation must never close a continuation started since review.
    pub fn close_reviewed(&self, run: ActivityId, expected: Option<Digest>) -> Result<Recovery> {
        let tx = self.immediate()?;
        let view = self.remaining(run)?;
        if expected.is_some_and(|id| id != view.previous) {
            return Err(blocked());
        }
        if !matches!(
            view.status.as_str(),
            "cancelled" | "failed" | "partial" | "closed"
        ) {
            return Err(blocked());
        }
        let _lock = self.abandoned_lock(view.previous, view.plan, true)?;
        tx.execute(
            "INSERT INTO closed_requests VALUES(?1,?2) ON CONFLICT DO NOTHING",
            params![view.previous.to_string(), ledger::now()?],
        )?;
        let closed = self.remaining(run)?;
        store::commit_authority(tx)?;
        Ok(closed)
    }

    pub fn plan_recovery(&self, run: ActivityId, check_only: bool) -> Result<(Digest, Recovery)> {
        let tx = self.immediate()?;
        let view = self.remaining(run)?;
        let id = view
            .operation(check_only)
            .map_err(|_| Problem::invalid("continue", view.remedy()))?;
        tx.execute(
            "INSERT INTO recovery_plans VALUES(?1,?2,?3) ON CONFLICT DO NOTHING",
            params![id.to_string(), check_only, store::encode(&view)?],
        )?;
        tx.commit()?;
        Ok((id, view))
    }

    pub fn recovery_plan(&self, id: Digest) -> Result<Option<(bool, Recovery)>> {
        let Some((check, document)) = self
            .db
            .query_row(
                "SELECT check_only,document FROM recovery_plans WHERE id=?1",
                [id.to_string()],
                |r| Ok((r.get::<_, bool>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()?
        else {
            return Ok(None);
        };
        let view: Recovery = store::decode(&document)?;
        if view.operation(check)? != id {
            return Err(blocked());
        }
        Ok(Some((check, view)))
    }

    pub fn check_receipts(&self, id: Digest, key: &str) -> Result<Receipt> {
        let request = request_id(key)?;
        let (true, view) = self.recovery_plan(id)?.ok_or_else(blocked)? else {
            return Err(blocked());
        };
        let tx = self.immediate()?;
        let prior: Option<String> = tx
            .query_row(
                "SELECT payload FROM requests WHERE id=?1 AND principal=?2",
                params![request.to_string(), principal()],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(prior) = prior {
            if prior != id.to_string() {
                return Err(blocked());
            }
            return self.receipt(request);
        }
        let current = self.remaining(view.run)?;
        if current.operation(true)? != id {
            return Err(blocked());
        }
        let _lock = self.abandoned_lock(current.previous, current.plan, true)?;
        let report = self.check_delivery(&tx, current)?;
        // A local status check inherits the original scope for audit only.
        // It has no slots, active lease, or provider transport.
        tx.execute(
            "INSERT INTO requests SELECT ?1,principal,?2,plan,grant_id,?3,?4,'complete',NULL
                FROM requests WHERE id=?5",
            params![
                request.to_string(),
                id.to_string(),
                activity()?.to_string(),
                ledger::now()?,
                view.previous.to_string()
            ],
        )?;
        tx.execute(
            "INSERT INTO reconciliations VALUES(?1,?2,?3)",
            params![request.to_string(), id.to_string(), store::encode(&report)?],
        )?;
        store::commit_authority(tx)?;
        self.receipt(request)
    }

    pub fn delivery_report(&self, request: Digest) -> Result<Option<Recovery>> {
        let body: Option<String> = self
            .db
            .query_row(
                "SELECT document FROM reconciliations WHERE request_id=?1",
                [request.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        Ok(body.map(|doc| store::decode(&doc)).transpose()?)
    }
}

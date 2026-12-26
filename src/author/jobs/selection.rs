//! A preview names the exact saved slots and proof. Only admission freezes
//! the selection. A replay uses a previously frozen run instead of the editor.
use super::*;
use crate::{
    draft::{Conditions, Draft, Setup},
    input::Skill,
    plan::{Preview, review::Review},
    policy::Settings,
    validate,
};

fn needs_checks() -> Problem {
    Problem::invalid(
        "validation",
        "Finish pending work and validate each current test before planning an evaluation.",
    )
}

impl Store {
    fn reviewed_selection(&self, d: &AuthorDraft, pack: &Pack) -> Result<Preview> {
        let original = self.author_plan(d.original)?.ok_or_else(denied)?;
        if original.source != recorded::revision()
            || original.draft != d.id
            || pack.revision() != original.source
            || d.slots.is_empty()
        {
            return Err(denied());
        }
        let mut pins = BTreeMap::new();
        let mut ordered = vec![];
        let mut seen = BTreeSet::new();
        for slot in &d.slots {
            let task = &slot.task;
            let validation = slot.validation.ok_or_else(needs_checks)?;
            let item = recorded::case(pack, &task.case, &mut seen)?;
            if slot.claim.is_some()
                || slot.proposal.is_some()
                || slot.item.as_ref() != Some(&item)
                || pack.case_revision(&task.case) != Some(task.origin)
                || !self.case_notices(task.origin)?.is_empty()
            {
                return Err(needs_checks());
            }
            let document: String = self
                .db
                .query_row(
                    "SELECT document FROM validation_evidence WHERE digest=?1",
                    [validation.to_string()],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or_else(needs_checks)?;
            let policy = validate::Preview::recorded(
                std::slice::from_ref(task),
                &original.provenance.profile.validation,
            )?
            .policy;
            let proof = validate::code::check(pack, &task.case).ok_or_else(needs_checks)?;
            let controls = validate::controls(pack, task, true)?;
            let outcomes = controls
                .iter()
                .map(|c| (&c.role, c.expected(), c.expected()))
                .collect::<Vec<_>>();
            let expected = store::encode(&(
                "validation/v2",
                proof,
                d.id,
                task.position,
                task.origin,
                task.content,
                policy,
                outcomes,
            ))?;
            if expected != document
                || Digest::document(document.as_bytes()) != validation
                || pins.insert(task.origin, validation).is_some()
            {
                return Err(needs_checks());
            }
            ordered.push((task, validation));
        }
        let binding = Digest::document(
            store::encode(&("selection/author/v1", d.id, d.original, d.revision, ordered))?
                .as_bytes(),
        );
        Ok(Preview {
            authoring: Some(binding),
            validations: pins,
            ..Preview::default()
        })
    }

    pub fn plan_authored(
        &mut self,
        id: ActivityId,
        conditions: Conditions,
        settings: Settings,
    ) -> Result<Digest> {
        self.plan_authored_workload(
            id,
            &Setup {
                conditions,
                ..Default::default()
            },
            settings,
        )
    }

    pub fn plan_authored_workload(
        &mut self,
        id: ActivityId,
        workload: &Setup,
        settings: Settings,
    ) -> Result<Digest> {
        let conditions = workload.conditions;
        let tx = self.immediate()?;
        let d = self.author_draft(id)?;
        let original = self.author_plan(d.original)?.ok_or_else(denied)?;
        let pack = self.pinned_pack(original.source, None)?;
        let options = self.reviewed_selection(&d, &pack)?;
        let setup = Setup {
            count: d.slots.len(),
            source: Some(pack.manifest().source.clone()),
            conditions,
            trials: workload.trials,
            workers: workload.workers,
            ..Default::default()
        };
        let draft = Draft::select(&[&pack], setup, |_, _| true).map_err(|_| denied())?;
        let skill = if conditions == Conditions::WithoutSkill {
            Skill::NoSkill
        } else {
            Skill::Reviewed(self.author_skill(&original)?)
        };
        tx.execute(
            "INSERT INTO authored_selections VALUES(?1,?2,?3) ON CONFLICT DO NOTHING",
            params![
                options.authoring.ok_or_else(denied)?.to_string(),
                id.to_string(),
                d.revision
            ],
        )?;
        tx.commit()?;
        let copy = ActivityId::new().map_err(|_| store::Error::Io)?;
        Ok(self.save_plan(copy, &draft, &pack, &skill, &options, settings)?)
    }

    pub(crate) fn check_authored(&self, review: &Review, draft: &Draft) -> Result<()> {
        let token = review.authoring.ok_or_else(denied)?;
        if let Some(parent) = review.parent {
            let saved: String = self.db.query_row(
                "SELECT plan FROM run_bindings WHERE run_id=?1",
                [parent.to_string()],
                |r| r.get(0),
            )?;
            let frozen = self.review(parse(saved)?)?;
            if frozen.authoring != Some(token)
                || frozen.candidate.suite() != review.candidate.suite()
                || frozen.candidate.members() != review.candidate.members()
                || frozen.candidate.source() != review.candidate.source()
            {
                return Err(denied());
            }
            return Ok(());
        }
        let (id, revision): (String, i64) = self.db.query_row(
            "SELECT draft,revision FROM authored_selections WHERE id=?1",
            [token.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let d = self.author_draft(parse(id)?)?;
        if d.revision != revision || d.slots.len() != draft.rows().len() {
            return Err(denied());
        }
        let pack = self.pinned_pack(recorded::revision(), None)?;
        let options = self.reviewed_selection(&d, &pack)?;
        if options.authoring != Some(token) {
            return Err(denied());
        }
        for ((s, row), member) in d
            .slots
            .iter()
            .zip(draft.rows())
            .zip(review.candidate.members())
        {
            if row.id != s.task.case
                || row.custom.is_some()
                || row.origin != Some(s.task.origin)
                || s.validation != Some(member.validation)
            {
                return Err(denied());
            }
        }
        Ok(())
    }

    pub fn author_drafts(&self) -> Result<Vec<ActivityId>> {
        if self.schema()? < 22 {
            return Ok(vec![]);
        }
        self.db
            .prepare("SELECT id FROM author_drafts ORDER BY updated DESC, rowid DESC")?
            .query_map([], |r| r.get(0))?
            .map(|r| parse(r?))
            .collect()
    }

    /// Main only needs counts. Leave the potentially large assignment text on disk.
    pub fn draft_progress(&self) -> Result<Vec<(ActivityId, u32, u32)>> {
        if self.schema()? < 22 {
            return Ok(vec![]);
        }
        self.db.prepare("SELECT d.id, count(CASE WHEN s.validation IS NOT NULL AND s.claim IS NULL AND s.proposal IS NULL THEN 1 END), count(s.position)
           FROM author_drafts d LEFT JOIN author_slots s ON s.draft=d.id GROUP BY d.id ORDER BY d.updated DESC,d.rowid DESC")?
            .query_map([],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?
            .map(|r|{let (id,ready,total)=r?;Ok((parse(id)?,ready,total))}).collect()
    }
}

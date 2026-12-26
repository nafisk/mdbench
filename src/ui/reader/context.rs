//! Current comparison, lifecycle warnings and live condition totals.
use super::*;
use mdbench::{compare::Comparison, identity::Digest, pack::registry, report::Result};
#[derive(Default)]
pub(super) struct Context {
    pub baseline: Option<Comparison>,
    pub conditions: Vec<Member>,
    pub focus: bool,
    pub target: Option<ActivityId>,
    pub warning: String,
    pub blocked: bool,
    pub pilot: bool,
}
pub(in crate::ui) struct Member {
    pub id: ActivityId,
    pub label: String,
    pub scored: usize,
    pub total: usize,
    pub average: Option<String>,
}

pub(in crate::ui) fn members(db: &Store, view: &RunView) -> Vec<Member> {
    if view.grade_set.is_some() {
        return vec![];
    }
    let mut data = vec![];
    for id in db.conditions(view.run.id).unwrap_or_default() {
        let sibling;
        let v = if id == view.run.id {
            view
        } else {
            let Ok(other) = db.inspect(id, None) else {
                continue;
            };
            if other.run.suite != view.run.suite || other.plan != view.plan {
                continue;
            }
            sibling = other;
            &sibling
        };
        data.push(Member {
            id,
            label: if v.run.skill.is_none() {
                "None".into()
            } else {
                format!("#{}", v.number)
            },
            scored: v.trials.observed(),
            total: v.trials.planned(),
            average: v.average.clone(),
        });
    }
    data
}

impl Context {
    fn load(db: &Store, v: &RunView) -> Self {
        let conditions = members(db, v);
        let mut ctx = Self {
            conditions,
            pilot: db.review(v.plan).is_ok_and(|r| r.pilot.is_some()),
            ..Default::default()
        };
        if v.status == "complete" {
            let first = v.run.parent.or_else(|| {
                ctx.conditions
                    .iter()
                    .find(|m| m.id != v.run.id)
                    .map(|m| m.id)
            });
            ctx.baseline = first
                .and_then(|b| db.compare(v.run.id, b, v.grade_set, None).ok())
                .filter(|p| p.reasons.is_empty());
        }
        for item in v.draft.rows() {
            let Some(pin) = item.origin else { continue };
            let Ok(notices) = db.case_notices(pin) else {
                ctx.blocked = true;
                ctx.warning.push_str("Cannot verify current case status.\n");
                break;
            };
            if notices.is_empty() {
                continue;
            }
            for n in notices {
                ctx.blocked |= n.action == registry::Action::Quarantine;
                writeln!(ctx.warning, "{}  {:?}\n{}", item.title, n.action, n.reason).unwrap();
            }
            for replacement in db.successors(pin).unwrap_or_default() {
                writeln!(ctx.warning, "Replacement  {replacement}").unwrap();
            }
        }
        ctx
    }
}

impl Reader {
    pub(in crate::ui) fn load(
        db: &Store,
        id: ActivityId,
        focus: Option<(usize, usize)>,
        set: Option<Digest>,
    ) -> Result<Self> {
        let card = if set.is_some() {
            let v = db.inspect_set(id, focus, set)?;
            let pack = db
                .pinned_pack(v.draft.source().revision, None)
                .ok()
                .map(Box::new);
            Card::Run(Box::new(v), pack)
        } else {
            Card::load(db, id, focus)?
        };
        let mut r = Self::new(card);
        if let Card::Run(v, pack) = &r.card {
            r.context = Context::load(db, v);
            if pack.is_none() {
                r.context.blocked = true;
                r.context
                    .warning
                    .push_str("Restore the pinned pack to replay.\n");
            }
        }
        Ok(r)
    }

    pub(in crate::ui) fn from_receipt(
        db: &Store,
        receipt: &mdbench::run::Receipt,
        id: ActivityId,
        focus: Option<(usize, usize)>,
    ) -> Result<Self> {
        let plan = db.review(receipt.plan)?;
        let grade = plan.regrade;
        let mut r = Self::load(db, id, focus, grade.as_ref().map(|g| g.id))?;
        if plan.pilot.is_some() && receipt.status == "complete" {
            r.overlay = Some(Overlay::new("Pilot findings", db.pilot_history(id)?.text()));
        }
        if grade.is_some() && receipt.status != "complete" && receipt.status != "active" {
            r.overlay = Some(Overlay::new(
                "Regrade incomplete",
                receipt
                    .reason
                    .as_deref()
                    .unwrap_or("Missing judgments remain unscored."),
            ));
        }
        Ok(r)
    }
}

impl Reader {
    pub(in crate::ui) fn update_from(&mut self, other: Reader) {
        let focused = self.context.focus;
        self.context = other.context;
        self.context.focus = focused && self.context.conditions.len() > 1;
        if other.overlay.is_some() {
            self.overlay = other.overlay;
        }
        if let Card::Run(view, _) = other.card {
            self.refresh(view);
        }
    }
    pub(super) fn average(&self, v: &RunView) -> String {
        let score = v.average.as_deref().unwrap_or("—");
        match self
            .context
            .baseline
            .as_ref()
            .and_then(|p| p.delta.as_ref())
        {
            Some(d) => format!("{score}  {:>5}", d.amount),
            None => score.into(),
        }
    }
    pub(super) fn heading(&self, f: &mut Frame, v: &RunView) {
        let suffix = if self.running {
            String::new()
        } else if let Some(p) = &self.context.baseline {
            format!("[C vs #{}]", p.baseline.number)
        } else {
            "[C Compare]".into()
        };
        let label = if self.context.pilot && v.run.simulated {
            "Pilot · simulated"
        } else if v.run.simulated {
            "Simulation"
        } else {
            "Saved"
        };
        let mark = if self.context.warning.is_empty() {
            ""
        } else {
            "! "
        };
        f.pair(&format!("{mark}#{}  {label}", v.number), &suffix, false);
        let g = &self.context.conditions;
        if g.len() > 1 && (self.running || self.context.focus) {
            let total = g.iter().map(|m| m.total).sum::<usize>();
            let scored = g.iter().map(|m| m.scored).sum::<usize>();
            let i = g.iter().position(|m| m.id == v.run.id).unwrap_or_default();
            let s = if g.len() == 2 {
                g.iter()
                    .map(|m| {
                        format!(
                            "{}{} {}/{}",
                            if m.id == v.run.id { ">" } else { "" },
                            m.label,
                            m.scored,
                            m.total
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                format!(
                    "{} {}/{}  {}/{}",
                    g[i].label,
                    i + 1,
                    g.len(),
                    g[i].scored,
                    g[i].total
                )
            };
            f.pair(&s, &format!("{scored}/{total} trials"), self.context.focus);
            return;
        }
        let revision = v.grade_set.map(|id| format!("G {}", &id.to_string()[..8]));
        let status = if self.running && self.stopping {
            "Stopping"
        } else if self.running {
            "Running"
        } else if let Some(ref rev) = revision {
            rev
        } else if v.status != "complete" {
            &v.status
        } else if let Some(p) = &self.context.baseline {
            p.collection
        } else {
            &v.draft.source().name
        };
        f.pair(
            status,
            &format!("{}/{} trials", v.trials.observed(), v.trials.planned()),
            false,
        );
    }
}

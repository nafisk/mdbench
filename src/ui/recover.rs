//! Resume is distinct from resolving a receipt or closing a partial run.
use super::{
    Screen,
    frame::Confirm,
    history::History,
    plan::{self, Approval},
    reader::Reader,
};
use mdbench::{
    cli,
    identity::{ActivityId, Digest},
    report::Result,
};
use std::fmt::Write;

pub(super) enum Choice {
    Stop,
    Regrade(Box<Approval>),
    Resume(ActivityId, Digest, Box<Approval>),
    Resolve(ActivityId, Digest),
    Close(ActivityId, Digest),
}

impl Choice {
    pub fn prompt(run: ActivityId, key: char) -> Result<(Self, Confirm)> {
        let db = cli::history()?;
        let saved = db.recovery(run)?;
        let resolve =
            key != 'x' && (key == 'z' || !saved.pending.is_empty() || saved.status == "active");
        let (check, saved) = if resolve {
            let (id, view) = db.plan_recovery(run, true)?;
            (Some(id), view)
        } else {
            (None, saved)
        };
        let mut summary = format!(
            "Request  {}\n{} trials left\n",
            saved.previous,
            saved.remaining.len()
        );
        for p in &saved.pending {
            writeln!(
                summary,
                "Pending  {}\nReserved  {} units",
                p.client_request, p.maximum
            )
            .unwrap();
        }
        if key == 'x' {
            summary.push_str("Keep saved results. This ends continuation for the group. Unresolved charges stay reserved.");
            return Ok((
                Self::Close(run, saved.previous),
                Confirm::new("Close partial run?", summary, "Close run"),
            ));
        }
        if let Some(id) = check {
            summary.push_str("Check saved local receipts only. No resubmission or provider calls.");
            return Ok((
                Self::Resolve(run, id),
                Confirm::new("Resolve deliveries?", summary, "Check receipts"),
            ));
        }
        let (id, current) = db.plan_recovery(run, false)?;
        let approval = Approval::review(&db, current.plan)?;
        let grades = current
            .remaining
            .iter()
            .filter(|r| r.grade_only.is_some())
            .count();
        let summary = format!(
            "{} trials left across all conditions\n{grades} can reuse a saved answer.\n\n{}\nContinuation  {id}",
            current.remaining.len(),
            approval.summary(&db)?
        );
        Ok((
            Self::Resume(run, id, Box::new(approval)),
            Confirm::new("Continue saved run?", summary, "Continue run"),
        ))
    }
    pub fn apply(self, state: &mut Screen) {
        if matches!(self, Self::Stop) {
            state.interrupt();
            return;
        }
        state.defer(move || {
            let run = match self {
                Self::Stop => unreachable!(),
                Self::Regrade(approval) => {
                    let work = approval.accept()?;
                    return Ok(Box::new(move |s| s.launch(work)));
                }
                Self::Resume(run, id, approval) => {
                    let mut work = approval.accept()?;
                    work.resume = Some((run, id));
                    return Ok(Box::new(move |s| s.launch(work)));
                }
                Self::Resolve(run, id) => {
                    cli::history()?.check_receipts(id, &plan::id()?.to_string())?;
                    run
                }
                Self::Close(run, previous) => {
                    cli::history()?.close_reviewed(run, Some(previous))?;
                    run
                }
            };
            let card = Reader::load(&cli::history()?, run, None, None)?;
            let history = History::load();
            Ok(Box::new(move |s| {
                s.history = history;
                s.present(card);
            }))
        });
    }
}

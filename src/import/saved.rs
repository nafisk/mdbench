use super::*;
use crate::{
    compare::{self, Change},
    identity::{ActivityId, Digest},
    report::inert,
    store::Store,
};
use rusqlite::{OptionalExtension, params};
use std::fmt::Write;

impl Store {
    pub fn save_import(&self, inspection: &Inspection) -> Result<(ActivityId, i64)> {
        let doc = &inspection.document;
        let body = store::encode(doc)?;
        let id = ActivityId::new().map_err(store::Error::from)?;
        let title = format!("Imported · {}", doc.source.name);
        let trials: usize = doc.cases.iter().map(|c| c.trials.len()).sum();
        let tx = self.admission()?;
        tx.execute(
            "INSERT INTO report_snapshots(number,run_id,started,title,trials,simulated,body,digest)
            SELECT number,?1,unixepoch(),?2,?3,?4,?5,?6 FROM next_history_number",
            params![
                id.to_string(),
                title,
                i64::try_from(trials).map_err(|_| invalid())?,
                doc.source.simulated,
                body,
                Digest::document(body.as_bytes()).to_string()
            ],
        )?;
        let number = tx.last_insert_rowid();
        tx.commit()?;
        Ok((id, number))
    }

    pub fn is_import(&self, id: ActivityId) -> Result<bool> {
        Ok(self.schema()? >= 26
            && self.db.query_row(
                "SELECT EXISTS(SELECT 1 FROM report_snapshots WHERE run_id=?1)",
                [id.to_string()],
                |r| r.get(0),
            )?)
    }

    pub fn imported(&self, id: ActivityId) -> Result<Option<Inspection>> {
        if self.schema()? < 26 {
            return Ok(None);
        }
        let row: Option<(String, String)> = self
            .db
            .query_row(
                "SELECT body,digest FROM report_snapshots WHERE run_id=?1",
                [id.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((body, digest)) = row else {
            return Ok(None);
        };
        if Digest::document(body.as_bytes()).to_string() != digest {
            return Err(Problem::invalid(
                "damaged",
                "This saved report has changed. Import a verified copy.",
            ));
        }
        read(&body).map(Some)
    }

    pub(crate) fn imported_set(
        &self,
        id: ActivityId,
        set: Option<Digest>,
    ) -> Result<Option<Inspection>> {
        let saved = self.imported(id)?;
        if saved.is_some() && set.is_some() {
            return Err(Problem::invalid(
                "grade_set",
                "An imported report has only the disclosed grades.",
            ));
        }
        Ok(saved)
    }

    pub fn inspect_report(&self, id: ActivityId, set: Option<Digest>) -> Result<Inspection> {
        let _snapshot = self.read_snapshot()?;
        match self.imported_set(id, set)? {
            Some(saved) => Ok(saved),
            None => reconcile(self.local_report(id, set)?),
        }
    }

    pub fn compare_reports(
        &self,
        id: ActivityId,
        baseline: ActivityId,
        set: Option<Digest>,
        other: Option<Digest>,
    ) -> Result<ReportComparison> {
        let _snapshot = self.db.unchecked_transaction()?;
        let left = self.inspect_report(id, set)?;
        let right = self.inspect_report(baseline, other)?;
        let mut reasons = left.reasons.clone();
        reasons.extend(right.reasons.iter().cloned());
        let (a, b) = (&left.document, &right.document);
        if let (Some(x), Some(y)) = (&a.controls, &b.controls) {
            reasons.extend(x.differences(y));
        }
        if a.source.adapter != b.source.adapter
            || a.source.name != b.source.name
            || a.source.revision != b.source.revision
            || a.source.grading_policy != b.source.grading_policy
            || a.source.simulated != b.source.simulated
            || a.selection != b.selection
            || population(a) != population(b)
        {
            reasons.insert("Different populations, source or grading policy".into());
        }
        if left
            .recomputed
            .iter()
            .map(|m| &m.measure)
            .ne(right.recomputed.iter().map(|m| &m.measure))
        {
            reasons.insert("Metric definitions differ".into());
        }
        let mut differences = vec![];
        if reasons.is_empty() {
            let index: BTreeMap<_, _> = b.cases.iter().map(|c| (&c.id, c)).collect();
            for (x, y) in left.recomputed.iter().zip(&right.recomputed) {
                let Some(change) = compare::native_change(x, y) else {
                    reasons.insert("Unknown units or incompatible coverage".into());
                    continue;
                };
                differences.push(Difference {
                    case: None,
                    name: x.measure.name.clone(),
                    change,
                });
                for case in &a.cases {
                    let row = |case: &crate::report::export::Case| {
                        aggregate(std::slice::from_ref(case), &x.measure, &mut BTreeSet::new())
                    };
                    if let (Some(l), Some(r)) = (row(case), row(index[&case.id]))
                        && let Some(change) = compare::native_change(&l, &r)
                    {
                        differences.push(Difference {
                            case: case.id.clone(),
                            name: x.measure.name.clone(),
                            change,
                        });
                    } else {
                        reasons.insert("Missing comparable test evidence".into());
                    }
                }
            }
        }
        if !reasons.is_empty() {
            differences.clear();
        }
        Ok(ReportComparison {
            candidate: id,
            baseline,
            simulated: a.source.simulated,
            reasons,
            differences,
        })
    }
}

fn population(doc: &Document) -> BTreeMap<&Option<String>, (&Option<String>, usize)> {
    doc.cases
        .iter()
        .map(|c| (&c.id, (&c.revision, c.trials.len())))
        .collect()
}

#[derive(Serialize)]
pub struct Difference {
    pub case: Option<String>,
    pub name: String,
    pub change: Change,
}

#[derive(Serialize)]
pub struct ReportComparison {
    pub candidate: ActivityId,
    pub baseline: ActivityId,
    pub simulated: Option<bool>,
    pub reasons: BTreeSet<String>,
    pub differences: Vec<Difference>,
}

impl ReportComparison {
    pub fn text(&self) -> String {
        let mut s = format!(
            "Historical observations · {} against {}",
            self.candidate, self.baseline
        );
        if self.simulated == Some(true) {
            s.push_str("\nSimulated");
        }
        for reason in &self.reasons {
            write!(s, "\nNo delta · {}", inert(reason)).unwrap();
        }
        for d in &self.differences {
            write!(
                s,
                "\n{}  {}  {} {}  {}",
                inert(d.case.as_deref().unwrap_or("Overall")),
                inert(&d.name),
                d.change.amount,
                inert(&d.change.unit),
                d.change.interpretation.unwrap_or("")
            )
            .unwrap();
        }
        s
    }
}

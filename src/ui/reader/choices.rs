//! Local views are separate from actions which can create fresh work.
use super::*;
use crate::ui::{Screen, draft, events::Apply, plan, recover};
use mdbench::{
    identity::Digest,
    policy::Settings,
    report::{Problem, Result},
    run::Replay,
};
type Revision = Option<Digest>;

#[derive(Clone, Copy)]
pub(in crate::ui) enum Pick {
    Cancel,
    Compare,
    Grades,
    Grade(Revision),
    Against(ActivityId, Revision),
    Clear,
    Prior,
    Repeat,
    Pair,
    Without,
    Regrade,
    Pilot,
    Switch(ActivityId),
    Reason,
}

pub(super) struct Picker {
    title: &'static str,
    rows: Vec<(String, Pick, String)>,
    index: usize,
}
impl Picker {
    fn new(title: &'static str) -> Self {
        Self {
            title,
            rows: vec![("Cancel".into(), Pick::Cancel, String::new())],
            index: 0,
        }
    }
    fn add(&mut self, title: impl Into<String>, key: Pick) {
        self.rows.push((title.into(), key, String::new()))
    }
    fn disabled(&mut self, title: String, reason: String) {
        self.rows.push((format!("- {title}"), Pick::Reason, reason));
    }
    pub fn key(&mut self, key: KeyCode, height: usize) -> Option<Pick> {
        match key {
            KeyCode::Escape => return Some(Pick::Cancel),
            KeyCode::Enter => return Some(self.rows[self.index].1),
            KeyCode::Tab => self.index = (self.index + 1) % self.rows.len(),
            KeyCode::BackTab => self.index = (self.index + self.rows.len() - 1) % self.rows.len(),
            _ => scroll(key, &mut self.index, height - 7),
        }
        self.index = self.index.min(self.rows.len() - 1);
        None
    }
    pub fn draw(&self, f: &mut Frame) {
        f.line(self.title);
        f.line("");
        let n = f.height - 7;
        let start = (self.index + 1).saturating_sub(n);
        for (i, (label, _, _)) in self.rows.iter().enumerate().skip(start).take(n) {
            f.choice(i == self.index, label);
        }
        let reason = &self.rows[self.index].2;
        f.line("");
        if reason.is_empty() {
            f.footer("Enter Choose    Esc Back");
        } else {
            f.line(reason);
            f.footer("Enter Why    Esc Back");
        }
    }
}

fn alternative(db: &Store, run: ActivityId) -> Result<Settings> {
    let mut settings = db.review(db.inspect(run, None)?.plan)?.settings;
    let (Some(judge), Some(projection)) = (&mut settings.judge, &mut settings.projection) else {
        return Err(Problem::invalid(
            "judge",
            "These checks have no recorded judge.",
        ));
    };
    judge.model = if judge.model == "simulation-judge-v1" {
        "simulation-judge-v2"
    } else {
        "simulation-judge-v1"
    }
    .into();
    projection.model = judge.model.clone();
    Ok(settings)
}

fn grade_picker(db: &Store, id: ActivityId) -> Result<Picker> {
    let mut p = Picker::new("Grades · saved scores");
    let sets = db.grade_sets(id)?;
    for (i, set) in std::iter::once(None)
        .chain(sets.iter().copied().map(Some))
        .enumerate()
    {
        let label = if i == 0 {
            "Original".into()
        } else {
            format!("Revision {i}")
        };
        match db.inspect_set(id, None, set) {
            Ok(v) => p.add(
                format!(
                    "{label}   {}   {}/{} trials",
                    v.average.as_deref().unwrap_or("—"),
                    v.trials.observed(),
                    v.trials.planned()
                ),
                Pick::Grade(set),
            ),
            Err(e) => p.disabled(label, e.message),
        }
    }
    match alternative(db, id).and_then(|settings| db.preview_regrade(id, settings, false)) {
        Ok(review) => {
            let g = review.regrade.unwrap();
            if !sets.contains(&g.id) || !db.inspect_set(id, None, Some(g.id))?.trials.complete() {
                p.add("Regrade · review new work", Pick::Regrade)
            }
        }
        Err(e) => p.disabled("Regrade".into(), e.message),
    }
    Ok(p)
}

fn public_pair(db: &Store, id: ActivityId, against: ActivityId, set: Revision) -> Result<String> {
    let pair = db.compare_reports(id, against, set, None)?;
    if pair.reasons.is_empty() {
        Ok(pair.text())
    } else {
        Err(Problem::invalid(
            "metrics",
            pair.reasons.into_iter().collect::<Vec<_>>().join("\n"),
        ))
    }
}

fn comparisons(
    db: &Store,
    id: ActivityId,
    set: Revision,
    native: bool,
    replayable: bool,
) -> Result<Picker> {
    let mut p = Picker::new("Compare · saved baselines");
    for row in db.history()?.into_iter().flatten().filter(|s| s.id != id) {
        let mut label = format!("#{}  {}", row.number, row.title);
        if native || !db.has_trial_records(row.id)? {
            match public_pair(db, id, row.id, set) {
                Ok(_) => p.add(label, Pick::Against(row.id, None)),
                Err(e) => p.disabled(label, e.message),
            }
            continue;
        }
        for (i, rev) in std::iter::once(None)
            .chain(
                db.grade_sets(row.id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(Some),
            )
            .enumerate()
        {
            if i > 0 {
                label = format!("#{}  Grades {i}  {}", row.number, row.title);
            }
            match db.compare(id, row.id, set, rev) {
                Ok(pair) if pair.reasons.is_empty() => {
                    p.add(label.clone(), Pick::Against(row.id, rev))
                }
                Ok(pair) => p.disabled(label.clone(), pair.reasons.join("\n")),
                Err(e) => p.disabled(label.clone(), e.message),
            }
        }
    }
    p.add("Clear baseline", Pick::Clear);
    if replayable {
        p.add("New run · without skill", Pick::Without);
        p.add("New pair · skill and no skill", Pick::Pair);
    }
    Ok(p)
}

impl Reader {
    pub(super) fn menu(&mut self, key: KeyCode, height: usize) -> Action {
        let p = self.picker.as_mut().unwrap();
        let Some(pick) = p.key(key, height) else {
            return Action::Stay;
        };
        if matches!(pick, Pick::Reason) {
            self.overlay = Some(Overlay::new("Unavailable", p.rows[p.index].2.clone()));
            return Action::Stay;
        }
        self.picker = None;
        match pick {
            Pick::Cancel => Action::Stay,
            Pick::Clear => {
                self.context.baseline = None;
                Action::Stay
            }
            _ => Action::Pick(pick),
        }
    }

    pub(super) fn move_condition(&mut self, key: KeyCode) -> Action {
        let Card::Run(v, _) = &self.card else {
            return Action::Stay;
        };
        let group = &self.context.conditions;
        let selected = self.context.target.unwrap_or(v.run.id);
        let Some(i) = group.iter().position(|m| m.id == selected) else {
            return Action::Stay;
        };
        let next = if key == KeyCode::Left {
            i + group.len() - 1
        } else {
            i + 1
        };
        let id = group[next % group.len()].id;
        if self.running {
            self.context.target = Some(id);
            Action::Stay
        } else {
            Action::Pick(Pick::Switch(id))
        }
    }
}

impl Screen {
    pub(in crate::ui) fn pick(&mut self, pick: Pick) {
        let Some(r) = &self.reader else { return };
        let (id, set, native, replayable) = match &r.card {
            Card::Imported(id, _) | Card::Native { id, .. } => (*id, None, true, false),
            Card::Run(v, _) => (
                v.run.id,
                v.grade_set,
                false,
                v.run.skill.is_some() && !r.context.blocked,
            ),
        };
        let can_pilot = replayable && set.is_none() && !r.context.pilot;
        let prior = r
            .context
            .baseline
            .as_ref()
            .map(|p| (p.baseline.run, p.baseline.grade_set, p.baseline.number));
        let row = r.row;
        let trial = r.trial;
        self.defer(move || -> Result<Apply> {
            let mut db = mdbench::cli::history()?;
            let picker = match pick {
                Pick::Compare => comparisons(&db, id, set, native, replayable)?,
                Pick::Grades => grade_picker(&db, id)?,
                Pick::Against(other, _) if native || !db.has_trial_records(other)? => {
                    let body = public_pair(&db, id, other, set)?;
                    return Ok(Box::new(move |s| {
                        s.overlay = Some(Overlay::new("Historical changes", body))
                    }));
                }
                Pick::Against(other, rev) => {
                    let pair = db.compare(id, other, set, rev)?;
                    if !pair.reasons.is_empty() {
                        return Err(Problem::invalid("baseline", pair.reasons.join("\n")));
                    }
                    return Ok(Box::new(move |s| {
                        s.reader.as_mut().unwrap().context.baseline = Some(pair)
                    }));
                }
                Pick::Prior => {
                    let (other, rev, number) = prior.ok_or_else(|| {
                        Problem::invalid("baseline", "Choose a compatible baseline with C first.")
                    })?;
                    let current = db.inspect_set(id, None, set)?;
                    let previous = db.inspect_set(other, None, rev)?;
                    let case = previous
                        .cases
                        .iter()
                        .position(|c| c.id == current.cases[row].id)
                        .ok_or_else(|| Problem::failed("Missing baseline case."))?;
                    let detail = db.inspect_set(other, Some((case + 1, trial + 1)), rev)?;
                    let text = output(&detail.cases[case].trials[trial]);
                    return Ok(Box::new(move |s| {
                        s.overlay = Some(Overlay::new(format!("Prior answer  #{number}"), text))
                    }));
                }
                Pick::Switch(_) | Pick::Grade(_) => {
                    let (target, rev, switch) = match pick {
                        Pick::Switch(run) => (run, None, true),
                        Pick::Grade(g) => (id, g, false),
                        _ => unreachable!(),
                    };
                    let mut next = Reader::load(&db, target, None, rev)?;
                    next.context.focus = switch;
                    next.row = row.min(next.card.count().saturating_sub(1));
                    return Ok(Box::new(move |s| {
                        s.feed = Default::default();
                        next.running = s.active.is_some();
                        s.reader = Some(next);
                    }));
                }
                Pick::Pilot => {
                    let history = db.pilot_history(id)?;
                    let mut summary = history.text();
                    if !can_pilot {
                        if set.is_some() {
                            summary = String::from("Choose original grades to inspect a pilot.");
                        } else {
                            summary.push_str(
                                "\nOpen the original evaluation with a skill to start a new pilot.",
                            );
                        }
                        return Ok(Box::new(move |s| {
                            s.overlay = Some(Overlay::new("Pilot findings", summary))
                        }));
                    }
                    let digest = db.plan_replay(
                        id,
                        Replay::Pilot(mdbench::calibration::Target::ScoreAtLeastEight),
                    )?;
                    let approval = plan::Approval::review(&db, digest)?;
                    let dialog = crate::ui::frame::Confirm::new(
                        "Calibration pilot?",
                        format!("{summary}\n\n{}", approval.summary(&db)?),
                        "Run pilot",
                    );
                    return Ok(Box::new(move |s| {
                        s.confirm = Some((recover::Choice::Launch(Box::new(approval)), dialog))
                    }));
                }
                Pick::Regrade => {
                    let settings = alternative(&db, id)?;
                    let digest = db.plan_regrade(id, settings, false)?;
                    let approval = plan::Approval::review(&db, digest)?;
                    let dialog = crate::ui::frame::Confirm::new(
                        "Regrade saved answers?",
                        approval.summary(&db)?,
                        "Regrade",
                    );
                    return Ok(Box::new(move |s| {
                        s.confirm = Some((recover::Choice::Launch(Box::new(approval)), dialog))
                    }));
                }
                Pick::Repeat | Pick::Without | Pick::Pair => {
                    let mode = match pick {
                        Pick::Without => Replay::WithoutSkill,
                        Pick::Pair => Replay::CompareWithoutSkill,
                        _ => Replay::Rerun,
                    };
                    let plan = db.plan_replay(id, mode)?;
                    let mut review = draft::Review::saved(&db, plan)?;
                    review.row = row;
                    return Ok(Box::new(move |s| s.review = Some(review)));
                }
                Pick::Reason | Pick::Cancel | Pick::Clear => unreachable!(),
            };
            Ok(Box::new(move |s| {
                s.reader.as_mut().unwrap().picker = Some(picker)
            }))
        });
    }
}

//! Read-only case browser. The store supplies scores and authorized artifacts.
pub(super) mod choices;
pub(super) mod context;
mod imported;
use super::frame::{Frame, Overlay, scroll};
use choices::{Pick, Picker};
use context::Context;
use mdbench::{
    draft::Item,
    evidence::State,
    identity::ActivityId,
    metrics::{Measurement, Observation, Policy},
    pack::Pack,
    report::{self, inert},
    run::{RunView, TrialView},
    store::Store,
};
use opentui::input::KeyCode;
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Test,
    Expected,
    Result,
}

pub(super) enum Card {
    Run(Box<RunView>, Option<Box<Pack>>),
    Imported(ActivityId, Box<mdbench::import::Inspection>),
    Native {
        id: ActivityId,
        measures: Vec<Measurement>,
        simulated: bool,
    },
}

impl Card {
    pub fn load(db: &Store, id: ActivityId, focus: Option<(usize, usize)>) -> report::Result<Self> {
        if let Some(saved) = db.imported(id)? {
            return Ok(Self::Imported(id, Box::new(saved)));
        }
        let record = db.get(id)?;
        if !record.measurements.is_empty() {
            return Ok(Self::Native {
                id,
                measures: record.measurements,
                simulated: record.run.simulated,
            });
        }
        let view = db.inspect(id, focus)?;
        if view.policy != Policy::TenPoint {
            return Ok(Self::Native {
                id,
                measures: view.measurements,
                simulated: view.run.simulated,
            });
        }
        let pack = db
            .pinned_pack(view.draft.source().revision, None)
            .ok()
            .map(Box::new);
        Ok(Self::Run(Box::new(view), pack))
    }

    fn count(&self) -> usize {
        match self {
            Self::Imported(_, s) => s.document.cases.len() + s.document.reported.len(),
            Self::Run(v, _) => v.cases.len(),
            Self::Native { measures: m, .. } => m.len(),
        }
    }

    fn label(&self, index: usize) -> (&str, String) {
        match self {
            Self::Run(v, _) => {
                let c = &v.cases[index];
                let state = match v.status.as_str() {
                    "active"
                        if c.trials
                            .iter()
                            .any(|t| t.attempts.iter().any(|a| a.answer_saved)) =>
                    {
                        "Scoring"
                    }
                    "active" if c.trials.iter().any(|t| !t.attempts.is_empty()) => "Running",
                    "cancelled" => "Interrupted",
                    "active" => "Queued",
                    _ => "Unscored",
                };
                (&c.title, c.average.clone().unwrap_or_else(|| state.into()))
            }
            Self::Imported(_, s) => imported::label(s, index),
            Self::Native { measures: m, .. } => (&m[index].measure.name, metric(&m[index])),
        }
    }
}

fn metric(m: &Measurement) -> String {
    match &m.observation {
        Observation::Missing(_) => "Missing".into(),
        Observation::Value(f) => {
            let mut value = if f.denominator.get() == 1 {
                f.numerator.to_string()
            } else {
                format!("{}/{}", f.numerator, f.denominator)
            };
            if m.measure.unit.as_deref() == Some("%") {
                value.push('%');
            } else if let Some(unit) = &m.measure.unit {
                write!(value, " {unit}").unwrap();
            }
            value
        }
    }
}

fn metric_detail(m: &Measurement) -> String {
    let mut body = format!("{}\n{}", inert(&m.measure.name), metric(m));
    if let Observation::Missing(reason) = &m.observation {
        write!(body, "\n{}", inert(reason)).unwrap();
    }
    if let Some(n) = m.sample_count {
        write!(body, "\nSamples  {n}").unwrap();
    }
    if let Some(c) = m.coverage {
        write!(body, "\nCoverage  {}/{}", c.observed(), c.planned()).unwrap();
    }
    if let Some(r) = &m.measure.rule {
        write!(body,"\nDenominator  {}\nDirection  {:?}\nAggregate  {:?}\nMissing  {:?}\nCoverage rule  {:?}",
            inert(&r.denominator),r.direction,r.aggregation,r.missing,r.coverage).unwrap();
    } else {
        body.push_str("\nDirection  Unknown\nScoring rules not supplied.");
    }
    body
}

pub(super) struct Brief<'a> {
    pub assignment: &'a str,
    pub expected: String,
    checks: Vec<(&'a str, &'a str)>,
    pub sources: Vec<(&'a str, &'a str)>,
}

impl<'a> Brief<'a> {
    pub fn new(item: &'a Item, pack: Option<&'a Pack>) -> Self {
        if let Some(custom) = &item.custom {
            let mut expected = custom.expected.clone().unwrap_or_default();
            for c in &custom.checks {
                write!(expected, "\n- {c}").unwrap();
            }
            for c in &custom.improvements {
                write!(expected, "\nExtra  {c}").unwrap();
            }
            return Self {
                assignment: &custom.assignment,
                expected,
                checks: vec![],
                sources: vec![("Setup", &custom.setup)],
            };
        }
        let Some((case, mut files)) = pack.and_then(|p| {
            Some((
                p.manifest().cases.iter().find(|c| c.id == item.id)?,
                p.public_files(&item.id)?,
            ))
        }) else {
            return Self {
                assignment: "Public files unavailable for this revision.",
                expected: "References unavailable.".into(),
                checks: vec![],
                sources: vec![],
            };
        };
        let assignment = files
            .remove(case.assignment.as_str())
            .unwrap_or("Assignment unavailable.");
        let mut sources = Vec::new();
        for name in case.starter.iter().chain(&case.sources) {
            if let Some(text) = files.remove(name.as_str()) {
                sources.push((name.as_str(), text));
            }
        }
        sources.extend(files);
        let mut expected = format!("{}\n", case.behavior);
        if let Some((_, contract)) = sources
            .iter()
            .find(|(name, _)| name.ends_with("/contract.md"))
        {
            write!(expected, "\n{contract}\n").unwrap();
        }
        let mut checks = Vec::new();
        for c in &case.checks {
            checks.push((c.id.as_str(), c.description.as_str()));
            let label = if c.improvement { "Extra" } else { "-" };
            writeln!(expected, "\n{label}  {}", c.description).unwrap();
        }
        if !case.private.is_empty() {
            expected.push_str("\nReference files are withheld to keep the evaluation independent.");
        }
        Self {
            assignment,
            expected,
            checks,
            sources,
        }
    }

    fn test(&self, trial: &TrialView, page: usize) -> String {
        let mut body = String::new();
        if let Some(reason) = trial.reason {
            writeln!(body, "{reason}\n").unwrap();
        }
        for (i, (name, _)) in self.sources.iter().skip(page * 9).take(9).enumerate() {
            writeln!(body, "{}  {}", i + 1, name).unwrap();
        }
        write!(body, "\n{}", self.assignment).unwrap();
        body
    }

    fn result(&self, trial: &TrialView) -> String {
        let mut body = String::new();
        let Some(attempt) = trial.attempts.last() else {
            return body;
        };
        if let Some(grade) = attempt.outcome.as_ref().and_then(|o| o.grade.as_ref()) {
            for c in &grade.checks {
                let label = self
                    .checks
                    .iter()
                    .find(|(k, _)| *k == c.check)
                    .map_or(c.check.as_str(), |(_, d)| *d);
                writeln!(body, "+{}  {label}", c.points).unwrap();
                if c.locked {
                    body.push_str("     Bonus requires all core checks.\n");
                }
                if let Some(r) = &c.rating {
                    writeln!(body, "     {}\n     {}", r.reason, inert(&r.quote)).unwrap();
                } else if c.examined > 0 {
                    writeln!(body, "     {} of {} matched", c.matched, c.examined).unwrap();
                }
                if let Some(note) = &c.explanation {
                    writeln!(body, "     {note}").unwrap();
                }
            }
        }
        write!(body, "\nAnswer\n{}", output(trial)).unwrap();
        body
    }
}

fn output(trial: &TrialView) -> String {
    let Some(view) = trial.attempts.iter().rev().find_map(|a| a.output.as_ref()) else {
        return "Saved output unavailable.".into();
    };
    if view.state == State::Complete
        && !view.excerpt
        && let Some(text) = &view.text
    {
        text.clone()
    } else {
        report::artifact(view)
    }
}

pub(super) struct Reader {
    pub card: Card,
    context: Context,
    picker: Option<Picker>,
    pub row: usize,
    pub running: bool,
    pub stopping: bool,
    trial: usize,
    first: usize,
    source_page: usize,
    tab: Option<Tab>,
    offset: usize,
    overlay: Option<Overlay>,
}

pub(super) enum Action {
    Stay,
    Pick(Pick),
    Back,
    Version,
    Load,
    Recover(ActivityId, char),
}

impl Reader {
    pub fn new(card: Card) -> Self {
        Self {
            card,
            context: Context::default(),
            picker: None,
            row: 0,
            running: false,
            stopping: false,
            trial: 0,
            first: 0,
            source_page: 0,
            tab: None,
            offset: 0,
            overlay: None,
        }
    }

    pub fn progress(&mut self, view: Box<RunView>, group: Vec<context::Member>) {
        if self.running
            && self.context.target == Some(view.run.id)
            && let Card::Run(current, _) = &mut self.card
            && current.plan == view.plan
            && current.run.suite == view.run.suite
            && self.context.conditions.iter().any(|m| m.id == view.run.id)
            && view
                .cases
                .get(self.row)
                .is_some_and(|c| self.trial < c.trials.len())
        {
            self.context.target = None;
            self.context.baseline = None;
            self.context.conditions = group;
            if self.tab == Some(Tab::Result)
                && view.cases[self.row].trials[self.trial].score.is_none()
            {
                self.tab = Some(Tab::Test);
            }
            *current = view;
            return;
        }
        if self.running && !group.is_empty() {
            self.context.conditions = group;
        }
        self.refresh(view);
    }

    pub fn selection(&self) -> Option<super::events::Selection> {
        let Card::Run(v, _) = &self.card else {
            return None;
        };
        Some(super::events::Selection::Run(
            self.context.target.unwrap_or(v.run.id),
            v.grade_set,
            self.tab.map(|_| (self.row + 1, self.trial + 1)),
        ))
    }

    pub fn refresh(&mut self, view: Box<RunView>) {
        if let Card::Run(current, _) = &mut self.card
            && current.run.id == view.run.id
            && current.grade_set == view.grade_set
            && current.run.suite == view.run.suite
            && current.cases.len() == view.cases.len()
            && view
                .cases
                .get(self.row)
                .is_some_and(|case| self.trial < case.trials.len())
        {
            *current = view;
            if self.tab == Some(Tab::Result)
                && current.cases[self.row].trials[self.trial].score.is_none()
            {
                self.tab = Some(Tab::Test);
            }
        }
    }

    pub fn key(&mut self, key: KeyCode, height: usize) -> Action {
        use KeyCode::{Char, Enter, Escape, Left, Right};
        if let Some(overlay) = &mut self.overlay {
            if overlay.key(key, height) {
                self.overlay = None;
            }
            return Action::Stay;
        }
        if self.picker.is_some() {
            return self.menu(key, height);
        }
        let count = self.card.count();
        if let Card::Imported(_, saved) = &self.card {
            match key {
                Char('i' | 'r' | 'v' | 'g' | 'o') => {
                    self.overlay = Some(imported::details(saved));
                    return Action::Stay;
                }
                Char('?') => {
                    self.overlay = Some(Overlay::new(
                        "Imported report",
                        "Up/Down  Select test or total\nEnter  Inspect\nI  Source and omissions\nC  Compare\nM  Main",
                    ));
                    return Action::Stay;
                }
                _ => {}
            }
        }
        if key == Char('?') {
            let help = if self.tab.is_none() {
                "Up/Down  Select\nEnter  Inspect\nC  Compare or plan a fresh pair\nG  Grades and regrading\nP  Calibration pilot\nR  Review rerun\nV  New version\nM  Main\nTab then Left/Right  Conditions\n!  Notices\nK  Continue saved work\nZ  Resolve receipts\nX  Close partial run\nEsc  Back or stop"
            } else {
                "T  Test\nE  Expected\nR  Result after scoring\n1–9  Open source\nS  Next group of sources\nO  Saved answer\nA  Attempts\nP  Prior answer\nLeft/Right  Other test\n[ ]  Other trial\nUp/Down  Scroll\nEsc  Back"
            };
            self.overlay = Some(Overlay::new("Help", help));
            return Action::Stay;
        }
        if self.tab.is_none() {
            if key == Char('!') && !self.context.warning.is_empty() {
                self.overlay = Some(Overlay::new("Case notices", self.context.warning.clone()));
                return Action::Stay;
            }
            if matches!(key, KeyCode::Tab | KeyCode::BackTab) && self.context.conditions.len() > 1 {
                self.context.focus = !self.context.focus;
                return Action::Stay;
            }
            if self.context.focus {
                if matches!(key, Left | Right) {
                    return self.move_condition(key);
                }
                self.context.focus = false;
                if key == Escape {
                    return Action::Stay;
                }
            }
            if key == Char('m') {
                return Action::Back;
            }
            if !self.running {
                if key == Char('c') {
                    return Action::Pick(Pick::Compare);
                }
                if let Card::Run(..) = &self.card {
                    if key == Char('p') {
                        return Action::Pick(Pick::Pilot);
                    }
                    if key == Char('g') {
                        return Action::Pick(Pick::Grades);
                    }
                    if matches!(key, Char('r' | 'v')) && self.context.blocked {
                        self.overlay = Some(Overlay::new(
                            "Replay unavailable",
                            self.context.warning.clone(),
                        ));
                        return Action::Stay;
                    }
                    if key == Char('r') {
                        return Action::Pick(Pick::Repeat);
                    }
                }
            }
            if let Char(k @ ('k' | 'z' | 'x')) = key
                && !self.running
                && let Card::Run(v, _) = &self.card
                && v.grade_set.is_none()
                && !matches!(v.status.as_str(), "closed" | "complete")
            {
                return Action::Recover(v.run.id, k);
            }
            if !self.running && key == Char('v') && matches!(self.card, Card::Run(..)) {
                return Action::Version;
            }
            if key == Escape {
                return Action::Back;
            }
            if count == 0 {
                return Action::Stay;
            }
            scroll(key, &mut self.row, height - 7);
            self.row = self.row.min(count - 1);
            if key == Enter {
                match &self.card {
                    Card::Imported(_, s) => self.overlay = Some(imported::inspect(s, self.row)),
                    Card::Native { measures: m, .. } => {
                        self.overlay =
                            Some(Overlay::new("Native metric", metric_detail(&m[self.row])))
                    }
                    Card::Run(v, _) => {
                        self.trial = 0;
                        self.offset = 0;
                        self.source_page = 0;
                        self.tab = Some(if v.cases[self.row].trials[0].score.is_some() {
                            Tab::Result
                        } else {
                            Tab::Test
                        });
                        return Action::Load;
                    }
                }
            }
            return Action::Stay;
        }
        let Card::Run(v, pack) = &self.card else {
            return Action::Stay;
        };
        let trials = &v.cases[self.row].trials;
        let trial = &trials[self.trial];
        match key {
            Escape => self.tab = None,
            Char('t') => self.tab = Some(Tab::Test),
            Char('e') => self.tab = Some(Tab::Expected),
            Char('r') if trial.score.is_some() => self.tab = Some(Tab::Result),
            Char('p') if !self.running => return Action::Pick(Pick::Prior),
            Char('a') => {
                let mut body = String::new();
                for (i, a) in trial.attempts.iter().enumerate() {
                    writeln!(
                        body,
                        "Execution {}  {}\n{}\n{}",
                        i + 1,
                        a.state,
                        a.job,
                        if a.answer_saved {
                            "Answer saved"
                        } else {
                            "No saved answer"
                        }
                    )
                    .unwrap();
                }
                for (i, a) in trial.judging.iter().enumerate() {
                    writeln!(
                        body,
                        "Judge {}  {}\n{}\n{}",
                        i + 1,
                        a.state,
                        a.job,
                        a.reason.unwrap_or("")
                    )
                    .unwrap();
                }
                if body.is_empty() {
                    body.push_str("No attempts recorded.")
                }
                self.overlay = Some(Overlay::new("Attempts", body));
                return Action::Stay;
            }
            Char('o') if trial.attempts.iter().any(|a| a.answer_saved) => {
                self.overlay = Some(Overlay::new("Saved answer", output(trial)));
                return Action::Stay;
            }
            Char('s') if self.tab == Some(Tab::Test) => {
                let b = Brief::new(&v.draft.rows()[self.row], pack.as_deref());
                self.source_page = (self.source_page + 1) % b.sources.len().div_ceil(9).max(1);
            }
            Char(n @ '1'..='9') if self.tab == Some(Tab::Test) => {
                let b = Brief::new(&v.draft.rows()[self.row], pack.as_deref());
                if let Some((name, text)) = b
                    .sources
                    .get(self.source_page * 9 + n as usize - '1' as usize)
                {
                    self.overlay = Some(Overlay::new(format!("Source {n}  {name}"), *text));
                }
                return Action::Stay;
            }
            Left | Right | Char('[' | ']') => {
                let prev = (self.row, self.trial);
                match key {
                    Left => self.row = self.row.saturating_sub(1),
                    Right => self.row = (self.row + 1).min(count - 1),
                    Char('[') => self.trial = self.trial.saturating_sub(1),
                    _ => self.trial = (self.trial + 1).min(trials.len() - 1),
                }
                if prev != (self.row, self.trial) {
                    self.source_page = 0;
                    self.offset = 0;
                    if self.tab == Some(Tab::Result)
                        && v.cases[self.row].trials[self.trial].score.is_none()
                    {
                        self.tab = Some(Tab::Test);
                    }
                    return Action::Load;
                }
                return Action::Stay;
            }
            _ => {
                scroll(key, &mut self.offset, height - 7);
                return Action::Stay;
            }
        }
        self.offset = 0;
        Action::Stay
    }

    pub fn draw(&mut self, f: &mut Frame) {
        if let Some(overlay) = &mut self.overlay {
            overlay.draw(f);
            return;
        }
        if let Some(p) = &self.picker {
            p.draw(f);
            return;
        }
        if let (Some(tab), Card::Run(v, pack)) = (self.tab, &self.card) {
            let trial = &v.cases[self.row].trials[self.trial];
            let item = &v.draft.rows()[self.row];
            let b = Brief::new(item, pack.as_deref());
            let score = trial.score.map(|n| format!("{n} / 10")).unwrap_or_default();
            f.pair(
                &format!("{:02}  {}", self.row + 1, item.title),
                &score,
                true,
            );
            let result = if trial.score.is_none() {
                "Result (none)"
            } else {
                "Result"
            };
            let tabs = [
                (Tab::Test, "Test"),
                (Tab::Expected, "Expected"),
                (Tab::Result, result),
            ]
            .map(|(t, name)| {
                if t == tab {
                    format!("[{name}]")
                } else {
                    name.to_string()
                }
            });
            f.line(&tabs.join("   "));
            f.pair(
                &format!(
                    "Trial {} / {}",
                    self.trial + 1,
                    v.cases[self.row].trials.len()
                ),
                if self.running {
                    "Running"
                } else if v.run.simulated {
                    "Simulation"
                } else {
                    ""
                },
                false,
            );
            if tab == Tab::Test && b.sources.len() > 9 {
                f.line(&format!(
                    "Sources {} / {}   S Next",
                    self.source_page + 1,
                    b.sources.len().div_ceil(9)
                ));
            } else {
                f.line("");
            }
            let body = match tab {
                Tab::Test => b.test(trial, self.source_page),
                Tab::Expected => b.expected,
                Tab::Result => b.result(trial),
            };
            let end = f.prose(&body, &mut self.offset, f.height - 7);
            let mut actions = Vec::new();
            if tab == Tab::Test && !b.sources.is_empty() {
                let n = (b.sources.len() - self.source_page * 9).min(9);
                actions.push(if n == 1 {
                    "1 Source".to_string()
                } else {
                    format!("1-{n} Sources")
                });
            }
            if trial.attempts.iter().any(|a| a.answer_saved) {
                actions.push("O Output".to_string());
            }
            if actions.len() < 2 {
                actions.push(if end { "? Help" } else { "Down More" }.to_string());
            }
            actions.push("Esc Back".to_string());
            if !end && !actions.iter().any(|s| s.contains("More")) {
                f.line("More below");
            }
            f.footer(&actions.join("   "));
            return;
        }
        let n = self.card.count();
        let rows = f.height - 7;
        self.first = self
            .first
            .min(self.row)
            .max((self.row + 1).saturating_sub(rows))
            .min(n.saturating_sub(rows));
        match &self.card {
            Card::Run(v, _) => {
                self.heading(f, v);
            }
            Card::Imported(_, s) => imported::heading(f, s),
            Card::Native { simulated, .. } => {
                f.pair(
                    "Native metrics",
                    if *simulated { "Simulation" } else { "Reported" },
                    false,
                );
                f.line("Original scale and units");
            }
        }
        if self.context.conditions.len() > 1 && (self.running || self.context.focus) {
            let scores = self
                .context
                .conditions
                .iter()
                .map(|m| format!("{}  {}", m.label, m.average.as_deref().unwrap_or("—")))
                .collect::<Vec<_>>()
                .join("   ");
            f.pair(&scores, "Tab Switch", false);
        } else {
            f.line("");
        }
        for i in self.first..(self.first + rows).min(n) {
            let (name, value) = self.card.label(i);
            let delta = self
                .context
                .baseline
                .as_ref()
                .and_then(|p| match &self.card {
                    Card::Run(v, _) => p.rows.iter().find(|r| r.id == v.cases[i].id),
                    _ => None,
                })
                .and_then(|r| r.delta.as_ref());
            let value =
                delta.map_or_else(|| value.clone(), |d| format!("{value}  {:>5}", d.amount));
            let marker = if i == self.row { ">" } else { " " };
            f.pair(
                &format!("{marker}  {:02}  {name}", i + 1),
                &value,
                i == self.row,
            );
        }
        f.line("");
        if let Card::Run(v, _) = &self.card {
            f.pair(
                &format!(
                    "{}  {}/{} tests",
                    if self.running { "Scored" } else { "Average" },
                    v.tests.observed(),
                    v.tests.planned()
                ),
                &self.average(v),
                false,
            );
        } else if let Card::Imported(_, s) = &self.card {
            let d = &s.document;
            f.pair(
                &format!("{} tests · {} totals", d.cases.len(), d.reported.len()),
                "Read only",
                false,
            );
        } else if n == 0 {
            f.line("No reported measurements.");
        }
        f.footer(match &self.card {
            Card::Run(..) if self.context.focus => "Left/Right Switch  Enter Inspect",
            Card::Run(..) if self.running && self.stopping => "Stopping · saving results",
            Card::Run(..) if self.running => "Enter Inspect   Esc Stop   ? Help",
            Card::Run(v, _) if v.status == "active" => "Enter Inspect  Z Resolve  Esc Back",
            Card::Run(v, _)
                if matches!(v.status.as_str(), "partial" | "failed" | "cancelled")
                    && v.grade_set.is_none() =>
            {
                "Enter Inspect  K Continue  Esc Back"
            }
            Card::Run(..) if self.context.blocked => "Enter Inspect   ! Notices   M Main",
            Card::Run(..) if self.context.pilot => "P Findings   C Compare   M Main",
            Card::Run(..) if f.width >= 46 => "R Rerun  V Version  P Pilot  G Grades  M Main",
            Card::Run(..) => "R Rerun  V Version  P Pilot  M Main",
            Card::Imported(..) => "Enter Open  I Info  C Compare  M Main",
            _ => "Enter Inspect    ? Help    Esc Back",
        });
    }
}

#[cfg(test)]
mod tests;

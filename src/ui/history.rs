use super::frame::{Frame, scroll};
use mdbench::{
    cli,
    identity::ActivityId,
    store::{self, Summary},
};
use opentui::input::KeyCode;

#[derive(Default)]
pub(super) struct History {
    rows: Vec<store::Result<Summary>>,
    drafts: Vec<(ActivityId, String)>,
    discoveries: Vec<ActivityId>,
    pub selected: usize,
    pub model: Option<mdbench::author::discovery::Choice>,
    pub error: bool,
}

impl History {
    pub fn load() -> Self {
        match cli::history().and_then(|db| {
            let mut rows = db.history()?;
            let pilots = db.pilot_runs()?;
            for row in rows.iter_mut().flatten() {
                if pilots.contains(&row.id) {
                    row.title = format!("Pilot · {}", row.title);
                }
            }
            let drafts = db
                .draft_progress()?
                .into_iter()
                .map(|(id, checked, count)| {
                    let short = id.to_string();
                    (
                        id,
                        format!("Draft {}   {checked}/{count} ready", &short[..6]),
                    )
                })
                .collect::<Vec<_>>();
            Ok((rows, drafts, db.discoveries()?, db.authoring_model()?))
        }) {
            Ok((rows, drafts, discoveries, model)) => Self {
                model,
                selected: usize::from(
                    !rows.is_empty() || !drafts.is_empty() || !discoveries.is_empty(),
                ),
                drafts,
                discoveries,
                rows,
                error: false,
            },
            Err(_) => Self {
                error: true,
                ..Self::default()
            },
        }
    }

    pub fn current(&self) -> Option<&Summary> {
        self.rows.get(self.selected.checked_sub(1)?)?.as_ref().ok()
    }

    pub fn current_discovery(&self) -> Option<ActivityId> {
        self.discoveries
            .get(
                self.selected
                    .checked_sub(self.rows.len() + self.drafts.len() + 1)?,
            )
            .copied()
    }
    pub fn current_draft(&self) -> Option<ActivityId> {
        self.drafts
            .get(self.selected.checked_sub(self.rows.len() + 1)?)
            .map(|r| r.0)
    }
    pub fn select_draft(&mut self, id: ActivityId) {
        if let Some(i) = self.drafts.iter().position(|r| r.0 == id) {
            self.selected = self.rows.len() + i + 1
        }
    }
    pub fn navigate(&mut self, key: KeyCode, height: usize) {
        let key = match key {
            KeyCode::Tab => KeyCode::Down,
            KeyCode::BackTab => KeyCode::Up,
            other => other,
        };
        scroll(key, &mut self.selected, height - 6);
        self.selected = self
            .selected
            .min(self.rows.len() + self.drafts.len() + self.discoveries.len());
    }

    pub fn draw(&self, f: &mut Frame) {
        f.pair("mdBench", "? Help", false);
        f.line("");
        f.choice(self.selected == 0, "New evaluation");
        f.line("");
        if self.error {
            f.line("History unavailable. Check access.");
        }
        let start = self.selected.saturating_sub(f.height - 6);
        for (i, row) in self.rows.iter().enumerate().skip(start).take(f.height - 6) {
            let focus = i + 1 == self.selected;
            match row {
                Ok(s) => f.choice(focus, &format!("#{}   {}", s.number, s.title)),
                Err(_) => f.choice(focus, "Unavailable record"),
            }
        }
        for (index, (_, label)) in self.drafts.iter().enumerate() {
            let i = self.rows.len() + index;
            if (start..start + f.height - 6).contains(&i) {
                f.choice(self.selected == i + 1, label)
            }
        }
        for (index, id) in self.discoveries.iter().enumerate() {
            let i = self.rows.len() + self.drafts.len() + index;
            if (start..start + f.height - 6).contains(&i) {
                f.choice(
                    self.selected == i + 1,
                    &format!("Skill tests {}", &id.to_string()[..6]),
                );
            }
        }
        f.footer("Enter Open  N New  S Settings  Q Quit");
    }
}

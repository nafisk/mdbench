use super::frame::{Frame, scroll};
use mdbench::{
    cli,
    store::{self, Summary},
};
use opentui::input::KeyCode;

#[derive(Default)]
pub(super) struct History {
    rows: Vec<store::Result<Summary>>,
    pub selected: usize,
    pub error: bool,
}

impl History {
    pub fn load() -> Self {
        match cli::history().and_then(|db| Ok(db.history()?)) {
            Ok(rows) => Self {
                selected: usize::from(!rows.is_empty()),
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

    pub fn navigate(&mut self, key: KeyCode, height: usize) {
        let key = match key {
            KeyCode::Tab => KeyCode::Down,
            KeyCode::BackTab => KeyCode::Up,
            other => other,
        };
        scroll(key, &mut self.selected, height - 6);
        self.selected = self.selected.min(self.rows.len());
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
        f.footer("Enter Open     N New     Q Quit");
    }
}

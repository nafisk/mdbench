use super::*;

impl Review {
    pub(in crate::ui) fn draw(&mut self, f: &mut Frame) {
        if let Some(dialog) = &mut self.dialog {
            dialog.draw(f);
            return;
        }
        let item = &self.draft.rows()[self.row];
        match &mut self.panel {
            Panel::Approve(a) => a.dialog.draw(f),
            Panel::Confirm(_, prompt) => prompt.draw(f),
            Panel::Entry(field, e) => {
                f.line(match field {
                    Entry::Count => "Number of tests",
                    Entry::Trials => "Trials per test",
                    Entry::Workers => "Workers   number or auto",
                    Entry::Settings => "Stage settings   JSON file",
                    Entry::Replace => "Replacement case ID",
                });
                f.line("");
                f.editor(&e.text, e.cursor, 1);
                f.footer("Enter Apply   Esc Cancel");
            }
            Panel::Edit(form) => {
                f.pair(
                    if form.adding { "Add test" } else { "Edit test" },
                    &format!("{} / 6", form.index + 1),
                    false,
                );
                f.line("");
                if let Some(e) = form.fields.get(form.index) {
                    f.line(Edit::LABELS[form.index]);
                    f.editor(&e.text, e.cursor, f.height - 7);
                    f.footer("Tab Next    Shift+Tab Prev    Esc");
                } else {
                    f.line("Saved as an unvalidated draft.");
                    f.line("");
                    f.choice(true, "Save edit");
                    f.footer("Enter Save   Shift+Tab Prev   Esc");
                }
            }
            Panel::Settings(_) => {
                let details = self.details();
                let Panel::Settings(offset) = &mut self.panel else {
                    unreachable!()
                };
                f.line("Plan");
                f.line("");
                let end = f.prose(&details, offset, f.height - 5);
                if !end {
                    f.line("Down More");
                }
                f.footer(if self.frozen {
                    "Frozen settings    Esc Back"
                } else {
                    "T Trials  W Workers  L Load  Esc Back"
                });
            }
            Panel::Test { expected, offset } => {
                f.line(&format!("{:02}  {}", self.row + 1, item.title));
                f.line(if *expected {
                    "Test   [Expected]   Result (none)"
                } else {
                    "[Test]   Expected   Result (none)"
                });
                f.line("");
                let b = Brief::new(item, Some(&self.pack));
                let body = if *expected {
                    b.expected
                } else {
                    let mut text = b
                        .sources
                        .iter()
                        .enumerate()
                        .map(|(i, (s, _))| format!("{}  {}", i + 1, s))
                        .collect::<Vec<_>>()
                        .join("\n");
                    text.push_str("\n\n");
                    text.push_str(b.assignment);
                    text
                };
                if !f.prose(&body, offset, f.height - 6) {
                    f.line("Down More");
                }
                f.footer("T Test    E Expected    Esc Back");
            }
            Panel::List => {
                let config = self.draft.setup();
                let count = self.draft.rows().len();
                let title = if self.saved.is_some() {
                    "Saved draft"
                } else {
                    &self.draft.source().name
                };
                f.pair(title, &format!("{count} tests"), false);
                f.pair(mode(config.conditions), "Simulation", false);
                f.line("");
                let rows = f.height - 7;
                self.first = self
                    .first
                    .min(self.row)
                    .max((self.row + 1).saturating_sub(rows))
                    .min(count.saturating_sub(rows));
                for (i, row) in self
                    .draft
                    .rows()
                    .iter()
                    .enumerate()
                    .skip(self.first)
                    .take(rows)
                {
                    let mark = if i == self.row { ">" } else { " " };
                    let state = if let Some(saved) = &self.saved {
                        let slot = &saved.draft.slots[i];
                        if saved.issues[i].is_some() {
                            "Needs review"
                        } else {
                            slot.status()
                        }
                    } else {
                        match &row.custom {
                            Some(c) if c.checks.len() != 4 || c.improvements.len() != 2 => {
                                "Needs checks"
                            }
                            Some(_) => "Unvalidated",
                            None => "",
                        }
                    };
                    f.pair(
                        &format!("{mark}  {:02}  {}", i + 1, row.title),
                        state,
                        i == self.row,
                    );
                }
                f.line("");
                if let Some(s) = &self.saved {
                    let slots = &s.draft.slots;
                    let ready = slots.iter().filter(|s| s.status() == "Ready").count();
                    let current = &slots[self.row];
                    let (hint, keys) = if s.pending.is_some() {
                        ("Unfinished work", "Z Check worker   Enter Test   Esc Back")
                    } else if slots.iter().any(|s| s.item.is_none()) {
                        ("Missing tests", "K Continue   Enter Test   ? Help")
                    } else if current.proposal.is_some() {
                        ("Proposed checks", "P Review    E Edit    ? Help")
                    } else if s.issues[self.row].is_some() {
                        ("No recorded evidence", "F Restore    E Edit    ? Help")
                    } else if current.status() == "Needs checks" {
                        ("Add checks", "P Propose   E Edit    ? Help")
                    } else if ready < count {
                        ("Saved", "V Validate   E Edit   ? Help")
                    } else {
                        ("Saved", "R Run    Enter Test    ? Help")
                    };
                    f.pair(&format!("{ready}/{count} ready"), hint, false);
                    f.footer(keys);
                    return;
                }
                f.pair(&self.preview(), "S Plan", false);
                f.footer(if self.frozen {
                    "R Run     Enter Inspect     Esc Back"
                } else if self.draft.rows().iter().any(|r| r.custom.is_some()) {
                    "E Edit   A Add   D Remove   ? Help"
                } else {
                    "R Run   G Generate recorded   E Edit   ? Help"
                });
            }
        }
    }
}

use super::*;

pub(super) struct Edit {
    pub(super) adding: bool,
    pub(super) index: usize,
    pub(super) fields: [Editor; 5],
}

impl Edit {
    pub(super) const LABELS: [&'static str; 5] = [
        "Assignment",
        "Setup",
        "Expected (optional)",
        "Four checks · one per line",
        "Two improvements · one per line",
    ];

    pub(super) fn new(adding: bool, item: &draft::Item, pack: &Pack) -> Self {
        let mut fields = std::array::from_fn(|_| Editor::default());
        if !adding {
            let c = item.custom.clone().unwrap_or_else(|| {
                let brief = Brief::new(item, Some(pack));
                let checks = pack
                    .manifest()
                    .cases
                    .iter()
                    .find(|c| c.id == item.id)
                    .into_iter()
                    .flat_map(|c| &c.checks);
                Custom {
                    assignment: brief.assignment.to_string(),
                    setup: brief
                        .sources
                        .iter()
                        .map(|(k, v)| format!("{k}\n{v}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                    expected: None,
                    checks: checks
                        .clone()
                        .filter(|c| !c.improvement)
                        .map(|c| c.description.clone())
                        .collect(),
                    improvements: checks
                        .filter(|c| c.improvement)
                        .map(|c| c.description.clone())
                        .collect(),
                }
            });
            fields = [
                c.assignment,
                c.setup,
                c.expected.unwrap_or_default(),
                c.checks.join("\n"),
                c.improvements.join("\n"),
            ]
            .map(Editor::new);
        }
        Self {
            adding,
            index: 0,
            fields,
        }
    }
    pub(super) fn content(&self) -> Custom {
        let [assignment, setup, expected, checks, extra] = &self.fields;
        let lines = |e: &Editor| {
            e.text
                .lines()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
                .collect()
        };
        Custom {
            assignment: assignment.text.clone(),
            setup: setup.text.clone(),
            expected: (!expected.text.trim().is_empty()).then(|| expected.text.clone()),
            checks: lines(checks),
            improvements: lines(extra),
        }
    }
}

//! All dimensions are terminal cells. Supplied prose always stays inside the viewport.
use mdbench::report;

// Keep pathological clusters out of the native text buffer, even when they occupy one cell.
fn terminal_line(s: &str) -> String {
    let line = report::terminal_line(s);
    if line.is_ascii() {
        return line;
    }
    let mut safe = String::with_capacity(line.len());
    for g in line.graphemes(true) {
        if g.len() > 64 {
            safe.push_str("[long grapheme]");
        } else {
            if g.starts_with(unicode_normalization::char::is_combining_mark) {
                safe.push('◌');
            }
            safe.push_str(g);
        }
    }
    safe
}
use opentui::{native::WidthMethod, prelude::*};
use unicode_segmentation::UnicodeSegmentation;

pub(super) struct Frame<'a> {
    app: &'a App,
    method: WidthMethod,
    pub width: usize,
    pub height: usize,
    inset: usize,
    lines: Vec<(String, bool)>,
}

impl<'a> Frame<'a> {
    pub fn new(app: &'a App) -> Self {
        let (cols, rows) = app.size();
        let inset = usize::from(cols.saturating_sub(80)) / 2 + 1;
        Self {
            app,
            method: app.width_method(),
            width: usize::from(cols.min(80)).saturating_sub(2),
            height: rows.into(),
            inset,
            lines: Vec::new(),
        }
    }

    pub fn fits(&self) -> bool {
        self.width >= 38 && self.height >= 16
    }

    fn cells(&self, s: &str) -> usize {
        if s.is_ascii() {
            return s.len();
        }
        self.app
            .session()
            .context()
            .text_width(s, self.method)
            .map_or(s.len(), |w| w as usize)
    }

    fn prefix<'s>(&self, s: &'s str, width: usize) -> &'s str {
        if s.as_bytes()[..s.len().min(width + 1)].is_ascii() {
            return &s[..s.len().min(width)];
        }
        let mut left = width;
        for (i, g) in s.grapheme_indices(true) {
            let w = self.cells(g);
            if w > left {
                return &s[..i];
            }
            left -= w;
        }
        s
    }

    fn fit(&self, s: &str, width: usize) -> String {
        let s = terminal_line(s);
        if self.cells(&s) <= width {
            return s;
        }
        format!("{}…", self.prefix(&s, width.saturating_sub(1)))
    }

    pub fn line(&mut self, s: &str) {
        self.lines.push((self.fit(s, self.width), false));
    }

    pub fn pair(&mut self, left: &str, right: &str, active: bool) {
        let right = terminal_line(right);
        let right = if self.cells(&right) > self.width.saturating_sub(10) {
            "Inspect".to_string()
        } else {
            right
        };
        let room = self.width.saturating_sub(self.cells(&right));
        let left = self.fit(left, room.saturating_sub(1));
        let gap = " ".repeat(room.saturating_sub(self.cells(&left)));
        self.lines.push((format!("{left}{gap}{right}"), active));
    }

    pub fn choice(&mut self, active: bool, label: &str) {
        let mark = if active { ">" } else { " " };
        self.pair(&format!("{mark}  {label}"), "", active);
    }

    pub fn path(&self, name: &str, room: usize) -> String {
        let name = terminal_line(name);
        if self.cells(&name) <= room {
            return name;
        }
        let head = self.prefix(&name, room / 3);
        let mut left = room.saturating_sub(self.cells(head) + 1);
        let mut tail = name.len();
        for (i, g) in name.grapheme_indices(true).rev() {
            let w = self.cells(g);
            if w > left {
                break;
            }
            left -= w;
            tail = i;
        }
        format!("{head}…{}", &name[tail..])
    }

    pub fn editor(&mut self, text: &str, cursor: usize, rows: usize) {
        let (left, right) = text.split_at(cursor);
        let before = left.rsplit('\n').next().unwrap();
        let mut start = before.len();
        let mut room = self.width / 2;
        for (i, g) in before.grapheme_indices(true).rev() {
            let n = self.cells(&terminal_line(g));
            if n > room {
                break;
            }
            room -= n;
            start = i;
        }
        let above = left[..left.len() - before.len()]
            .lines()
            .rev()
            .take(rows / 2)
            .collect::<Vec<_>>();
        for line in above.iter().rev() {
            self.line(&format!("| {line}"));
        }
        let more = if start == 0 { "" } else { "…" };
        let mut rest = right.split('\n');
        self.pair(
            &format!("| {more}{}│{}", &before[start..], rest.next().unwrap()),
            "",
            true,
        );
        for line in rest.take(rows - above.len() - 1) {
            self.line(&format!("| {line}"));
        }
    }

    pub fn footer(&mut self, text: &str) {
        self.lines
            .resize(self.height.saturating_sub(1), Default::default());
        self.line(text);
    }

    /// Break the supplied body separately so no embedded newline can move the actions.
    pub fn prose(&mut self, body: &str, scroll: &mut usize, capacity: usize) -> bool {
        let width = self.width - 2;
        let mut rows = std::collections::VecDeque::with_capacity(capacity);
        let mut count = 0;
        for raw in body.split('\n') {
            let line = terminal_line(raw);
            let mut rest = line.as_str();
            loop {
                let mut chunk = self.prefix(rest, width);
                if chunk.len() < rest.len()
                    && let Some(pos) = chunk.rfind(' ')
                    && pos > width / 2
                {
                    chunk = &chunk[..=pos];
                }
                if count < scroll.saturating_add(capacity) {
                    if rows.len() == capacity {
                        rows.pop_front();
                    }
                    rows.push_back(format!("| {chunk}"));
                }
                count += 1;
                if chunk.is_empty() || chunk.len() == rest.len() {
                    break;
                }
                rest = &rest[chunk.len()..];
            }
        }
        let last = count.saturating_sub(capacity);
        *scroll = (*scroll).min(last);
        self.lines.extend(rows.into_iter().map(|s| (s, false)));
        *scroll == last
    }

    pub fn show(self, widget: &Text, mono: bool) {
        let mut spans = Vec::new();
        for (i, (line, active)) in self.lines.into_iter().take(self.height).enumerate() {
            let line = format!(
                "{}{}{}",
                if i == 0 { "" } else { "\n" },
                " ".repeat(self.inset),
                line
            );
            let mut span = Span::raw(line);
            if i == 0 || active {
                span = span.bold();
            }
            if active && !mono {
                span = span.fg(self.app.theme().accent);
            }
            spans.push(span);
        }
        widget.set_text(spans);
    }
}

pub(super) fn scroll(key: KeyCode, offset: &mut usize, page: usize) {
    use KeyCode::*;
    *offset = match key {
        Down => offset.saturating_add(1),
        Up => offset.saturating_sub(1),
        PageDown => offset.saturating_add(page),
        PageUp => offset.saturating_sub(page),
        Home => 0,
        End => usize::MAX,
        _ => *offset,
    };
}

pub(super) struct Overlay {
    pub title: String,
    pub body: String,
    offset: usize,
}

impl Overlay {
    pub fn new(title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            body: body.into(),
            offset: 0,
        }
    }

    pub fn key(&mut self, key: KeyCode, height: usize) -> bool {
        scroll(key, &mut self.offset, height - 5);
        matches!(key, KeyCode::Enter | KeyCode::Escape)
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        frame.line(&self.title);
        frame.line("");
        let end = frame.prose(&self.body, &mut self.offset, frame.height - 5);
        frame.footer(if end && self.offset == 0 {
            "> Close     Esc Back"
        } else if end {
            "> Close     Up Scroll    Esc Back"
        } else {
            "> Close     Down More    Esc Back"
        });
    }
}

pub(super) struct Confirm {
    title: &'static str,
    action: &'static str,
    summary: String,
    offset: usize,
    at_end: bool,
    selected: bool,
}

impl Confirm {
    pub fn new(title: &'static str, summary: String, action: &'static str) -> Self {
        Self {
            title,
            summary,
            action,
            offset: 0,
            at_end: false,
            selected: false,
        }
    }

    pub fn key(&mut self, key: KeyCode, height: usize) -> Option<bool> {
        use KeyCode::*;
        match key {
            Escape => return Some(false),
            Enter => return Some(self.selected && self.at_end),
            Down if self.at_end => self.selected = true,
            Up if self.selected => self.selected = false,
            Tab | BackTab | Left | Right if self.at_end => self.selected = !self.selected,
            _ => scroll(key, &mut self.offset, height - 6),
        }
        None
    }

    pub fn draw(&mut self, f: &mut Frame) {
        f.line(self.title);
        f.line("");
        self.at_end = f.prose(&self.summary, &mut self.offset, f.height - 6);
        if !self.at_end {
            self.selected = false;
        }
        f.line("");
        f.choice(!self.selected, "Cancel");
        if self.at_end {
            f.choice(self.selected, self.action);
        }
        f.footer(if self.at_end {
            "Tab Select   Enter Choose   Esc Back"
        } else {
            "Down More    Esc Cancel"
        });
    }
}

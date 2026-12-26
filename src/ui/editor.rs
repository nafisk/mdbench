//! A byte cursor always moves across a whole grapheme.
use mdbench::input::FILE_LIMIT;
use opentui::input::KeyCode;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default)]
pub(super) struct Editor {
    pub text: String,
    pub cursor: usize,
    pub selected: bool,
    pub vim: bool,
    pub normal: bool,
}

impl Editor {
    pub fn new(text: String) -> Self {
        Self {
            cursor: text.len(),
            text,
            selected: true,
            ..Self::default()
        }
    }

    pub fn insert(&mut self, text: &str) -> bool {
        let retained = if self.selected { 0 } else { self.text.len() };
        if text.len() > FILE_LIMIT.saturating_sub(retained) {
            return false;
        }
        if self.selected {
            self.text.clear();
            self.cursor = 0;
            self.selected = false;
        }
        self.text.insert_str(self.cursor, text);
        self.cursor += text.len();
        true
    }

    fn before(&self) -> usize {
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn after(&self) -> usize {
        self.cursor
            + self.text[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }

    fn vertical(&mut self, up: bool) {
        let (left, right) = self.text.split_at(self.cursor);
        let current = left.rsplit('\n').next().unwrap();
        let column = current.graphemes(true).count();
        let start = self.cursor - current.len();
        let target = if up {
            if start == 0 {
                return;
            }
            self.text[..start - 1].rfind('\n').map_or(0, |i| i + 1)
        } else {
            let Some(end) = right.find('\n') else {
                return;
            };
            self.cursor + end + 1
        };
        let line = self.text[target..].split('\n').next().unwrap();
        self.cursor = target
            + line
                .grapheme_indices(true)
                .nth(column)
                .map_or(line.len(), |(i, _)| i);
    }

    pub fn toggle(&mut self) {
        self.vim = !self.vim;
        self.normal = self.vim;
    }

    pub fn key(&mut self, key: KeyCode) -> bool {
        use KeyCode::*;
        let key = if self.normal {
            match key {
                Char('h') => Left,
                Char('l') => Right,
                Char('j') => Down,
                Char('k') => Up,
                Char('x') => Delete,
                Char('0') => Home,
                Char('$') => End,
                Char('i') => {
                    self.normal = false;
                    return true;
                }
                Char('a') => {
                    self.normal = false;
                    Right
                }
                Char(_) | Enter => return true,
                k => k,
            }
        } else {
            key
        };
        match key {
            Char(c) => return self.insert(c.encode_utf8(&mut [0; 4])),
            Enter => return self.insert("\n"),
            Backspace | Delete if self.selected => return self.insert(""),
            Backspace => {
                let start = self.before();
                self.text.drain(start..self.cursor);
                self.cursor = start;
            }
            Delete => {
                self.text.drain(self.cursor..self.after());
            }
            Left => self.cursor = self.before(),
            Right => self.cursor = self.after(),
            Up | Down => self.vertical(key == Up),
            Home => self.cursor = self.text[..self.cursor].rfind('\n').map_or(0, |i| i + 1),
            End => {
                self.cursor += self.text[self.cursor..]
                    .find('\n')
                    .unwrap_or(self.text.len() - self.cursor)
            }
            _ => {}
        }
        self.selected = false;
        true
    }
}

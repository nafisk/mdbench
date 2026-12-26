//! A single response for terminals and scripts. Errors never interpolate user input.
pub mod export;
use serde::Serialize;
use serde_json::{Value, json};
use std::io::{self, Write};

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum Status {
    Complete = 0,
    Invalid = 2,
    Partial = 3,
    Failed = 4,
    Cancelled = 130,
}

#[derive(Debug, Serialize)]
pub struct Problem {
    pub code: &'static str,
    pub message: String,
    #[serde(skip)]
    pub status: Status,
}
impl Problem {
    pub fn invalid(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            status: Status::Invalid,
        }
    }
    pub fn failed(message: &'static str) -> Self {
        Self {
            code: "operation_failed",
            message: message.into(),
            status: Status::Failed,
        }
    }
}
pub type Result<T> = std::result::Result<T, Problem>;

#[derive(Serialize)]
pub struct Report {
    version: u32,
    pub status: Status,
    pub ids: Value,
    pub data: Value,
    pub warnings: Vec<String>,
    pub errors: Vec<Problem>,
    #[serde(skip)]
    pub text: String,
}

impl Report {
    pub fn complete(ids: Value, data: Value, text: String) -> Self {
        Self {
            version: 1,
            status: Status::Complete,
            ids,
            data,
            warnings: vec![],
            errors: vec![],
            text,
        }
    }
    pub fn from_result(result: Result<Self>) -> Self {
        result.unwrap_or_else(|e| Self {
            status: e.status,
            errors: vec![e],
            ..Self::complete(json!({}), Value::Null, String::new())
        })
    }
    pub fn emit(&self, json: bool, out: &mut impl Write, err: &mut impl Write) -> io::Result<u8> {
        if json {
            let encoded = serde_json::to_string(self)?;
            writeln!(out, "{}", escape_format(&encoded))?;
        } else if !self.text.is_empty() {
            writeln!(out, "{}", escape_format(&self.text))?;
        }
        out.flush()?;
        for message in self
            .warnings
            .iter()
            .chain(self.errors.iter().map(|e| &e.message))
        {
            let _ = writeln!(err, "mdbench: {}", inert(message));
        }
        Ok(self.status as u8)
    }
}

// Preserve the value for JSON readers while preventing directional overrides in raw output.
fn escape_format(value: &str) -> String {
    use std::fmt::Write;
    let mut result = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\u{0}'..='\u{8}'
            | '\u{b}'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{061c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}' => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    write!(result, "\\u{unit:04x}").unwrap();
                }
            }
            _ => result.push(c),
        }
    }
    result
}

/// Encode control and formatting characters in a single terminal row.
pub fn terminal_line(value: &str) -> String {
    escape_format(value)
        .replace('\n', "\\n")
        .replace('\t', "    ")
}

/// Quote the entire supplied field, keeping trusted labels outside it.
pub fn inert(value: &str) -> String {
    escape_format(&serde_json::to_string(value).expect("strings are JSON values"))
}

/// Render an already authorized excerpt with a trusted omission label.
pub fn artifact(view: &crate::evidence::View) -> String {
    use crate::evidence::State;
    match (&view.text, view.state) {
        (Some(text), State::Complete) if view.excerpt => format!("{}  [excerpt]", inert(text)),
        (Some(text), State::Complete) => inert(text),
        (_, State::Withheld) => "[withheld]".into(),
        (_, State::Redacted) => "[redacted]".into(),
        (_, State::Truncated) => "[capture limit exceeded]".into(),
        _ => "[missing]".into(),
    }
}

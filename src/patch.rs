//! Exact, in-memory application of a restricted UTF-8 unified diff.
//! The caller supplies a frozen file map. No name in a diff is ever opened.
use crate::{
    identity::Digest,
    input::{self, FILE_LIMIT, Root},
};
use std::collections::{BTreeMap, BTreeSet};

pub type Files = BTreeMap<String, String>;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    InvalidPatch,
    Unavailable,
}
use Error::*;
type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, PartialEq, Eq)]
pub struct Applied {
    pub starter: Digest,
    pub patch: Digest,
    pub result: Digest,
    pub files: Files,
}

pub fn capture(root: &Root, names: &[&str]) -> Result<Files> {
    if names.len() > 128 {
        return Err(Unavailable);
    }
    input::check_names(names.iter().copied()).map_err(|_| Unavailable)?;
    let mut files = Files::new();
    let mut remaining = 8 * FILE_LIMIT;
    for name in names {
        let text = root
            .read(name, remaining.min(FILE_LIMIT))
            .map_err(|_| Unavailable)?;
        remaining -= text.len();
        files.insert(name.to_string(), text);
    }
    Ok(files)
}

pub(crate) fn manifest(files: &Files) -> Option<Digest> {
    if files.is_empty() || files.len() > 128 {
        return None;
    }
    input::check_names(files.keys().map(String::as_str)).ok()?;
    let mut remaining = 8 * FILE_LIMIT;
    let mut pins = BTreeMap::new();
    for (path, body) in files {
        if body.len() > FILE_LIMIT {
            return None;
        }
        remaining = remaining.checked_sub(body.len())?;
        input::check_text(body).ok()?;
        pins.insert(path.clone(), Digest::bytes(body.as_bytes()));
    }
    Some(Digest::record("starter-files/v1", &pins))
}

fn range(text: &str) -> Option<(usize, usize)> {
    let number = |s: &str| {
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse::<usize>().ok())
            .flatten()
    };
    let (start, len) = text.split_once(',').unwrap_or((text, "1"));
    let len = number(len)?;
    let index = number(start)?.checked_sub(usize::from(len != 0))?;
    Some((index, index.checked_add(len)?))
}

type Lines<'a> = std::iter::Peekable<std::str::SplitInclusive<'a, char>>;

fn apply_file(before: &str, diff: &mut Lines<'_>) -> Option<String> {
    let mut source = before.split_inclusive('\n');
    let mut result = String::new();
    let (mut old, mut new) = (0usize, 0usize);
    let mut previous = None;
    while diff.peek().is_some_and(|s| s.starts_with("@@ ")) {
        let header = diff.next()?.strip_prefix("@@ -")?.strip_suffix(" @@\n")?;
        let (left, right) = header.split_once(" +")?;
        let (start, end) = range(left)?;
        let (target, limit) = range(right)?;
        if start < old || previous == Some(start) || target != new.checked_add(start - old)? {
            return None;
        }
        previous = Some(start);
        for _ in old..start {
            result.push_str(source.next()?);
        }
        old = start;
        new = target;
        let mut changed = false;
        while old < end || new < limit {
            let line = diff.next()?;
            let mut text = line.get(1..)?;
            if diff.next_if_eq(&"\\ No newline at end of file\n").is_some() {
                text = text.strip_suffix('\n')?;
                if text.is_empty() {
                    return None;
                }
            }
            let op = *line.as_bytes().first()?;
            if !matches!(op, b' ' | b'-' | b'+') {
                return None;
            }
            if op != b'+' {
                if old >= end || text != source.next()? {
                    return None;
                }
                old += 1;
            }
            if op != b'-' {
                if new >= limit || (!result.is_empty() && !result.ends_with('\n')) {
                    return None;
                }
                new += 1;
                result.push_str(text);
            }
            changed |= op != b' ';
        }
        if !changed
            || (!result.is_empty() && !result.ends_with('\n') && source.clone().next().is_some())
        {
            return None;
        }
    }
    result.extend(source);
    (previous.is_some() && result != before).then_some(result)
}

pub fn apply(starter: &Files, allowed: &[&str], bytes: &[u8]) -> Result<Applied> {
    let original = manifest(starter).ok_or(Unavailable)?;
    if allowed.len() > starter.len() || allowed.iter().any(|p| !starter.contains_key(*p)) {
        return Err(Unavailable);
    }
    input::check_names(allowed.iter().copied()).map_err(|_| Unavailable)?;
    if bytes.len() > FILE_LIMIT || !bytes.ends_with(b"\n") {
        return Err(InvalidPatch);
    }
    let patch = std::str::from_utf8(bytes).map_err(|_| InvalidPatch)?;
    input::check_text(patch).map_err(|_| InvalidPatch)?;
    let mut diff = patch.split_inclusive('\n').peekable();
    let mut targets = BTreeSet::new();
    let mut files = starter.clone();
    while let Some(line) = diff.next() {
        let name = line
            .strip_prefix("--- a/")
            .and_then(|s| s.strip_suffix('\n'))
            .ok_or(InvalidPatch)?;
        if !allowed.contains(&name)
            || !targets.insert(name)
            || diff.next() != Some(format!("+++ b/{name}\n").as_str())
        {
            return Err(InvalidPatch);
        }
        let after = apply_file(&starter[name], &mut diff).ok_or(InvalidPatch)?;
        files.insert(name.into(), after);
    }
    let changed: BTreeSet<_> = files
        .iter()
        .filter(|(p, s)| starter.get(*p) != Some(s))
        .map(|(p, _)| p.as_str())
        .collect();
    if changed != targets || !files.keys().eq(starter.keys()) {
        return Err(InvalidPatch);
    }
    let result = manifest(&files).ok_or(InvalidPatch)?;
    Ok(Applied {
        starter: original,
        patch: Digest::bytes(bytes),
        result,
        files,
    })
}

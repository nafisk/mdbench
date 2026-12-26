//! All capture is local and all-or-nothing. Only publish a successfully returned snapshot.
mod guard;
use crate::identity::{self, Digest};
pub use guard::{check_names, check_path, check_text};
use rustix::fs::{self, AtFlags, FileType, Mode, OFlags};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    os::unix::fs::MetadataExt,
    path::Path,
};

pub const FILE_LIMIT: usize = 1024 * 1024;
const SKILL_LIMIT: usize = 8 * FILE_LIMIT;
const MAX_ATTACHMENTS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Path,
    Unreadable,
    Changed,
    Conflict,
    Sensitive,
    TooLarge,
    InvalidText,
    Empty,
    NotMarkdown,
}
pub type Result<T> = std::result::Result<T, Error>;

impl From<io::Error> for Error {
    fn from(_: io::Error) -> Self {
        Self::Unreadable
    }
}
impl From<rustix::io::Errno> for Error {
    fn from(_: rustix::io::Errno) -> Self {
        Self::Unreadable
    }
}

/// Errors deliberately contain no untrusted bytes, even when printed with Debug.
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Path => "Choose a regular file within the approved folder.",
            Self::Unreadable => "Check file access or paste the text.",
            Self::Changed => "The file changed during review. Select it again.",
            Self::Conflict => "Choose distinct, nonoverlapping file names.",
            Self::Sensitive => "Remove credentials or protected files before review.",
            Self::TooLarge => "Reduce the input size or number of files.",
            Self::InvalidText => "Supply plain UTF-8 text without control codes.",
            Self::Empty => "Enter a nonempty skill.",
            Self::NotMarkdown => "Choose a Markdown file or a folder containing SKILL.md.",
        })
    }
}
impl std::error::Error for Error {}

fn read_text(reader: impl Read, limit: usize, mid_read: impl FnOnce()) -> Result<String> {
    let mut bytes = Vec::new();
    let mut bounded = reader.take((limit as u64).saturating_add(1));
    bounded.by_ref().take(4096).read_to_end(&mut bytes)?;
    mid_read();
    bounded.read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(Error::TooLarge);
    }
    let text = String::from_utf8(bytes).map_err(|_| Error::InvalidText)?;
    check_text(&text)?;
    Ok(text)
}

fn open_child(dir: &File, name: &str, directory: bool) -> Result<File> {
    let before = fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
    let kind = FileType::from_raw_mode(before.st_mode);
    if kind != FileType::Directory && (directory || kind != FileType::RegularFile) {
        return Err(Error::Path);
    }
    let mut flags =
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY;
    if directory {
        flags |= OFlags::DIRECTORY;
    }
    let file = File::from(fs::openat(dir, name, flags, Mode::empty())?);
    let after = fs::fstat(&file)?;
    if before.st_dev != after.st_dev
        || before.st_ino != after.st_ino
        || before.st_mode != after.st_mode
    {
        return Err(Error::Changed);
    }
    Ok(file)
}

#[derive(PartialEq, Eq)]
struct Stamp {
    device: u64,
    inode: u64,
    length: u64,
    modified: (i64, i64),
    changed: (i64, i64),
}

fn stamp(file: &File) -> Result<Stamp> {
    let m = file.metadata()?;
    if !m.is_file() || m.nlink() != 1 {
        return Err(Error::Path);
    }
    Ok(Stamp {
        device: m.dev(),
        inode: m.ino(),
        length: m.len(),
        modified: (m.mtime(), m.mtime_nsec()),
        changed: (m.ctime(), m.ctime_nsec()),
    })
}

pub struct Root(File);

impl Root {
    /// Takes the absolute, physical path approved by the caller. Never resolve a supplied link.
    pub fn open(path: &Path) -> Result<Self> {
        let path = path
            .to_str()
            .and_then(|p| p.strip_prefix('/'))
            .ok_or(Error::Path)?;
        check_path(path)?;
        let mut dir = File::open("/")?;
        for name in path.split('/') {
            dir = open_child(&dir, name, true)?;
        }
        Ok(Self(dir))
    }

    fn open_relative(&self, path: &str) -> Result<File> {
        check_path(path)?;
        let mut file = self.0.try_clone()?;
        let mut parts = path.split('/').peekable();
        while let Some(name) = parts.next() {
            file = open_child(&file, name, parts.peek().is_some())?;
        }
        Ok(file)
    }

    pub fn identity(&self) -> Result<Digest> {
        let metadata = self.0.metadata()?;
        Ok(Digest::record(
            "input-root/v1",
            &BTreeMap::from([
                ("device".into(), Digest::integer(metadata.dev().into())),
                ("inode".into(), Digest::integer(metadata.ino().into())),
            ]),
        ))
    }

    pub(crate) fn operator_file(&self, name: &str) -> Result<String> {
        let file = self.open_relative(name)?;
        let before = stamp(&file)?;
        for info in [self.0.metadata()?, file.metadata()?] {
            if info.uid() != rustix::process::geteuid().as_raw() || info.mode() & 0o077 != 0 {
                return Err(Error::Path);
            }
        }
        let text = read_text(&file, FILE_LIMIT, || {})?;
        if stamp(&file)? != before || stamp(&self.open_relative(name)?)? != before {
            return Err(Error::Changed);
        }
        Ok(text)
    }

    pub(crate) fn directory(&self, name: &str) -> Result<Self> {
        if name == "." {
            return Ok(Self(self.0.try_clone()?));
        }
        let dir = self.open_relative(name)?;
        if !dir.metadata()?.is_dir() {
            return Err(Error::Path);
        }
        Ok(Self(dir))
    }

    /// List only direct Markdown or directory matches under a verified handle.
    #[cfg(feature = "tui")]
    pub fn matches(&self, folder: &str, prefix: &str) -> Result<Vec<String>> {
        let dir = self.directory(folder)?;
        let mut names = Vec::new();
        for entry in fs::Dir::read_from(&dir.0)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().to_str() else {
                continue;
            };
            if !name.starts_with(prefix)
                || (name.starts_with('.') && !prefix.starts_with('.'))
                || check_path(name).is_err()
            {
                continue;
            }
            let Ok(stat) = fs::statat(&dir.0, name, AtFlags::SYMLINK_NOFOLLOW) else {
                continue;
            };
            match FileType::from_raw_mode(stat.st_mode) {
                FileType::Directory => names.push(format!("{name}/")),
                FileType::RegularFile
                    if stat.st_nlink == 1 && name.to_ascii_lowercase().ends_with(".md") =>
                {
                    names.push(name.to_string())
                }
                _ => continue,
            }
            if names.len() > 1024 {
                return Err(Error::TooLarge);
            }
        }
        names.sort();
        Ok(names)
    }

    pub fn read(&self, path: &str, limit: usize) -> Result<String> {
        self.read_checked(path, limit, || {})
    }

    fn read_checked(&self, path: &str, limit: usize, mid_read: impl FnOnce()) -> Result<String> {
        let file = self.open_relative(path)?;
        let before = stamp(&file)?;
        if before.length > limit as u64 {
            return Err(Error::TooLarge);
        }
        let text = read_text(&file, limit, mid_read)?;
        if text.len() as u64 != before.length
            || stamp(&file).as_ref() != Ok(&before)
            || self
                .open_relative(path)
                .and_then(|file| stamp(&file))
                .as_ref()
                != Ok(&before)
        {
            return Err(Error::Changed);
        }
        Ok(text)
    }
}

pub enum Skill {
    NoSkill,
    Reviewed(Snapshot),
}

/// Intentionally no Debug implementation. Readers explicitly request permitted fields.
#[derive(Clone)]
pub struct Snapshot {
    pub(crate) input_root: Option<Digest>,
    source: Option<String>,
    markdown: String,
    files: BTreeMap<String, String>,
}

impl Snapshot {
    /// Only called with content authenticated by Store::reviewed_files.
    pub(crate) fn restored(
        mut files: BTreeMap<String, String>,
        input_root: Option<Digest>,
    ) -> Result<Self> {
        let markdown = files.remove("SKILL.md").ok_or(Error::Empty)?;
        Ok(Self {
            input_root,
            source: None,
            markdown,
            files,
        })
    }

    pub fn source(&self) -> Option<&str> {
        self.source.as_deref()
    }
    pub fn markdown(&self) -> &str {
        &self.markdown
    }
    pub fn files(&self) -> &BTreeMap<String, String> {
        &self.files
    }
    pub fn digest(&self, delivery: &str) -> Digest {
        let hashes = self
            .files
            .iter()
            .map(|(name, text)| (name.clone(), Digest::bytes(text.as_bytes())))
            .collect();
        identity::skill(self.markdown.as_bytes(), &hashes, delivery)
    }

    pub fn paste(input: impl Read) -> Result<Self> {
        let markdown = read_text(input, FILE_LIMIT, || {})?;
        if markdown.trim().is_empty() {
            return Err(Error::Empty);
        }
        Ok(Self {
            input_root: None,
            source: None,
            markdown,
            files: BTreeMap::new(),
        })
    }
}

impl Root {
    /// Attachment names are relative to the skill's directory. Never scan siblings.
    pub fn skill(&self, selection: &str, attachments: &[&str]) -> Result<Snapshot> {
        if attachments.len() > MAX_ATTACHMENTS {
            return Err(Error::TooLarge);
        }
        let path = if selection == "." {
            "SKILL.md".to_owned()
        } else if self.open_relative(selection)?.metadata()?.is_dir() {
            format!("{selection}/SKILL.md")
        } else if selection.to_ascii_lowercase().ends_with(".md") {
            selection.to_owned()
        } else {
            return Err(Error::NotMarkdown);
        };
        let (base, entry) = path.split_at(path.rfind('/').map_or(0, |i| i + 1));
        check_names(std::iter::once(entry).chain(attachments.iter().copied()))?;
        let markdown = self.read(&path, FILE_LIMIT)?;
        if markdown.trim().is_empty() {
            return Err(Error::Empty);
        }
        let files = self.attachments(base, attachments, markdown.len())?;
        Ok(Snapshot {
            input_root: Some(self.identity()?),
            source: Some(path),
            markdown,
            files,
        })
    }

    pub fn paste_with_files(&self, input: impl Read, attachments: &[&str]) -> Result<Snapshot> {
        let mut snapshot = Snapshot::paste(input)?;
        snapshot.files = self.attachments("", attachments, snapshot.markdown.len())?;
        if !attachments.is_empty() {
            snapshot.input_root = Some(self.identity()?);
        }
        Ok(snapshot)
    }

    fn attachments(
        &self,
        base: &str,
        attachments: &[&str],
        entry_len: usize,
    ) -> Result<BTreeMap<String, String>> {
        if attachments.len() > MAX_ATTACHMENTS {
            return Err(Error::TooLarge);
        }
        // The delivered entry is always SKILL.md, even for a renamed or pasted source.
        check_names(std::iter::once("SKILL.md").chain(attachments.iter().copied()))?;
        let mut remaining = SKILL_LIMIT - entry_len;
        let mut files = BTreeMap::new();
        for &name in attachments {
            let text = self.read(&format!("{base}{name}"), remaining.min(FILE_LIMIT))?;
            remaining -= text.len();
            files.insert(name.to_owned(), text);
        }
        Ok(files)
    }
}

#[cfg(test)]
mod tests;

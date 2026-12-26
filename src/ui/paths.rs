//! Interpret only the leading home shorthand. Resolve everything else through Root.
use mdbench::input::{self, Error, Result, Root, Snapshot};
use std::{
    env,
    path::{Path, PathBuf},
};

pub(super) struct Paths {
    pub home: Option<PathBuf>,
    pub base: PathBuf,
    pub confined: bool,
}

impl Default for Paths {
    fn default() -> Self {
        let configured = env::var_os("MDBENCH_INPUT_ROOT");
        Self {
            home: env::var_os("HOME").map(PathBuf::from),
            confined: configured.is_some(),
            base: configured
                .map(PathBuf::from)
                .unwrap_or_else(|| env::current_dir().unwrap_or_default()),
        }
    }
}

impl Paths {
    pub fn initial(&self) -> String {
        if self.confined {
            "./".into()
        } else {
            "~/.agents/skills/".into()
        }
    }

    fn resolve(&self, raw: &str, folder: bool) -> Result<(Root, String)> {
        if !self.base.is_absolute() || raw.is_empty() {
            return Err(Error::Path);
        }
        let home_only = raw == "~/";
        let raw = raw.trim_end_matches('/');
        let path = if home_only {
            self.home
                .clone()
                .filter(|p| p.is_absolute())
                .ok_or(Error::Path)?
        } else if let Some(rest) = raw.strip_prefix("~/") {
            input::check_path(rest)?;
            self.home.as_ref().ok_or(Error::Path)?.join(rest)
        } else if Path::new(raw).is_absolute() {
            input::check_path(raw.strip_prefix('/').unwrap())?;
            PathBuf::from(raw)
        } else if raw == "." {
            self.base.clone()
        } else {
            let rest = raw.strip_prefix("./").unwrap_or(raw);
            input::check_path(rest)?;
            self.base.join(rest)
        };
        if let Ok(relative) = path.strip_prefix(&self.base) {
            let name = relative.to_str().ok_or(Error::Path)?;
            return Ok((
                Root::open(&self.base)?,
                if name.is_empty() {
                    ".".into()
                } else {
                    name.into()
                },
            ));
        }
        if self.confined {
            return Err(Error::Path);
        }
        if folder
            || !path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("md"))
        {
            return Ok((Root::open(&path)?, ".".into()));
        }
        if let Ok(dir) = Root::open(&path) {
            return Ok((dir, ".".into()));
        }
        let root = Root::open(path.parent().ok_or(Error::Path)?)?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or(Error::Path)?;
        Ok((root, name.to_owned()))
    }

    pub fn capture(&self, path: &str) -> Result<Snapshot> {
        let (root, name) = self.resolve(path, false)?;
        root.skill(&name, &[])
    }

    pub fn complete(&self, field: &str) -> Result<Vec<String>> {
        let (prefix, part) = field.split_at(field.rfind('/').map_or(0, |i| i + 1));
        let (root, folder) = self.resolve(if prefix.is_empty() { "." } else { prefix }, true)?;
        Ok(root
            .matches(&folder, part)?
            .into_iter()
            .map(|s| format!("{prefix}{s}"))
            .collect())
    }
}

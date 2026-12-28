//! The manifest describes data and names installed capabilities. Loading grants no authority.
pub mod controls;
pub mod registry;
mod schema;
use crate::{
    identity::Digest,
    input::{self, FILE_LIMIT, Root},
    metrics::Policy,
};
pub use schema::*;
use std::collections::{BTreeMap, BTreeSet};

const PACK_LIMIT: usize = 32 * FILE_LIMIT;
const MAX_ITEMS: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Input(input::Error),
    Schema,
    Version,
    Limit,
    Duplicate,
    InvalidImage,
    Dependency,
    Visibility,
    InvalidCase,
    WrongRevision,
}
impl From<input::Error> for Error {
    fn from(err: input::Error) -> Self {
        Self::Input(err)
    }
}
type Result<T> = std::result::Result<T, Error>;

pub struct Pack {
    manifest: Manifest,
    revision: Digest,
    cases: BTreeMap<String, Digest>,
    assets: BTreeMap<String, String>,
}

impl Pack {
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }
    pub fn revision(&self) -> Digest {
        self.revision
    }
    pub fn case_revision(&self, id: &str) -> Option<Digest> {
        self.cases.get(id).copied()
    }
    /// For the local reviewer. Agents must use the case-specific public projection.
    pub fn review_asset(&self, path: &str) -> Option<&str> {
        self.assets.get(path).map(String::as_str)
    }

    /// Only reachable public files in the selected case, including shared dependencies.
    pub fn public_files(&self, id: &str) -> Option<BTreeMap<&str, &str>> {
        self.files_for_case(id, false)
    }

    fn files_for_case(&self, id: &str, review: bool) -> Option<BTreeMap<&str, &str>> {
        let case = self.manifest.cases.iter().find(|c| c.id == id)?;
        let defs: BTreeMap<_, _> = self
            .manifest
            .assets
            .iter()
            .map(|a| (a.path.as_str(), a))
            .collect();
        let mut paths: Vec<_> = case
            .references()
            .filter_map(|(path, private)| (review || !private).then_some(path))
            .collect();
        let mut files = BTreeMap::new();
        while let Some(path) = paths.pop() {
            let asset = defs.get(path)?;
            if asset.private && !review {
                return None;
            }
            if files.insert(path, self.review_asset(path)?).is_none() {
                paths.extend(asset.includes.iter().map(String::as_str));
            }
        }
        Some(files)
    }

    pub fn load(root: &Root, pin: Option<Digest>) -> Result<Self> {
        let text = root.read("pack.json", FILE_LIMIT)?;
        Self::read(&text, pin, |name, limit| Ok(root.read(name, limit)?))
    }

    fn read(
        text: &str,
        pin: Option<Digest>,
        mut read: impl FnMut(&str, usize) -> Result<String>,
    ) -> Result<Self> {
        input::check_text(text)?;
        if text.len() > FILE_LIMIT {
            return Err(Error::Limit);
        }
        let manifest: Manifest = serde_json::from_str(text).map_err(|_| Error::Schema)?;
        if manifest.schema != 1 {
            return Err(Error::Version);
        }
        if manifest.assets.len() > MAX_ITEMS || manifest.cases.len() > MAX_ITEMS {
            return Err(Error::Limit);
        }
        if manifest.cases.is_empty()
            || manifest.source.trim().is_empty()
            || manifest.release.trim().is_empty()
            || manifest.terms.license.trim().is_empty()
        {
            return Err(Error::Schema);
        }
        // Screen decoded keys and values too, including Unicode escapes in the source.
        checked_value(&manifest)?;
        input::check_names(
            manifest
                .assets
                .iter()
                .map(|asset| asset.path.as_str())
                .chain(["pack.json"]),
        )?;
        let definitions: BTreeMap<_, _> = manifest
            .assets
            .iter()
            .map(|a| (a.path.as_str(), a))
            .collect();
        let mut assets = BTreeMap::new();
        let mut remaining = PACK_LIMIT - text.len();
        for asset in &manifest.assets {
            let body = read(&asset.path, FILE_LIMIT.min(remaining))?;
            if body.len() > FILE_LIMIT.min(remaining) {
                return Err(Error::Limit);
            }
            input::check_text(&body)?;
            remaining -= body.len();
            assets.insert(asset.path.clone(), body);
        }

        let mut hashes = BTreeMap::new();
        let mut cases = BTreeMap::new();
        let source = Digest::text(&manifest.source);
        for case in &manifest.cases {
            let id = case_digest(case, source, &definitions, &assets, &mut hashes)?;
            if cases.insert(case.id.clone(), id).is_some() {
                return Err(Error::Duplicate);
            }
        }
        if hashes.len() != assets.len() {
            return Err(Error::Dependency);
        }
        let members: Vec<_> = manifest.cases.iter().map(|case| cases[&case.id]).collect();
        let mut release = BTreeMap::from([
            ("source".into(), source),
            ("terms".into(), screened(&manifest.terms)?),
            ("track".into(), screened(&manifest.track)?),
            ("cases".into(), Digest::list(&members)),
        ]);
        if !manifest.splits.is_empty() {
            let mut names = BTreeSet::new();
            for split in &manifest.splits {
                let mut ids = BTreeSet::new();
                if split.name.trim().is_empty()
                    || !names.insert(&split.name)
                    || !(1..=split.members.len()).contains(&split.minimum)
                    || split
                        .members
                        .iter()
                        .any(|id| !cases.contains_key(id) || !ids.insert(id))
                {
                    return Err(Error::Schema);
                }
            }
            release.insert("splits".into(), screened(&manifest.splits)?);
        }
        if !manifest.lineage.is_empty() {
            let mut linked = BTreeSet::new();
            for link in &manifest.lineage {
                if !linked.insert(&link.case)
                    || link.changes.trim().is_empty()
                    || !cases.contains_key(&link.case)
                    || cases[&link.case] == link.parent
                {
                    return Err(Error::Dependency);
                }
            }
            release.insert("lineage".into(), screened(&manifest.lineage)?);
        }
        let revision = Digest::record("pack/v1", &release);
        if pin.is_some_and(|expected| expected != revision) {
            return Err(Error::WrongRevision);
        }
        Ok(Self {
            manifest,
            revision,
            cases,
            assets,
        })
    }
}

impl Case {
    fn references(&self) -> impl Iterator<Item = (&str, bool)> {
        [&self.assignment, &self.environment]
            .into_iter()
            .chain(self.sources.iter())
            .chain(self.starter.iter())
            .map(|s| (s.as_str(), false))
            .chain(self.private.iter().map(|s| (s.as_str(), true)))
    }
}

fn validate(case: &Case) -> Result<()> {
    if case.id.trim().is_empty()
        || case.title.trim().is_empty()
        || case.behavior.trim().is_empty()
        || case.checks.is_empty()
        || (case.deliverable == Deliverable::Patch && case.starter.is_none())
    {
        return Err(Error::InvalidCase);
    }
    let mut ids = BTreeSet::new();
    for check in &case.checks {
        if check.id.trim().is_empty()
            || check.description.trim().is_empty()
            || !ids.insert(&check.id)
        {
            return Err(Error::InvalidCase);
        }
    }
    if let Policy::Native(measures) = &case.policy {
        let mut names = BTreeSet::new();
        if measures.is_empty()
            || measures
                .iter()
                .any(|m| m.name.trim().is_empty() || !names.insert(&m.name) || m.rule.is_none())
        {
            return Err(Error::InvalidCase);
        }
    }
    match &case.image {
        Some(image) => {
            let hex = image.strip_prefix("sha256:").ok_or(Error::InvalidImage)?;
            if hex.len() != 64
                || !hex
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            {
                return Err(Error::InvalidImage);
            }
        }
        None if case.verifier != Verifier::RecordedV1 => return Err(Error::InvalidImage),
        None => {}
    }
    Ok(())
}

/// Pack identities use the key order of a JSON Value. Stored typed documents
/// use declaration order and hash their serialized bytes separately.
pub(crate) fn screened(value: &impl serde::Serialize) -> Result<Digest> {
    Ok(Digest::text(&checked_value(value)?.to_string()))
}

pub(crate) fn checked_value(value: &impl serde::Serialize) -> Result<serde_json::Value> {
    let data = serde_json::to_value(value).map_err(|_| Error::Schema)?;
    fn visit(v: &serde_json::Value) -> Result<()> {
        match v {
            serde_json::Value::String(s) => input::check_text(s)?,
            serde_json::Value::Array(items) => {
                for item in items {
                    visit(item)?;
                }
            }
            serde_json::Value::Object(fields) => {
                for (key, item) in fields {
                    input::check_text(key)?;
                    visit(item)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    visit(&data)?;
    Ok(data)
}

fn case_digest(
    case: &Case,
    source: Digest,
    definitions: &BTreeMap<&str, &Asset>,
    assets: &BTreeMap<String, String>,
    hashes: &mut BTreeMap<String, Digest>,
) -> Result<Digest> {
    validate(case)?;
    let mut dependencies = BTreeMap::new();
    for (path, private) in case.references() {
        let digest = asset_digest(path, private, definitions, assets, hashes, 0)?;
        dependencies.insert(path.to_string(), digest);
    }
    Ok(Digest::record(
        "case/v1",
        &BTreeMap::from([
            ("source".into(), source),
            ("case".into(), screened(case)?),
            (
                "assets".into(),
                Digest::record("dependencies", &dependencies),
            ),
        ]),
    ))
}

/// Check visibility on every edge, including cache hits. Depth also bounds cycles.
fn asset_digest(
    path: &str,
    private: bool,
    defs: &BTreeMap<&str, &Asset>,
    files: &BTreeMap<String, String>,
    cache: &mut BTreeMap<String, Digest>,
    depth: usize,
) -> Result<Digest> {
    if depth >= 32 {
        return Err(Error::Dependency);
    }
    let asset = defs.get(path).ok_or(Error::Dependency)?;
    if asset.private != private {
        return Err(Error::Visibility);
    }
    if let Some(cached) = cache.get(path) {
        return Ok(*cached);
    }
    let mut children = Vec::new();
    for child in &asset.includes {
        children.push(asset_digest(child, private, defs, files, cache, depth + 1)?);
    }
    let digest = Digest::record(
        "asset/v1",
        &BTreeMap::from([
            ("path".into(), Digest::text(path)),
            ("private".into(), Digest::boolean(private)),
            (
                "bytes".into(),
                Digest::bytes(files.get(path).ok_or(Error::Dependency)?.as_bytes()),
            ),
            ("includes".into(), Digest::list(&children)),
        ]),
    );
    cache.insert(path.to_string(), digest);
    Ok(digest)
}

// This explicit simulation changes two rubric decisions. Pin the resulting
// release independently so the default deterministic benchmark stays intact.
impl Pack {
    pub(crate) fn judged_sample(mut self) -> Result<Self> {
        if self.revision() != crate::runtime::bundled_revision() {
            return Err(Error::InvalidCase);
        }
        self.manifest.source = crate::judge::SOURCE.into();
        let case = self
            .manifest
            .cases
            .iter_mut()
            .find(|c| c.id == "export-flags")
            .ok_or(Error::InvalidCase)?;
        for check in &mut case.checks {
            match check.id.as_str() {
                "conflict" => check.kind = CheckKind::Combined,
                "example" => check.kind = CheckKind::Judged,
                _ => {}
            }
        }
        let text = serde_json::to_string(&self.manifest).map_err(|_| Error::Schema)?;
        Self::read(&text, None, |name, _| {
            self.assets.remove(name).ok_or(Error::Dependency)
        })
    }
}

// Compose the authoring catalog without changing the original release or
// allowing the extension to shadow any of its data.
impl Pack {
    pub(crate) fn with_extension(mut self, mut extra: Self) -> Result<Self> {
        if self.revision() != crate::runtime::bundled_revision()
            || extra.manifest.source != crate::author::SOURCE
            || extra.manifest.cases.len() != 3
            || self.assets.get("environment.md") != extra.assets.get("environment.md")
        {
            return Err(Error::WrongRevision);
        }
        // Preserve the source namespace so inherited cases keep their
        // exact digests and cannot escape quarantine under a different ID.
        self.manifest.release = format!("{}+authored", extra.manifest.release);
        self.manifest.cases.extend(extra.manifest.cases);
        extra.assets.remove("environment.md");
        self.manifest.assets.extend(
            extra
                .manifest
                .assets
                .into_iter()
                .filter(|a| a.path != "environment.md"),
        );
        self.assets.extend(extra.assets);
        let text = serde_json::to_string(&self.manifest).map_err(|_| Error::Schema)?;
        Self::read(&text, None, |name, _| {
            self.assets.remove(name).ok_or(Error::Dependency)
        })
    }
}

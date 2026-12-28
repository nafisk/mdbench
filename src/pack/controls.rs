//! Structural validation of inert recordings. This cannot certify a solution's behavior.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Recording {
    schema: u32,
    simulated: bool,
    pub entry: String,
    pub examples: Vec<Example>,
    pub controls: Vec<Control>,
    files: Vec<Pin>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Example {
    pub id: String,
    pub category: String,
    pub check: String,
    pub input: Value,
    pub expected: Value,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Control {
    pub role: String,
    pub patch: Option<String>,
    pub explanation: String,
    /// Unlisted examples have the recorded expected outcome.
    pub misses: Vec<Miss>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Miss {
    pub example: String,
    pub observed: Value,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Pin {
    path: String,
    sha256: String,
}

impl Pack {
    pub fn recording(&self, id: &str) -> Result<Recording> {
        let case = self
            .manifest
            .cases
            .iter()
            .find(|c| c.id == id)
            .ok_or(Error::InvalidCase)?;
        let path = case
            .private
            .iter()
            .find(|p| p.ends_with("/records.json"))
            .ok_or(Error::Dependency)?;
        let raw = self.review_asset(path).ok_or(Error::Dependency)?;
        let recording: Recording = serde_json::from_str(raw).map_err(|_| Error::Schema)?;
        checked_value(&recording)?;
        recording.validate(self, case, path)?;
        Ok(recording)
    }
}

fn require(valid: bool) -> Result<()> {
    if valid {
        Ok(())
    } else {
        Err(Error::InvalidCase)
    }
}

impl Recording {
    fn validate(&self, pack: &Pack, case: &Case, path: &str) -> Result<()> {
        require(
            self.schema == 1
                && self.simulated
                && !self.entry.trim().is_empty()
                && case.verifier == Verifier::RecordedV1
                && case.validation == Validation::ControlsV1
                && case.deliverable == Deliverable::Patch
                && case.policy == Policy::TenPoint,
        )?;
        let starter = case.starter.as_deref().ok_or(Error::InvalidCase)?;
        let public = pack.public_files(&case.id).ok_or(Error::Dependency)?;
        let sources: BTreeSet<_> = case.sources.iter().map(String::as_str).collect();
        require(
            sources.len() >= 3
                && !sources.contains(starter)
                && !sources.contains(case.assignment.as_str())
                && public.values().all(|s| !s.trim().is_empty()),
        )?;
        let required: BTreeSet<_> = case
            .checks
            .iter()
            .filter(|c| !c.improvement)
            .map(|c| c.id.as_str())
            .collect();
        require(required.len() == 4 && case.checks.len() == 6)?;
        let mut files: BTreeSet<_> = public
            .keys()
            .copied()
            .chain(case.private.iter().map(String::as_str))
            .collect();
        files.remove(path);
        for pin in &self.files {
            require(files.remove(pin.path.as_str()))?;
            let content = pack.review_asset(&pin.path).ok_or(Error::Dependency)?;
            require(Digest::document(content.as_bytes()).to_string() == pin.sha256)?;
        }
        require(files.is_empty())?;
        self.check_examples(&required)?;
        self.check_controls(pack, case, starter, path)
    }

    fn check_examples(&self, required: &BTreeSet<&str>) -> Result<()> {
        let allowed = [
            "defect",
            "control",
            "below",
            "above",
            "regression",
            "unseen",
        ];
        let mut categories = BTreeSet::from(allowed);
        let mut checks = BTreeSet::new();
        let mut ids = BTreeSet::new();
        let mut inputs = BTreeSet::new();
        for ex in &self.examples {
            require(
                allowed.contains(&ex.category.as_str())
                    && !ex.id.trim().is_empty()
                    && ids.insert(&ex.id)
                    && inputs.insert(ex.input.to_string()),
            )?;
            categories.remove(ex.category.as_str());
            checks.insert(ex.check.as_str());
        }
        require(inputs.len() >= 9 && categories.is_empty() && &checks == required)
    }

    fn check_controls(&self, pack: &Pack, case: &Case, starter: &str, path: &str) -> Result<()> {
        let mut roles = BTreeSet::from([
            "starter",
            "reference",
            "alternative",
            "mistake_a",
            "mistake_b",
        ]);
        let mut patches = BTreeSet::new();
        let mut paths = BTreeSet::new();
        let mut faults = BTreeSet::new();
        let filename = starter.rsplit('/').next().ok_or(Error::InvalidCase)?;
        let header = format!("--- a/{filename}\n+++ b/{filename}\n@@ ");
        for control in &self.controls {
            let role = control.role.as_str();
            require(roles.remove(role) && !control.explanation.trim().is_empty())?;
            if role == "starter" {
                require(control.patch.is_none())?;
            } else {
                let patch = control.patch.as_ref().ok_or(Error::InvalidCase)?;
                require(patch != path && case.private.contains(patch) && paths.insert(patch))?;
                let body = pack.review_asset(patch).ok_or(Error::Dependency)?;
                require(body.starts_with(&header) && patches.insert(body))?;
            }
            let mut misses = BTreeSet::new();
            let mut reasons = BTreeSet::new();
            let mut misses_defect = false;
            for miss in &control.misses {
                let ex = self
                    .examples
                    .iter()
                    .find(|e| e.id == miss.example)
                    .ok_or(Error::InvalidCase)?;
                require(misses.insert(&miss.example) && miss.observed != ex.expected)?;
                reasons.insert(ex.check.as_str());
                misses_defect |= ex.category == "defect";
            }
            match role {
                "starter" => require(misses_defect)?,
                "reference" | "alternative" => require(misses.is_empty())?,
                _ => require(!reasons.is_empty() && faults.insert(reasons))?,
            }
        }
        require(roles.is_empty() && paths.len() + 1 == case.private.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_case_requires_all_categories_and_at_least_nine_inputs() {
        let pack = crate::cli::builtin().unwrap();
        for case in &pack.manifest.cases {
            let path = format!("{}/private/records.json", case.id);
            let valid = |r: &Recording| r.validate(&pack, case, &path);
            let mut short = pack.recording(&case.id).unwrap();
            if case.id == "empty-input" {
                // The ninth example is neither the only one of its kind nor a control target.
                short.examples.truncate(9);
                valid(&short).unwrap();
            }
            short.examples.truncate(8);
            assert_eq!(valid(&short), Err(Error::InvalidCase), "{}", case.id);
            for category in [
                "defect",
                "control",
                "below",
                "above",
                "regression",
                "unseen",
            ] {
                let mut r = pack.recording(&case.id).unwrap();
                for ex in &mut r.examples {
                    if ex.category == category {
                        ex.category = if category == "control" {
                            "regression"
                        } else {
                            "control"
                        }
                        .into();
                    }
                }
                assert_eq!(valid(&r), Err(Error::InvalidCase), "{} {category}", case.id);
            }
        }
    }

    #[test]
    fn removing_or_renaming_any_required_finding_blocks_its_case() {
        let mut pack = crate::cli::builtin().unwrap();
        for i in 0..pack.manifest.cases.len() {
            let id = pack.manifest.cases[i].id.clone();
            for j in 0..pack.manifest.cases[i].checks.len() {
                if pack.manifest.cases[i].checks[j].improvement {
                    continue;
                }
                let mut check = pack.manifest.cases[i].checks.remove(j);
                assert!(pack.recording(&id).is_err(), "{id} {}", check.id);
                let original = std::mem::replace(&mut check.id, "unknown-check".into());
                pack.manifest.cases[i].checks.insert(j, check);
                assert!(pack.recording(&id).is_err(), "{id} {original}");
                pack.manifest.cases[i].checks[j].id = original;
            }
            pack.recording(&id).unwrap();
        }
    }
}

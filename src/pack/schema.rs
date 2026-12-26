use crate::metrics::Policy;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: u32,
    pub source: String,
    pub release: String,
    pub terms: Terms,
    pub track: Track,
    pub assets: Vec<Asset>,
    pub cases: Vec<Case>,
    /// When declared, select exactly one named split and respect its size constraints.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub splits: Vec<Split>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lineage: Vec<Link>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Terms {
    pub license: String,
    pub cache: bool,
    pub redistribute: bool,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Track {
    Regression,
    Challenge,
    External,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub path: String,
    pub private: bool,
    #[serde(default)]
    pub includes: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub title: String,
    pub behavior: String,
    pub assignment: String,
    pub sources: Vec<String>,
    pub starter: Option<String>,
    pub deliverable: Deliverable,
    pub environment: String,
    /// Absent only for recorded data with no container runtime.
    pub image: Option<String>,
    pub checks: Vec<Check>,
    pub private: Vec<String>,
    pub verifier: Verifier,
    pub policy: Policy,
    pub validation: Validation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub evidence: Vec<String>,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Deliverable {
    Text,
    Patch,
    Document,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    pub id: String,
    pub description: String,
    pub kind: CheckKind,
    #[serde(default)]
    pub improvement: bool,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    Exact,
    Fixture,
    Structural,
    Judged,
    Combined,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Verifier {
    RecordedV1,
    ExactV1,
    IsolatedPatchV1,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Validation {
    ControlsV1,
    CustomV1,
    ExternalV1,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Split {
    pub name: String,
    pub members: Vec<String>,
    pub minimum: usize,
    pub indivisible: bool,
}

/// Lineage is separate from case content. An identical case cannot shed its ancestry.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub case: String,
    pub parent: crate::identity::Digest,
    pub replaces: bool,
    pub changes: String,
}

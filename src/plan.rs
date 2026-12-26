//! An immutable proposal describes work. It is neither approval nor permission to launch.
use crate::{
    draft::{Conditions, Draft, Item, Label, Source},
    identity::{self, Digest},
    input::Skill,
    metrics::Policy,
    pack::{self, Case, CheckKind, Deliverable, Pack, Validation, Verifier},
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    Skill(Digest),
    WithoutSkill,
}

/// Effective local capabilities supplied by the installed runner and verifier.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Capabilities {
    pub instructions: bool,
    pub attachments: bool,
    pub deliverables: Vec<Deliverable>,
    pub tools: BTreeSet<String>,
    pub evidence: BTreeSet<String>,
    pub images: BTreeSet<String>,
    pub checks: Vec<CheckKind>,
    pub verifier: Verifier,
}

impl Capabilities {
    pub fn recorded() -> Self {
        Self {
            instructions: true,
            attachments: true,
            deliverables: vec![Deliverable::Text, Deliverable::Patch],
            tools: BTreeSet::new(),
            evidence: BTreeSet::new(),
            images: BTreeSet::new(),
            checks: vec![CheckKind::Exact, CheckKind::Fixture, CheckKind::Structural],
            verifier: Verifier::RecordedV1,
        }
    }

    pub(crate) fn supports(&self, case: &Case) -> Result<(), Block> {
        if !self.deliverables.contains(&case.deliverable) {
            return Err(Block::Deliverable(case.deliverable));
        }
        if self.verifier != case.verifier {
            return Err(Block::Verifier(case.verifier));
        }
        if case
            .image
            .as_ref()
            .is_some_and(|i| !self.images.contains(i))
        {
            return Err(Block::Environment);
        }
        if let Some(tool) = case.tools.iter().find(|t| !self.tools.contains(*t)) {
            return Err(Block::Tool(tool.clone()));
        }
        if let Some(field) = case.evidence.iter().find(|f| !self.evidence.contains(*f)) {
            return Err(Block::Evidence(field.clone()));
        }
        if let Some(check) = case.checks.iter().find(|c| !self.checks.contains(&c.kind)) {
            return Err(Block::Check(check.kind));
        }
        Ok(())
    }
}

pub struct Preview {
    pub parent: Option<crate::identity::ActivityId>,
    pub capabilities: Capabilities,
    pub policy: Policy,
    /// Historical selection evidence, independent of today's evaluation skill.
    pub authoring: Option<Digest>,
    pub calibration: Option<Digest>,
    pub pilot: Option<crate::calibration::Pilot>,
    /// Trusted local validation records, keyed by exact case and policy identity.
    pub validations: BTreeMap<Digest, Digest>,
}
impl Default for Preview {
    fn default() -> Self {
        Self {
            parent: None,
            capabilities: Capabilities::recorded(),
            policy: Policy::TenPoint,
            authoring: None,
            calibration: None,
            pilot: None,
            validations: BTreeMap::new(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Block {
    ChangedSource,
    MissingSkill,
    UnsupportedInstructions,
    UnsupportedAttachments,
    Deliverable(Deliverable),
    Verifier(Verifier),
    Environment,
    Tool(String),
    Evidence(String),
    Check(CheckKind),
    MissingChecks(String),
    SeparateSuite(String),
    MissingValidation { case: String, subject: Digest },
    InvalidInput,
    TooManyTrials,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Member {
    pub id: String,
    pub revision: Digest,
    pub validation: Digest,
}

#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Candidate {
    source: Source,
    label: Label,
    draft_revision: u64,
    selection: Digest,
    suite: Digest,
    members: Vec<Member>,
    policy: Policy,
    simulated: bool,
    conditions: Vec<Condition>,
    repetitions: usize,
    slots: usize,
}

impl Candidate {
    pub fn source(&self) -> &Source {
        &self.source
    }
    pub fn label(&self) -> Label {
        self.label
    }
    pub fn draft_revision(&self) -> u64 {
        self.draft_revision
    }
    pub fn selection(&self) -> Digest {
        self.selection
    }
    pub fn suite(&self) -> Digest {
        self.suite
    }
    pub fn members(&self) -> &[Member] {
        &self.members
    }
    pub fn policy(&self) -> &Policy {
        &self.policy
    }
    pub fn simulated(&self) -> bool {
        self.simulated
    }
    pub fn conditions(&self) -> &[Condition] {
        &self.conditions
    }
    pub fn repetitions(&self) -> usize {
        self.repetitions
    }
    pub fn slots(&self) -> usize {
        self.slots
    }
}

fn conditions(
    mode: Conditions,
    skill: &Skill,
    caps: &Capabilities,
) -> Result<Vec<Condition>, Block> {
    if mode == Conditions::WithoutSkill {
        return Ok(vec![Condition::WithoutSkill]);
    }
    let Skill::Reviewed(snapshot) = skill else {
        return Err(Block::MissingSkill);
    };
    if !caps.instructions {
        return Err(Block::UnsupportedInstructions);
    }
    if !snapshot.files().is_empty() && !caps.attachments {
        return Err(Block::UnsupportedAttachments);
    }
    let mut result = vec![Condition::Skill(snapshot.digest("instruction"))];
    if mode == Conditions::Compare {
        result.push(Condition::WithoutSkill);
    }
    Ok(result)
}

fn selection(draft: &Draft, options: &Preview) -> Result<Digest, Block> {
    let setup = draft.setup();
    let mut data = BTreeMap::from([
        ("source".into(), draft.source().revision),
        ("explicit".into(), Digest::boolean(setup.source.is_some())),
        (
            "behaviors".into(),
            pack::screened(&setup.behaviors).map_err(|_| Block::InvalidInput)?,
        ),
        (
            "policy".into(),
            pack::screened(&options.policy).map_err(|_| Block::InvalidInput)?,
        ),
        (
            "verifier".into(),
            pack::screened(&options.capabilities.verifier).map_err(|_| Block::InvalidInput)?,
        ),
    ]);
    if let Some(split) = &setup.split {
        data.insert("split".into(), Digest::text(split));
    }
    if let Some(seed) = setup.seed {
        data.insert("seed".into(), Digest::integer(seed.into()));
    }
    if let Some(id) = options.authoring {
        data.insert("skill-informed".into(), id);
    }
    if let Some(id) = options.calibration {
        data.insert("calibration".into(), id);
    }
    Ok(Digest::record("selection/v1", &data))
}

fn member(
    item: &Item,
    case: Option<&Case>,
    pack: &Pack,
    options: &Preview,
) -> Result<Member, Block> {
    let caps = &options.capabilities;
    if item.origin != pack.case_revision(&item.id) {
        return Err(Block::ChangedSource);
    }
    if let Some(case) = case {
        caps.supports(case)?;
        if item.custom.is_none() && case.policy != options.policy {
            return Err(Block::SeparateSuite(item.id.clone()));
        }
    } else if !caps.deliverables.contains(&Deliverable::Text) {
        return Err(Block::Deliverable(Deliverable::Text));
    }
    let mut fields = BTreeMap::from([
        ("id".into(), Digest::text(&item.id)),
        (
            "policy".into(),
            pack::screened(&options.policy).map_err(|_| Block::InvalidInput)?,
        ),
        (
            "verifier".into(),
            pack::screened(&caps.verifier).map_err(|_| Block::InvalidInput)?,
        ),
    ]);
    if let Some(origin) = item.origin {
        fields.insert("origin".into(), origin);
    }
    if let Some(custom) = &item.custom {
        if custom.checks.is_empty()
            || custom
                .checks
                .iter()
                .chain(&custom.improvements)
                .any(|s| s.trim().is_empty())
        {
            return Err(Block::MissingChecks(item.id.clone()));
        }
        if options.policy == Policy::TenPoint
            && (custom.checks.len() != 4 || custom.improvements.len() != 2)
        {
            return Err(Block::SeparateSuite(item.id.clone()));
        }
        fields.insert(
            "custom".into(),
            pack::screened(custom).map_err(|_| Block::InvalidInput)?,
        );
    } else if let Some(case) = case
        && options.policy == Policy::TenPoint
        && (case.checks.len() != 6
            || case.checks.iter().filter(|check| check.improvement).count() != 2)
    {
        return Err(Block::SeparateSuite(item.id.clone()));
    }
    let revision = Digest::record("reviewed-case/v1", &fields);
    let missing = || Block::MissingValidation {
        case: item.id.clone(),
        subject: revision,
    };
    let validation = if pack.revision() == crate::author::pool_revision() {
        if options.authoring.is_none() || item.custom.is_some() {
            return Err(missing());
        }
        *options
            .validations
            .get(&revision)
            .or_else(|| item.origin.and_then(|pin| options.validations.get(&pin)))
            .ok_or_else(missing)?
    } else if item.custom.is_none()
        && caps.verifier == Verifier::RecordedV1
        && case.is_some_and(|c| c.validation == Validation::ControlsV1)
    {
        pack.recording(&item.id).map_err(|_| missing())?;
        Digest::record(
            "simulated-controls/v1",
            &BTreeMap::from([("case".into(), revision)]),
        )
    } else {
        *options.validations.get(&revision).ok_or_else(missing)?
    };
    Ok(Member {
        id: item.id.clone(),
        revision,
        validation,
    })
}

pub fn prepare(
    draft: &Draft,
    pack: &Pack,
    skill: &Skill,
    options: &Preview,
) -> Result<Candidate, Block> {
    if pack.revision() != draft.source().revision {
        return Err(Block::ChangedSource);
    }
    crate::runtime::oci::check(options.capabilities.verifier)?;
    let setup = draft.setup();
    let conditions = conditions(setup.conditions, skill, &options.capabilities)?;
    let repetitions = setup.trials.get();
    let slots = draft
        .rows()
        .len()
        .checked_mul(conditions.len())
        .and_then(|n| n.checked_mul(repetitions))
        .ok_or(Block::TooManyTrials)?;
    let index: BTreeMap<_, _> = pack
        .manifest()
        .cases
        .iter()
        .map(|case| (case.id.as_str(), case))
        .collect();
    let members: Vec<_> = draft
        .rows()
        .iter()
        .map(|item| member(item, index.get(item.id.as_str()).copied(), pack, options))
        .collect::<Result<_, _>>()?;
    let ordered: Vec<_> = members
        .iter()
        .map(|m| Digest::list(&[m.revision, m.validation]))
        .collect();
    let selection = selection(draft, options)?;
    Ok(Candidate {
        source: draft.source().clone(),
        label: draft.label(),
        draft_revision: draft.revision(),
        selection,
        suite: identity::suite(selection, &ordered),
        members,
        policy: options.policy.clone(),
        simulated: options.capabilities.verifier == Verifier::RecordedV1,
        conditions,
        repetitions,
        slots,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn required_inputs_cannot_be_dropped_to_fit_an_adapter() {
        let mut manifest: pack::Manifest =
            serde_json::from_str(include_str!("../tests/fixtures/packs/mini/pack.json")).unwrap();
        let case = &mut manifest.cases[0];
        case.tools.push("editor".into());
        case.evidence.push("diff".into());
        let mut caps = Capabilities::recorded();
        assert_eq!(caps.supports(case), Err(Block::Environment));
        caps.images.insert(case.image.clone().unwrap());
        assert_eq!(caps.supports(case), Err(Block::Tool("editor".into())));
        caps.tools.insert("editor".into());
        assert_eq!(caps.supports(case), Err(Block::Evidence("diff".into())));
        caps.evidence.insert("diff".into());
        assert_eq!(caps.supports(case), Ok(()));
    }
}
pub mod review;

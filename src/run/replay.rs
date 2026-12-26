//! Copy the selected, frozen draft into a new plan. No active pack lookup,
//! default selection or path re-read can change the parent's cases.
use super::*;
use crate::{
    draft::Conditions,
    input::{Skill, Snapshot},
    pack::registry::Action,
    plan::Preview,
};

pub enum Replay {
    Rerun,
    CompareWithoutSkill,
    Pilot(crate::calibration::Target),
    WithoutSkill,
    NewVersion {
        snapshot: Snapshot,
        accept_name_change: bool,
    },
}

// The name is a warning only. Never interpret front matter as configuration.
pub fn declared_name(markdown: &str) -> Option<&str> {
    let mut lines = markdown.trim_start_matches('\u{feff}').lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    let mut value = None;
    for line in lines {
        if matches!(line.trim_end(), "---" | "...") {
            return value;
        }
        if let Some((key, text)) = line.split_once(':')
            && key.trim_end() == "name"
        {
            let text = text.trim();
            value = Some(
                text.strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .or_else(|| text.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
                    .unwrap_or(text),
            );
        }
    }
    None
}

impl Store {
    pub fn reviewed_name(&self, plan: Digest, pin: Digest) -> Result<Option<String>> {
        let files = self.condition_files(plan, pin)?;
        let markdown = files.get("SKILL.md").ok_or(store::Error::Corrupt)?;
        Ok(declared_name(markdown).map(str::to_owned))
    }

    pub fn plan_replay(&mut self, parent: ActivityId, action: Replay) -> Result<Digest> {
        let saved = self.inspect(parent, None)?;
        let review = self.review(saved.plan)?;
        for item in saved.draft.rows() {
            if let Some(pin) = item.origin
                && self
                    .case_notices(pin)?
                    .iter()
                    .any(|n| n.action == Action::Quarantine)
            {
                return Err(Problem::invalid(
                    "quarantined",
                    "A saved case is quarantined. Inspect the run for replacements.",
                ));
            }
        }
        let pack = self
            .pinned_pack(review.candidate.source().revision, None)
            .map_err(|_| {
                Problem::invalid("assets", "Restore the exact saved pack to replay this run.")
            })?;
        let pilot = match action {
            Replay::Pilot(target) => Some(crate::calibration::Pilot::recorded(target)),
            _ => None,
        };
        let paired = matches!(action, Replay::CompareWithoutSkill) || pilot.is_some();
        let skill = match action {
            Replay::WithoutSkill => Skill::NoSkill,
            Replay::Rerun if saved.run.skill.is_none() => Skill::NoSkill,
            Replay::Rerun | Replay::CompareWithoutSkill | Replay::Pilot(_) => {
                let pin = saved.run.skill.ok_or_else(|| {
                    Problem::invalid("skill", "Select the run that supplied a skill.")
                })?;
                let root = review
                    .condition_roots
                    .get(&pin)
                    .copied()
                    .unwrap_or(review.input_root);
                let snapshot = Snapshot::restored(self.condition_files(saved.plan, pin)?, root)?;
                if Some(snapshot.digest("instruction")) != saved.run.skill {
                    return Err(store::Error::Corrupt.into());
                }
                Skill::Reviewed(snapshot)
            }
            Replay::NewVersion {
                snapshot,
                accept_name_change,
            } => {
                if let Some(pin) = saved.run.skill
                    && !accept_name_change
                    && self.reviewed_name(saved.plan, pin)?.as_deref()
                        != declared_name(snapshot.markdown())
                {
                    return Err(Problem::invalid(
                        "name_changed",
                        "The declared skill name changed. Check the file or add --accept-name-change to review it.",
                    ));
                }
                Skill::Reviewed(snapshot)
            }
        };
        let conditions = match &skill {
            Skill::Reviewed(_) if paired => Conditions::Compare,
            Skill::Reviewed(_) => Conditions::Skill,
            Skill::NoSkill => Conditions::WithoutSkill,
        };
        let mut draft = saved.draft.for_replay(conditions);
        if pilot.is_some() {
            draft.workload(
                conditions,
                crate::calibration::REPETITIONS,
                draft.setup().workers,
            );
        }
        let options = Preview {
            parent: Some(parent),
            capabilities: review.capabilities,
            policy: review.candidate.policy().clone(),
            authoring: review.authoring,
            calibration: review.calibration,
            pilot,
            validations: review
                .candidate
                .members()
                .iter()
                .map(|m| (m.revision, m.validation))
                .collect(),
        };
        let candidate = crate::plan::prepare(&draft, &pack, &skill, &options)
            .map_err(crate::plan::review::Error::Blocked)?;
        if candidate.suite() != saved.run.suite
            || candidate.members() != review.candidate.members()
            || Digest::document(store::encode(&review.settings)?.as_bytes()) != saved.run.settings
        {
            return Err(Problem::invalid(
                "replay",
                "Saved suite or settings cannot be reproduced.",
            ));
        }
        Ok(self.save_plan(
            activity()?,
            &draft,
            &pack,
            &skill,
            &options,
            review.settings,
        )?)
    }
}

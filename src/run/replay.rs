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
    WithoutSkill,
    NewVersion {
        snapshot: Snapshot,
        accept_name_change: bool,
    },
}

// The name is a warning only. Never interpret front matter as configuration.
fn name(markdown: &str) -> Option<&str> {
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
        let paired = matches!(action, Replay::CompareWithoutSkill);
        let skill = match action {
            Replay::WithoutSkill => Skill::NoSkill,
            Replay::Rerun if saved.run.skill.is_none() => Skill::NoSkill,
            Replay::Rerun | Replay::CompareWithoutSkill => {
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
                {
                    let previous = self.condition_files(saved.plan, pin)?;
                    let old = previous.get("SKILL.md").and_then(|text| name(text));
                    if old != name(snapshot.markdown()) {
                        return Err(Problem::invalid(
                            "name_changed",
                            "The declared skill name changed. Check the file or add --accept-name-change to review it.",
                        ));
                    }
                }
                Skill::Reviewed(snapshot)
            }
        };
        let conditions = match &skill {
            Skill::Reviewed(_) if paired => Conditions::Compare,
            Skill::Reviewed(_) => Conditions::Skill,
            Skill::NoSkill => Conditions::WithoutSkill,
        };
        let draft = saved.draft.for_replay(conditions);
        let options = Preview {
            parent: Some(parent),
            capabilities: review.capabilities,
            policy: review.candidate.policy().clone(),
            authoring: review.authoring,
            calibration: review.calibration,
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

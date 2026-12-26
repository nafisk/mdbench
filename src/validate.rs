//! Recorded controls are private and local. They never receive a candidate
//! session, instruction snapshot, host path or permission to run a command.
use crate::{
    author::Task,
    identity::Digest,
    pack::Pack,
    report::{Problem, Result},
    store,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Preview {
    pub policy: Digest,
    pub controls: usize,
    pub executions: usize,
    pub model_calls: usize,
    pub ceiling: u64,
    pub recipients: Vec<String>,
    pub simulated: bool,
}

impl Preview {
    pub(crate) fn recorded(tasks: &[Task], policy: &str) -> store::Result<Self> {
        if tasks.iter().any(|t| t.content.is_none()) || policy != "controls-v1" {
            return Err(store::Error::UnsafeData);
        }
        Ok(Self {
            policy: Digest::text("controls-v1/recorded-code/v1"),
            controls: tasks.len().checked_mul(5).ok_or(store::Error::TooLarge)?,
            executions: 0,
            model_calls: 0,
            ceiling: 0,
            recipients: vec!["local".into()],
            simulated: true,
        })
    }
}

#[derive(Serialize)]
pub(crate) struct Input {
    pub role: String,
    pub subject: Digest,
    // Reference only the immutable local recording. A changed case has no observation.
    pub origin: Digest,
    pub matches_recording: bool,
}

pub(crate) fn controls(pack: &Pack, task: &Task, matches_recording: bool) -> Result<Vec<Input>> {
    let missing = || Problem::invalid("validation", "Restore the approved control recording.");
    if pack.case_revision(&task.case) != Some(task.origin) {
        return Err(missing());
    }
    let subject = Digest::document(
        store::encode(&(task.origin, task.content.ok_or_else(missing)?))?.as_bytes(),
    );
    let records = pack.recording(&task.case).map_err(|_| missing())?;
    records
        .controls
        .into_iter()
        .map(|c| {
            let input = Input {
                role: c.role,
                origin: task.origin,
                subject,
                matches_recording,
            };
            store::encode(&input)?;
            Ok(input)
        })
        .collect()
}

impl Input {
    pub fn expected(&self) -> &'static str {
        match self.role.as_str() {
            "reference" | "alternative" => "meets",
            _ => "misses",
        }
    }
    pub fn observe(&self, pack: &Pack, case: &str) -> Result<&'static str> {
        if !self.matches_recording || pack.case_revision(case) != Some(self.origin) {
            return Ok("unverified");
        }
        let missing = || Problem::invalid("validation", "Check the recorded observations.");
        let records = pack.recording(case).map_err(|_| missing())?;
        let control = records
            .controls
            .iter()
            .find(|c| c.role == self.role)
            .ok_or_else(missing)?;
        Ok(if control.misses.is_empty() {
            "meets"
        } else {
            "misses"
        })
    }
}

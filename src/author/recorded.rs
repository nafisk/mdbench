//! Replay only locally pinned authoring output. Controls stay inside the pack.
use super::*;
use crate::{
    draft::Custom,
    pack::Pack,
    report::{Problem, Result},
};

fn missing() -> Problem {
    Problem::invalid(
        "recording",
        "Restore the reviewed authoring recording and its controls.",
    )
}

pub(super) fn supported(pin: Digest) -> bool {
    pin == crate::runtime::bundled_revision()
}

pub(super) fn case(pack: &Pack, id: &str, seen: &mut BTreeSet<Digest>) -> Result<Custom> {
    if !supported(pack.revision()) {
        return Err(missing());
    }
    let case = pack
        .manifest()
        .cases
        .iter()
        .find(|c| c.id == id)
        .ok_or_else(missing)?;
    let records = pack.recording(id).map_err(|_| missing())?;
    let public = pack.public_files(id).ok_or_else(missing)?;
    let file = |path: &str| public.get(path).map(|s| s.to_string()).ok_or_else(missing);
    let starter = case.starter.as_ref().ok_or_else(missing)?;
    let [incident, contract, repro] = case.sources.as_slice() else {
        return Err(missing());
    };
    let mut sources = BTreeMap::new();
    for path in case.sources.iter().chain([starter]) {
        sources.insert(path.clone(), file(path)?);
    }
    let brief = Assignment {
        title: case.title.clone(),
        task: file(&case.assignment)?,
        deliverable: format!("Unified diff for {starter}"),
        work: Work::Code {
            starter: starter.clone(),
            entry: records.entry.clone(),
        },
        sources,
    };
    let rules: Vec<_> = case
        .checks
        .iter()
        .filter(|c| !c.improvement)
        .map(|c| c.description.clone())
        .collect();
    let citations = [incident, repro, starter]
        .into_iter()
        .zip(&rules)
        .map(|(other, decision)| Rule {
            decision: decision.clone(),
            citations: [contract, other]
                .map(|s| (s.clone(), brief.sources[s].clone()))
                .into(),
        })
        .collect();
    let example = |category: &str| {
        records
            .examples
            .iter()
            .find(|e| e.category == category)
            .map(|e| e.id.clone())
            .ok_or_else(missing)
    };
    let notes = Rationale {
        target: case.behavior.clone(),
        mistake: records
            .controls
            .iter()
            .find(|c| c.role == "starter")
            .ok_or_else(missing)?
            .explanation
            .clone(),
        rules: citations,
        authority: contract.clone(),
        superseded: incident.clone(),
        precedence: "The contract takes precedence over the incident report.".into(),
        boundary: format!("{} / {}", example("below")?, example("above")?),
        preserve: example("regression")?,
    };
    let solutions = records
        .controls
        .iter()
        .filter_map(|c| c.patch.as_ref())
        .map(|path| pack.review_asset(path).ok_or_else(missing))
        .collect::<Result<Vec<_>>>()?;
    brief
        .check(&notes, &solutions, seen)
        .map_err(|e| Problem::invalid("authoring", format!("Review {id} before use ({e:?}).")))?;
    Ok(Custom {
        assignment: brief.task,
        setup: brief
            .sources
            .into_iter()
            .map(|(path, text)| format!("{path}\n{text}"))
            .collect::<Vec<_>>()
            .join("\n"),
        expected: None,
        checks: rules,
        improvements: case
            .checks
            .iter()
            .filter(|c| c.improvement)
            .map(|c| c.description.clone())
            .collect(),
    })
}

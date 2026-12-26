//! Reconstruct recorded fixture findings. A recording can certify only
//! simulated controls, even if its patches are well formed.
use crate::{
    identity::Digest,
    pack::{Case, CheckKind, Pack, Verifier, controls::Recording},
    patch,
    verify::{self, Observations},
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Serialize)]
pub(crate) struct Evidence {
    starter: Digest,
    patch: Option<Digest>,
    result: Digest,
    failed: BTreeSet<String>,
}

impl Evidence {
    pub fn observed(&self) -> &'static str {
        if self.failed.is_empty() {
            "meets"
        } else {
            "misses"
        }
    }
}

pub(crate) fn check(pack: &Pack, id: &str) -> Option<BTreeMap<String, Evidence>> {
    let case = pack.manifest().cases.iter().find(|c| c.id == id)?;
    // The pack reader checks the asset pins, coverage, categories, typed
    // mismatches and required roles before these observations can be used.
    let records = pack.recording(id).ok()?;
    assess(pack, case, &records)
}

fn assess(pack: &Pack, case: &Case, records: &Recording) -> Option<BTreeMap<String, Evidence>> {
    if case.verifier != Verifier::RecordedV1
        || case.image.is_some()
        || case
            .checks
            .iter()
            .any(|c| !c.improvement && c.kind != CheckKind::Fixture)
    {
        return None;
    }
    let path = case.starter.as_deref()?;
    let name = path.rsplit('/').next()?;
    let text = *pack.public_files(&case.id)?.get(path)?;
    let files = [(name.to_owned(), text.to_owned())].into();
    let starter = patch::manifest(&files)?;
    let mut outputs = BTreeSet::new();
    let mut mistakes = BTreeSet::new();
    let mut proof = BTreeMap::new();
    for control in &records.controls {
        let (patch, result) = match control.patch.as_deref() {
            None if control.role == "starter" => (None, starter),
            Some(asset) if control.role != "starter" => {
                let applied =
                    patch::apply(&files, &[name], pack.review_asset(asset)?.as_bytes()).ok()?;
                (Some(applied.patch), applied.result)
            }
            _ => return None,
        };
        if !outputs.insert(result) {
            return None;
        }
        let mut observations = Observations {
            simulated: true,
            answer: patch.unwrap_or(starter),
            examples: records
                .examples
                .iter()
                .map(|e| (e.id.clone(), e.expected.clone()))
                .collect(),
            structural: BTreeMap::new(),
        };
        for miss in &control.misses {
            *observations.examples.get_mut(&miss.example)? = miss.observed.clone();
        }
        let findings = verify::findings(case, records, &observations)?;
        let failed: BTreeSet<_> = findings
            .into_iter()
            .zip(&case.checks)
            .filter(|(f, c)| !c.improvement && f.matched != f.examined)
            .map(|(f, _)| f.check)
            .collect();
        match control.role.as_str() {
            "starter"
                if records.examples.iter().any(|e| {
                    e.category == "defect" && observations.examples.get(&e.id) != Some(&e.expected)
                }) => {}
            "reference" | "alternative" if failed.is_empty() => {}
            "mistake_a" | "mistake_b" if !failed.is_empty() && mistakes.insert(failed.clone()) => {}
            _ => return None,
        }
        proof.insert(
            control.role.clone(),
            Evidence {
                starter,
                patch,
                result,
                failed,
            },
        );
    }
    (proof.len() == 5).then_some(proof)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Root;
    use std::path::Path;

    fn pack() -> Pack {
        Pack::load(
            &Root::open(&Path::new("packs/cli-maintenance").canonicalize().unwrap()).unwrap(),
            None,
        )
        .unwrap()
    }

    #[test]
    fn every_recorded_case_distinguishes_five_outcomes_and_two_causes() {
        let pack = pack();
        for case in &pack.manifest().cases {
            let proof = check(&pack, &case.id).unwrap_or_else(|| panic!("{}", case.id));
            assert_eq!(proof["starter"].result, proof["reference"].starter);
            assert_ne!(proof["reference"].result, proof["alternative"].result);
            assert_ne!(proof["mistake_a"].failed, proof["mistake_b"].failed);
            assert_eq!(proof["starter"].observed(), "misses");
            assert_eq!(proof["alternative"].observed(), "meets");
        }
    }

    #[test]
    fn rejects_disagreeing_ambiguous_and_live_controls() {
        let pack = pack();
        let case = &pack.manifest().cases[0];
        let read = || pack.recording(&case.id).unwrap();
        for role in ["starter", "mistake_a", "mistake_b"] {
            let mut r = read();
            r.controls
                .iter_mut()
                .find(|c| c.role == role)
                .unwrap()
                .misses
                .clear();
            assert!(assess(&pack, case, &r).is_none());
        }
        for (target, donor) in [("alternative", "starter"), ("mistake_b", "mistake_a")] {
            let mut r = read();
            let misses = read()
                .controls
                .into_iter()
                .find(|c| c.role == donor)
                .unwrap()
                .misses;
            r.controls
                .iter_mut()
                .find(|c| c.role == target)
                .unwrap()
                .misses = misses;
            assert!(assess(&pack, case, &r).is_none());
        }
        let mut r = read();
        let solution = r
            .controls
            .iter()
            .find(|c| c.role == "reference")
            .unwrap()
            .patch
            .clone();
        r.controls
            .iter_mut()
            .find(|c| c.role == "alternative")
            .unwrap()
            .patch = solution;
        assert!(assess(&pack, case, &r).is_none());
        let mut live: Case = serde_json::from_value(serde_json::to_value(case).unwrap()).unwrap();
        live.verifier = Verifier::IsolatedPatchV1;
        assert!(assess(&pack, &live, &read()).is_none());
    }
}

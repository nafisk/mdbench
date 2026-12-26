//! Pack declarations and preview flags cannot attest to the local host.
//! Operator-only Linux probes do not grant a CLI run permission.
use crate::{pack::Verifier, plan::Block};

pub(crate) fn check(verifier: Verifier) -> Result<(), Block> {
    match verifier {
        Verifier::RecordedV1 => Ok(()),
        Verifier::IsolatedPatchV1 | Verifier::ExactV1 => Err(Block::Environment),
    }
}

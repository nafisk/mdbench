//! Pack declarations and preview flags cannot attest to the local host.
//! No measured runtime has qualified on this release.
use crate::{pack::Verifier, plan::Block};

pub(crate) fn check(verifier: Verifier) -> Result<(), Block> {
    match verifier {
        Verifier::RecordedV1 => Ok(()),
        Verifier::IsolatedPatchV1 | Verifier::ExactV1 => Err(Block::Environment),
    }
}

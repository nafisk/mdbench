//! Pilot policy is separate from historical calibration used to select cases.
mod findings;
use crate::{
    identity::{ActivityId, Digest},
    metrics::{Direction, Fraction, Policy},
    plan::{Candidate, Condition},
};
pub use findings::{Counts, Evidence, Finding, History};
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, num::NonZeroUsize};

pub const REPETITIONS: NonZeroUsize = NonZeroUsize::new(5).unwrap();
pub(crate) const ORDER: &str = "pilot-random-pairs/v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    ScoreAtLeastEight,
    BinarySuccess,
}

impl Target {
    pub fn for_policy(policy: &Policy) -> Option<Self> {
        match policy {
            Policy::TenPoint => Some(Self::ScoreAtLeastEight),
            Policy::Binary => Some(Self::BinarySuccess),
            _ => None,
        }
    }

    pub fn hit(self, value: Fraction) -> Option<bool> {
        let compare = |n| value.compare_value(Fraction::new(n, 1).unwrap());
        match self {
            Self::ScoreAtLeastEight if !compare(0).is_lt() && !compare(10).is_gt() => {
                Some(!compare(8).is_lt())
            }
            Self::BinarySuccess
                if compare(0) == Ordering::Equal || compare(1) == Ordering::Equal =>
            {
                Some(compare(1).is_eq())
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pilot {
    pub version: u32,
    pub target: Target,
    pub direction: Direction,
    pub repetitions: NonZeroUsize,
    pub order: String,
    pub reuse_answers: bool,
    pub independent: bool,
    pub effective_seeds: bool,
    pub blinded_grading: bool,
}

impl Pilot {
    pub fn recorded(target: Target) -> Self {
        Self {
            version: 1,
            target,
            direction: Direction::Higher,
            repetitions: REPETITIONS,
            order: ORDER.into(),
            reuse_answers: false,
            independent: false,
            effective_seeds: false,
            blinded_grading: true,
        }
    }

    pub(crate) fn valid(&self, c: &Candidate) -> bool {
        c.simulated()
            && c.repetitions() == REPETITIONS.get()
            && matches!(
                c.conditions(),
                [Condition::Skill(_), Condition::WithoutSkill]
            )
            && Self::recorded(self.target) == *self
            && Target::for_policy(c.policy()) == Some(self.target)
    }
}

/// The group seed and logical trial survive retries. Record the requested allocation
/// separately from the guarantee (the recorded adapter has no stochastic sampling).
pub(crate) fn sample_seed(group: Digest, trial: ActivityId) -> Digest {
    Digest::list(&[
        Digest::text("pilot-sample/v1"),
        group,
        Digest::text(&trial.to_string()),
    ])
}

#[cfg(test)]
#[test]
fn targets_use_exact_native_values() {
    let score = Target::ScoreAtLeastEight;
    assert_eq!(score.hit(Fraction::new(799, 100).unwrap()), Some(false));
    assert_eq!(score.hit(Fraction::new(8, 1).unwrap()), Some(true));
    assert_eq!(
        Target::BinarySuccess.hit(Fraction::new(8, 1).unwrap()),
        None
    );
    assert_eq!(
        Target::BinarySuccess.hit(Fraction::new(1, 1).unwrap()),
        Some(true)
    );
    assert_eq!(
        Target::BinarySuccess.hit(Fraction::new(0, 1).unwrap()),
        Some(false)
    );
    assert_eq!(Target::for_policy(&Policy::Exact), None);
}

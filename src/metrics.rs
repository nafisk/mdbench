//! Native values keep their reported scale. 8/10 points and 2/3 trials are independent.
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, num::NonZeroU64};

/// Structural equality preserves the original denominator, even for zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Fraction {
    pub numerator: i64,
    pub denominator: NonZeroU64,
}

impl Fraction {
    pub(crate) fn exact(self) -> num_rational::BigRational {
        num_rational::BigRational::new(self.numerator.into(), self.denominator.get().into())
    }

    pub(crate) fn compact(n: &num_rational::BigRational) -> Option<Self> {
        Self::new(n.numer().try_into().ok()?, n.denom().try_into().ok()?)
    }

    pub fn new(numerator: i64, denominator: u64) -> Option<Self> {
        Some(Self {
            numerator,
            denominator: NonZeroU64::new(denominator)?,
        })
    }

    pub fn compare_value(self, other: Self) -> Ordering {
        // A signed 64-bit numerator times an unsigned 64-bit denominator fits i128.
        let scale = |n: i64, d: NonZeroU64| i128::from(n) * i128::from(d.get());
        scale(self.numerator, other.denominator).cmp(&scale(other.numerator, self.denominator))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[serde(try_from = "Counts")]
pub struct Coverage {
    observed: usize,
    planned: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Counts {
    observed: usize,
    planned: usize,
}

impl TryFrom<Counts> for Coverage {
    type Error = &'static str;
    fn try_from(value: Counts) -> Result<Self, Self::Error> {
        Coverage::new(value.observed, value.planned).ok_or("Invalid coverage")
    }
}

impl Coverage {
    pub fn new(observed: usize, planned: usize) -> Option<Self> {
        (observed <= planned).then_some(Self { observed, planned })
    }

    pub fn observed(self) -> usize {
        self.observed
    }

    pub fn planned(self) -> usize {
        self.planned
    }

    pub fn complete(self) -> bool {
        self.planned > 0 && self.observed == self.planned
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Direction {
    Higher,
    Lower,
    Unknown,
}

impl Direction {
    /// Call only after establishing compatibility and sufficient coverage.
    pub fn preference(self, change: Ordering) -> Option<Ordering> {
        match self {
            Self::Higher => Some(change),
            Self::Lower => Some(change.reverse()),
            Self::Unknown => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Policy {
    TenPoint,
    Exact,
    Binary,
    Native(Vec<Measure>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Measure {
    pub name: String,
    pub unit: Option<String>,
    /// No rule means a reported, undeclared measure. Never infer one from the name.
    pub rule: Option<Rule>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Rule {
    pub direction: Direction,
    /// What the denominator counts, such as attempts or eligible tokens.
    pub denominator: String,
    pub aggregation: Aggregation,
    pub missing: MissingRule,
    pub coverage: CoverageRule,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Aggregation {
    Sum,
    Mean,
    RatioOfSums,
    EqualCaseMean,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum MissingRule {
    Exclude,
    Zero,
    Unavailable,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CoverageRule {
    Complete,
    Observed,
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Observation {
    Value(Fraction),
    Missing(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub struct Measurement {
    pub measure: Measure,
    pub observation: Observation,
    /// An upstream sample count can differ from both the scale and trial coverage.
    pub sample_count: Option<u64>,
    pub coverage: Option<Coverage>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering::{Equal, Greater, Less};

    fn native(name: &str, unit: &str, direction: Direction, value: Fraction) -> Measurement {
        Measurement {
            measure: Measure {
                name: name.into(),
                unit: Some(unit.into()),
                rule: Some(Rule {
                    direction,
                    denominator: "operations".into(),
                    aggregation: Aggregation::Mean,
                    missing: MissingRule::Exclude,
                    coverage: CoverageRule::Complete,
                }),
            },
            observation: Observation::Value(value),
            sample_count: Some(40),
            coverage: Coverage::new(2, 3),
        }
    }

    #[test]
    fn independent_dimensions_keep_units_and_denominators() {
        let mut success = native(
            "success",
            "ratio",
            Direction::Higher,
            Fraction::new(8, 10).unwrap(),
        );
        success.measure.rule.as_mut().unwrap().aggregation = Aggregation::RatioOfSums;
        let records = [
            native(
                "latency",
                "ms",
                Direction::Lower,
                Fraction::new(79, 2).unwrap(),
            ),
            success,
            Measurement {
                measure: Measure {
                    name: "reward".into(),
                    unit: None,
                    rule: None,
                },
                observation: Observation::Value(Fraction::new(-1, 3).unwrap()),
                sample_count: None,
                coverage: None,
            },
        ];
        let policy = Policy::Native(records.iter().map(|x| x.measure.clone()).collect());
        let Policy::Native(defs) = policy else {
            unreachable!()
        };
        let observations = records
            .iter()
            .map(|x| (x.observation.clone(), x.sample_count, x.coverage));
        let restored: Vec<_> = defs
            .into_iter()
            .zip(observations)
            .map(
                |(measure, (observation, sample_count, coverage))| Measurement {
                    measure,
                    observation,
                    sample_count,
                    coverage,
                },
            )
            .collect();
        assert_eq!(restored, records);
        assert_eq!(restored[1].sample_count, Some(40));
        assert_eq!(restored[1].coverage.unwrap().planned(), 3);
        assert_eq!(
            restored[1].observation,
            Observation::Value(Fraction::new(8, 10).unwrap())
        );
        assert!(restored[2].measure.rule.is_none());
    }

    #[test]
    fn absence_and_zero_are_distinct() {
        assert!(Fraction::new(1, 0).is_none());
        assert!(Coverage::new(3, 2).is_none());
        assert!(!Coverage::new(0, 0).unwrap().complete());
        assert!(Coverage::new(2, 2).unwrap().complete());
        let zero = Fraction::new(0, 10).unwrap();
        assert_ne!(
            Observation::Value(zero),
            Observation::Missing("timeout".into())
        );
        assert_ne!(zero, Fraction::new(0, 1).unwrap());
        assert_eq!(zero.compare_value(Fraction::new(0, 1).unwrap()), Equal);
    }

    #[test]
    fn values_have_no_implicit_preference() {
        let change = Fraction::new(9, 100)
            .unwrap()
            .compare_value(Fraction::new(12, 100).unwrap());
        assert_eq!(change, Less);
        assert_eq!(Direction::Lower.preference(change), Some(Greater));
        assert_eq!(Direction::Higher.preference(change), Some(Less));
        for order in [Less, Equal, Greater] {
            assert_eq!(Direction::Unknown.preference(order), None)
        }
        assert_eq!(
            Fraction::new(i64::MIN, u64::MAX)
                .unwrap()
                .compare_value(Fraction::new(i64::MAX, u64::MAX).unwrap()),
            Less
        );
    }
}

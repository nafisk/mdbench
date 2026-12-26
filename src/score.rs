//! Only resolved findings enter the scoring rules. A missing answer is never a zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finding {
    Met,
    Unmet,
    Inapplicable,
    Missing,
}

pub fn binary(observed: Option<bool>) -> Finding {
    match observed {
        Some(true) => Finding::Met,
        Some(false) => Finding::Unmet,
        None => Finding::Missing,
    }
}

/// Exact comparisons preserve types and whitespace. They award no rubric points.
pub fn exact<T: Eq + ?Sized>(expected: &T, observed: Option<&T>) -> Finding {
    binary(observed.map(|answer| answer == expected))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rubric {
    pub required: [Finding; 4],
    pub improvements: [Finding; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unscored {
    Required { index: usize, finding: Finding },
    MissingImprovement { index: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bonus {
    Locked,
    Inapplicable,
    Earned,
    Unearned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Points {
    required: [u8; 4],
    improvements: [Bonus; 2],
}

impl Points {
    pub fn required(&self) -> &[u8; 4] {
        &self.required
    }

    pub fn improvements(&self) -> &[Bonus; 2] {
        &self.improvements
    }

    pub fn total(&self) -> u8 {
        self.required.iter().sum::<u8>()
            + self
                .improvements
                .iter()
                .filter(|b| **b == Bonus::Earned)
                .count() as u8
    }
}

impl Rubric {
    pub fn score(self) -> Result<Points, Unscored> {
        let mut required = [0; 4];
        for (index, finding) in self.required.into_iter().enumerate() {
            required[index] = match finding {
                Finding::Met => 2,
                Finding::Unmet => 0,
                _ => return Err(Unscored::Required { index, finding }),
            };
        }

        let mut improvements = [Bonus::Locked; 2];
        if required == [2; 4] {
            for (index, finding) in self.improvements.into_iter().enumerate() {
                improvements[index] = match finding {
                    Finding::Met => Bonus::Earned,
                    Finding::Unmet => Bonus::Unearned,
                    Finding::Inapplicable => Bonus::Inapplicable,
                    Finding::Missing => return Err(Unscored::MissingImprovement { index }),
                };
            }
        }
        Ok(Points {
            required,
            improvements,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Finding::*;

    #[test]
    fn all_64_decisions_match_the_rubric() {
        for mask in 0_u8..64 {
            let finding = |bit: usize| binary(Some(mask & (1u8 << bit) != 0));
            let rubric = Rubric {
                required: std::array::from_fn(finding),
                improvements: [finding(4), finding(5)],
            };
            let points = rubric.score().unwrap();
            let expected = match (mask & 15).count_ones() {
                4 => 8 + (mask >> 4).count_ones(),
                n => {
                    assert_eq!(points.improvements, [Bonus::Locked; 2]);
                    n * 2
                }
            };
            assert_eq!(u32::from(points.total()), expected, "{mask:06b}");
        }
    }

    #[test]
    fn missing_is_only_ignored_when_bonuses_are_locked() {
        let mut rubric = Rubric {
            required: [Met; 4],
            improvements: [Inapplicable, Missing],
        };
        assert_eq!(
            rubric.score(),
            Err(Unscored::MissingImprovement { index: 1 })
        );
        rubric.improvements[1] = Unmet;
        let points = rubric.score().unwrap();
        assert_eq!(points.total(), 8);
        assert_eq!(points.improvements, [Bonus::Inapplicable, Bonus::Unearned]);
        rubric.improvements = [Missing; 2];
        rubric.required[0] = Unmet;
        assert_eq!(rubric.score().unwrap().total(), 6);
        for finding in [Missing, Inapplicable] {
            rubric.required[3] = finding;
            assert_eq!(
                rubric.score(),
                Err(Unscored::Required { index: 3, finding })
            );
        }
    }

    #[test]
    fn independent_binary_and_typed_exact_checks() {
        assert_eq!(binary(Some(false)), Unmet);
        assert_eq!(binary(None), Missing);
        assert_eq!(exact("ok", Some("ok ")), Unmet);
        assert_eq!(exact(&[1, 2], Some(&[1, 2])), Met);
        assert_eq!(exact(&0, None), Missing);
    }
}

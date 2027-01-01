//! Ordered grade levels and inclusive grade spans used to match NYSED
//! certificate grade ranges against NYC DOE vacancy grade requirements.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::data::SchoolBand;

/// Errors returned while parsing a grade or grade span string.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum GradeParseError {
    #[error("unknown grade `{0}`")]
    UnknownGrade(String),

    #[error("invalid grade span `{0}`: expected `all` or `<min>-<max>`")]
    InvalidSpan(String),

    #[error("inverted grade span `{min}-{max}`: minimum grade exceeds maximum")]
    InvertedSpan { min: Grade, max: Grade },
}

/// Ordered New York State grade levels from Birth through Grade 12.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    Birth,
    PreK,
    K,
    G1,
    G2,
    G3,
    G4,
    G5,
    G6,
    G7,
    G8,
    G9,
    G10,
    G11,
    G12,
}

impl fmt::Display for Grade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            Self::Birth => "birth",
            Self::PreK => "pk",
            Self::K => "k",
            Self::G1 => "1",
            Self::G2 => "2",
            Self::G3 => "3",
            Self::G4 => "4",
            Self::G5 => "5",
            Self::G6 => "6",
            Self::G7 => "7",
            Self::G8 => "8",
            Self::G9 => "9",
            Self::G10 => "10",
            Self::G11 => "11",
            Self::G12 => "12",
        };
        f.write_str(s)
    }
}

impl FromStr for Grade {
    type Err = GradeParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "birth" => Ok(Self::Birth),
            "pk" | "prek" | "pre-k" => Ok(Self::PreK),
            "k" => Ok(Self::K),
            "1" => Ok(Self::G1),
            "2" => Ok(Self::G2),
            "3" => Ok(Self::G3),
            "4" => Ok(Self::G4),
            "5" => Ok(Self::G5),
            "6" => Ok(Self::G6),
            "7" => Ok(Self::G7),
            "8" => Ok(Self::G8),
            "9" => Ok(Self::G9),
            "10" => Ok(Self::G10),
            "11" => Ok(Self::G11),
            "12" => Ok(Self::G12),
            other => Err(GradeParseError::UnknownGrade(other.to_string())),
        }
    }
}

/// Inclusive range of grades `[min, max]` covered by a certificate or required
/// by a vacancy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct GradeSpan {
    min: Grade,
    max: Grade,
}

impl GradeSpan {
    /// Construct an inclusive grade span, rejecting inverted ranges (`min > max`).
    pub fn new(min: Grade, max: Grade) -> Result<Self, GradeParseError> {
        if min > max {
            return Err(GradeParseError::InvertedSpan { min, max });
        }
        Ok(Self { min, max })
    }

    pub const fn all() -> Self {
        Self {
            min: Grade::Birth,
            max: Grade::G12,
        }
    }

    pub const fn birth_to_2() -> Self {
        Self {
            min: Grade::Birth,
            max: Grade::G2,
        }
    }

    pub const fn grades_1_6() -> Self {
        Self {
            min: Grade::G1,
            max: Grade::G6,
        }
    }

    pub const fn grades_5_9() -> Self {
        Self {
            min: Grade::G5,
            max: Grade::G9,
        }
    }

    pub const fn grades_7_12() -> Self {
        Self {
            min: Grade::G7,
            max: Grade::G12,
        }
    }

    /// Typical grade span served by an NYC [`SchoolBand`].
    pub const fn for_school_band(band: SchoolBand) -> Self {
        match band {
            SchoolBand::Elementary => Self {
                min: Grade::K,
                max: Grade::G5,
            },
            SchoolBand::Middle => Self {
                min: Grade::G6,
                max: Grade::G8,
            },
            SchoolBand::High => Self {
                min: Grade::G9,
                max: Grade::G12,
            },
            SchoolBand::K8 => Self {
                min: Grade::K,
                max: Grade::G8,
            },
            SchoolBand::Grades6To12 => Self {
                min: Grade::G6,
                max: Grade::G12,
            },
            SchoolBand::K12 => Self {
                min: Grade::K,
                max: Grade::G12,
            },
        }
    }

    /* Getters */

    pub const fn min(self) -> Grade {
        self.min
    }

    pub const fn max(self) -> Grade {
        self.max
    }

    /// True if every grade in `required` falls within `self`.
    pub const fn covers(self, required: Self) -> bool {
        self.min as u8 <= required.min as u8 && self.max as u8 >= required.max as u8
    }
}

impl fmt::Display for GradeSpan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.min == Grade::Birth && self.max == Grade::G12 {
            f.write_str("all")
        } else {
            write!(f, "{}-{}", self.min, self.max)
        }
    }
}

impl FromStr for GradeSpan {
    type Err = GradeParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();
        if trimmed.eq_ignore_ascii_case("all") {
            return Ok(Self::all());
        }
        let Some((left, right)) = trimmed.split_once('-') else {
            return Err(GradeParseError::InvalidSpan(trimmed.to_string()));
        };
        let min = left.parse::<Grade>()?;
        let max = right.parse::<Grade>()?;
        Self::new(min, max)
    }
}

impl TryFrom<String> for GradeSpan {
    type Error = GradeParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<GradeSpan> for String {
    fn from(span: GradeSpan) -> Self {
        span.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nysed_grade_spans_check_coverage_accurately() {
        let all = "all".parse::<GradeSpan>().unwrap();
        let birth_2 = "birth-2".parse::<GradeSpan>().unwrap();
        let g1_6 = "1-6".parse::<GradeSpan>().unwrap();
        let g5_9 = "5-9".parse::<GradeSpan>().unwrap();
        let g7_12 = "7-12".parse::<GradeSpan>().unwrap();
        let g6_8 = "6-8".parse::<GradeSpan>().unwrap();
        let g9_12 = "9-12".parse::<GradeSpan>().unwrap();
        let k_2 = "k-2".parse::<GradeSpan>().unwrap();

        // All grades covers every band.
        assert!(all.covers(birth_2));
        assert!(all.covers(g9_12));

        // Childhood 1-6 does NOT cover Kindergarten (Early Childhood Birth-2 does).
        assert!(birth_2.covers(k_2));
        assert!(!g1_6.covers(k_2));

        // Middle school 6-8 is covered by 5-9, not by 7-12 alone.
        assert!(g5_9.covers(g6_8));
        assert!(!g7_12.covers(g6_8));

        // High school 9-12 is covered by 7-12, not by 5-9.
        assert!(g7_12.covers(g9_12));
        assert!(!g5_9.covers(g9_12));
    }

    #[test]
    fn inverted_or_malformed_grade_spans_fail() {
        assert!(matches!(
            "12-7".parse::<GradeSpan>(),
            Err(GradeParseError::InvertedSpan {
                min: Grade::G12,
                max: Grade::G7
            })
        ));
        assert!(matches!(
            "middle".parse::<GradeSpan>(),
            Err(GradeParseError::InvalidSpan(_))
        ));
    }
}

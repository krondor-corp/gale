//! The closed vocabulary of hiring-history event kinds.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::StoreError;

/// What happened in a hiring-history event. Mirrors the `hist_event.kind`
/// `CHECK`, so a kind outside this list fails to parse before it reaches SQL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistKind {
    VacancyOpen,
    VacancyClose,
    Application,
    Offer,
    OfferResponse,
    Hire,
    Transfer,
    Exit,
}

impl HistKind {
    /// Every kind, in lifecycle order.
    pub const ALL: [Self; 8] = [
        Self::VacancyOpen,
        Self::VacancyClose,
        Self::Application,
        Self::Offer,
        Self::OfferResponse,
        Self::Hire,
        Self::Transfer,
        Self::Exit,
    ];

    pub(crate) fn from_db(raw: &str) -> Result<Self, StoreError> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == raw)
            .ok_or_else(|| StoreError::CorruptEnum {
                field: "hist_event.kind",
                raw: raw.to_string(),
            })
    }

    /* Getters */

    pub fn as_str(self) -> &'static str {
        match self {
            Self::VacancyOpen => "vacancy_open",
            Self::VacancyClose => "vacancy_close",
            Self::Application => "application",
            Self::Offer => "offer",
            Self::OfferResponse => "offer_response",
            Self::Hire => "hire",
            Self::Transfer => "transfer",
            Self::Exit => "exit",
        }
    }

    /// Whether events of this kind name a teacher. Vacancy events do not;
    /// every other kind must.
    pub fn has_teacher(self) -> bool {
        !matches!(self, Self::VacancyOpen | Self::VacancyClose)
    }
}

impl fmt::Display for HistKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_round_trips_through_its_database_name() {
        for kind in HistKind::ALL {
            assert_eq!(HistKind::from_db(kind.as_str()).unwrap(), kind);
            let json = serde_json::to_string(&kind).unwrap();
            assert_eq!(json, format!("\"{kind}\""));
        }
        assert!(HistKind::from_db("promotion").is_err());
    }
}

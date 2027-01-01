//! Errors from loading distributions, generating a world, and writing it out.

use thiserror::Error;

/// Everything that can go wrong seeding a world.
#[derive(Debug, Error)]
pub enum SeedError {
    #[error("invalid data/seed/dist.toml: {0}")]
    DistParse(#[from] toml::de::Error),

    #[error("invalid data/seed/dist.toml: {0}")]
    Dist(String),

    #[error("invalid data/seed/calendar.toml: {0}")]
    CalendarParse(toml::de::Error),

    #[error("invalid data/seed/calendar.toml: {0}")]
    Calendar(String),

    #[error("--applicants must be at least 1")]
    NoApplicants,

    #[error("--schools must be between 1 and {available}, got {requested}")]
    SchoolCount { requested: usize, available: usize },

    #[error("could not draw a valid {entity} after {attempts} attempts: {reason}")]
    Redraw {
        entity: String,
        attempts: usize,
        reason: String,
    },

    #[error("generated row fails DOE validation: {0}")]
    InvalidRow(String),

    #[error("no scenario named `{0}` (see `gale seed scenario --list`)")]
    UnknownScenario(String),

    #[error("scenario `{scenario}` has an invalid {file}: {reason}")]
    InvalidScenario {
        scenario: String,
        file: String,
        reason: String,
    },

    #[error("io error writing {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("could not read {path}: {source}")]
    Read {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error(
        "{dir} is not a world this gale-seed writes: {file} differs (re-run `gale seed world`)"
    )]
    WorldMismatch { dir: String, file: String },

    #[error("--to {to} is before --from {from}")]
    FeedDates {
        from: chrono::NaiveDate,
        to: chrono::NaiveDate,
    },

    #[error("the feed's matcher failed")]
    Matcher(#[source] Box<dyn std::error::Error + Send + Sync>),

    #[error("the matcher and the feed disagree on {0}")]
    Feed(String),

    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

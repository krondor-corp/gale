//! Bitemporal "what was known at a revision" reads, shared by every
//! time-versioned table.
//!
//! A row in a table with `valid_from`, `valid_to`, `created_revision` and
//! `closed_revision` has two clocks: valid time (when the fact held in the
//! world) and transaction time (the revision at which the store learned it).
//! Reading `known_at(valid_ts, revision)` answers: "as of revision `R`, what
//! did the store believe was true at `valid_ts`?"
//!
//! - A row is not known before the revision that created it:
//!   `created_revision <= R`. A back-dated correction ingested after `R`
//!   stays invisible to a read at `R`, however early its `valid_from`.
//! - A close is not known before the revision that closed it. As of `R`, a
//!   row whose `closed_revision > R` still looks open (its `valid_to` was not
//!   written yet), so it is valid at every `valid_ts >= valid_from`.
//! - Once the close is known (`closed_revision <= R`), the ordinary half-open
//!   valid-time filter applies, so `known_at(t, latest)` equals the as-of
//!   read at `t`.

use chrono::{DateTime, Utc};
use rusqlite::ToSql;

use crate::ids::Revision;
use crate::time::format_timestamp;

/// The SQL filter selecting rows of a bitemporal table known at
/// `(:valid_ts, :revision)`, bind them with [`KnownAt::params`].
///
/// `prefix` qualifies the columns (`""` for a bare table, `"e."` for an alias).
pub(crate) fn predicate(prefix: &str) -> String {
    format!(
        "{prefix}valid_from <= :valid_ts
         AND {prefix}created_revision <= :revision
         AND ({prefix}valid_to IS NULL
              OR {prefix}valid_to > :valid_ts
              OR {prefix}closed_revision > :revision)"
    )
}

/// A bitemporal read point, encoded for binding as named SQL parameters.
pub(crate) struct KnownAt {
    valid_ts: String,
    revision: i64,
}

impl KnownAt {
    pub(crate) fn new(valid_ts: DateTime<Utc>, revision: Revision) -> Self {
        Self {
            valid_ts: format_timestamp(valid_ts),
            revision: revision.as_i64(),
        }
    }

    /* Getters */

    /// `:valid_ts` and `:revision`, for the SQL built by [`predicate`].
    pub(crate) fn params(&self) -> [(&str, &dyn ToSql); 2] {
        [
            (":valid_ts", &self.valid_ts as &dyn ToSql),
            (":revision", &self.revision as &dyn ToSql),
        ]
    }
}

//! Pinning a run to what the store knew: a revision and the valid time it
//! reads the graph at.
//!
//! A run reads `GraphSnapshot::known_at(valid_ts, revision)`, so re-reading a
//! pin later gives the same graph however much has been written since. The
//! valid time is also the hiring date the hard eligibility rules are checked
//! on (posting windows, certificate expiry, the Open Market window).

use std::fmt;
use std::str::FromStr;

use chrono::{DateTime, NaiveDate, Utc};
use gale_store::{Database, GraphSnapshot, Revision, RevisionRecord};
use serde::{Deserialize, Serialize};

use crate::error::MatchError;

/// What `--as-of` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AsOf {
    /// The latest revision.
    #[default]
    Latest,
    /// A revision number (`12`, `r12`).
    Revision(Revision),
    /// An RFC 3339 timestamp: the latest revision written at or before it,
    /// read at that time.
    Timestamp(DateTime<Utc>),
}

impl FromStr for AsOf {
    type Err = MatchError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let t = s.trim();
        let digits = t.strip_prefix('r').unwrap_or(t);
        if let Ok(n) = digits.parse::<i64>() {
            return Ok(Self::Revision(Revision::new(n)));
        }
        DateTime::parse_from_rfc3339(t)
            .map(|ts| Self::Timestamp(ts.with_timezone(&Utc)))
            .map_err(|_| MatchError::InvalidAsOf(s.to_string()))
    }
}

impl fmt::Display for AsOf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Latest => f.write_str("the latest revision"),
            Self::Revision(r) => write!(f, "revision {r}"),
            Self::Timestamp(ts) => write!(f, "{}", ts.to_rfc3339()),
        }
    }
}

/// A resolved read point: revision `revision`, valid time `valid_ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub revision: Revision,
    pub valid_ts: DateTime<Utc>,
}

impl Pin {
    /// Resolve `as_of` against the store.
    ///
    /// - [`AsOf::Latest`] and [`AsOf::Revision`] read at the latest batch
    ///   timestamp the store had reached by that revision.
    /// - [`AsOf::Timestamp`] reads at that time, pinned to the latest
    ///   revision written at or before it.
    pub fn resolve(as_of: AsOf, db: &Database) -> Result<Self, MatchError> {
        let latest = RevisionRecord::latest(db)?;
        let (revision, valid_ts) = match as_of {
            AsOf::Latest | AsOf::Revision(_) => {
                let revision = match as_of {
                    AsOf::Revision(r) => r,
                    _ => latest,
                };
                if revision > latest || (revision <= Revision::ZERO && latest > Revision::ZERO) {
                    return Err(MatchError::NoSuchRevision {
                        requested: revision,
                        latest,
                    });
                }
                let ts = RevisionRecord::valid_through(revision, db)?;
                (revision, ts)
            }
            AsOf::Timestamp(ts) => (RevisionRecord::as_of(ts, db)?, Some(ts)),
        };
        match valid_ts {
            Some(valid_ts) if revision > Revision::ZERO => Ok(Self { revision, valid_ts }),
            _ => Err(MatchError::EmptyStore(as_of.to_string())),
        }
    }

    /* Getters */

    /// The graph as the store knew it at this pin.
    pub fn snapshot(&self, db: &Database) -> Result<GraphSnapshot, MatchError> {
        Ok(GraphSnapshot::known_at(self.valid_ts, self.revision, db)?)
    }

    /// The hiring date the eligibility rules are checked on.
    pub fn hiring_date(&self) -> NaiveDate {
        self.valid_ts.date_naive()
    }
}

impl fmt::Display for Pin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "revision {} at {}",
            self.revision,
            gale_store::format_timestamp(self.valid_ts)
        )
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use chrono::TimeZone;
    use gale_store::{ingest_reader, IngestOptions};

    use super::*;

    fn ts(day: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 6, day, 9, 0, 0).unwrap()
    }

    fn ingest(db: &mut Database, at: DateTime<Utc>, line: &str) {
        ingest_reader(db, Cursor::new(line), &IngestOptions::new("t", at)).unwrap();
    }

    #[test]
    fn as_of_reads_revision_numbers_and_timestamps() {
        assert_eq!(
            "12".parse::<AsOf>().unwrap(),
            AsOf::Revision(Revision::new(12))
        );
        assert_eq!(
            "r3".parse::<AsOf>().unwrap(),
            AsOf::Revision(Revision::new(3))
        );
        assert_eq!(
            "2026-06-01T09:00:00Z".parse::<AsOf>().unwrap(),
            AsOf::Timestamp(ts(1))
        );
        assert!(matches!(
            "yesterday".parse::<AsOf>(),
            Err(MatchError::InvalidAsOf(_))
        ));
    }

    #[test]
    fn alice_pins_the_latest_revision_a_past_one_and_a_time_between() {
        let mut db = Database::open_in_memory().unwrap();
        assert!(matches!(
            Pin::resolve(AsOf::Latest, &db),
            Err(MatchError::EmptyStore(_))
        ));

        // June 1: Alice applies. June 3: Bob applies.
        ingest(
            &mut db,
            ts(1),
            r#"{"type":"node","kind":"applicant","external_id":"alice"}"#,
        );
        ingest(
            &mut db,
            ts(3),
            r#"{"type":"node","kind":"applicant","external_id":"bob"}"#,
        );

        let latest = Pin::resolve(AsOf::Latest, &db).unwrap();
        assert_eq!(latest.revision, Revision::new(2));
        assert_eq!(latest.valid_ts, ts(3));
        assert_eq!(latest.snapshot(&db).unwrap().nodes.len(), 2);

        let first = Pin::resolve(AsOf::Revision(Revision::new(1)), &db).unwrap();
        assert_eq!(first.valid_ts, ts(1));
        assert_eq!(first.snapshot(&db).unwrap().nodes.len(), 1);
        assert_eq!(first.hiring_date(), ts(1).date_naive());

        // June 2 sees revision 1 only.
        let between = Pin::resolve(AsOf::Timestamp(ts(2)), &db).unwrap();
        assert_eq!(between.revision, Revision::new(1));
        assert_eq!(between.valid_ts, ts(2));

        assert!(matches!(
            Pin::resolve(AsOf::Revision(Revision::new(9)), &db),
            Err(MatchError::NoSuchRevision { .. })
        ));
    }
}

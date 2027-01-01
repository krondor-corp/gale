//! Canonical UTC timestamp encoding for SQLite.
//!
//! Every timestamp is stored as fixed-width nanosecond RFC 3339 in UTC
//! (`YYYY-MM-DDTHH:MM:SS.nnnnnnnnnZ`), so SQLite `TEXT` ordering matches
//! exact chronological ordering without mixed-precision pitfalls.

use chrono::{DateTime, SecondsFormat, Utc};

use crate::error::StoreError;

/// Format a UTC timestamp into canonical fixed-width RFC 3339.
pub(crate) fn format_timestamp(ts: DateTime<Utc>) -> String {
    ts.to_rfc3339_opts(SecondsFormat::Nanos, true)
}

/// Parse a timestamp stored in SQLite back into `DateTime<Utc>`.
pub(crate) fn parse_timestamp(raw: &str) -> Result<DateTime<Utc>, StoreError> {
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|source| StoreError::CorruptTimestamp {
            raw: raw.to_string(),
            source,
        })
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn canonical_timestamps_sort_chronologically_as_text() {
        let whole = Utc.with_ymd_and_hms(2026, 3, 1, 12, 0, 0).unwrap();
        let half_sec = whole + chrono::Duration::milliseconds(500);
        let one_nano = whole + chrono::Duration::nanoseconds(1);

        let s_whole = format_timestamp(whole);
        let s_one_nano = format_timestamp(one_nano);
        let s_half = format_timestamp(half_sec);

        assert!(s_whole < s_one_nano);
        assert!(s_one_nano < s_half);
        assert_eq!(parse_timestamp(&s_whole).unwrap(), whole);
        assert_eq!(parse_timestamp(&s_one_nano).unwrap(), one_nano);
        assert_eq!(parse_timestamp(&s_half).unwrap(), half_sec);
    }
}

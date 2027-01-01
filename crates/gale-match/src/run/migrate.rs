//! Append-only schema migrations for the match-run tables.
//!
//! The tables live in the same SQLite file as the trait graph, with their
//! own version table (`match_schema_migrations`), as `gale-semantic` does.

use chrono::Utc;
use gale_store::{format_timestamp, Database};
use rusqlite::params;

use crate::error::MatchError;

struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "0001_match_runs",
    sql: r#"
CREATE TABLE IF NOT EXISTS match_runs (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at      TEXT    NOT NULL,
    revision        INTEGER NOT NULL,
    valid_ts        TEXT    NOT NULL,
    proposer        TEXT    NOT NULL,
    policy_name     TEXT    NOT NULL,
    policy_hash     TEXT    NOT NULL,
    policy          TEXT    NOT NULL,
    seed            INTEGER NOT NULL,
    list_len        INTEGER NOT NULL,
    engine_version  TEXT    NOT NULL,
    stable          INTEGER NOT NULL,
    blocking_pairs  TEXT    NOT NULL,
    summary         TEXT    NOT NULL
);

CREATE TABLE IF NOT EXISTS match_applicants (
    run_id          INTEGER NOT NULL REFERENCES match_runs(id),
    applicant       TEXT    NOT NULL,
    label           TEXT    NOT NULL,
    eligible        INTEGER NOT NULL,
    vacancy         TEXT,
    applicant_rank  INTEGER,
    vacancy_rank    INTEGER,
    PRIMARY KEY (run_id, applicant)
);

CREATE TABLE IF NOT EXISTS match_vacancies (
    run_id          INTEGER NOT NULL REFERENCES match_runs(id),
    vacancy         TEXT    NOT NULL,
    label           TEXT    NOT NULL,
    school          TEXT    NOT NULL,
    license_area    TEXT    NOT NULL,
    borough         TEXT    NOT NULL,
    seats           INTEGER NOT NULL,
    filled          INTEGER NOT NULL,
    eligible        INTEGER NOT NULL,
    PRIMARY KEY (run_id, vacancy)
);

CREATE TABLE IF NOT EXISTS match_lists (
    run_id          INTEGER NOT NULL REFERENCES match_runs(id),
    side            TEXT    NOT NULL,
    owner           TEXT    NOT NULL,
    rank            INTEGER NOT NULL,
    candidate       TEXT    NOT NULL,
    score           REAL    NOT NULL,
    priority        INTEGER NOT NULL,
    parts           TEXT    NOT NULL,
    PRIMARY KEY (run_id, side, owner, rank)
);

CREATE TABLE IF NOT EXISTS match_events (
    run_id          INTEGER NOT NULL REFERENCES match_runs(id),
    seq             INTEGER NOT NULL,
    round           INTEGER NOT NULL,
    event           TEXT    NOT NULL,
    applicant       TEXT    NOT NULL,
    vacancy         TEXT    NOT NULL,
    reason          TEXT,
    PRIMARY KEY (run_id, seq)
);
"#,
}];

/// Apply any unapplied match-run migrations.
pub fn migrate(db: &mut Database) -> Result<(), MatchError> {
    let conn = db.conn_mut();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS match_schema_migrations (
             version    INTEGER PRIMARY KEY,
             name       TEXT    NOT NULL,
             applied_at TEXT    NOT NULL
         );",
    )?;
    let current: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM match_schema_migrations",
        [],
        |row| row.get(0),
    )?;
    for m in MIGRATIONS.iter().filter(|m| m.version > current) {
        let tx = conn.transaction()?;
        tx.execute_batch(m.sql)?;
        tx.execute(
            "INSERT INTO match_schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
            params![m.version, m.name, format_timestamp(Utc::now())],
        )?;
        tx.commit()?;
    }
    Ok(())
}

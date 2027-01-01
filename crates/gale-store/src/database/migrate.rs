//! Append-only SQLite schema migrations.
//!
//! Migrations only ever add tables, columns, or indexes — nothing is
//! dropped or rewritten destructively. Applied versions are recorded in
//! `schema_migrations`.

use chrono::Utc;
use rusqlite::{params, Connection};

use crate::error::StoreError;
use crate::time::format_timestamp;

struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "0001_initial_trait_graph",
        sql: r#"
CREATE TABLE IF NOT EXISTS revisions (
    revision    INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at  TEXT    NOT NULL,
    source      TEXT,
    summary     TEXT
);

CREATE TABLE IF NOT EXISTS nodes (
    id                INTEGER PRIMARY KEY AUTOINCREMENT,
    kind              TEXT    NOT NULL,
    external_id       TEXT    NOT NULL UNIQUE,
    label             TEXT    NOT NULL,
    created_at        TEXT    NOT NULL,
    created_revision  INTEGER NOT NULL REFERENCES revisions(revision)
);

CREATE INDEX IF NOT EXISTS idx_nodes_kind
    ON nodes(kind);
CREATE INDEX IF NOT EXISTS idx_nodes_created_at
    ON nodes(created_at);

CREATE TABLE IF NOT EXISTS edges (
    id                INTEGER PRIMARY KEY AUTOINCREMENT,
    src               INTEGER NOT NULL REFERENCES nodes(id),
    rel               TEXT    NOT NULL,
    dst               INTEGER NOT NULL REFERENCES nodes(id),
    value             TEXT,
    weight            REAL,
    source            TEXT    NOT NULL,
    valid_from        TEXT    NOT NULL,
    valid_to          TEXT,
    created_revision  INTEGER NOT NULL REFERENCES revisions(revision),
    closed_revision   INTEGER REFERENCES revisions(revision)
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_edges_open_unique
    ON edges(src, rel, dst) WHERE valid_to IS NULL;
CREATE INDEX IF NOT EXISTS idx_edges_src_rel
    ON edges(src, rel, valid_from, valid_to);
CREATE INDEX IF NOT EXISTS idx_edges_dst_rel
    ON edges(dst, rel, valid_from, valid_to);
CREATE INDEX IF NOT EXISTS idx_edges_valid_from
    ON edges(valid_from);
CREATE INDEX IF NOT EXISTS idx_edges_valid_to
    ON edges(valid_to);

CREATE TABLE IF NOT EXISTS attrs (
    id                INTEGER PRIMARY KEY AUTOINCREMENT,
    node_id           INTEGER NOT NULL REFERENCES nodes(id),
    key               TEXT    NOT NULL,
    value             TEXT    NOT NULL,
    source            TEXT    NOT NULL,
    valid_from        TEXT    NOT NULL,
    valid_to          TEXT,
    created_revision  INTEGER NOT NULL REFERENCES revisions(revision),
    closed_revision   INTEGER REFERENCES revisions(revision)
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_attrs_open_unique
    ON attrs(node_id, key) WHERE valid_to IS NULL;
CREATE INDEX IF NOT EXISTS idx_attrs_node_key
    ON attrs(node_id, key, valid_from, valid_to);
CREATE INDEX IF NOT EXISTS idx_attrs_valid_from
    ON attrs(valid_from);
CREATE INDEX IF NOT EXISTS idx_attrs_valid_to
    ON attrs(valid_to);
"#,
    },
    Migration {
        version: 2,
        name: "0002_sim_policy_run_result_draw",
        sql: r#"
CREATE TABLE IF NOT EXISTS sim_policy (
    id                INTEGER PRIMARY KEY AUTOINCREMENT,
    name              TEXT    NOT NULL,
    toml              TEXT    NOT NULL,
    sha256            TEXT    NOT NULL UNIQUE,
    created_revision  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS sim_run (
    id                  INTEGER PRIMARY KEY AUTOINCREMENT,
    kind                TEXT    NOT NULL CHECK (kind IN ('run', 'sweep', 'backtest')),
    policy_id           INTEGER NOT NULL REFERENCES sim_policy(id),
    baseline_policy_id  INTEGER REFERENCES sim_policy(id),
    as_of               TEXT    NOT NULL,
    as_of_revision      INTEGER NOT NULL,
    seed                INTEGER NOT NULL,
    draws               INTEGER NOT NULL CHECK (draws >= 0),
    params_json         TEXT    NOT NULL,
    world_hash          TEXT    NOT NULL,
    engine_version      TEXT    NOT NULL,
    created_at          TEXT    NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_sim_run_policy
    ON sim_run(policy_id);
CREATE INDEX IF NOT EXISTS idx_sim_run_created_at
    ON sim_run(created_at);

CREATE TABLE IF NOT EXISTS sim_result (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id    INTEGER NOT NULL REFERENCES sim_run(id),
    matching  TEXT    NOT NULL
              CHECK (matching IN ('applicant_opt', 'school_opt', 'welfare_max')),
    metric    TEXT    NOT NULL,
    grp       TEXT,
    mean      REAL    NOT NULL,
    lo        REAL,
    hi        REAL
);

CREATE INDEX IF NOT EXISTS idx_sim_result_run
    ON sim_result(run_id, matching, metric);

CREATE TABLE IF NOT EXISTS sim_draw (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id       INTEGER NOT NULL REFERENCES sim_run(id),
    draw         INTEGER NOT NULL CHECK (draw >= 0),
    matching     TEXT    NOT NULL
                 CHECK (matching IN ('applicant_opt', 'school_opt', 'welfare_max')),
    assignments  BLOB    NOT NULL,
    UNIQUE (run_id, draw, matching)
);
"#,
    },
    Migration {
        version: 3,
        name: "0003_hist_event",
        sql: r#"
CREATE TABLE IF NOT EXISTS hist_event (
    id                INTEGER PRIMARY KEY AUTOINCREMENT,
    external_id       TEXT    NOT NULL UNIQUE,
    kind              TEXT    NOT NULL
                      CHECK (kind IN ('vacancy_open', 'vacancy_close', 'application', 'offer',
                                      'offer_response', 'hire', 'transfer', 'exit')),
    occurred_at       TEXT    NOT NULL,
    teacher_id        INTEGER REFERENCES nodes(id),
    school_id         INTEGER REFERENCES nodes(id),
    vacancy_ref       TEXT,
    outcome           TEXT,
    payload_json      TEXT,
    source            TEXT    NOT NULL,
    created_revision  INTEGER NOT NULL REFERENCES revisions(revision)
);

CREATE INDEX IF NOT EXISTS idx_hist_event_occurred_at
    ON hist_event(occurred_at);
CREATE INDEX IF NOT EXISTS idx_hist_event_teacher_occurred_at
    ON hist_event(teacher_id, occurred_at);
"#,
    },
];

/// Apply any unapplied migrations in ascending version order.
pub(crate) fn run(conn: &mut Connection) -> Result<(), StoreError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
             version    INTEGER PRIMARY KEY,
             name       TEXT    NOT NULL,
             applied_at TEXT    NOT NULL
         );",
    )?;

    let current = current_version(conn)?;

    for migration in MIGRATIONS {
        if migration.version <= current {
            continue;
        }
        apply(conn, migration)?;
    }

    Ok(())
}

/// Apply one migration and record it, in a single transaction.
fn apply(conn: &mut Connection, migration: &Migration) -> Result<(), StoreError> {
    let tx = conn.transaction()?;
    tx.execute_batch(migration.sql)?;
    tx.execute(
        "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
        params![
            migration.version,
            migration.name,
            format_timestamp(Utc::now())
        ],
    )?;
    tx.commit()?;
    Ok(())
}

/// Highest applied migration version, or `0` if none have run.
pub(crate) fn current_version(conn: &Connection) -> Result<i64, StoreError> {
    let version: Option<i64> =
        conn.query_row("SELECT MAX(version) FROM schema_migrations", [], |row| {
            row.get(0)
        })?;
    Ok(version.unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table_names(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap();
        let rows = stmt.query_map([], |row| row.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    #[test]
    fn a_v1_database_with_alice_upgrades_to_the_latest_schema_and_keeps_alice() {
        // A database last opened by a v1 gale: only the trait graph schema,
        // with Alice and her years of experience in it.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gale.db");
        let mut conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_migrations (
                 version    INTEGER PRIMARY KEY,
                 name       TEXT    NOT NULL,
                 applied_at TEXT    NOT NULL
             );",
        )
        .unwrap();
        apply(&mut conn, &MIGRATIONS[0]).unwrap();
        conn.execute_batch(
            "INSERT INTO revisions (created_at, source, summary)
                 VALUES ('2026-04-01T09:00:00.000000000Z', 'seed', 'roster');
             INSERT INTO nodes (kind, external_id, label, created_at, created_revision)
                 VALUES ('applicant', 'alice', 'Alice Rivera', '2026-04-01T09:00:00.000000000Z', 1);
             INSERT INTO attrs (node_id, key, value, source, valid_from, created_revision)
                 VALUES (1, 'years_experience', '4', 'doe-hr', '2026-04-01T09:00:00.000000000Z', 1);",
        )
        .unwrap();
        assert_eq!(current_version(&conn).unwrap(), 1);
        assert!(!table_names(&conn).contains(&"sim_run".to_string()));

        // A newer gale opens it and runs its migrations.
        run(&mut conn).unwrap();

        // The sim tables now exist, and the schema is at the latest version.
        assert_eq!(current_version(&conn).unwrap(), 3);
        let tables = table_names(&conn);
        for table in ["sim_policy", "sim_run", "sim_result", "sim_draw"] {
            assert!(tables.contains(&table.to_string()), "missing {table}");
        }

        // Alice and her attribute are untouched.
        let (label, years): (String, String) = conn
            .query_row(
                "SELECT n.label, a.value FROM nodes n JOIN attrs a ON a.node_id = n.id
                 WHERE n.external_id = 'alice'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(label, "Alice Rivera");
        assert_eq!(years, "4");

        // Running the migrations again changes nothing.
        run(&mut conn).unwrap();
        assert_eq!(current_version(&conn).unwrap(), 3);
    }

    #[test]
    fn a_v2_database_with_a_stored_policy_upgrades_to_v3_and_gains_hist_event() {
        // A database last opened by a v2 gale: the trait graph and sim
        // tables, with Alice, P.S. 11 and the HTS bonus policy in it.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gale.db");
        let mut conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE schema_migrations (
                 version    INTEGER PRIMARY KEY,
                 name       TEXT    NOT NULL,
                 applied_at TEXT    NOT NULL
             );",
        )
        .unwrap();
        apply(&mut conn, &MIGRATIONS[0]).unwrap();
        apply(&mut conn, &MIGRATIONS[1]).unwrap();
        conn.execute_batch(
            "INSERT INTO revisions (created_at, source, summary)
                 VALUES ('2026-04-01T09:00:00.000000000Z', 'seed', 'roster');
             INSERT INTO nodes (kind, external_id, label, created_at, created_revision)
                 VALUES ('applicant', 'alice', 'Alice Rivera', '2026-04-01T09:00:00.000000000Z', 1),
                        ('employer', 'ps-11', 'P.S. 11', '2026-04-01T09:00:00.000000000Z', 1);
             INSERT INTO sim_policy (name, toml, sha256, created_revision)
                 VALUES ('hts-bonus', 'hts_bonus = 1.5', 'c0ffee', 1);",
        )
        .unwrap();
        assert_eq!(current_version(&conn).unwrap(), 2);
        assert!(!table_names(&conn).contains(&"hist_event".to_string()));

        // A newer gale opens it and runs its migrations.
        run(&mut conn).unwrap();
        assert_eq!(current_version(&conn).unwrap(), 3);
        assert!(table_names(&conn).contains(&"hist_event".to_string()));

        // The policy and nodes are untouched.
        let policy: String = conn
            .query_row(
                "SELECT name FROM sim_policy WHERE sha256 = 'c0ffee'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(policy, "hts-bonus");

        // Alice's hire at P.S. 11 can be recorded against the existing nodes.
        conn.execute(
            "INSERT INTO hist_event (external_id, kind, occurred_at, teacher_id, school_id,
                                     source, created_revision)
             VALUES ('ev-1', 'hire', '2024-04-05T00:00:00.000000000Z', 1, 2, 'doe:hires.jsonl', 1)",
            [],
        )
        .unwrap();

        // The kind CHECK rejects a kind outside the vocabulary.
        let err = conn
            .execute(
                "INSERT INTO hist_event (external_id, kind, occurred_at, source, created_revision)
                 VALUES ('ev-2', 'promotion', '2024-04-05T00:00:00.000000000Z', 'doe:x', 1)",
                [],
            )
            .unwrap_err();
        assert!(err.to_string().contains("CHECK constraint failed"));

        // Running the migrations again changes nothing.
        run(&mut conn).unwrap();
        assert_eq!(current_version(&conn).unwrap(), 3);
    }
}

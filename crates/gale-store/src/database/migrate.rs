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

const MIGRATIONS: &[Migration] = &[Migration {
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
}];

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

//! Append-only schema migrations for the semantic embedding tables in the shared
//! SQLite database, plus dynamic `vec0` virtual table management per dimension.

use chrono::Utc;
use gale_store::format_timestamp;
use rusqlite::{params, Connection, OptionalExtension};

use crate::error::SemanticError;

struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "0001_semantic_embeddings",
    sql: r#"
CREATE TABLE IF NOT EXISTS embeddings (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    node_id     INTEGER NOT NULL REFERENCES nodes(id),
    trait_key   TEXT    NOT NULL,
    revision    INTEGER NOT NULL REFERENCES revisions(revision),
    attr_id     INTEGER NOT NULL REFERENCES attrs(id),
    model       TEXT    NOT NULL,
    dims        INTEGER NOT NULL,
    created_at  TEXT    NOT NULL,
    UNIQUE(attr_id, model)
);

CREATE INDEX IF NOT EXISTS idx_embeddings_node_trait_rev
    ON embeddings(node_id, trait_key, revision, model);
CREATE INDEX IF NOT EXISTS idx_embeddings_node_model
    ON embeddings(node_id, model);
CREATE INDEX IF NOT EXISTS idx_embeddings_revision
    ON embeddings(revision);
"#,
}];

/// Apply any unapplied semantic schema migrations in ascending version order.
pub(crate) fn run(conn: &mut Connection) -> Result<(), SemanticError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS semantic_schema_migrations (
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
        let tx = conn.transaction()?;
        tx.execute_batch(migration.sql)?;
        tx.execute(
            "INSERT INTO semantic_schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
            params![
                migration.version,
                migration.name,
                format_timestamp(Utc::now()),
            ],
        )?;
        tx.commit()?;
    }

    Ok(())
}

/// Highest applied semantic migration version, or `0` if none have run.
pub(crate) fn current_version(conn: &Connection) -> Result<i64, SemanticError> {
    let version: Option<i64> = conn.query_row(
        "SELECT MAX(version) FROM semantic_schema_migrations",
        [],
        |row| row.get(0),
    )?;
    Ok(version.unwrap_or(0))
}

/// Safe SQLite identifier for the `vec0` virtual table storing `dims`-dim vectors.
pub(crate) fn vec_table_name(dims: usize) -> Result<String, SemanticError> {
    if dims == 0 {
        return Err(SemanticError::InvalidDimensions(0));
    }
    Ok(format!("vec_embeddings_{dims}"))
}

/// Ensure the `vec0` virtual table for `dims`-dimensional cosine vectors exists.
pub(crate) fn ensure_vec_table(conn: &Connection, dims: usize) -> Result<String, SemanticError> {
    let table = vec_table_name(dims)?;
    let ddl = format!(
        "CREATE VIRTUAL TABLE IF NOT EXISTS {table} USING vec0(
             embedding float[{dims}] distance_metric=cosine
         );"
    );
    conn.execute_batch(&ddl)?;
    Ok(table)
}

/// Whether the `vec0` virtual table for `dims` already exists in `sqlite_master`.
pub(crate) fn vec_table_exists(conn: &Connection, dims: usize) -> Result<bool, SemanticError> {
    let table = vec_table_name(dims)?;
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
            params![table],
            |row| row.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

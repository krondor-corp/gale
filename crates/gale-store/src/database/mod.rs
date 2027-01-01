//! SQLite database handle: opening, pragmas (WAL, foreign keys), and migrations.

use std::path::Path;

use rusqlite::Connection;

use crate::error::StoreError;

mod migrate;

/// Handle to a migrated SQLite trait graph database.
#[derive(Debug)]
pub struct Database {
    conn: Connection,
}

impl Database {
    /// Open (or create) the SQLite database at `path`, enable WAL mode and
    /// foreign keys, and apply any pending migrations.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let mut conn = Connection::open(path)?;
        configure_and_migrate(&mut conn, true)?;
        Ok(Self { conn })
    }

    /// Open an existing SQLite database at `path`. Fails with
    /// [`StoreError::DatabaseNotFound`] if the file does not exist yet.
    pub fn open_existing(path: &Path) -> Result<Self, StoreError> {
        if !path.exists() {
            return Err(StoreError::DatabaseNotFound(path.to_path_buf()));
        }
        let mut conn = Connection::open(path)?;
        configure_and_migrate(&mut conn, true)?;
        Ok(Self { conn })
    }

    /// Open an in-memory SQLite database with the full schema applied.
    pub fn open_in_memory() -> Result<Self, StoreError> {
        let mut conn = Connection::open_in_memory()?;
        configure_and_migrate(&mut conn, false)?;
        Ok(Self { conn })
    }

    /* Getters */

    /// Highest applied schema migration version.
    pub fn schema_version(&self) -> Result<i64, StoreError> {
        migrate::current_version(&self.conn)
    }

    /// Active SQLite journal mode (e.g. `"wal"` for file-backed databases).
    pub fn journal_mode(&self) -> Result<String, StoreError> {
        let mode: String = self
            .conn
            .query_row("PRAGMA journal_mode;", [], |row| row.get(0))?;
        Ok(mode)
    }

    /// Borrow the underlying SQLite connection (used by extension crates such
    /// as `gale-semantic` that share the same SQLite database file).
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    /// Mutably borrow the underlying SQLite connection.
    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}

fn configure_and_migrate(conn: &mut Connection, enable_wal: bool) -> Result<(), StoreError> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "busy_timeout", 5000i64)?;
    if enable_wal {
        let _: String = conn.query_row("PRAGMA journal_mode = WAL;", [], |row| row.get(0))?;
    }
    migrate::run(conn)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_a_file_database_enables_wal_and_runs_migrations_idempotently() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gale.db");

        // Opening creates the file, enables WAL mode, and applies every migration (schema v3).
        let db = Database::open(&path).unwrap();
        assert_eq!(db.journal_mode().unwrap().to_lowercase(), "wal");
        assert_eq!(db.schema_version().unwrap(), 3);
        drop(db);

        // Re-opening is idempotent and leaves schema version intact.
        let db = Database::open_existing(&path).unwrap();
        assert_eq!(db.journal_mode().unwrap().to_lowercase(), "wal");
        assert_eq!(db.schema_version().unwrap(), 3);
    }

    #[test]
    fn open_existing_fails_when_database_file_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.db");
        assert!(matches!(
            Database::open_existing(&missing),
            Err(StoreError::DatabaseNotFound(_))
        ));
    }
}

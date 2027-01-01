//! Process-wide registration of the `sqlite-vec` SQLite extension.
//!
//! This module isolates the single FFI `unsafe` block required to pass
//! `sqlite_vec::sqlite3_vec_init` to `sqlite3_auto_extension`. Every other
//! module in `gale-semantic` and every other crate in the workspace stays
//! strictly safe Rust.

use std::ffi::{c_char, c_int};
use std::sync::OnceLock;

use rusqlite::ffi::{sqlite3, sqlite3_api_routines, sqlite3_auto_extension, SQLITE_OK};

use crate::error::SemanticError;

type SqliteAutoExtensionFn =
    unsafe extern "C" fn(*mut sqlite3, *mut *mut c_char, *const sqlite3_api_routines) -> c_int;

static REGISTERED: OnceLock<Result<(), i32>> = OnceLock::new();

/// Register `sqlite-vec` as a SQLite auto-extension for all connections opened
/// subsequently in this process. Safe to call repeatedly across threads.
pub fn register_sqlite_vec() -> Result<(), SemanticError> {
    let res = *REGISTERED.get_or_init(|| {
        // SAFETY: `sqlite_vec::sqlite3_vec_init` is the C entry point exported
        // by the statically linked `sqlite_vec0` library with the standard
        // SQLite extension initializer signature
        // `int (*)(sqlite3*, char**, const sqlite3_api_routines*)`.
        #[allow(unsafe_code)]
        let rc = unsafe {
            let init_fn: SqliteAutoExtensionFn =
                std::mem::transmute::<*const (), SqliteAutoExtensionFn>(
                    sqlite_vec::sqlite3_vec_init as *const (),
                );
            sqlite3_auto_extension(Some(init_fn))
        };
        if rc == SQLITE_OK {
            Ok(())
        } else {
            Err(rc)
        }
    });

    res.map_err(|code| SemanticError::SqliteVecInit { code })
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    #[test]
    fn sqlite_vec_registers_idempotently_and_exposes_vec_version() {
        register_sqlite_vec().unwrap();
        register_sqlite_vec().unwrap();

        let conn = Connection::open_in_memory().unwrap();
        let version: String = conn
            .query_row("SELECT vec_version()", [], |row| row.get(0))
            .unwrap();
        assert!(
            version.starts_with('v'),
            "unexpected vec_version: {version}"
        );
    }
}

//! Stored simulation policies, de-duplicated by the SHA-256 of their TOML.

use rusqlite::{params, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::database::Database;
use crate::error::StoreError;
use crate::ids::{Revision, SimPolicyId};
use crate::models::revision::latest_in_conn;

/// A policy file as it was when a simulation used it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimPolicy {
    pub id: SimPolicyId,
    pub name: String,
    /// The policy's TOML text, verbatim.
    pub toml: String,
    /// Lowercase hex SHA-256 of `toml`.
    pub sha256: String,
    /// Latest store revision when the policy was first stored.
    pub created_revision: Revision,
}

impl SimPolicy {
    /// Store a policy, or return the stored one if a policy with the same
    /// TOML (by SHA-256) already exists. The first name stored is kept.
    pub fn insert(name: &str, toml: &str, db: &Database) -> Result<Self, StoreError> {
        let sha256 = sha256_hex(toml);
        let revision = latest_in_conn(db.conn())?;
        db.conn().execute(
            "INSERT OR IGNORE INTO sim_policy (name, toml, sha256, created_revision)
             VALUES (?1, ?2, ?3, ?4)",
            params![name, toml, sha256, revision.as_i64()],
        )?;
        Ok(db.conn().query_row(
            "SELECT id, name, toml, sha256, created_revision
             FROM sim_policy
             WHERE sha256 = ?1",
            params![sha256],
            row_to_policy,
        )?)
    }

    /// Fetch a policy by id.
    pub fn get(id: SimPolicyId, db: &Database) -> Result<Option<Self>, StoreError> {
        Ok(db
            .conn()
            .query_row(
                "SELECT id, name, toml, sha256, created_revision
                 FROM sim_policy
                 WHERE id = ?1",
                params![id.as_i64()],
                row_to_policy,
            )
            .optional()?)
    }

    /// All stored policies, ordered by id.
    pub fn list(db: &Database) -> Result<Vec<Self>, StoreError> {
        let mut stmt = db.conn().prepare(
            "SELECT id, name, toml, sha256, created_revision
             FROM sim_policy
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], row_to_policy)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }
}

fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn row_to_policy(row: &Row<'_>) -> rusqlite::Result<SimPolicy> {
    Ok(SimPolicy {
        id: SimPolicyId::new(row.get(0)?),
        name: row.get(1)?,
        toml: row.get(2)?,
        sha256: row.get(3)?,
        created_revision: Revision::new(row.get(4)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_policy_hash_is_the_sha256_of_its_toml() {
        // The well-known SHA-256 of "abc".
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}

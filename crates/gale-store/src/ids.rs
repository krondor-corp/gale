//! Strongly typed identifier and key newtypes for the trait graph.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::StoreError;

/// Internal integer primary key for a graph node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(i64);

impl NodeId {
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /* Getters */

    pub const fn as_i64(self) -> i64 {
        self.0
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Internal integer primary key for a trait edge row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EdgeId(i64);

impl EdgeId {
    pub(crate) const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /* Getters */

    pub const fn as_i64(self) -> i64 {
        self.0
    }
}

impl fmt::Display for EdgeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Internal integer primary key for a node attribute row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AttrId(i64);

impl AttrId {
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /* Getters */

    pub const fn as_i64(self) -> i64 {
        self.0
    }
}

impl fmt::Display for AttrId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Internal integer primary key for a stored simulation policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SimPolicyId(i64);

impl SimPolicyId {
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /* Getters */

    pub const fn as_i64(self) -> i64 {
        self.0
    }
}

impl fmt::Display for SimPolicyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Internal integer primary key for a simulation run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SimRunId(i64);

impl SimRunId {
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /* Getters */

    pub const fn as_i64(self) -> i64 {
        self.0
    }
}

impl fmt::Display for SimRunId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Internal integer primary key for a simulation result row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SimResultId(i64);

impl SimResultId {
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /* Getters */

    pub const fn as_i64(self) -> i64 {
        self.0
    }
}

impl fmt::Display for SimResultId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Internal integer primary key for a kept simulation draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SimDrawId(i64);

impl SimDrawId {
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /* Getters */

    pub const fn as_i64(self) -> i64 {
        self.0
    }
}

impl fmt::Display for SimDrawId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Internal integer primary key for a hiring-history event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HistEventId(i64);

impl HistEventId {
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /* Getters */

    pub const fn as_i64(self) -> i64 {
        self.0
    }
}

impl fmt::Display for HistEventId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Monotonically increasing write-batch revision number.
///
/// `Revision::ZERO` represents an empty store before any write batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Revision(i64);

impl Revision {
    pub const ZERO: Self = Self(0);

    /// Construct a revision number from a raw integer.
    pub const fn new(raw: i64) -> Self {
        Self(raw)
    }

    /* Getters */

    pub const fn as_i64(self) -> i64 {
        self.0
    }
}

impl fmt::Display for Revision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

fn validate_non_empty(value: impl Into<String>, field: &'static str) -> Result<String, StoreError> {
    let s = value.into();
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err(StoreError::EmptyIdentifier { field });
    }
    Ok(trimmed.to_string())
}

/// Free-text node kind (`applicant`, `employer`, `vacancy`, `credential`, …).
///
/// Domain-level validation happens later in `gale-doe`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeKind(String);

impl NodeKind {
    pub fn new(raw: impl Into<String>) -> Result<Self, StoreError> {
        Ok(Self(validate_non_empty(raw, "kind")?))
    }

    pub(crate) fn from_db(raw: String) -> Self {
        Self(raw)
    }

    /* Getters */

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NodeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Stable external identifier for a node (unique across the graph).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ExternalId(String);

impl ExternalId {
    pub fn new(raw: impl Into<String>) -> Result<Self, StoreError> {
        Ok(Self(validate_non_empty(raw, "external_id")?))
    }

    pub(crate) fn from_db(raw: String) -> Self {
        Self(raw)
    }

    /* Getters */

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ExternalId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Directed edge relation name (`holds`, `requires`, `prefers`, `located_in`, `has_vacancy`, …).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Relation(String);

impl Relation {
    pub fn new(raw: impl Into<String>) -> Result<Self, StoreError> {
        Ok(Self(validate_non_empty(raw, "rel")?))
    }

    pub(crate) fn from_db(raw: String) -> Self {
        Self(raw)
    }

    /* Getters */

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Relation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Scalar attribute key on a node.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AttrKey(String);

impl AttrKey {
    pub fn new(raw: impl Into<String>) -> Result<Self, StoreError> {
        Ok(Self(validate_non_empty(raw, "key")?))
    }

    pub(crate) fn from_db(raw: String) -> Self {
        Self(raw)
    }

    /* Getters */

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AttrKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_or_whitespace_identifiers_are_rejected() {
        assert!(matches!(
            NodeKind::new(""),
            Err(StoreError::EmptyIdentifier { field: "kind" })
        ));
        assert!(matches!(
            ExternalId::new("   "),
            Err(StoreError::EmptyIdentifier {
                field: "external_id"
            })
        ));
        assert!(matches!(
            Relation::new("\t"),
            Err(StoreError::EmptyIdentifier { field: "rel" })
        ));
        assert!(matches!(
            AttrKey::new(""),
            Err(StoreError::EmptyIdentifier { field: "key" })
        ));
    }

    #[test]
    fn identifiers_trim_surrounding_whitespace() {
        assert_eq!(ExternalId::new("  alice  ").unwrap().as_str(), "alice");
        assert_eq!(Relation::new(" prefers ").unwrap().as_str(), "prefers");
    }
}

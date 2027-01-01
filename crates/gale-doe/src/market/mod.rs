//! The typed NYC DOE hiring market read out of a trait-graph snapshot.
//!
//! [`Market::from_snapshot`] turns the generic nodes, edges and attributes of
//! a [`GraphSnapshot`] written in the `--schema doe` vocabulary into typed
//! [`Applicant`]s, [`SchoolProfile`]s and [`Vacancy`]s, the inputs of
//! [`crate::eligible`] and of the typed preferences.
//!
//! Hydration is lenient, because a graph need not have been validated:
//!
//! - A trait the hard rules need but the graph lacks takes its conservative
//!   value, so the rules reject rather than admit: no `clearance` is
//!   `not_started`, and a certificate without `issued_on` is never valid.
//! - A node that cannot be read at all (a vacancy with no grade span or
//!   posting window, a school with no grade band) is left out of the market
//!   and reported as a [`MarketIssue`].
//! - Values that do not parse are reported as issues and ignored.
//!
//! Everything is ordered by external id, so the same snapshot always gives
//! the same market.

mod applicant;
mod school;

use std::collections::HashMap;
use std::str::FromStr;

use gale_store::{ExternalId, GraphSnapshot, Node, NodeId, SnapshotIndex};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::applicant::Applicant;
use crate::data::Borough;
use crate::employer::{SchoolProfile, Vacancy};
use crate::ids::{DistrictNumber, SchoolDbn};

const EARTH_RADIUS_KM: f64 = 6371.0;

/// A point on the map, in degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GeoPoint {
    pub lat: f64,
    pub lon: f64,
}

impl GeoPoint {
    /* Getters */

    /// Great-circle (haversine) distance to `other`, in kilometres.
    pub fn distance_km(self, other: GeoPoint) -> f64 {
        let (p1, p2) = (self.lat.to_radians(), other.lat.to_radians());
        let dp = p2 - p1;
        let dl = (other.lon - self.lon).to_radians();
        let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
        2.0 * EARTH_RADIUS_KM * h.sqrt().asin()
    }
}

/// Where a graph node sits in the store, for callers that go back to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeRef {
    pub id: NodeId,
    pub external_id: ExternalId,
    pub label: String,
}

impl NodeRef {
    fn of(node: &Node) -> Self {
        Self {
            id: node.id,
            external_id: node.external_id.clone(),
            label: node.label.clone(),
        }
    }
}

/// An applicant node and its typed traits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarketApplicant {
    pub node: NodeRef,
    pub applicant: Applicant,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<GeoPoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_borough: Option<Borough>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_district: Option<DistrictNumber>,
    /// The school the applicant is `employed_at`, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub employed_at: Option<ExternalId>,
}

impl MarketApplicant {
    /* Getters */

    /// True if the applicant is an excessed teacher (Absent Teacher Reserve).
    pub fn is_excessed(&self) -> bool {
        matches!(
            self.applicant.status,
            crate::applicant::ApplicantStatus::ExcessedAtr { .. }
        )
    }
}

/// A school node and its typed profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarketSchool {
    pub node: NodeRef,
    pub profile: SchoolProfile,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<GeoPoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enrolment: Option<u32>,
    /// Economic Need Index, `0..=1`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub need_index: Option<f64>,
}

/// A vacancy node, its typed posting, and the school that posted it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarketVacancy {
    pub node: NodeRef,
    pub vacancy: Vacancy,
    /// Index of the posting school in [`Market::schools`].
    pub school: usize,
}

/// A node left out of the market, or a value ignored, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketIssue {
    pub node: ExternalId,
    pub problem: String,
}

/// Every applicant, school and vacancy in a snapshot, typed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Market {
    pub applicants: Vec<MarketApplicant>,
    pub schools: Vec<MarketSchool>,
    pub vacancies: Vec<MarketVacancy>,
    pub issues: Vec<MarketIssue>,
}

impl Market {
    /// Read the typed market out of `snapshot`.
    pub fn from_snapshot(snapshot: &GraphSnapshot) -> Self {
        let index = snapshot.index();
        let mut issues = Issues::default();

        let schools: Vec<MarketSchool> = index
            .nodes_of_kind("school")
            .into_iter()
            .filter_map(|n| school::school(&index, n, &mut issues))
            .collect();
        let school_at: HashMap<NodeId, usize> = schools
            .iter()
            .enumerate()
            .map(|(i, s)| (s.node.id, i))
            .collect();

        let vacancies = index
            .nodes_of_kind("vacancy")
            .into_iter()
            .filter_map(|n| school::vacancy(&index, n, &schools, &school_at, &mut issues))
            .collect();

        let applicants = index
            .nodes_of_kind("applicant")
            .into_iter()
            .filter_map(|n| applicant::applicant(&index, n, &mut issues))
            .collect();

        Self {
            applicants,
            schools,
            vacancies,
            issues: issues.0,
        }
    }

    /* Getters */

    /// The school that posted `vacancy`.
    pub fn school_of(&self, vacancy: &MarketVacancy) -> &MarketSchool {
        &self.schools[vacancy.school]
    }
}

/// Issues collected while reading one snapshot.
#[derive(Debug, Default)]
struct Issues(Vec<MarketIssue>);

impl Issues {
    fn push(&mut self, node: &Node, problem: impl Into<String>) {
        self.0.push(MarketIssue {
            node: node.external_id.clone(),
            problem: problem.into(),
        });
    }
}

/// Typed reads of one node's attributes, reporting values that do not parse.
struct Reader<'i, 'a> {
    index: &'i SnapshotIndex<'a>,
    node: &'a Node,
}

impl<'i, 'a> Reader<'i, 'a> {
    fn new(index: &'i SnapshotIndex<'a>, node: &'a Node) -> Self {
        Self { index, node }
    }

    fn raw(&self, key: &str) -> Option<&'a Value> {
        self.index.attr(self.node.id, key)
    }

    /// Attribute `key` deserialized as `T`, or `None` (with an issue if it
    /// was there but did not parse).
    fn get<T: serde::de::DeserializeOwned>(&self, key: &str, issues: &mut Issues) -> Option<T> {
        let value = self.raw(key)?;
        match serde_json::from_value(value.clone()) {
            Ok(v) => Some(v),
            Err(e) => {
                issues.push(self.node, format!("ignored `{key}` = {value}: {e}"));
                None
            }
        }
    }

    /// Attribute `key`, a string parsed with `FromStr`.
    fn parse<T: FromStr>(&self, key: &str, issues: &mut Issues) -> Option<T>
    where
        T::Err: std::fmt::Display,
    {
        let raw: String = self.get(key, issues)?;
        match raw.parse() {
            Ok(v) => Some(v),
            Err(e) => {
                issues.push(self.node, format!("ignored `{key}` = {raw:?}: {e}"));
                None
            }
        }
    }

    fn location(&self, issues: &mut Issues) -> Option<GeoPoint> {
        Some(GeoPoint {
            lat: self.get("lat", issues)?,
            lon: self.get("lon", issues)?,
        })
    }

    fn district(&self, key: &str, issues: &mut Issues) -> Option<DistrictNumber> {
        let raw: u8 = self.get(key, issues)?;
        match DistrictNumber::new(raw) {
            Ok(d) => Some(d),
            Err(e) => {
                issues.push(self.node, format!("ignored `{key}` = {raw}: {e}"));
                None
            }
        }
    }
}

/// The typed value a vocabulary node stands for: its `attr` if present,
/// else its external id after the `prefix:`, else its label.
fn vocab<T: FromStr>(index: &SnapshotIndex<'_>, node: &Node, attr: &str) -> Option<T> {
    let from_attr = index
        .attr(node.id, attr)
        .and_then(|v| match v {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .and_then(|s| s.parse().ok());
    from_attr
        .or_else(|| {
            node.external_id
                .as_str()
                .split_once(':')
                .and_then(|(_, rest)| rest.parse().ok())
        })
        .or_else(|| node.label.parse().ok())
        .or_else(|| node.label.to_ascii_lowercase().parse().ok())
}

/// A school's DBN: its `dbn` attribute, or its external id after `sch:`.
fn dbn_of(index: &SnapshotIndex<'_>, node: &Node) -> Option<SchoolDbn> {
    vocab(index, node, "dbn")
}

#[cfg(test)]
mod tests;

//! `expect.json` and a scenario's `truth.json`, and the checks that they fit
//! the rows they describe.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::Declared;

/// What `gale match` must produce on a scenario (`expect.json`), under the
/// DOE default policy, whichever side proposes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    pub version: u32,
    pub scenario: String,
    /// When the rows are ingested (`gale ingest --at`) and what the match
    /// reads at (`gale match --as-of`): its date is the hiring date the
    /// eligibility rules are checked on.
    pub as_of: DateTime<Utc>,
    /// Matched applicants and their vacancies.
    pub matched: BTreeMap<String, String>,
    /// Every other applicant.
    pub unmatched: Vec<String>,
    /// Pairs that fail the hard rules, with one reason each must include
    /// (a `gale_doe::Reason` kind, such as `certificate_expired`).
    #[serde(default)]
    pub ineligible: Vec<ExpectIneligible>,
    /// Vacancies left with open seats, and why (`no_eligible`, `unclaimed`).
    #[serde(default)]
    pub open: Vec<ExpectOpen>,
    /// Whether the engine's stability check must pass.
    pub stable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectIneligible {
    pub applicant: String,
    pub vacancy: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExpectOpen {
    pub vacancy: String,
    pub open_seats: u32,
    pub reason: String,
}

/// The preferences a scenario was planted with (its `truth.json`).
///
/// The scenarios fix preferences as ranked lists, not as utility
/// coefficients: each applicant's vacancies and each vacancy's applicants,
/// best first, over the pairs that pass the hard eligibility rules. These
/// are the engine's input, so the matching can be recomputed from them
/// alone; `outside_option` says every listed counterpart beats staying
/// unmatched.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenarioTruth {
    pub version: u32,
    pub scenario: String,
    /// Applicant id → its vacancies, best first.
    pub teacher_prefs: BTreeMap<String, Vec<String>>,
    /// Vacancy id → the applicants its school ranks for it, best first.
    pub school_prefs: BTreeMap<String, Vec<String>>,
    pub outside_option: f64,
}

const VERSION: u32 = 1;

impl Expect {
    pub(super) fn check(&self, name: &str, nodes: &Declared) -> Result<(), String> {
        header(self.version, &self.scenario, name)?;
        let applicants = ids(nodes, "applicant");
        let vacancies = ids(nodes, "vacancy");
        let mut seen = BTreeSet::new();
        for a in self.matched.keys().chain(&self.unmatched) {
            known(&applicants, "applicant", a)?;
            if !seen.insert(a) {
                return Err(format!("applicant `{a}` is listed twice"));
            }
        }
        if seen.len() != applicants.len() {
            return Err("every applicant must be matched or unmatched".to_string());
        }
        for v in self.matched.values() {
            known(&vacancies, "vacancy", v)?;
        }
        for i in &self.ineligible {
            known(&applicants, "applicant", &i.applicant)?;
            known(&vacancies, "vacancy", &i.vacancy)?;
        }
        for o in &self.open {
            known(&vacancies, "vacancy", &o.vacancy)?;
        }
        Ok(())
    }
}

impl ScenarioTruth {
    pub(super) fn check(&self, name: &str, nodes: &Declared) -> Result<(), String> {
        header(self.version, &self.scenario, name)?;
        let applicants = ids(nodes, "applicant");
        let vacancies = ids(nodes, "vacancy");
        lists(&self.teacher_prefs, (&applicants, "applicant"), &vacancies)?;
        lists(&self.school_prefs, (&vacancies, "vacancy"), &applicants)
    }
}

fn header(version: u32, scenario: &str, name: &str) -> Result<(), String> {
    if version != VERSION {
        return Err(format!("version {version}, expected {VERSION}"));
    }
    if scenario != name {
        return Err(format!("names scenario `{scenario}`"));
    }
    Ok(())
}

fn ids<'n>(nodes: &'n Declared, kind: &str) -> BTreeSet<&'n str> {
    nodes
        .get(kind)
        .map(|s| s.iter().map(String::as_str).collect())
        .unwrap_or_default()
}

fn known(ids: &BTreeSet<&str>, kind: &str, id: &str) -> Result<(), String> {
    if ids.contains(id) {
        Ok(())
    } else {
        Err(format!("`{id}` is not a declared {kind}"))
    }
}

/// One list per owner, each a strict order over declared counterparts.
fn lists(
    prefs: &BTreeMap<String, Vec<String>>,
    (owners, kind): (&BTreeSet<&str>, &str),
    counterparts: &BTreeSet<&str>,
) -> Result<(), String> {
    let keys: BTreeSet<&str> = prefs.keys().map(String::as_str).collect();
    if &keys != owners {
        return Err(format!("every {kind}, and only those, needs a list"));
    }
    for (owner, list) in prefs {
        let distinct: BTreeSet<&str> = list.iter().map(String::as_str).collect();
        if distinct.len() != list.len() {
            return Err(format!("`{owner}` lists a counterpart twice"));
        }
        if let Some(stray) = distinct.difference(counterparts).next() {
            return Err(format!("`{owner}` lists `{stray}`, which is not declared"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Alice and Bob applying to one math vacancy.
    fn alice_bob_and_one_vacancy() -> Declared {
        Declared::from([
            (
                "applicant".to_string(),
                BTreeSet::from(["app:alice".to_string(), "app:bob".to_string()]),
            ),
            (
                "vacancy".to_string(),
                BTreeSet::from(["vac:15K011:001".to_string()]),
            ),
        ])
    }

    fn expect(matched: &[(&str, &str)], unmatched: &[&str]) -> Expect {
        Expect {
            version: 1,
            scenario: "story".to_string(),
            as_of: "2026-06-15T09:00:00Z".parse().unwrap(),
            matched: matched
                .iter()
                .map(|(a, v)| (a.to_string(), v.to_string()))
                .collect(),
            unmatched: unmatched.iter().map(|a| a.to_string()).collect(),
            ineligible: Vec::new(),
            open: Vec::new(),
            stable: true,
        }
    }

    #[test]
    fn an_expect_json_must_place_every_applicant_exactly_once() {
        let nodes = alice_bob_and_one_vacancy();
        let both = expect(&[("app:alice", "vac:15K011:001")], &["app:bob"]);
        assert_eq!(both.check("story", &nodes), Ok(()));

        // Bob is forgotten, then listed twice, then Carol is made up.
        let forgot_bob = expect(&[("app:alice", "vac:15K011:001")], &[]);
        assert!(forgot_bob.check("story", &nodes).is_err());
        let bob_twice = expect(&[("app:bob", "vac:15K011:001")], &["app:alice", "app:bob"]);
        assert!(bob_twice.check("story", &nodes).is_err());
        let carol = expect(
            &[("app:carol", "vac:15K011:001")],
            &["app:alice", "app:bob"],
        );
        assert!(carol.check("story", &nodes).is_err());

        // And it must name its own scenario.
        assert!(both.check("another", &nodes).is_err());
    }

    #[test]
    fn a_truth_json_needs_one_strict_list_per_participant() {
        let nodes = alice_bob_and_one_vacancy();
        let truth = |alice: &[&str], school: &[&str]| ScenarioTruth {
            version: 1,
            scenario: "story".to_string(),
            teacher_prefs: BTreeMap::from([
                (
                    "app:alice".to_string(),
                    alice.iter().map(|v| v.to_string()).collect(),
                ),
                ("app:bob".to_string(), Vec::new()),
            ]),
            school_prefs: BTreeMap::from([(
                "vac:15K011:001".to_string(),
                school.iter().map(|a| a.to_string()).collect(),
            )]),
            outside_option: 0.0,
        };
        let ok = truth(&["vac:15K011:001"], &["app:alice"]);
        assert_eq!(ok.check("story", &nodes), Ok(()));

        // P.S. 11 lists Alice twice; Alice lists a vacancy nobody posted.
        let twice = truth(&["vac:15K011:001"], &["app:alice", "app:alice"]);
        assert!(twice.check("story", &nodes).is_err());
        let stray = truth(&["vac:24Q042:001"], &["app:alice"]);
        assert!(stray.check("story", &nodes).is_err());

        // Bob has no list at all.
        let mut no_bob = ok.clone();
        no_bob.teacher_prefs.remove("app:bob");
        assert!(no_bob.check("story", &nodes).is_err());
    }
}

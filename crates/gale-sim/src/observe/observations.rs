//! [`Observations`]: the rows a fit at `(t, R_t)` may see, with corrections
//! applied, and the lookups the evidence builders share.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::rows::{Employment, Event, EventKind, FeatureRow};
use super::{application, school, teacher};
use super::{Built, Choices, Evidence, ObserveError};
use crate::noise::Side;

/// Everything known at the fit time `(t, R_t)`: events (corrections
/// applied), employment going into each season, and option features.
#[derive(Debug, Clone, PartialEq)]
pub struct Observations {
    /// Events in `(occurred_at, id)` order, superseded ones dropped.
    events: Vec<Event>,
    /// Where each teacher worked going into each season.
    employment: BTreeMap<(u32, i32), Employment>,
    /// The latest feature row of each option.
    features: BTreeMap<(Side, u32, u32, i32), FeatureRow>,
}

impl Observations {
    /// The observations of a fit at time `fit_at` (Unix seconds) as of store
    /// revision `fit_revision`.
    ///
    /// The leakage guard: any event that happened after `fit_at` or was
    /// learned after `fit_revision`, and any employment or feature row
    /// observed or learned after them, is an error, not silently dropped,
    /// since reading it at all means the caller's read leaks the future.
    /// An event named by another's `supersedes` is dropped: the correction
    /// replaces it (a chain of corrections leaves only the last).
    pub fn new(
        fit_at: i64,
        fit_revision: u64,
        events: Vec<Event>,
        employment: Vec<Employment>,
        features: Vec<FeatureRow>,
    ) -> Result<Self, ObserveError> {
        if let Some(e) = events
            .iter()
            .find(|e| e.occurred_at > fit_at || e.created_revision > fit_revision)
        {
            return Err(ObserveError::FutureEvent {
                id: e.id.clone(),
                occurred_at: e.occurred_at,
                created_revision: e.created_revision,
                fit_at,
                fit_revision,
            });
        }
        let future = |what, teacher, school, observed_at, created_revision| {
            (observed_at > fit_at || created_revision > fit_revision).then_some(
                ObserveError::FutureRow {
                    what,
                    teacher,
                    school,
                    observed_at,
                    created_revision,
                    fit_at,
                    fit_revision,
                },
            )
        };
        if let Some(err) = employment.iter().find_map(|e| {
            future(
                "employment",
                e.teacher,
                e.school,
                e.observed_at,
                e.created_revision,
            )
        }) {
            return Err(err);
        }
        if let Some(err) = features.iter().find_map(|f| {
            future(
                "feature",
                f.teacher,
                f.school,
                f.observed_at,
                f.created_revision,
            )
        }) {
            return Err(err);
        }

        let superseded: HashSet<String> =
            events.iter().filter_map(|e| e.supersedes.clone()).collect();
        let mut events: Vec<Event> = events
            .into_iter()
            .filter(|e| !superseded.contains(&e.id))
            .collect();
        events.sort_by(|a, b| (a.occurred_at, &a.id).cmp(&(b.occurred_at, &b.id)));

        Ok(Self {
            events,
            employment: latest(employment, |e| {
                ((e.teacher, e.season), (e.observed_at, e.created_revision))
            }),
            features: latest(features, |f| {
                (
                    (f.side, f.teacher, f.school, f.season),
                    (f.observed_at, f.created_revision),
                )
            }),
        })
    }

    /* Getters */

    /// The events used, corrections applied, in `(occurred_at, id)` order.
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// The kinds `evidence` needs that no event has.
    pub fn missing(&self, evidence: Evidence) -> Vec<EventKind> {
        let present: BTreeSet<EventKind> = self.events.iter().map(|e| e.kind).collect();
        evidence
            .requires()
            .iter()
            .copied()
            .filter(|k| !present.contains(k))
            .collect()
    }

    /// The observed choices of `evidence`, or the kinds it is missing.
    pub fn build(&self, evidence: Evidence) -> Result<Built, ObserveError> {
        let kinds = self.missing(evidence);
        if !kinds.is_empty() {
            return Ok(Built::Missing { evidence, kinds });
        }
        let (observed, school_initiated) = match evidence {
            Evidence::OfferResponse => (teacher::offer_responses(self)?, 0),
            Evidence::Application => (application::applications(self)?, 0),
            Evidence::Hire => (school::hires(self)?, 0),
            Evidence::TransferExit => teacher::transfers_and_exits(self)?,
        };
        Ok(Built::Choices(Choices {
            evidence,
            observed,
            school_initiated,
        }))
    }

    /// Events of `kind`, in time order.
    pub(crate) fn of_kind(&self, kind: EventKind) -> impl Iterator<Item = &Event> {
        self.events.iter().filter(move |e| e.kind == kind)
    }

    /// Events of `kind` about `teacher` in `season`, in time order.
    pub(crate) fn teacher_events(
        &self,
        kind: EventKind,
        teacher: u32,
        season: i32,
    ) -> impl Iterator<Item = &Event> {
        self.of_kind(kind)
            .filter(move |e| e.teacher == Some(teacher) && e.season == season)
    }

    /// Employment rows, one per teacher and season.
    pub(crate) fn employment(&self) -> impl Iterator<Item = &Employment> {
        self.employment.values()
    }

    /// The school `teacher` worked at going into `season`.
    pub(crate) fn employer(&self, teacher: u32, season: i32) -> Option<u32> {
        self.employment.get(&(teacher, season)).map(|e| e.school)
    }

    /// Whether there is a feature row for this option.
    pub(crate) fn has_features(&self, side: Side, teacher: u32, school: u32, season: i32) -> bool {
        self.features.contains_key(&(side, teacher, school, season))
    }

    /// The feature row of this option.
    pub(crate) fn features(
        &self,
        side: Side,
        teacher: u32,
        school: u32,
        season: i32,
    ) -> Result<&[f64], ObserveError> {
        self.features
            .get(&(side, teacher, school, season))
            .map(|f| f.values.as_slice())
            .ok_or(ObserveError::MissingFeatures {
                side,
                teacher,
                school,
                season,
            })
    }

    /// The schools whose offers `teacher` held at `at` in `season`: offers
    /// received by then and not declined before then, in the order received.
    pub(crate) fn offers_held(&self, teacher: u32, season: i32, at: i64) -> Vec<u32> {
        let declined_before = |offer: &Event| {
            self.teacher_events(EventKind::OfferResponse, teacher, season)
                .any(|r| {
                    r.accepted == Some(false)
                        && r.occurred_at < at
                        && r.school == offer.school
                        && r.vacancy == offer.vacancy
                })
        };
        let mut schools = Vec::new();
        for offer in self.teacher_events(EventKind::Offer, teacher, season) {
            if offer.occurred_at <= at
                && !declined_before(offer)
                && !schools.contains(&offer.school)
            {
                schools.push(offer.school);
            }
        }
        schools
    }
}

/// Keeps, per key, the row with the greatest `(observed_at, revision)`.
fn latest<K: Ord, T>(rows: Vec<T>, key: impl Fn(&T) -> (K, (i64, u64))) -> BTreeMap<K, T> {
    let mut out: BTreeMap<K, (T, (i64, u64))> = BTreeMap::new();
    for row in rows {
        let (k, when) = key(&row);
        if out.get(&k).is_none_or(|(_, seen)| when >= *seen) {
            out.insert(k, (row, when));
        }
    }
    out.into_iter().map(|(k, (row, _))| (k, row)).collect()
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::*;
    use super::*;

    #[test]
    fn a_planted_future_event_is_rejected_whether_it_happened_or_was_learned_late() {
        // The fit is at 1 June 2025 as of revision 3.
        let on_time = offer("ev-1", APR_1, 2, ALICE, PS_11);

        // An offer dated after the fit time leaks the future.
        let late = offer("ev-9", JUL_1, 2, ALICE, PS_42);
        let err =
            Observations::new(JUN_1, 3, vec![on_time.clone(), late], vec![], vec![]).unwrap_err();
        assert!(matches!(err, ObserveError::FutureEvent { ref id, .. } if id == "ev-9"));

        // So does a back-dated offer learned in revision 4: it happened in
        // April, but a fit as of revision 3 could not have known it.
        let backdated = offer("ev-8", APR_1, 4, ALICE, PS_42);
        let err = Observations::new(JUN_1, 3, vec![on_time.clone(), backdated], vec![], vec![])
            .unwrap_err();
        assert!(matches!(err, ObserveError::FutureEvent { ref id, .. } if id == "ev-8"));

        // On its own, the April offer learned in revision 2 is fine.
        assert!(Observations::new(JUN_1, 3, vec![on_time], vec![], vec![]).is_ok());
    }

    #[test]
    fn a_feature_or_employment_row_newer_than_the_fit_is_rejected_too() {
        let future_features = FeatureRow {
            created_revision: 4,
            ..teacher_row(ALICE, PS_11, &[1.0])
        };
        let err = Observations::new(JUN_1, 3, vec![], vec![], vec![future_features]).unwrap_err();
        assert!(matches!(
            err,
            ObserveError::FutureRow {
                what: "feature",
                ..
            }
        ));

        let future_job = Employment {
            observed_at: JUL_1,
            ..employed(BOB, PS_42)
        };
        let err = Observations::new(JUN_1, 3, vec![], vec![future_job], vec![]).unwrap_err();
        assert!(matches!(
            err,
            ObserveError::FutureRow {
                what: "employment",
                ..
            }
        ));
    }

    #[test]
    fn alices_exit_is_corrected_to_an_excessing_and_only_the_correction_is_used() {
        // First recorded as Alice leaving P.S. 11 on her own, then corrected:
        // the school excessed her. The correction was corrected once more,
        // to fix the date.
        let left = exit("ev-5", MAY_1, ALICE, PS_11, false);
        let excessed = Event {
            supersedes: Some("ev-5".into()),
            ..exit("ev-5b", MAY_1, ALICE, PS_11, true)
        };
        let redated = Event {
            supersedes: Some("ev-5b".into()),
            ..exit("ev-5c", APR_1, ALICE, PS_11, true)
        };

        let obs =
            Observations::new(JUN_1, 3, vec![left, excessed, redated], vec![], vec![]).unwrap();

        let ids: Vec<&str> = obs.events().iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["ev-5c"]);
        assert!(obs.events()[0].by_school);
    }

    #[test]
    fn with_no_offer_events_there_is_no_offer_based_fit_and_the_result_says_so() {
        // Only Alice's response survives; the offer itself was never recorded.
        let obs = Observations::new(
            JUN_1,
            3,
            vec![response("ev-4", MAY_1, ALICE, PS_11, true)],
            vec![],
            vec![teacher_row(ALICE, PS_11, &[1.0])],
        )
        .unwrap();

        assert_eq!(
            obs.build(Evidence::OfferResponse).unwrap(),
            Built::Missing {
                evidence: Evidence::OfferResponse,
                kinds: vec![EventKind::Offer],
            }
        );
        // Every other evidence is missing something too; none is built from
        // what is left.
        for evidence in [
            Evidence::Application,
            Evidence::Hire,
            Evidence::TransferExit,
        ] {
            assert!(matches!(
                obs.build(evidence).unwrap(),
                Built::Missing { kinds, .. } if kinds == evidence.requires()
            ));
        }
    }

    #[test]
    fn the_latest_feature_row_of_an_option_wins() {
        let old = teacher_row(ALICE, PS_11, &[1.0]);
        let new = FeatureRow {
            observed_at: MAY_1,
            ..teacher_row(ALICE, PS_11, &[2.0])
        };

        let obs = Observations::new(JUN_1, 3, vec![], vec![], vec![new, old]).unwrap();

        assert_eq!(
            obs.features(Side::Teacher, ALICE, PS_11, SEASON).unwrap(),
            &[2.0]
        );
    }
}

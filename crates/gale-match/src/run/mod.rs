//! Running a match: pin a revision, build preferences, run deferred
//! acceptance, check stability, and store everything in SQLite.

mod event;
mod list;
mod migrate;
mod participant;
mod record;

use chrono::{DateTime, Utc};
use gale_doe::{Market, MarketIssue};
use gale_engine::{
    deferred_acceptance_with_trace, is_stable, ApplicantId, EmployerId, Instance, Matching,
    Proposer, TraceEvent,
};
use gale_semantic::{Embedder, SemanticStore};
use gale_store::ExternalId;
use rusqlite::TransactionBehavior;
use serde::Serialize;

use crate::build::{BuildOptions, Preferences};
use crate::error::MatchError;
use crate::pin::{AsOf, Pin};
use crate::policy::MatchPolicy;
use crate::signals::Signals;
use crate::summary::{applicant_rank, vacancy_rank, RunSummary};

pub use event::{EventKind, RunEvent};
pub use list::ListEntry;
pub use migrate::migrate;
pub use participant::{RunApplicant, RunVacancy, Side};
pub use record::{proposer_str, BlockingPairRef, RunId, RunRecord, Stability};

/// What to run.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchRequest {
    pub as_of: AsOf,
    pub proposer: Proposer,
    pub policy: MatchPolicy,
    pub options: BuildOptions,
}

/// A stored run and what reading the market reported.
#[derive(Debug, Clone, Serialize)]
pub struct MatchRun {
    pub run: RunRecord,
    pub issues: Vec<MarketIssue>,
}

/// Run `request` against `store` and store the run; `now` stamps it.
pub fn run_match(
    store: &mut SemanticStore,
    embedder: &dyn Embedder,
    request: &MatchRequest,
    now: DateTime<Utc>,
) -> Result<MatchRun, MatchError> {
    migrate(store.db_mut())?;
    let Prepared {
        pin,
        market,
        prefs,
        instance,
        matching,
    } = prepare(store, embedder, request)?;
    let stability = stability(&market, is_stable(&instance, &matching));
    let summary = RunSummary::of(&market, &prefs, &matching);

    let id = persist(
        store,
        &market,
        &prefs,
        &matching,
        record::NewRun {
            created_at: now,
            pin,
            proposer: request.proposer,
            policy: &request.policy,
            seed: request.options.seed,
            list_len: request.options.list_len,
            stability: &stability,
            summary: &summary,
        },
    )?;
    Ok(MatchRun {
        run: RunRecord::get(id, store.db())?,
        issues: market.issues,
    })
}

/// What a run would pair, by external id, without storing anything.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DryRun {
    pub pin: Pin,
    /// The engine's `(applicant, vacancy)` pairs, by applicant.
    pub pairs: Vec<(ExternalId, ExternalId)>,
    /// Each applicant's ranked list of vacancies (eligible ones, best first,
    /// cut to `list_len`), in market order.
    pub lists: Vec<(ExternalId, Vec<ExternalId>)>,
}

/// Build preferences and run the engine as [`run_match`] does, but store
/// nothing: for callers (such as the mock feed) that only need the pairs.
pub fn dry_run(
    store: &SemanticStore,
    embedder: &dyn Embedder,
    request: &MatchRequest,
) -> Result<DryRun, MatchError> {
    let p = prepare(store, embedder, request)?;
    let app_id = |i: usize| p.market.applicants[i].node.external_id.clone();
    let vac_id = |j: usize| p.market.vacancies[j].node.external_id.clone();
    let pairs = (0..p.market.applicants.len())
        .filter_map(|i| {
            p.matching
                .employer_of(ApplicantId::new(i as u32))
                .map(|e| (app_id(i), vac_id(e.index())))
        })
        .collect();
    let lists = p
        .prefs
        .applicants
        .iter()
        .enumerate()
        .map(|(i, l)| (app_id(i), l.iter().map(|r| vac_id(r.candidate)).collect()))
        .collect();
    Ok(DryRun {
        pin: p.pin,
        pairs,
        lists,
    })
}

/// A pinned market, its preferences and the engine's matching.
struct Prepared {
    pin: Pin,
    market: Market,
    prefs: Preferences,
    instance: Instance,
    matching: Matching,
}

fn prepare(
    store: &SemanticStore,
    embedder: &dyn Embedder,
    request: &MatchRequest,
) -> Result<Prepared, MatchError> {
    let pin = Pin::resolve(request.as_of, store.db())?;
    let snapshot = pin.snapshot(store.db())?;
    let market = Market::from_snapshot(&snapshot);
    let signals = Signals::load(&market, &snapshot.index(), store, embedder, pin.valid_ts)?;
    let prefs = Preferences::build(
        &market,
        &signals,
        &request.policy,
        request.options,
        pin.hiring_date(),
    );
    let instance = prefs.instance(&market);
    let matching = deferred_acceptance_with_trace(&instance, request.proposer)?;
    Ok(Prepared {
        pin,
        market,
        prefs,
        instance,
        matching,
    })
}

fn stability(market: &Market, result: Result<(), Vec<gale_engine::BlockingPair>>) -> Stability {
    let blocking_pairs: Vec<BlockingPairRef> = result
        .err()
        .unwrap_or_default()
        .into_iter()
        .map(|b| BlockingPairRef {
            applicant: market.applicants[b.applicant.index()]
                .node
                .external_id
                .clone(),
            vacancy: market.vacancies[b.employer.index()]
                .node
                .external_id
                .clone(),
            reason: format!("{:?}", b.reason),
        })
        .collect();
    Stability {
        stable: blocking_pairs.is_empty(),
        blocking_pairs,
    }
}

fn persist(
    store: &mut SemanticStore,
    market: &Market,
    prefs: &Preferences,
    matching: &Matching,
    run: record::NewRun<'_>,
) -> Result<RunId, MatchError> {
    // Take the write lock now, so a concurrent writer waits (busy_timeout)
    // instead of failing when this transaction's first write upgrades it.
    let tx = store
        .db_mut()
        .conn_mut()
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = RunRecord::log(&tx, &run)?;
    let app_id = |i: usize| &market.applicants[i].node.external_id;
    let vac_id = |j: usize| &market.vacancies[j].node.external_id;

    for (i, a) in market.applicants.iter().enumerate() {
        let assigned = matching
            .employer_of(ApplicantId::new(i as u32))
            .map(EmployerId::index);
        RunApplicant {
            applicant: a.node.external_id.clone(),
            label: a.node.label.clone(),
            eligible: prefs.applicant_eligible[i],
            vacancy: assigned.map(|j| vac_id(j).clone()),
            applicant_rank: assigned.and_then(|j| applicant_rank(prefs, i, j)),
            vacancy_rank: assigned.and_then(|j| vacancy_rank(prefs, i, j)),
        }
        .log(id, &tx)?;
        log_list(
            id,
            Side::Applicant,
            &a.node.external_id,
            &prefs.applicants[i],
            vac_id,
            &tx,
        )?;
    }
    for (j, v) in market.vacancies.iter().enumerate() {
        let school = market.school_of(v);
        let seats = u32::from(v.vacancy.seats);
        RunVacancy {
            vacancy: v.node.external_id.clone(),
            label: v.node.label.clone(),
            school: school.node.external_id.clone(),
            license_area: v.vacancy.license_area.as_str().to_string(),
            borough: school.profile.borough.to_string(),
            seats,
            filled: seats - matching.unfilled_seats_of(EmployerId::new(j as u32)),
            eligible: prefs.vacancy_eligible[j],
        }
        .log(id, &tx)?;
        log_list(
            id,
            Side::Vacancy,
            &v.node.external_id,
            &prefs.vacancies[j],
            app_id,
            &tx,
        )?;
    }
    for (seq, event) in matching.trace().unwrap_or_default().iter().enumerate() {
        let (round, kind, a, e, reason) = match *event {
            TraceEvent::Proposed {
                round,
                applicant,
                employer,
            } => (round, EventKind::Proposed, applicant, employer, None),
            TraceEvent::TentativelyAccepted {
                round,
                applicant,
                employer,
            } => (round, EventKind::Accepted, applicant, employer, None),
            TraceEvent::Rejected {
                round,
                applicant,
                employer,
                reason,
            } => (
                round,
                EventKind::Rejected,
                applicant,
                employer,
                Some(reason),
            ),
        };
        RunEvent {
            seq: seq as u32,
            round: round as u32,
            kind,
            applicant: app_id(a.index()).clone(),
            vacancy: vac_id(e.index()).clone(),
            reason,
        }
        .log(id, &tx)?;
    }
    tx.commit()?;
    Ok(id)
}

fn log_list<'m>(
    run: RunId,
    side: Side,
    owner: &gale_store::ExternalId,
    list: &[crate::build::Ranked],
    candidate_id: impl Fn(usize) -> &'m gale_store::ExternalId,
    tx: &rusqlite::Transaction<'_>,
) -> Result<(), MatchError> {
    for (k, r) in list.iter().enumerate() {
        ListEntry {
            rank: k as u32 + 1,
            candidate: candidate_id(r.candidate).clone(),
            score: r.score.total,
            priority: r.score.priority,
            parts: r.score.parts.clone(),
        }
        .log(run, side, owner, tx)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;

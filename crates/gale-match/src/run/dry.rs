//! Matching without storing: the pairs and lists a run would have.

use gale_engine::ApplicantId;
use gale_semantic::{Embedder, SemanticStore};
use gale_store::ExternalId;
use serde::Serialize;

use super::{prepare, MatchRequest};
use crate::error::MatchError;
use crate::pin::Pin;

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

//! Display helpers shared by the ops that show runs (`match`, `runs`,
//! `explain`, `diff`, `watch`).

use std::collections::BTreeMap;
use std::fmt;

use gale_match::{proposer_str, OpenReason, RunRecord, RunSummary};
use gale_store::{format_timestamp, ExternalId};

use crate::cli::ui;

/// How many ids a list shows before `… and N more`.
pub const PREVIEW: usize = 8;

/// `run 3  revision 2 @ …  applicants propose  policy doe-default (3f2a1c9d)  seed 0`
pub fn header(run: &RunRecord) -> String {
    format!(
        "{}  {}  {}  {}  {}",
        ui::ident(format!("run {}", run.id)),
        ui::label(
            "revision",
            &format!(
                "{} @ {}",
                run.pin.revision,
                format_timestamp(run.pin.valid_ts)
            )
        ),
        ui::label("proposer", proposer_str(run.proposer)),
        ui::label(
            "policy",
            &format!("{} {}", run.policy_name, ui::dim(&run.policy_hash[..8]))
        ),
        ui::label("seed", &run.seed.to_string()),
    )
}

/// `stable` or `UNSTABLE: 2 blocking pairs`.
pub fn stability(run: &RunRecord) -> String {
    if run.stability.stable {
        ui::ok("stable")
    } else {
        ui::bad(format!(
            "UNSTABLE: {} blocking pairs",
            run.stability.blocking_pairs.len()
        ))
    }
}

/// `matched 38/50` and the rest of a summary, one indented line each.
pub fn summary(f: &mut fmt::Formatter<'_>, s: &RunSummary) -> fmt::Result {
    let unmatched = s.eligible_for_nothing.len() + s.lost_out.len();
    writeln!(
        f,
        "  {}  {}",
        ui::label(
            "matched",
            &format!("{}/{} applicants", s.matched, s.applicants)
        ),
        ui::dim(format!(
            "({} of {} seats in {} vacancies filled)",
            s.seats - s.unfilled_seats,
            s.seats,
            s.vacancies
        )),
    )?;
    writeln!(f, "  {}", ui::label("unmatched", &unmatched.to_string()))?;
    writeln!(
        f,
        "    {} {}",
        ui::label(
            "eligible for nothing",
            &s.eligible_for_nothing.len().to_string()
        ),
        ids(&s.eligible_for_nothing),
    )?;
    writeln!(
        f,
        "    {} {}",
        ui::label("lost out", &s.lost_out.len().to_string()),
        ids(&s.lost_out),
    )?;
    writeln!(
        f,
        "  {}",
        ui::label("unfilled seats", &s.unfilled_seats.to_string())
    )?;
    for u in &s.unfilled {
        writeln!(
            f,
            "    {:<24} {:<14} {}",
            ui::rel(u.license_area.as_str()),
            u.borough.name(),
            u.seats
        )?;
    }
    let no_eligible: Vec<ExternalId> = s
        .open_vacancies
        .iter()
        .filter(|v| v.reason == OpenReason::NoEligible)
        .map(|v| v.vacancy.clone())
        .collect();
    if !no_eligible.is_empty() {
        writeln!(
            f,
            "    {} {}",
            ui::label(
                OpenReason::NoEligible.as_str(),
                &no_eligible.len().to_string()
            ),
            ids(&no_eligible),
        )?;
    }
    let rank = |r: Option<f64>| r.map_or("-".to_string(), |r| format!("{r:.2}"));
    writeln!(
        f,
        "  {}  {}",
        ui::label("mean rank: applicants", &rank(s.mean_applicant_rank)),
        ui::label("vacancies", &rank(s.mean_vacancy_rank)),
    )?;
    if s.market_issues > 0 {
        writeln!(
            f,
            "  {}",
            ui::dim(format!(
                "{} graph nodes left out or values ignored while reading the market",
                s.market_issues
            ))
        )?;
    }
    Ok(())
}

/// Up to [`PREVIEW`] ids, dimmed, then `… and N more`.
pub fn ids(ids: &[ExternalId]) -> String {
    if ids.is_empty() {
        return String::new();
    }
    let shown: Vec<&str> = ids.iter().take(PREVIEW).map(ExternalId::as_str).collect();
    let more = ids.len().saturating_sub(PREVIEW);
    let tail = if more > 0 {
        format!(" … and {more} more")
    } else {
        String::new()
    };
    ui::dim(format!("{}{tail}", shown.join(", ")))
}

/// `app:00012 (Applicant 00012)`, or the bare id without a label.
pub fn named(id: &ExternalId, labels: &BTreeMap<ExternalId, String>) -> String {
    match labels
        .get(id)
        .filter(|l| !l.is_empty() && *l != id.as_str())
    {
        Some(label) => format!(
            "{} {}",
            ui::ident(id.as_str()),
            ui::dim(format!("({label})"))
        ),
        None => ui::ident(id.as_str()),
    }
}

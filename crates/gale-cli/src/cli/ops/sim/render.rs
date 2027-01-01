//! The table `gale sim run` and `gale sim show` print: one column per
//! matching, one row per metric, then the baseline delta.

use std::fmt;

use gale_match::SimReport;
use gale_sim::{MeanInterval, MetricsSummary};
use gale_store::format_timestamp;

use crate::cli::ui;

/// How many market issues a run lists.
pub const PREVIEW: usize = 8;

const LABEL: usize = 23;
const COLUMNS: [usize; 3] = [15, 12, 12];

/// The whole report: header, table, baseline delta.
pub fn report(f: &mut fmt::Formatter<'_>, r: &SimReport) -> fmt::Result {
    writeln!(f, "{}", header(r))?;
    let s = &r.summary;
    let matchings: [Option<&MetricsSummary>; 3] = [
        Some(&s.applicant_opt),
        Some(&s.school_opt),
        s.welfare_max.as_ref(),
    ];
    row(
        f,
        "",
        ["applicant-opt", "school-opt", "welfare-max"].map(String::from),
        "",
    )?;
    let pct = |m: &MeanInterval| format!("{:.1}%", m.mean);
    let each = |value: &dyn Fn(&MetricsSummary) -> String| {
        matchings.map(|m| m.map_or_else(|| "-".to_string(), value))
    };
    row(f, "placed", each(&|m| pct(&m.placed_pct)), "")?;
    row(f, "hard-to-staff fill", each(&|m| pct(&m.hts_fill_pct)), "")?;
    row(f, "other fill", each(&|m| pct(&m.other_fill_pct)), "")?;
    // Relative to applicant-optimal, when that is a positive baseline.
    let base = s.applicant_opt.welfare_normalized.mean;
    let (welfare, note): (&dyn Fn(&MetricsSummary) -> String, _) = if base > 0.0 {
        (
            &|m| format!("{:.3}", m.welfare_normalized.mean / base),
            "(normalized, applicant-opt = 1)",
        )
    } else {
        (
            &|m| format!("{:.3}", m.welfare_normalized.mean),
            "(normalized)",
        )
    };
    row(f, "welfare (sum utility)", each(welfare), note)?;
    row(
        f,
        "blocking pairs (mean)",
        each(&|m| count(m.blocking_pairs.mean)),
        "",
    )?;
    let mut differ = each(&|m| {
        if r.teachers == 0 {
            "-".to_string()
        } else {
            format!(
                "{:.1}%",
                100.0 * m.differ_from_applicant_opt.mean / r.teachers as f64
            )
        }
    });
    differ[0] = "-".to_string();
    row(f, "applicants who differ", differ, "(vs applicant-opt)")?;

    if let Some(b) = &r.baseline {
        let d = &b.delta.applicant_opt;
        writeln!(
            f,
            "baseline delta (placed, hts fill): {}, {}   {}",
            pp(d.placed_pct.mean),
            pp(d.hts_fill_pct.mean),
            ui::dim(format!(
                "(95% over draws: {}, {})",
                interval(&d.placed_pct),
                interval(&d.hts_fill_pct)
            ))
        )?;
    }
    Ok(())
}

/// `run 41  policy=hts-incentive  baseline=default  draws=200  seed=7  as-of=… (r3)`
fn header(r: &SimReport) -> String {
    let run = match r.run {
        Some(id) => format!("run {id}"),
        None => "run (not saved)".to_string(),
    };
    let baseline = r
        .baseline
        .as_ref()
        .map(|b| format!("  baseline={}", b.policy.name))
        .unwrap_or_default();
    let weights = r.key.welfare_weights;
    let weights = if (weights.applicant, weights.school) == (1.0, 1.0) {
        String::new()
    } else {
        format!("  welfare-weights={},{}", weights.applicant, weights.school)
    };
    format!(
        "{}  policy={}{baseline}  draws={}  seed={}  as-of={} (r{}){weights}  {}",
        ui::ident(run),
        r.policy.name,
        r.key.draws,
        r.key.seed,
        format_timestamp(r.as_of),
        r.as_of_revision,
        ui::dim(format!(
            "{} applicants, {} vacancies, {} seats",
            r.teachers, r.vacancies, r.seats
        )),
    )
}

fn row(f: &mut fmt::Formatter<'_>, label: &str, cells: [String; 3], note: &str) -> fmt::Result {
    let mut line = format!("{label:<LABEL$}");
    for (cell, width) in cells.iter().zip(COLUMNS) {
        line.push_str(&format!("{cell:<width$}"));
    }
    if note.is_empty() {
        writeln!(f, "{}", line.trim_end())
    } else {
        writeln!(f, "{line}{}", ui::dim(note))
    }
}

/// A mean count: whole when it is, else one decimal.
fn count(x: f64) -> String {
    if x.fract() == 0.0 {
        format!("{x:.0}")
    } else {
        format!("{x:.1}")
    }
}

/// A difference in percentage points, signed.
fn pp(x: f64) -> String {
    format!("{x:+.1}pp")
}

fn interval(m: &MeanInterval) -> String {
    format!("[{:+.1},{:+.1}]", m.lo, m.hi)
}

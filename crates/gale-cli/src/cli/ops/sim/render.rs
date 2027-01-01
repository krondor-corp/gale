//! The tables `gale sim run`, `gale sim sweep` and `gale sim show` print:
//! for a run, one column per matching, one row per metric, then the
//! baseline delta; for a sweep, one row per grid point.

use std::fmt;

use gale_match::{SimReport, SweepReport};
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

/// A sweep: header, then per grid point its levels and the
/// applicant-optimal matching's fill rates.
pub fn sweep(f: &mut fmt::Formatter<'_>, r: &SweepReport) -> fmt::Result {
    let run = match r.run {
        Some(id) => format!("sweep {id}"),
        None => "sweep (not saved)".to_string(),
    };
    writeln!(
        f,
        "{}  policy={}  draws={}  seed={}  as-of={} (r{})  {}",
        ui::ident(run),
        r.policy.name,
        r.draws,
        r.seed,
        format_timestamp(r.as_of),
        r.as_of_revision,
        ui::dim(format!(
            "{} applicants, {} vacancies, {} seats; applicant-optimal",
            r.teachers, r.vacancies, r.seats
        )),
    )?;
    let mut header: Vec<String> = r.params.iter().map(|p| p.name.clone()).collect();
    header.extend(["hts_fill", "other_fill", "placed"].map(String::from));
    let rows: Vec<Vec<String>> = r
        .points
        .iter()
        .map(|p| {
            let mut row: Vec<String> = r
                .params
                .iter()
                .map(|param| {
                    p.params
                        .get(&param.name)
                        .map_or_else(String::new, |l| l.to_string())
                })
                .collect();
            let m = &p.summary.applicant_opt;
            row.extend(
                [m.hts_fill_pct, m.other_fill_pct, m.placed_pct].map(|e| format!("{:.1}%", e.mean)),
            );
            row
        })
        .collect();
    let widths: Vec<usize> = (0..header.len())
        .map(|c| {
            rows.iter()
                .map(|row| row[c].len())
                .chain([header[c].len()])
                .max()
                .unwrap_or(0)
                + 2
        })
        .collect();
    for line in std::iter::once(&header).chain(&rows) {
        let text: String = line
            .iter()
            .zip(&widths)
            .map(|(cell, &w)| format!("{cell:<w$}"))
            .collect();
        writeln!(f, "{}", text.trim_end())?;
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

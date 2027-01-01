//! A sweep as CSV: a header, then one row per grid point.
//!
//! Columns are each swept parameter, then for each matching the sweep has
//! (`applicant_opt`, `school_opt`, and `welfare_max` if it was solved) and
//! each metric its mean and 95% interval: `applicant_opt.placed_pct`,
//! `applicant_opt.placed_pct.lo`, `applicant_opt.placed_pct.hi`, ….

use gale_sim::{MeanInterval, MetricsSummary};

use super::SweepReport;
use crate::sim::report::{MATCHINGS, METRICS};

impl SweepReport {
    /// The sweep as CSV text, with a trailing newline.
    pub fn csv(&self) -> String {
        let matchings = &MATCHINGS[..if self.welfare_max { 3 } else { 2 }];
        let mut header: Vec<String> = self.params.iter().map(|p| field(&p.name)).collect();
        for matching in matchings {
            for metric in METRICS {
                for suffix in ["", ".lo", ".hi"] {
                    header.push(format!("{matching}.{metric}{suffix}"));
                }
            }
        }
        let mut out = header.join(",");
        out.push('\n');
        for point in &self.points {
            let mut row: Vec<String> = self
                .params
                .iter()
                .map(|p| {
                    point
                        .params
                        .get(&p.name)
                        .map_or_else(String::new, |l| field(&l.to_string()))
                })
                .collect();
            let s = &point.summary;
            let by_matching = [
                Some(&s.applicant_opt),
                Some(&s.school_opt),
                s.welfare_max.as_ref(),
            ];
            for m in &by_matching[..matchings.len()] {
                for e in values(*m) {
                    row.extend(match e {
                        Some(e) => [e.mean, e.lo, e.hi].map(|x| x.to_string()),
                        None => [String::new(), String::new(), String::new()],
                    });
                }
            }
            out.push_str(&row.join(","));
            out.push('\n');
        }
        out
    }
}

/// A summary's metrics in [`METRICS`] order; all `None` when it is missing.
fn values(m: Option<&MetricsSummary>) -> [Option<MeanInterval>; 7] {
    m.map_or([None; 7], |m| {
        [
            m.placed_pct,
            m.hts_fill_pct,
            m.other_fill_pct,
            m.welfare,
            m.welfare_normalized,
            m.blocking_pairs,
            m.differ_from_applicant_opt,
        ]
        .map(Some)
    })
}

/// A field, quoted when it holds a comma, a quote or a line break.
fn field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

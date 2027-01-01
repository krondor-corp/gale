//! Draw the applicant pool: pathway, seniority, certificates, languages, home.

use chrono::{Days, Months, NaiveDate};
use gale_doe::data::{schools as skeleton, School, SchoolBand};

use super::{levels_of, redraw, Home, SeedApplicant, SeedCert, SeedConfig, SeedSchool};
use crate::dist::{parse_license, table, CertArea, Dist, Lang, Status};
use crate::error::SeedError;
use crate::rng::Stream;
use crate::rows;

/// The applicant side's streams: adding draws to one never shifts another.
pub struct Streams {
    /// Pathway, clearance, seniority, language, band preference, school.
    pub applicants: Stream,
    /// Certificates and extensions.
    pub certs: Stream,
    /// Home location.
    pub home: Stream,
}

pub fn draw(
    config: &SeedConfig,
    dist: &Dist,
    schools: &[SeedSchool],
    rng: &mut Streams,
) -> Result<Vec<SeedApplicant>, SeedError> {
    let homes = homes(dist)?;
    let mut out = Vec::with_capacity(config.applicants);
    for k in 1..=config.applicants {
        let id = format!("app:{k:05}");
        let applicant = redraw(
            || id.clone(),
            || draw_one(&id, config, dist, schools, &homes, rng),
            |a| rows::applicant(a, schools),
        )?;
        out.push(applicant);
    }
    Ok(out)
}

/// A new applicant whose first certificate NYSED issued on `day`: a new
/// hire with no seniority and no school.
pub fn draw_newcomer(
    id: &str,
    day: NaiveDate,
    dist: &Dist,
    schools: &[SeedSchool],
    rng: &mut Streams,
) -> Result<SeedApplicant, SeedError> {
    let homes = homes(dist)?;
    let config = SeedConfig {
        seed: 0,
        applicants: 1,
        schools: None,
        asof: day,
    };
    redraw(
        || id.to_string(),
        || {
            let mut a = draw_one(id, &config, dist, schools, &homes, rng);
            a.status = Status::NewHire;
            a.seniority = 0;
            a.tenured = false;
            a.school = None;
            let cert = &mut a.certs[0];
            cert.issued_on = day;
            cert.expires_on = cert
                .cert_type
                .validity_years()
                .map(|y| day + Months::new(12 * y));
            a
        },
        |a| rows::applicant(a, schools),
    )
}

/// The skeleton schools applicants' homes are drawn around.
fn homes(dist: &Dist) -> Result<Vec<&'static School>, SeedError> {
    let [lo, hi] = dist.applicant.home.districts;
    let homes: Vec<&School> = skeleton()
        .iter()
        .filter(|s| (lo..=hi).contains(&s.district))
        .collect();
    if homes.is_empty() {
        return Err(SeedError::Dist(format!(
            "no schools in home districts {lo}..={hi}"
        )));
    }
    Ok(homes)
}

fn draw_one(
    id: &str,
    config: &SeedConfig,
    dist: &Dist,
    schools: &[SeedSchool],
    homes: &[&School],
    rng: &mut Streams,
) -> SeedApplicant {
    let a = &dist.applicant;
    let r = &mut rng.applicants;

    let status = *r.weighted(&table(&a.status));
    let clearance = *r.weighted(&table(&a.clearance));
    let seniority = match status {
        Status::NewHire => 0,
        _ => {
            (r.exponential(a.seniority.median_years).round() as u32).clamp(1, a.seniority.max_years)
        }
    };
    let language = draw_language(r, dist);

    let certs = draw_certs(config.asof, seniority, dist, &mut rng.certs);
    let bilingual_ext = language
        .filter(|_| rng.certs.chance_pct(a.bilingual.extension_pct))
        .map(|_| config.asof - Days::new(1 + rng.certs.below(8 * 365) as u64));

    let levels = &certs[0].levels;
    let bands: Vec<SchoolBand> = SchoolBand::ALL
        .into_iter()
        .filter(|b| levels_of(*b).iter().any(|l| levels.contains(l)))
        .collect();
    let preferred_band = *r.pick(&bands);

    let school = (status != Status::NewHire).then(|| {
        let fitting: Vec<usize> = (0..schools.len())
            .filter(|&i| {
                levels_of(schools[i].school.band)
                    .iter()
                    .any(|l| levels.contains(l))
            })
            .collect();
        if fitting.is_empty() {
            r.below(schools.len())
        } else {
            *r.pick(&fitting)
        }
    });

    let h = &mut rng.home;
    let anchor = *h.pick(homes);
    let jitter = a.home.jitter_deg;
    let home = Home {
        district: anchor.district,
        borough: anchor.borough,
        lat: round5(anchor.lat + (h.unit() * 2.0 - 1.0) * jitter),
        lon: round5(anchor.lon + (h.unit() * 2.0 - 1.0) * jitter),
    };

    SeedApplicant {
        id: id.to_string(),
        status,
        clearance,
        seniority,
        tenured: status != Status::NewHire && seniority >= a.seniority.tenure_years,
        certs,
        language,
        bilingual_ext,
        home,
        preferred_band,
        school,
        statement: String::new(),
    }
}

/// A language by its percent share, or English only for the remainder.
fn draw_language(r: &mut Stream, dist: &Dist) -> Option<Lang> {
    let mut u = r.unit() * 100.0;
    for (lang, pct) in &dist.applicant.language {
        if u < *pct {
            return Some(*lang);
        }
        u -= pct;
    }
    None
}

fn draw_certs(asof: NaiveDate, seniority: u32, dist: &Dist, r: &mut Stream) -> Vec<SeedCert> {
    let areas = table(&dist.applicant.cert_area);
    let mut certs = vec![draw_cert(*r.weighted(&areas), asof, seniority, dist, r)];
    if r.chance_pct(dist.applicant.certs.second_cert_pct) {
        let second = draw_cert(*r.weighted(&areas), asof, seniority, dist, r);
        if second.code != certs[0].code {
            certs.push(second);
        }
    }
    certs
}

fn draw_cert(
    area: CertArea,
    asof: NaiveDate,
    seniority: u32,
    dist: &Dist,
    r: &mut Stream,
) -> SeedCert {
    let option = *r.weighted(&dist.certs_in(area));
    let cert_type = *r.weighted(&table(&dist.applicant.cert_type));
    let days_ago = |d: u64| asof - Days::new(d);

    let issued_on = match cert_type.validity_years() {
        None => {
            // Professional: at least three years in, more for senior teachers.
            let years = 3 + r.below(seniority.max(3) as usize) as u64;
            days_ago(years * 365 + r.below(365) as u64)
        }
        Some(5) if r.chance_pct(dist.applicant.certs.initial_expired_pct) => {
            // An Initial certificate that ran out 1 to 30 months ago.
            days_ago(5 * 365 + 30 + r.below(900) as u64)
        }
        Some(years) => days_ago(1 + r.below(years as usize * 365 - 2) as u64),
    };
    let expires_on = cert_type
        .validity_years()
        .map(|y| issued_on + Months::new(12 * y));

    SeedCert {
        area,
        code: option.code.clone(),
        license: parse_license(&option.license).expect("checked at load"),
        levels: option.levels.clone(),
        cert_type,
        issued_on,
        expires_on,
    }
}

fn round5(x: f64) -> f64 {
    (x * 100_000.0).round() / 100_000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dist::CertType;

    #[test]
    fn an_expired_initial_certificate_ran_out_before_asof_and_a_fresh_one_did_not() {
        let asof = NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
        let dist = Dist::vendored();
        let mut r = Stream::new(1, "test");
        let initials: Vec<SeedCert> = (0..2_000)
            .map(|_| draw_cert(CertArea::Math, asof, 0, dist, &mut r))
            .filter(|c| c.cert_type == CertType::Initial)
            .collect();
        let expired = initials.iter().filter(|c| c.is_expired(asof)).count();
        let share = expired as f64 / initials.len() as f64 * 100.0;
        assert!((share - 6.0).abs() < 2.0, "expired share {share}");
        assert!(initials.iter().all(|c| c.issued_on < asof));
    }
}

//! Synthetic NYC DOE world generator and preference scorer.
//!
//! Ported from `docs/sim/prototype/main.rs`, sampling real NYC schools embedded
//! from `data/nyc/schools.csv` via `gale_doe::data::schools()`.

use std::sync::OnceLock;

use gale_doe::data::{schools as vendored_schools, Borough, SchoolBand};
use gale_engine::{ApplicantId, EmployerId, Instance};

use super::model::{eligible, Applicant, Band, Cert, Seat, SimSchool, Status, Vacancy};
use super::rng::Rng;
use super::SimParams;

const LIST_LEN: usize = 20;

const ELEM_SEATS: [Seat; 7] = [
    Seat::Plain(Cert::Childhood1to6),
    Seat::Plain(Cert::Childhood1to6),
    Seat::Plain(Cert::Swd1to6),
    Seat::Plain(Cert::Swd1to6),
    Seat::Bilingual(Cert::Childhood1to6),
    Seat::Plain(Cert::Tesol),
    Seat::Plain(Cert::PhysEd),
];

const SECONDARY_SEATS: [Seat; 8] = [
    Seat::Plain(Cert::Math7to12),
    Seat::IctMath,
    Seat::Plain(Cert::Bio7to12),
    Seat::Plain(Cert::Bio7to12),
    Seat::Plain(Cert::Swd7to12),
    Seat::Plain(Cert::Ela7to12),
    Seat::Bilingual(Cert::SocStudies7to12),
    Seat::Plain(Cert::Tesol),
];

struct RealSchool {
    dbn: &'static str,
    name: &'static str,
    borough: Borough,
    band: Band,
}

fn real_schools() -> &'static [RealSchool] {
    static CACHE: OnceLock<Vec<RealSchool>> = OnceLock::new();
    CACHE.get_or_init(|| {
        vendored_schools()
            .iter()
            .filter_map(|s| {
                let band = match s.band {
                    SchoolBand::Elementary | SchoolBand::K8 => Band::Elem,
                    SchoolBand::Middle | SchoolBand::High | SchoolBand::Grades6To12 => {
                        Band::Secondary
                    }
                    SchoolBand::K12 => return None,
                };
                Some(RealSchool {
                    dbn: s.dbn.as_str(),
                    name: s.name.as_str(),
                    borough: s.borough,
                    band,
                })
            })
            .collect()
    })
}

pub(crate) struct World {
    pub(crate) applicants: Vec<Applicant>,
    pub(crate) schools: Vec<SimSchool>,
    pub(crate) vacancies: Vec<Vacancy>,
}

/// Converts user-configured shortage area shares into a 9-certificate discrete
/// weight table. At default shares (SWD 15%, TESOL 6%, STEM 16%), this matches
/// the prototype's weights `[26, 14, 13, 9, 7, 8, 7, 6, 10]`.
pub(crate) fn supply_weights(params: &SimParams) -> [(Cert, u32); 9] {
    let mut swd = params.swd_share.clamp(0.0, 1.0);
    let mut tesol = params.tesol_share.clamp(0.0, 1.0);
    let mut stem = params.stem_share.clamp(0.0, 1.0);

    let shortage_sum = swd + tesol + stem;
    if shortage_sum > 1.0 {
        swd /= shortage_sum;
        tesol /= shortage_sum;
        stem /= shortage_sum;
    }
    let rem = (1.0 - (swd + tesol + stem)).max(0.0);

    let scale = |share: f64| -> u32 {
        if share <= 0.0 {
            0
        } else {
            (share * 10_000.0).round().max(1.0) as u32
        }
    };

    let mut weights = [
        (Cert::Childhood1to6, scale(rem * (26.0 / 63.0))),
        (Cert::Ela7to12, scale(rem * (14.0 / 63.0))),
        (Cert::SocStudies7to12, scale(rem * (13.0 / 63.0))),
        (Cert::Math7to12, scale(stem * (9.0 / 16.0))),
        (Cert::Bio7to12, scale(stem * (7.0 / 16.0))),
        (Cert::Swd1to6, scale(swd * (8.0 / 15.0))),
        (Cert::Swd7to12, scale(swd * (7.0 / 15.0))),
        (Cert::Tesol, scale(tesol)),
        (Cert::PhysEd, scale(rem * (10.0 / 63.0))),
    ];

    // Guard against all-zero weights if floating point rounding ever collapses.
    if weights.iter().all(|(_, w)| *w == 0) {
        weights[0].1 = 1;
    }
    weights
}

pub(crate) fn generate_world(params: &SimParams, rng: &mut Rng) -> World {
    let n = params.applicants.clamp(50, 5_000);
    let seats_per_app = params.seats_per_applicant.clamp(0.2, 2.0);
    let bilingual_share = params.bilingual_share.clamp(0.0, 1.0);
    let supply = supply_weights(params);

    let mut applicants = Vec::with_capacity(n);
    for i in 0..n {
        let c1 = rng.weighted(&supply);
        let mut certs = vec![c1];
        if rng.chance(0.3) {
            let c2 = rng.weighted(&supply);
            if c2 != c1 {
                certs.push(c2);
            }
        }
        let status = rng.weighted(&[
            (Status::NewHire, 60),
            (Status::Transfer, 30),
            (Status::Excessed, 10),
        ]);
        let years = match status {
            Status::NewHire => 0,
            Status::Transfer | Status::Excessed => 1 + rng.below(20) as u32,
        };
        let wants_band = if certs.iter().all(|c| c.band() == Band::Elem) {
            Band::Elem
        } else if certs.iter().all(|c| c.band() == Band::Secondary) {
            Band::Secondary
        } else {
            Band::Any
        };
        applicants.push(Applicant {
            id: format!("A{:04}", i + 1),
            wants_band,
            certs,
            cert_valid: !(status == Status::NewHire && rng.chance(0.08)),
            cleared: rng.chance(0.94),
            bilingual_ext: rng.chance(bilingual_share),
            status,
            home: *rng.pick(&Borough::ALL),
            years,
        });
    }

    let real = real_schools();
    let target_seats = ((n as f64) * seats_per_app).round().max(1.0) as usize;
    let est_schools = (target_seats / 3).max(3);

    let mut schools = Vec::with_capacity(est_schools + 16);
    let mut vacancies = Vec::with_capacity(target_seats);
    let mut seats_total = 0usize;

    while seats_total < target_seats {
        let school_idx = schools.len();
        let picked = &real[rng.below(real.len())];
        let hard_to_staff =
            (matches!(picked.borough, Borough::Bronx) && rng.chance(0.6)) || rng.chance(0.15);

        schools.push(SimSchool {
            dbn: picked.dbn.to_string(),
            name: picked.name.to_string(),
            borough: picked.borough,
            band: picked.band,
            hard_to_staff,
        });

        let k = 1 + rng.below(3);
        for j in 0..k {
            if seats_total >= target_seats && school_idx > 0 {
                break;
            }
            let seat = match picked.band {
                Band::Elem => *rng.pick(&ELEM_SEATS),
                Band::Secondary | Band::Any => *rng.pick(&SECONDARY_SEATS),
            };
            let seats = 1 + rng.below(2) as u32;
            seats_total += seats as usize;
            vacancies.push(Vacancy {
                id: format!("{}-{}", schools[school_idx].dbn, j + 1),
                school: school_idx,
                seat,
                seats,
            });
        }
    }

    World {
        applicants,
        schools,
        vacancies,
    }
}

/// Builds a strict, mutual [`Instance`] for `gale_engine::deferred_acceptance`.
///
/// Uses the same scoring formulas as `docs/sim/prototype/main.rs`:
/// - Applicant side: random taste in `[0, 2)`, `+3` for home borough, `+1` for
///   preferred grade band, `+(hts_incentive - 1.0)` for hard-to-staff schools.
/// - School side: random fit in `[0, 2)`, `+0.25 * min(years, 10)`, `+1` for
///   bilingual extension, `+2` for excessed (ATR) priority when enabled, and
///   `+0.5` for dual certification.
pub(crate) fn build_instance(
    world: &World,
    rng: &mut Rng,
    hts_incentive: f64,
    excessed_priority: bool,
) -> Instance {
    let n_apps = world.applicants.len();
    let n_vacs = world.vacancies.len();

    let mut applicant_prefs: Vec<Vec<EmployerId>> = Vec::with_capacity(n_apps);
    let mut vac_candidates: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n_vacs];
    let mut app_buf: Vec<(usize, f64, f64)> = Vec::new();

    for (ai, a) in world.applicants.iter().enumerate() {
        app_buf.clear();
        if a.cleared && a.cert_valid {
            for (vi, v) in world.vacancies.iter().enumerate() {
                let s = &world.schools[v.school];
                if eligible(a, v, s).is_err() {
                    continue;
                }
                let mut sa = rng.f64() * 2.0;
                if s.borough == a.home {
                    sa += 3.0;
                }
                if a.wants_band == Band::Any || a.wants_band == s.band {
                    sa += 1.0;
                }
                if s.hard_to_staff {
                    sa += hts_incentive - 1.0;
                }

                let mut sv = rng.f64() * 2.0 + f64::from(a.years.min(10)) * 0.25;
                if a.bilingual_ext {
                    sv += 1.0;
                }
                if excessed_priority && a.status == Status::Excessed {
                    sv += 2.0;
                }
                if a.certs.len() > 1 {
                    sv += 0.5;
                }

                app_buf.push((vi, sa, sv));
            }
        }

        // Strict deterministic ordering: highest score first, lower index breaks ties.
        app_buf.sort_unstable_by(|x, y| y.1.total_cmp(&x.1).then_with(|| x.0.cmp(&y.0)));
        app_buf.truncate(LIST_LEN);

        let mut prefs = Vec::with_capacity(app_buf.len());
        for &(vi, _, sv) in &app_buf {
            prefs.push(EmployerId::new(vi as u32));
            vac_candidates[vi].push((ai, sv));
        }
        applicant_prefs.push(prefs);
    }

    let employer_prefs: Vec<Vec<ApplicantId>> = vac_candidates
        .into_iter()
        .map(|mut xs| {
            xs.sort_unstable_by(|x, y| y.1.total_cmp(&x.1).then_with(|| x.0.cmp(&y.0)));
            xs.truncate(LIST_LEN);
            xs.into_iter()
                .map(|(ai, _)| ApplicantId::new(ai as u32))
                .collect()
        })
        .collect();

    let capacity: Vec<u32> = world.vacancies.iter().map(|v| v.seats).collect();

    Instance {
        applicants: n_apps,
        employers: n_vacs,
        applicant_prefs,
        employer_prefs,
        capacity,
    }
}

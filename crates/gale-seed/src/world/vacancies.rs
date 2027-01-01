//! Post vacancies at the world's schools until seats reach the target.
//!
//! Each draw picks an area by demand weight, a license area and level the
//! area posts at a level some school serves, then a school serving that
//! level. Core-content draws may be ICT classes, which post a second, SWD
//! co-teacher vacancy; vacancies in bilingual areas may be bilingual seats.

use chrono::Days;
use gale_doe::InstructionalSetting;

use super::{levels_of, redraw, SeedConfig, SeedSchool, SeedVacancy};
use crate::dist::{parse_license, parse_subject, table, CertArea, Dist, Level};
use crate::error::SeedError;
use crate::rng::Stream;
use crate::rows;

const CORE_CONTENT: [CertArea; 5] = [
    CertArea::Childhood,
    CertArea::Ela,
    CertArea::Math,
    CertArea::Science,
    CertArea::SocialStudies,
];

pub fn draw(
    config: &SeedConfig,
    dist: &Dist,
    schools: &[SeedSchool],
    rng: &mut Stream,
) -> Result<Vec<SeedVacancy>, SeedError> {
    let target = (dist.vacancies.seats_per_applicant * config.applicants as f64).ceil() as u64;

    let mut levels: Vec<Level> = schools
        .iter()
        .flat_map(|s| levels_of(s.school.band).iter().copied())
        .collect();
    levels.sort();
    levels.dedup();

    // Only areas that can post at a level some school serves.
    let areas: Vec<(CertArea, f64)> = table(&dist.vacancies.area)
        .into_iter()
        .filter(|(a, _)| !dist.vacancies_in(*a, &levels).is_empty())
        .collect();
    let seat_weights: Vec<(u16, f64)> = (1..).zip(dist.vacancies.seats.iter().copied()).collect();
    let languages = table(&dist.vacancies.bilingual_language);
    let posting_start = config.asof - Days::new(dist.vacancies.posting_opens_days_before.into());
    let posting_end = config.asof + Days::new(dist.vacancies.posting_closes_days_after.into());

    let mut per_school = vec![0usize; schools.len()];
    let mut out: Vec<SeedVacancy> = Vec::new();
    let mut seats: u64 = 0;

    while seats < target && !areas.is_empty() {
        let n = out.len();
        let drawn = redraw(
            || format!("vacancy #{}", n + 1),
            || {
                let area = *rng.weighted(&areas);
                let option = *rng.weighted(&dist.vacancies_in(area, &levels));
                let serving: Vec<usize> = (0..schools.len())
                    .filter(|&i| levels_of(schools[i].school.band).contains(&option.level))
                    .collect();
                let school = *rng.pick(&serving);
                let ict = CORE_CONTENT.contains(&area) && rng.chance_pct(dist.vacancies.ict_pct);
                let bilingual = (dist.vacancies.bilingual_areas.contains(&area)
                    && rng.chance_pct(dist.vacancies.bilingual_pct))
                .then(|| *rng.weighted(&languages));
                let seats = *rng.weighted(&seat_weights);

                let mut posted = vec![SeedVacancy {
                    id: String::new(),
                    school,
                    area,
                    license: parse_license(&option.license).expect("checked at load"),
                    subject: parse_subject(&option.subject).expect("checked at load"),
                    level: option.level,
                    grade_span: dist.levels[&option.level].clone(),
                    setting: if ict {
                        InstructionalSetting::Ict
                    } else {
                        InstructionalSetting::GeneralEd
                    },
                    bilingual,
                    seats,
                    posting_start,
                    posting_end,
                    description: String::new(),
                }];
                if ict {
                    // The SWD co-teacher of the same ICT class.
                    let mut partner = posted[0].clone();
                    partner.area = CertArea::Swd;
                    partner.license =
                        parse_license(&dist.ict_partner[&option.level]).expect("checked at load");
                    partner.bilingual = None;
                    posted.push(partner);
                }
                for (k, v) in posted.iter_mut().enumerate() {
                    v.id = format!(
                        "vac:{}:{:03}",
                        schools[school].school.dbn,
                        per_school[school] + k + 1
                    );
                }
                posted
            },
            |posted| {
                let mut set = rows::RowSet::default();
                for v in posted {
                    set.merge(rows::vacancy(v, &schools[v.school]));
                }
                set
            },
        )?;
        for v in drawn {
            per_school[v.school] += 1;
            seats += u64::from(v.seats);
            out.push(v);
        }
    }

    out.sort_by(|a, b| (a.school, &a.id).cmp(&(b.school, &b.id)));
    Ok(out)
}

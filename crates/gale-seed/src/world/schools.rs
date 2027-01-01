//! Sample the world's schools from the vendored NYC skeleton.

use gale_doe::data::schools as skeleton;

use super::{redraw, SeedConfig, SeedSchool};
use crate::dist::Dist;
use crate::error::SeedError;
use crate::rng::Stream;
use crate::rows;

/// Sample `config.schools` schools (or the default count) without
/// replacement, sorted by DBN.
pub fn draw(
    config: &SeedConfig,
    dist: &Dist,
    rng: &mut Stream,
) -> Result<Vec<SeedSchool>, SeedError> {
    let pool: Vec<_> = skeleton()
        .iter()
        .filter(|s| !dist.schools.exclude_districts.contains(&s.district))
        .collect();

    let wanted = match config.schools {
        Some(n) => n,
        None => config
            .applicants
            .div_ceil(dist.schools.applicants_per_school.max(1))
            .max(dist.schools.min)
            .min(pool.len()),
    };
    if wanted == 0 || wanted > pool.len() {
        return Err(SeedError::SchoolCount {
            requested: wanted,
            available: pool.len(),
        });
    }

    // Partial Fisher-Yates over pool indices.
    let mut idx: Vec<usize> = (0..pool.len()).collect();
    let mut chosen = Vec::with_capacity(wanted);
    for i in 0..wanted {
        let j = i + rng.below(idx.len() - i);
        idx.swap(i, j);
        let school = pool[idx[i]];
        let seeded = redraw(
            || format!("school {}", school.dbn),
            || SeedSchool {
                id: format!("sch:{}", school.dbn),
                school,
                hard_to_staff: school.need_index >= dist.schools.hard_to_staff_need_index,
                need: String::new(),
            },
            rows::school,
        )?;
        chosen.push(seeded);
    }
    chosen.sort_by(|a, b| a.school.dbn.cmp(&b.school.dbn));
    Ok(chosen)
}

//! Linear-time CSR cross-ranking tables.
//!
//! Precomputes exact O(1) receiver-rank lookups for every preference list
//! entry in `O(applicants + employers + total_list_length)` time and
//! `O(total_list_length)` space, without hashing or `O(applicants * employers)`
//! matrices. Validates bounds and strict uniqueness in the same pass.

use crate::error::EngineError;
use crate::instance::{ApplicantId, EmployerId, Instance, UNRANKED};

/// For every slot in `instance.applicant_prefs`, holds the employer's 0-based
/// rank of that applicant (or [`UNRANKED`] if the employer does not list them).
pub(crate) struct EmployerRanksForApplicants {
    pub app_offsets: Vec<usize>,
    pub ranks: Vec<u32>,
}

/// For every slot in `instance.employer_prefs`, holds the applicant's 0-based
/// rank of that employer (or [`UNRANKED`] if the applicant does not list them).
pub(crate) struct ApplicantRanksForEmployers {
    pub emp_offsets: Vec<usize>,
    pub ranks: Vec<u32>,
}

impl EmployerRanksForApplicants {
    pub(crate) fn build(instance: &Instance) -> Result<Self, EngineError> {
        instance.validate_dimensions()?;

        // Pass 1: validate applicant_prefs bounds/duplicates, build app_offsets,
        // and count incoming references per employer.
        let mut app_offsets = Vec::with_capacity(instance.applicants + 1);
        app_offsets.push(0);
        let mut emp_in_degree = vec![0usize; instance.employers];
        let mut seen_emp = vec![UNRANKED; instance.employers];
        let mut total_app_prefs = 0usize;

        for (a_idx, prefs) in instance.applicant_prefs.iter().enumerate() {
            let stamp = a_idx as u32;
            let applicant = ApplicantId::new(stamp);
            for &employer in prefs {
                let e_idx = employer.index();
                if e_idx >= instance.employers {
                    return Err(EngineError::EmployerOutOfRange {
                        applicant,
                        employer,
                        employers: instance.employers,
                    });
                }
                if seen_emp[e_idx] == stamp {
                    return Err(EngineError::DuplicateEmployerPreference {
                        applicant,
                        employer,
                    });
                }
                seen_emp[e_idx] = stamp;
                emp_in_degree[e_idx] += 1;
            }
            total_app_prefs += prefs.len();
            app_offsets.push(total_app_prefs);
        }

        // Prefix sums for CSR grouped by employer.
        let mut by_emp_offsets = Vec::with_capacity(instance.employers + 1);
        let mut acc = 0usize;
        for &deg in &emp_in_degree {
            by_emp_offsets.push(acc);
            acc += deg;
        }
        by_emp_offsets.push(acc);

        // Pass 2: scatter (applicant, flat_slot) into employer buckets.
        let mut cursor = by_emp_offsets[..instance.employers].to_vec();
        let mut by_employer = vec![(ApplicantId::new(0), 0usize); total_app_prefs];
        for (a_idx, prefs) in instance.applicant_prefs.iter().enumerate() {
            let applicant = ApplicantId::new(a_idx as u32);
            let base = app_offsets[a_idx];
            for (k, &employer) in prefs.iter().enumerate() {
                let e_idx = employer.index();
                let pos = cursor[e_idx];
                by_employer[pos] = (applicant, base + k);
                cursor[e_idx] = pos + 1;
            }
        }

        // Pass 3: validate employer_prefs and populate exact ranks via scratch array.
        let mut rank_scratch = vec![UNRANKED; instance.applicants];
        let mut ranks = vec![UNRANKED; total_app_prefs];
        for (e_idx, prefs) in instance.employer_prefs.iter().enumerate() {
            let employer = EmployerId::new(e_idx as u32);
            for (rank, &applicant) in prefs.iter().enumerate() {
                let a_idx = applicant.index();
                if a_idx >= instance.applicants {
                    return Err(EngineError::ApplicantOutOfRange {
                        employer,
                        applicant,
                        applicants: instance.applicants,
                    });
                }
                if rank_scratch[a_idx] != UNRANKED {
                    return Err(EngineError::DuplicateApplicantPreference {
                        employer,
                        applicant,
                    });
                }
                rank_scratch[a_idx] = rank as u32;
            }

            let start = by_emp_offsets[e_idx];
            let end = by_emp_offsets[e_idx + 1];
            for &(applicant, slot) in &by_employer[start..end] {
                ranks[slot] = rank_scratch[applicant.index()];
            }

            for &applicant in prefs {
                rank_scratch[applicant.index()] = UNRANKED;
            }
        }

        Ok(Self { app_offsets, ranks })
    }
}

impl ApplicantRanksForEmployers {
    pub(crate) fn build(instance: &Instance) -> Result<Self, EngineError> {
        instance.validate_dimensions()?;

        // Pass 1: validate employer_prefs bounds/duplicates, build emp_offsets,
        // and count incoming references per applicant.
        let mut emp_offsets = Vec::with_capacity(instance.employers + 1);
        emp_offsets.push(0);
        let mut app_in_degree = vec![0usize; instance.applicants];
        let mut seen_app = vec![UNRANKED; instance.applicants];
        let mut total_emp_prefs = 0usize;

        for (e_idx, prefs) in instance.employer_prefs.iter().enumerate() {
            let stamp = e_idx as u32;
            let employer = EmployerId::new(stamp);
            for &applicant in prefs {
                let a_idx = applicant.index();
                if a_idx >= instance.applicants {
                    return Err(EngineError::ApplicantOutOfRange {
                        employer,
                        applicant,
                        applicants: instance.applicants,
                    });
                }
                if seen_app[a_idx] == stamp {
                    return Err(EngineError::DuplicateApplicantPreference {
                        employer,
                        applicant,
                    });
                }
                seen_app[a_idx] = stamp;
                app_in_degree[a_idx] += 1;
            }
            total_emp_prefs += prefs.len();
            emp_offsets.push(total_emp_prefs);
        }

        // Prefix sums for CSR grouped by applicant.
        let mut by_app_offsets = Vec::with_capacity(instance.applicants + 1);
        let mut acc = 0usize;
        for &deg in &app_in_degree {
            by_app_offsets.push(acc);
            acc += deg;
        }
        by_app_offsets.push(acc);

        // Pass 2: scatter (employer, flat_slot) into applicant buckets.
        let mut cursor = by_app_offsets[..instance.applicants].to_vec();
        let mut by_applicant = vec![(EmployerId::new(0), 0usize); total_emp_prefs];
        for (e_idx, prefs) in instance.employer_prefs.iter().enumerate() {
            let employer = EmployerId::new(e_idx as u32);
            let base = emp_offsets[e_idx];
            for (k, &applicant) in prefs.iter().enumerate() {
                let a_idx = applicant.index();
                let pos = cursor[a_idx];
                by_applicant[pos] = (employer, base + k);
                cursor[a_idx] = pos + 1;
            }
        }

        // Pass 3: validate applicant_prefs and populate exact ranks via scratch array.
        let mut rank_scratch = vec![UNRANKED; instance.employers];
        let mut ranks = vec![UNRANKED; total_emp_prefs];
        for (a_idx, prefs) in instance.applicant_prefs.iter().enumerate() {
            let applicant = ApplicantId::new(a_idx as u32);
            for (rank, &employer) in prefs.iter().enumerate() {
                let e_idx = employer.index();
                if e_idx >= instance.employers {
                    return Err(EngineError::EmployerOutOfRange {
                        applicant,
                        employer,
                        employers: instance.employers,
                    });
                }
                if rank_scratch[e_idx] != UNRANKED {
                    return Err(EngineError::DuplicateEmployerPreference {
                        applicant,
                        employer,
                    });
                }
                rank_scratch[e_idx] = rank as u32;
            }

            let start = by_app_offsets[a_idx];
            let end = by_app_offsets[a_idx + 1];
            for &(employer, slot) in &by_applicant[start..end] {
                ranks[slot] = rank_scratch[employer.index()];
            }

            for &employer in prefs {
                rank_scratch[employer.index()] = UNRANKED;
            }
        }

        Ok(Self { emp_offsets, ranks })
    }
}

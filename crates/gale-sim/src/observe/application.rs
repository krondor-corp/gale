//! Application evidence: a binary choice per teacher and vacancy, applied or
//! not. A robustness check, fitted on its own, never pooled with offers.

use std::collections::BTreeSet;

use super::observations::Observations;
use super::rows::{Event, EventKind};
use super::{Alternative, ObserveError, Observed};
use crate::estimate::ChoiceSituation;
use crate::noise::Side;

/// For every teacher applying in a season: each vacancy open while she was
/// applying (posted by her last application, not closed before her first)
/// that she was eligible for (has a teacher-side feature row), plus every
/// vacancy she applied to; one binary situation each, applied or not.
pub(crate) fn applications(obs: &Observations) -> Result<Vec<Observed>, ObserveError> {
    let applicants: BTreeSet<(u32, i32)> = obs
        .of_kind(EventKind::Application)
        .filter_map(|a| a.teacher.map(|t| (t, a.season)))
        .collect();
    let mut out = Vec::new();
    for (teacher, season) in applicants {
        let applied: Vec<&Event> = obs
            .teacher_events(EventKind::Application, teacher, season)
            .collect();
        let (first, last) = (
            applied[0].occurred_at,
            applied[applied.len() - 1].occurred_at,
        );
        let applied_to: BTreeSet<(u32, Option<&String>)> = applied
            .iter()
            .map(|a| (a.school, a.vacancy.as_ref()))
            .collect();

        let open: BTreeSet<(u32, Option<&String>)> = obs
            .of_kind(EventKind::VacancyOpen)
            .filter(|v| v.season == season && v.occurred_at <= last)
            .filter(|v| {
                !obs.of_kind(EventKind::VacancyClose).any(|c| {
                    c.school == v.school && c.vacancy == v.vacancy && c.occurred_at < first
                })
            })
            .filter(|v| obs.has_features(Side::Teacher, teacher, v.school, season))
            .map(|v| (v.school, v.vacancy.as_ref()))
            .collect();

        for (school, vacancy) in open.union(&applied_to) {
            let x = obs.features(Side::Teacher, teacher, *school, season)?;
            let chosen = applied_to.contains(&(*school, *vacancy)).then_some(0);
            out.push(Observed {
                chooser: teacher,
                season,
                at: last,
                options: vec![Alternative::School(*school)],
                chosen,
                situation: ChoiceSituation::new(&[x.to_vec()], chosen, teacher)?,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::fixtures::*;
    use super::super::{Built, Evidence, FeatureRow};
    use super::*;

    #[test]
    fn alice_applies_to_ps_11_of_the_vacancies_open_and_eligible_while_she_searched() {
        // P.S. 11 and P.S. 42 post in March; P.S. 7's vacancy closed before
        // Alice started, and she is not eligible for P.S. 42's.
        let events = vec![
            opening("ev-0", MAR_1, PS_11, "v-swd", 1),
            opening("ev-1", MAR_1, PS_42, "v-math", 1),
            opening("ev-2", MAR_1, PS_7, "v-ela", 1),
            at_vacancy("ev-3", EventKind::VacancyClose, MAR_15, None, PS_7, "v-ela"),
            at_vacancy(
                "ev-4",
                EventKind::Application,
                APR_1,
                Some(ALICE),
                PS_11,
                "v-swd",
            ),
        ];
        let features: Vec<FeatureRow> = every_teacher_row(&[])
            .into_iter()
            .filter(|f| !(f.teacher == ALICE && f.school == PS_42))
            .collect();
        let obs = Observations::new(JUN_1, 3, events, vec![], features).unwrap();

        let Built::Choices(choices) = obs.build(Evidence::Application).unwrap() else {
            panic!("applications and openings are both there")
        };

        // One binary choice: P.S. 11, applied.
        let [ps_11] = choices.observed.as_slice() else {
            panic!("one eligible open vacancy")
        };
        assert_eq!(ps_11.options, [Alternative::School(PS_11)]);
        assert_eq!(ps_11.chosen, Some(0));
    }

    #[test]
    fn bob_passes_on_ps_42_which_is_a_binary_choice_of_the_outside_option() {
        let events = vec![
            opening("ev-0", MAR_1, PS_11, "v-swd", 1),
            opening("ev-1", MAR_1, PS_42, "v-math", 1),
            at_vacancy(
                "ev-2",
                EventKind::Application,
                APR_1,
                Some(BOB),
                PS_11,
                "v-swd",
            ),
        ];
        let obs = Observations::new(JUN_1, 3, events, vec![], every_teacher_row(&[])).unwrap();

        let Built::Choices(choices) = obs.build(Evidence::Application).unwrap() else {
            panic!("applications and openings are both there")
        };

        let chosen: Vec<(Alternative, Option<usize>)> = choices
            .observed
            .iter()
            .map(|o| (o.options[0], o.chosen))
            .collect();
        assert_eq!(
            chosen,
            [
                (Alternative::School(PS_11), Some(0)),
                (Alternative::School(PS_42), None),
            ]
        );
    }
}

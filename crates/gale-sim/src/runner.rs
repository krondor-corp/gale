//! The Monte Carlo runner: many noisy draws of a world under a policy, each
//! solved both ways, summarized.
//!
//! Each draw is pure: it scores every pair with its own taste noise (see
//! [`crate::noise`]), builds the instance, runs deferred acceptance with each
//! side proposing, checks both matchings for blocking pairs (any is a bug and
//! fails the run), solves for welfare-max unless told to skip it (its
//! blocking pairs are counted as data), measures each matching, and drops
//! the instance. Draws run in parallel
//! on `jobs` threads, and results are reduced in draw-index order, so any
//! `jobs` gives byte-identical results.

use gale_engine::{deferred_acceptance, EmployerId};
use rayon::prelude::*;
use rayon::ThreadPoolBuilder;
use serde::Serialize;

use crate::key::RunKey;
use crate::metrics::{Comparison, SimError, Solver};
use crate::noise::draw_seed;
use crate::pipeline::Utilities;
use crate::policy::Policy;
use crate::summary::ComparisonSummary;
use crate::welfare::WelfareWeights;
use crate::world::World;

/// How to run: which seed, how many draws, on how many threads, whether to
/// solve for welfare-max and how to weigh each side's welfare, and whether
/// to keep every draw's matchings.
#[derive(Debug, Clone, PartialEq)]
pub struct MonteCarlo {
    pub seed: u64,
    /// At least 1.
    pub draws: u32,
    /// Worker threads; 0 means one per CPU. Does not change results.
    pub jobs: usize,
    /// Solve for the welfare-max matching in every draw. At NYC size it
    /// costs about 150 times both deferred-acceptance runs together; without
    /// it the summary and kept draws have no welfare-max, and the
    /// deferred-acceptance results are unchanged. Part of the [`RunKey`].
    pub welfare_max: bool,
    /// How much each side's normalised utility counts in welfare, both in
    /// welfare-max and in every matching's `welfare_normalized`. Part of
    /// the [`RunKey`].
    pub welfare_weights: WelfareWeights,
    /// Keep each draw's matchings in the result (memory grows with
    /// `draws × teachers`).
    pub keep_draws: bool,
}

/// What a run of one policy reports.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Run {
    pub key: RunKey,
    pub summary: ComparisonSummary,
    /// Each draw's matchings, in draw order, if `keep_draws` was set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draws: Option<Vec<DrawMatchings>>,
}

/// Where every teacher went in one draw, by teacher index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DrawMatchings {
    pub draw: u32,
    pub applicant_opt: Vec<Option<EmployerId>>,
    pub school_opt: Vec<Option<EmployerId>>,
    /// `None` if the run skipped welfare-max.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub welfare_max: Option<Vec<Option<EmployerId>>>,
}

/// A baseline and a what-if over the same draws, and the per-draw
/// difference (policy − baseline) between them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PolicyComparison {
    pub baseline: Run,
    pub policy: Run,
    pub delta: ComparisonSummary,
}

/// One policy in one draw.
struct Outcome {
    comparison: Comparison,
    matchings: Option<DrawMatchings>,
}

impl MonteCarlo {
    /// `draws` draws seeded with `seed`, one thread per CPU, welfare-max
    /// solved with weights `1,1`, matchings not kept.
    pub fn new(seed: u64, draws: u32) -> Self {
        Self {
            seed,
            draws,
            jobs: 0,
            welfare_max: true,
            welfare_weights: WelfareWeights::default(),
            keep_draws: false,
        }
    }

    /// Runs `world` under `policy`.
    pub fn run(&self, world: &World, policy: &Policy) -> Result<Run, SimError> {
        let [outcomes] = self.simulate(world, [policy], deferred_acceptance)?;
        self.report(world, policy, outcomes)
    }

    /// Runs `world` under `baseline` and `policy` with the same noise in
    /// each draw, so the difference in a draw comes from the policy alone.
    pub fn compare(
        &self,
        world: &World,
        baseline: &Policy,
        policy: &Policy,
    ) -> Result<PolicyComparison, SimError> {
        let [before, after] = self.simulate(world, [baseline, policy], deferred_acceptance)?;
        let delta = ComparisonSummary::of_deltas(&comparisons(&before), &comparisons(&after))
            .ok_or(SimError::NoDraws)?;
        Ok(PolicyComparison {
            baseline: self.report(world, baseline, before)?,
            policy: self.report(world, policy, after)?,
            delta,
        })
    }

    /// Every draw of `world` under each of `policies`, solved by `solver`:
    /// one list per policy, in draw order.
    fn simulate<const P: usize>(
        &self,
        world: &World,
        policies: [&Policy; P],
        solver: Solver,
    ) -> Result<[Vec<Outcome>; P], SimError> {
        if self.draws == 0 {
            return Err(SimError::NoDraws);
        }
        world.validate()?;
        let pool = ThreadPoolBuilder::new()
            .num_threads(self.jobs)
            .build()
            .map_err(|e| SimError::ThreadPool {
                jobs: self.jobs,
                reason: e.to_string(),
            })?;
        // Collecting keeps draw order; the first failure by draw index wins,
        // whichever thread finished first.
        let draws: Vec<[Result<Outcome, SimError>; P]> = pool.install(|| {
            (0..self.draws)
                .into_par_iter()
                .map(|d| self.draw(world, policies, d, solver))
                .collect()
        });
        let mut by_policy: [Vec<Outcome>; P] =
            std::array::from_fn(|_| Vec::with_capacity(self.draws as usize));
        for (d, draw) in (0..self.draws).zip(draws) {
            for (list, outcome) in by_policy.iter_mut().zip(draw) {
                list.push(outcome.map_err(|e| SimError::Draw {
                    draw: d,
                    source: Box::new(e),
                })?);
            }
        }
        Ok(by_policy)
    }

    /// Draw `d` under each policy, with the same noise for all of them.
    fn draw<const P: usize>(
        &self,
        world: &World,
        policies: [&Policy; P],
        d: u32,
        solver: Solver,
    ) -> [Result<Outcome, SimError>; P] {
        let seed = draw_seed(self.seed, d);
        policies.map(|policy| {
            let utilities = Utilities::drawn(world, policy, seed)?;
            let solved = Comparison::solve(
                world,
                policy,
                &utilities,
                solver,
                self.welfare_max,
                self.welfare_weights,
            )?;
            Ok(Outcome {
                comparison: solved.comparison,
                matchings: self.keep_draws.then(|| DrawMatchings {
                    draw: d,
                    applicant_opt: solved.applicant_opt.applicant_assignments().to_vec(),
                    school_opt: solved.school_opt.applicant_assignments().to_vec(),
                    welfare_max: solved
                        .welfare_max
                        .as_ref()
                        .map(|m| m.applicant_assignments().to_vec()),
                }),
            })
        })
    }

    fn report(
        &self,
        world: &World,
        policy: &Policy,
        outcomes: Vec<Outcome>,
    ) -> Result<Run, SimError> {
        let summary = ComparisonSummary::of(&comparisons(&outcomes)).ok_or(SimError::NoDraws)?;
        Ok(Run {
            key: RunKey::new(world, policy, self),
            summary,
            draws: self
                .keep_draws
                .then(|| outcomes.into_iter().filter_map(|o| o.matchings).collect()),
        })
    }
}

fn comparisons(outcomes: &[Outcome]) -> Vec<Comparison> {
    outcomes.iter().map(|o| o.comparison.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use gale_engine::{EngineError, Instance, Matching, Proposer};

    use crate::world::{Eligibility, Features, PairFeatures, SchoolFeatures, TeacherFeatures};

    /// Alice and Bob; P.S. 11 and P.S. 42, one seat each; everyone acceptable
    /// to everyone, with some taste noise.
    fn alice_bob_ps_11_and_ps_42() -> World {
        let pair = |school| PairFeatures {
            school,
            eligibility: Eligibility::Eligible,
            teacher_value: 1.0,
            school_value: 1.0,
        };
        let teacher = TeacherFeatures {
            excessed: false,
            outside_option: -100.0,
        };
        let school = SchoolFeatures {
            hard_to_staff: false,
            outside_option: -100.0,
        };
        World {
            teachers: vec!["Alice".into(), "Bob".into()],
            schools: vec!["P.S. 11".into(), "P.S. 42".into()],
            seats: vec![1, 1],
            features: Features {
                teachers: vec![teacher, teacher],
                schools: vec![school, school],
                pairs: vec![vec![pair(0), pair(1)], vec![pair(1), pair(0)]],
            },
            taste_noise: 1.0,
        }
    }

    /// Correct when applicants propose; when schools propose, "forgets" to
    /// place anyone, so both seats sit open while Alice and Bob would take
    /// them.
    fn school_proposing_is_broken(
        instance: &Instance,
        proposer: Proposer,
    ) -> Result<Matching, EngineError> {
        match proposer {
            Proposer::Applicants => deferred_acceptance(instance, proposer),
            Proposer::Employers => {
                Matching::from_assignments(instance, vec![None; instance.applicants])
            }
        }
    }

    #[test]
    fn a_broken_solver_that_leaves_blocking_pairs_fails_the_run_at_draw_0() {
        let world = alice_bob_ps_11_and_ps_42();
        let runner = MonteCarlo::new(7, 5);

        let result = runner.simulate(&world, [&Policy::default()], school_proposing_is_broken);

        let Err(SimError::Draw { draw, source }) = result else {
            panic!("an unstable matching must fail the run");
        };
        assert_eq!(draw, 0);
        assert!(matches!(
            *source,
            SimError::UnstableDeferredAcceptance {
                proposer: Proposer::Employers,
                blocking_pairs: 1..,
            }
        ));
    }

    #[test]
    fn the_real_solver_runs_the_same_world_cleanly() {
        let world = alice_bob_ps_11_and_ps_42();
        let run = MonteCarlo::new(7, 5)
            .run(&world, &Policy::default())
            .unwrap();

        // Everyone is acceptable, so every draw places both teachers.
        let a = &run.summary.applicant_opt;
        assert_eq!(a.placed_pct.mean, 100.0);
        assert_eq!(a.blocking_pairs.mean, 0.0);
        assert_eq!(run.summary.school_opt.blocking_pairs.hi, 0.0);
        assert_eq!(run.summary.welfare_max.unwrap().placed_pct.mean, 100.0);
        assert!(run.draws.is_none());
    }

    #[test]
    fn skipping_welfare_max_leaves_it_out_of_the_summary_and_the_kept_draws() {
        let world = alice_bob_ps_11_and_ps_42();
        let runner = MonteCarlo {
            welfare_max: false,
            keep_draws: true,
            ..MonteCarlo::new(7, 5)
        };

        let run = runner.run(&world, &Policy::default()).unwrap();

        assert!(run.summary.welfare_max.is_none());
        assert!(!run.key.welfare_max);
        let draws = run.draws.unwrap();
        assert_eq!(draws.len(), 5);
        assert!(draws.iter().all(|d| d.welfare_max.is_none()));
    }

    #[test]
    fn zero_draws_is_an_error_not_an_empty_summary() {
        let world = alice_bob_ps_11_and_ps_42();
        assert_eq!(
            MonteCarlo::new(7, 0).run(&world, &Policy::default()),
            Err(SimError::NoDraws)
        );
    }
}

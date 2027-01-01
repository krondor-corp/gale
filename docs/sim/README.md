# Preliminary simulations

First look at what gale's matching does on NYC-shaped data. **Simulated**: synthetic applicants, the real NYC school list from `data/nyc/schools.csv` (2019–21), and the prototype's rough rules, not `gale-doe`'s. Numbers are illustrative, not findings.

The setup: 500 applicants, about 100 schools sampled from the real list, about 0.8 seats per applicant, 200 random trials. Eligibility is a hard filter (clearance, valid certificate, license area, grade band). Applicants prefer their home borough and the right grade band, and mildly avoid hard-to-staff schools. Schools prefer experience, the bilingual extension, and excessed teachers. Many-to-one deferred acceptance, both sides proposing; every matching checked for blocking pairs (none, in every trial).

![Fill rate by license area](fill-by-area.svg)

Bilingual and TESOL seats fill least: few applicants hold those licenses. (SWD 7–12 fills well here only because the prototype's demand weights for it are low; gale-seed's distributions fix that.)

![Placed by status](placed-by-status.svg)

New hires are placed least: they rank low on experience, and expired Initial certificates and missing clearance only hit them. About 18% of all applicants are eligible for nothing.

![Fill rate by borough](fill-by-borough.svg)

![Hard-to-staff incentive](policy-hts-incentive.svg)

A policy what-if: add an incentive to hard-to-staff schools in applicants' scores. At about 1 it cancels the default aversion; past that, hard-to-staff fill goes from 77% to 98%, and other schools drop from 87% to 80%. Total placements barely move: the incentive redistributes teachers more than it adds them.

Applicant-proposing and school-proposing agree for 99% of applicants: with short, correlated lists there is almost no room between the two stable extremes.

## Survival baseline

`gale_sim::survival` is the baseline the structural churn model (choice model plus deferred acceptance over parameter draws) is judged against in the back-test. It is optional to run, since exits may not be in the data, but it is tested on synthetic data.

- Input: in-memory `PersonPeriod` rows, one per teacher per year at a school (one period per hiring season): teacher, tenure, covariates (such as tenure, experience, school features, borough, prior transfers), and whether they left the school (moved or left). A censored teacher just has no row with `left`. Building rows from the store is the back-test's job.
- `DiscreteHazard`: logistic regression of leaving on the covariates plus an intercept, fitted by the conditional logit's Newton–Raphson (`estimate::maximize`, through the same fit that gives the plain and teacher-clustered covariance) into an `Estimate`. `FittedHazard::predict` scores a teacher's probability of leaving in the next period.
- `KaplanMeier`: the floor, the leaving rate by tenure alone (`predict`), with the survivor function (`survival`) and life table. A tenure with no rows takes the nearest observed tenure below it.

Its tests recover a planted hazard over 200 replications of 4,000 teachers (coverage of the 95% interval within 90–99%, bias under 2 Monte Carlo standard errors) and check Kaplan–Meier against a hand-computed life table.

## Monte Carlo runner

`gale_sim::MonteCarlo` is the workspace version of the trials loop above. Given `(world, policy, seed, draws)`:

- Draw `d` has seed `draw_seed(seed, d)` (SplitMix64). The Gumbel taste noise on a pair is ChaCha8 keyed by `(draw seed, teacher, school, side)`, scaled by `World::taste_noise`. It is a function of the pair alone: it doesn't change with list order, with which other pairs exist, or with the policy. A baseline and a what-if therefore see the same noise (common random numbers), and `compare` reports per-draw deltas.
- Each draw scores pairs, filters eligibility and outside options, builds the instance, runs deferred acceptance with each side proposing, rebuilds each matching with `Matching::from_assignments`, and checks it with `is_stable`. A blocking pair is a bug and fails the run. It then solves for the welfare-max matching (`gale_sim::welfare`, exact min-cost flow), whose blocking pairs are counted as a result, never an error. Only metrics are kept (the matchings too with `keep_draws`).
- `MonteCarlo::welfare_max` (default `true`) can turn the solver off. Then no draw runs it, `ComparisonSummary::welfare_max` and each kept draw's `welfare_max` are `None` (left out of the JSON), and both DA summaries and matchings are byte-identical to a run with it on: the DA matchings' `welfare_normalized` needs only the objective's normalisation, not its solution. Whether it ran is in the `RunKey`, so the two are different runs of the same world and policy.
- Draws run in parallel on `jobs` threads. Results are reduced in draw order with sequential sums, so any `jobs` gives byte-identical results.
- Results are a `MetricsSummary` per matching (placed %, HTS fill, other fill, raw welfare, `welfare_normalized` (the welfare-max objective: each side at unit variance over acceptable pairs, weighted by `MonteCarlo::welfare_weights` (default `1,1`), so welfare-max is never below a DA matching on it), blocking pairs, teachers who differ from applicant-optimal), each as a mean with a 95% interval (± 1.96 standard errors), keyed by `RunKey` (`world_hash`, `policy_id`, seed, draws, `welfare_max`, `welfare_weights`, engine version).

### Benchmark

`make bench` (`crates/gale-sim/benches/monte_carlo.rs`): a synthetic market of 70,000 teachers, 1,800 schools and 20 candidate schools per teacher (1.4M pairs), with `hts_bonus = 1.0`. It ran on a box limited to 2 CPUs (cgroup quota), release build, Criterion's median of 10 samples:

| Run | Welfare-max | Time |
|-----|-------------|------|
| 1 draw, 1 job | off | 0.56 s |
| 24 draws, default jobs (2 here) | off | 6.4 s |
| 1 draw, 1 job | on | 44 s |

Without welfare-max, a draw is taste noise (2.8M ChaCha8 keyings), scoring, ranking, both DA runs, both stability checks, the welfare objective's normalisation (for `welfare_normalized`) and metrics. Time scales with available cores: with 2 CPUs, 24 draws take about 24 × 0.56 / 2 s. Each draw in flight adds about 100 MB (measured before welfare-max: 86 MB for the world alone, 187 MB for one draw, 900 MB for 16 draws on 8 jobs), so memory grows with `jobs`, not with `draws`.

With welfare-max on, the solver is nearly all of the draw: about 44 s of it, against about 0.4 s for both DA runs together. It routes one teacher at a time along a shortest augmenting path, so it costs what those searches touch, and in a crowded market they grow with its size. Earlier timings on the same synthetic markets (one draw, one job, release, 2 CPUs) put the whole draw at 0.11 s for 2,000 teachers, 1.0 s for 8,000, 6.2 s for 20,000 and about 65 s for 70,000. For NYC-scale sweeps that don't need it, set `welfare_max: false`.

## `gale sim run` and `gale sim show`

The CLI runs the Monte Carlo runner on the graph. On a `gale seed world --seed 42 --applicants 500` world ingested as of June 1:

```
$ gale sim run --policy hts-incentive.toml --baseline default.toml --draws 50 --seed 7
run 1  policy=hts-incentive  baseline=default  draws=50  seed=7  as-of=2026-06-01T09:00:00.000000000Z (r3)  500 applicants, 337 vacancies, 400 seats
                       applicant-opt  school-opt  welfare-max
placed                 61.2%          61.2%       61.8%
hard-to-staff fill     79.9%          79.9%       79.6%
other fill             73.9%          73.9%       75.5%
welfare (sum utility)  1.000          1.000       1.201       (normalized, applicant-opt = 1)
blocking pairs (mean)  0              0           530.5
applicants who differ  -              2.3%        45.2%       (vs applicant-opt)
baseline delta (placed, hts fill): +0.2pp, +8.4pp   (95% over draws: [+0.1,+0.4], [+7.9,+8.9])
```

- **Policy files** are GALE-6 match policies (`crates/gale-match/policy/doe.toml`; keys left out keep the DOE default) plus an optional `[sim]` table: `hts_bonus` (utility a teacher gains at a hard-to-staff vacancy, default 0) and `taste_noise` (the Gumbel scale, default 1, the logit scale the match weights are on). `[school] excessed_priority` is the simulation's excessed priority.
- **The world** (`gale_match::sim::world_of`) is the market at the pin (`--as-of`, default the latest revision). Its employers are vacancies, as in `gale match`: eligibility (`gale_doe::eligible` on the pin's date) is per vacancy, and a vacancy is hard-to-staff when its school is. Each applicant's pairs are its top `DEFAULT_LIST_LEN` (20) eligible vacancies by its score, so the world stays sparse. Values are both sides' policy scores; nobody has an outside option. Certification-extension rulings (`cert_rule.*`) do not apply: `gale-doe`'s eligibility is already final.
- **A baseline** runs on the same draws (common random numbers), so it must score pairs the same way: same match weights and taste noise. Only `[sim] hts_bonus` and `[school] excessed_priority` may differ; otherwise the run fails.
- **Welfare** is `welfare_normalized`: `--welfare-weights a,s` (default `1,1`) weighs each side after scaling it to unit variance over acceptable pairs. The table shows it relative to applicant-optimal.
- **Saving** (unless `--no-save`): both policy files verbatim (`sim_policy`, de-duplicated), the run (`sim_run`: pin `as_of`/`as_of_revision`, seed, draws, world hash, engine version, and in `params_json` the `gale_sim` policy ids, welfare weights, world size and embedder), one `sim_result` row per matching and metric (`placed_pct`, …; the baseline's prefixed `baseline.`, per-draw differences `delta.`), and with `--keep-draws` every draw's three matchings of the policy in `sim_draw` (per teacher a little-endian `u32` vacancy index, `u32::MAX` unplaced).
- **`gale sim show <run>`** rebuilds the report from those rows: its `--plain` JSON equals the run's. **`--replay`** re-reads the stored pin and policy files, fails if the world no longer hashes the same, reruns on `--jobs` threads and fails unless every stored number (compared as bits) and kept draw is the same.

## `gale sim sweep` and `gale sim compare`

A sweep is the prototype's HTS chart on the graph. On the same 500-applicant world:

```
$ gale sim sweep --policy default.toml --param hts_bonus=0:4:0.5 --draws 100 --seed 7 --out sweep.csv
sweep 1  policy=default  draws=100  seed=7  as-of=2026-06-01T09:00:00.000000000Z (r3)  500 applicants, 337 vacancies, 400 seats; applicant-optimal
hts_bonus  hts_fill  other_fill  placed
0.0        71.6%     80.0%       61.0%
0.5        74.3%     78.2%       61.2%
1.0        77.1%     76.1%       61.2%
1.5        79.8%     74.1%       61.3%
2.0        81.9%     72.5%       61.3%
2.5        83.7%     71.2%       61.3%
3.0        85.1%     70.2%       61.4%
3.5        86.0%     69.5%       61.4%
4.0        86.7%     68.9%       61.4%
```

The shape is the prototype's: hard-to-staff fill rises with the bonus, other schools' fill falls, and placements barely move. The levels differ: `gale seed`'s applicants are eligible for fewer seats than the prototype's (so about 61% are placed, not 91%), and the DOE default's HTS aversion is `hts = -0.6` on top of the need-index weight. `gale-match`'s `tests/sim_sweep.rs` asserts the shape on a seeded 300-applicant world: HTS fill never falls and other fill never rises from one point to the next, each moves by more than 10 and 5 points from 0 to 4, and placed stays within 2 points.

- **`--param name=start:stop:step`** sweeps a knob over a range, both ends included (`hts_bonus=0:4:0.5` is nine points); **`name=a,b,…`** over a list (`excessed_priority=none,first`, `hts_bonus=0,1.5`). Names are `gale_sim::Override` keys: `hts_bonus`, `excessed_priority`, `cert_rule.<rule>`. Repeat `--param` for a grid: the cartesian product, the first parameter varying slowest, at most 1,000 points. Each point overrides the base policy's knobs (`[sim] hts_bonus`, `[school] excessed_priority`); its match weights make the world, which every point shares.
- **Common random numbers**: every point runs with the same seed, so the same taste noise on every pair; points differ by the policy alone (`MonteCarlo::sweep`, whose points are byte-identical to runs of each point's policy).
- **Welfare-max** is off unless `--welfare-max`: a sweep is many runs, and the table shows the applicant-optimal matching's fill rates.
- **`--out f.csv`** writes one row per grid point after a header: each parameter, then per matching (`applicant_opt`, `school_opt`, and `welfare_max` if solved) and metric its mean and 95% interval (`applicant_opt.hts_fill_pct`, `applicant_opt.hts_fill_pct.lo`, `applicant_opt.hts_fill_pct.hi`, …). `--plain` prints the whole report as JSON: `params` and per point its levels, `gale_sim` policy id and summary.
- **Saving** (unless `--no-save`): the base policy file (`sim_policy`), one `sim_run` of kind `sweep` (pin, seed, draws, world hash, engine version, and in `params_json` the `--param`s and each point's levels and policy id), and each point's metrics as `sim_result` rows in group (`grp`) `hts_bonus=0.5[,excessed_priority=first]`. `gale sim show <sweep>` rebuilds the table from them; `--replay` is for runs only.

`gale sim compare <a> <b>` says who a policy moves. Both runs must have kept their draws (`gale sim run --keep-draws`) and be of the same world, so indices name the same applicants and vacancies; with the same seed their draws share noise. Draw `d` of `a` is diffed against draw `d` of `b` with `gale_engine::diff` (moved, gained, lost, unchanged), on `--matching` (default `applicant-opt`):

```
$ gale sim compare 2 3
run 2 (default) → run 3 (hts-incentive)  applicant_opt  10 draws, same seed
per draw: 85.3 moved, 8.3 gained, 7.7 lost, 398.7 unchanged  (of 500 applicants)
applicant       moved  gained  lost  placed a  placed b  usual a → usual b
app:00291       9      0       0     10/10     10/10     vac:06M366:001 → vac:10X023:005
…
vacancy         hts  seats  filled a  filled b  arrivals  departures
vac:15K698:001  yes  2      1.10      1.80      1.00      0.30
…
```

Applicants are listed by the draws they changed in (the text shows 20, `--plain` all), with their most frequent vacancy in each run; vacancies by the change in mean seats filled, with mean arrivals and departures per draw. The world is re-read from `a`'s pin to name them, and must still hash as stored. `tests/sim_sweep.rs` compares the planted `excessed-priority` scenario under `excessed_priority = "none"` and `"first"` (no taste noise): Bob holds P.S. 11's seat in every draw of the first, Alice, as `expect.json` plants, in every draw of the second.

## Reproduce

```bash
cargo build --release --manifest-path docs/sim/prototype/Cargo.toml
B=docs/sim/prototype/target/release/gale-sim S=data/nyc/schools.csv
$B --schools $S --seed 7 --verbose                  # one 50-person world, every assignment
$B --schools $S --n 500 --trials 200 --dump > base.jsonl
for h in 0 0.5 1 1.5 2 2.5 3 3.5 4; do $B --schools $S --n 500 --trials 100 --hts-bonus $h --dump | grep '"vac"' | sed "s/^{/{\"bonus\":$h,/"; done > sweep.jsonl
python3 docs/sim/make_charts.py docs/sim            # reads base.jsonl and sweep.jsonl from the current directory
```

The site's simulator (`crates/gale-wasm`, `make site`) ports this generator and runs the real `gale-engine` on it in the browser.

`prototype/` is a throwaway one-file stand-in until `gale seed` and `gale match` land (GALE-6, GALE-8); it is not part of the workspace.

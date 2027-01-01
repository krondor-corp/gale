# Project Guide

gale: a Rust matching engine and CLI. It runs Gale–Shapley (deferred acceptance) over a continually updated knowledge graph of applicant and employer traits, kept in SQLite, and is modeled on NYC DOE teacher hiring.

## Quick Reference

Required tools: cargo (stable), make.

```bash
make check                    # Quality gate: fmt-check + clippy -D warnings + cargo check (CI)
make test                     # Run all tests
make bench                    # Run Criterion benchmarks
make build                    # cargo build --workspace
make fmt                      # Format code
make lint                     # Clippy, warnings are errors
make refresh-data             # Re-fetch and rebuild vendored CSVs in data/
make ref-fixtures             # Regenerate the statsmodels logit fixture (dev-only, needs uv)
make site                     # Build the GitHub Pages site (wasm + static files) into site/dist
make site-serve               # Serve site/dist at http://localhost:8000
make site-check               # Check the wasm build against the native fixed-seed fixture
make install-dev              # Symlink ~/.cargo/bin/gale to the debug build
make install                  # Release install into ~/.cargo/bin
make uninstall                # Remove ~/.cargo/bin/gale
make help                     # Every target
cargo run --bin gale -- --help # Run the CLI
```

## Project Structure

```
crates/
├── gale-cli/      # The `gale` binary: clap args, Op pattern, ui, --plain JSON
├── gale-engine/   # Pure Gale–Shapley (deferred acceptance) matching. No IO
├── gale-match/    # Preferences from the graph, engine runs pinned to a revision, stored runs, explain, diff
├── gale-semantic/ # Semantic embeddings (`sqlite-vec`), embedders, semantic + graph similarity
├── gale-sim/      # Pure policy what-ifs: World + PolicyDelta → engine Instance, metrics, Monte Carlo, welfare-max; conditional logit estimator. No IO
├── gale-store/    # SQLite knowledge graph of applicant and employer traits
├── gale-doe/      # Domain: NYC DOE teacher hiring (applicants, schools, traits)
├── gale-seed/     # Deterministic mock NYC hiring worlds (`gale seed world`), their hiring-calendar feed (`gale seed feed`) and planted scenarios (`gale seed scenario`)
└── gale-wasm/     # The site's simulator: synthetic NYC world + gale-engine, for wasm32

data/              # Vendored NYC school skeleton, NYSED certificate titles, NYSED staffing/turnover + DBN crosswalk (+ SOURCES.md), seed distributions and hiring calendar
scripts/           # Utility scripts, run with uv (`uv run scripts/…`): `refresh-data.py` + `nysed_staff.py` (refresh needs `mdb-export` from mdbtools), `ref_logit.py`
docs/              # Contributor/agent documentation
site/              # GitHub Pages site: static files in src/, built into dist/ by `make site`
```

`gale-store` implements the time-versioned SQLite trait graph (valid-time `GraphSnapshot::at` reads, and bitemporal `GraphSnapshot::known_at(valid_ts, revision)` reads of what was known at a revision) and JSONL ingest (with an optional domain-agnostic `IngestValidator` hook). `gale-semantic` adds `sqlite-vec` embeddings over free-text traits (deterministic hash embedder by default; local `fastembed` behind `--features fastembed`) and graph-derived Jaccard similarity. `gale-engine` implements pure many-to-one deferred acceptance with stability checks and diffs. `gale-doe` models the NYC DOE teacher-hiring domain: vendored NYC schools and NYSED certificate titles (`gale_doe::data`), typed applicants/schools/vacancies/preferences, data-driven hard eligibility rules (`data/doe/license_rules.csv`, `gale_doe::eligible`), and the `DoeSchema` validator for `gale ingest --schema doe`. `gale-sim` is the pure simulation layer (depends on `gale-engine` only; no IO, no clock, seeds always passed in): a `World` of teachers, schools, seats and features plus a `Policy` with typed `PolicyDelta` overrides (`hts_bonus = 1.5`, `excessed_priority = "first"`, `cert_rule.swd_7_12 = "allow-extension"`) becomes an engine `Instance` (utilities `u_ij`/`v_ji`, eligibility as a hard filter, outside options), and `Comparison::run` reports `Metrics` for teacher- and school-proposing matchings. `gale-wasm` ports the `docs/sim/prototype` generator (synthetic applicants, real schools embedded from `data/nyc/schools.csv`), runs the real `gale-engine` on it, and exports `simulate(params)` through `wasm-bindgen`; it depends only on `gale-engine`, because `gale-store`'s bundled SQLite does not build for `wasm32`. Its fixed-seed numbers live in `crates/gale-wasm/tests/fixed_seed.json`, checked natively by `make test` and in wasm by `make site-check`. `gale_sim::estimate` recovers preferences from revealed choices: a conditional logit (McFadden) with an outside option over in-memory `ChoiceSituation`s (exploded logit for multi-seat school hires), fitted by a reusable Newton–Raphson (`maximize` over any `Objective`) into an `Estimate` (`beta_hat`, `Sigma_hat`, clustered covariance, log-likelihood, convergence, choice-set definition, feature names and hash). Its test fixture `crates/gale-sim/tests/fixtures/ref_logit.json` comes from statsmodels via `make ref-fixtures` (uv; never run by `make test`). `gale-store` implements the time-versioned SQLite trait graph and JSONL ingest (with an optional domain-agnostic `IngestValidator` hook). `gale-seed` generates deterministic mock worlds: schools sampled from the skeleton (with coordinates, enrolment and Economic Need Index), vacancies weighted toward SWD, bilingual and STEM, applicants drawn from `data/seed/dist.toml`, and template statements. One ChaCha8 stream per purpose seeded from `(seed, name)`, sequential ids, sorted output and dates from `--asof` make the output byte-identical per seed; a committed hash test guards it. It also writes `truth.json`, the planted utility coefficients, whose feature names are defined in `gale_seed::features`. `gale_seed::feed` replays a written world (`load_world` regenerates it from `manifest.json` and refuses one whose files differ) through the hiring calendar in `data/seed/calendar.toml` (certificates, expiries and withdrawals all year; postings ramping March–May; June excessing; the Open Market window and hiring days June–August; late postings, hiring and resignations September–October): one `<date>.jsonl` ingest file and one `<date>.history.jsonl` history file per day, plus `feed.json`, from its own `feed` streams and no clock. On a hiring day a caller-supplied `Matcher` (the CLI's is `gale_match::Scratch`, an in-memory store ingested, embedded and matched with `gale_match::dry_run`, which stores no run) matches the previous day's graph; every pair is an offer, each teacher accepts one, stays or takes the outside option by the planted teacher utility plus Gumbel noise, and accepted offers become hires (seat filled, `employed_at`, `seeking: false`). `gale_doe::Market::from_snapshot` leaves out applicants with `seeking: false`. `gale_seed::scenarios` holds the planted scenarios, one file each in `crates/gale-seed/src/scenarios/`: 5–22 hand-written ingest rows, an `expect.json` (as-of, who is matched where, who is not, ineligible pairs with a `gale_doe::Reason` kind, open vacancies with their `OpenReason`, stability) and a `truth.json` of the planted ranked lists (`teacher_prefs`, `school_prefs`); `gale-match`'s `tests/scenarios.rs` is the golden test that matches each from either side and checks all three. A `World` lists only each teacher's candidate schools (sparse pairs), so NYC-sized markets fit. `MonteCarlo::run`/`compare` repeat this over seeded draws with Gumbel taste noise (`World::taste_noise`) keyed by `(draw seed, i, j, side)`, so noise does not depend on list order and a baseline and a what-if share it; draws run on `rayon` and are reduced in draw order, so any `jobs` gives byte-identical results; a blocking pair in either DA matching fails the run; results are `MetricsSummary` (mean, 95% interval) plus per-draw deltas, keyed by `RunKey` (`world_hash`, `policy_id`, seed, draws, engine version). See `docs/sim/README.md`. Migration 0002 adds the simulation tables `sim_policy`, `sim_run`, `sim_result` and `sim_draw` to the same `gale.db`, so runs join against the graph by `as_of`/`as_of_revision`; the store keeps them opaque (policy TOML and run params as text, draw assignments as a BLOB) behind the `SimPolicy` (de-duplicated by SHA-256), `SimRun`, `SimResult` and `SimDraw` models, with `CHECK`s on run `kind` and `matching`. `gale_sim::survival` is the churn baseline the structural model is judged against: over in-memory `PersonPeriod` rows (one per teacher per year at a school; outcome: left the school), a discrete-time hazard `DiscreteHazard` (logistic regression with an intercept, fitted through the same `fit_objective`/`maximize` Newton path as the conditional logit, so there is a single Newton implementation) and `KaplanMeier` by tenure as the floor; both predict the probability of leaving in the next period in `[0, 1]`. Migration 0003 adds `hist_event`, dated immutable hiring events (`vacancy_open`, `vacancy_close`, `application`, `offer`, `offer_response`, `hire`, `transfer`, `exit`) about existing teacher and school nodes: `ingest_history_reader` loads a JSONL file as one revision, idempotent on the event `external_id` (a changed event is an error; corrections are new events with `payload.supersedes`), `HistEvent::list_known_at(valid_ts, revision)` is its bitemporal read, and `HistCoverage` counts events per kind; `gale_doe::history` says what a missing kind rules out. See `docs/history.md`. no IO, no clock, seeds always passed in): a `World` of teachers, schools, seats and features plus a `Policy` with typed `PolicyDelta` overrides (`hts_bonus = 1.5`, `excessed_priority = "first"`, `cert_rule.swd_7_12 = "allow-extension"`) becomes an engine `Instance` (utilities `u_ij`/`v_ji`, eligibility as a hard filter, outside options), and `Comparison::run` reports `Metrics` for teacher- and school-proposing matchings and the welfare-max matching. `gale_sim::welfare` computes welfare-max exactly: `WelfareObjective` normalises each side's utilities to unit variance over acceptable pairs, weights them (`WelfareWeights`, default `1,1`), and `solve` runs successive-shortest-path min-cost flow on integer costs (`COST_SCALE` = 10^6) into a `Matching` plus its welfare; its blocking pairs are data, not errors (in `Comparison` and in every Monte Carlo draw). `Metrics` carries both the raw `welfare` and `welfare_normalized`, the solver's own objective, so welfare-max never scores below a DA matching on the latter. Its tests check it against brute force, `pathfinding`'s Hungarian algorithm (dev-only) and both deferred-acceptance matchings. `gale_sim::observe` turns those events into choice situations: `Observations::new(t, R_t, events, employment, features)` over in-memory rows rejects any event, employment or feature row that happened after `t` or was learned after revision `R_t` (the leakage guard), drops events a correction (`supersedes`) replaces, and `build(Evidence)` makes the offer-response (offers held + stay + outside), application (binary per teacher and open eligible vacancy, a robustness check), hire (applicant pool at each hire, exploded for multi-seat vacancies) and transfer/exit (offers held + stay + outside; school-initiated exits left out) situations, or `Built::Missing` with the kinds it lacks. Each evidence's `choice_set()` records how its sets were drawn and the identification caveat (teacher coefficients come from choices among offers, not all vacancies), and `Choices::logit` stores it on the fit. `gale_doe::observe` reads stored `HistEvent`s as those rows (dense `Roster` indices, `season_of` for the September–August hiring season, offer outcomes, `payload.by`/`seats`/`supersedes`) and `gale_doe::observe::gaps_of` says what a missing kind rules out. results are `MetricsSummary` (mean, 95% interval) plus per-draw deltas, keyed by `RunKey` (`world_hash`, `policy_id`, seed, draws, `welfare_max`, engine version). `MonteCarlo::welfare_max` (default `true`) can skip the welfare-max solver, 44 s of a 44.6 s draw at NYC size (see `docs/sim/README.md`); then the summary's and kept draws' `welfare_max` are `None` and the DA results are byte-identical to a run with it. `gale-doe` models the NYC DOE teacher-hiring domain: vendored NYC schools and NYSED certificate titles (`gale_doe::data`), typed applicants/schools/vacancies/preferences, data-driven hard eligibility rules (`data/doe/license_rules.csv`, `gale_doe::eligible`), and the `DoeSchema` validator for `gale ingest --schema doe`; `gale_doe::Market::from_snapshot` reads typed applicants, schools and vacancies back out of a graph snapshot (leniently: missing hard-rule traits take conservative values, unreadable nodes are left out and reported as `MarketIssue`s), and `ApplicantPreference`/`SchoolPreference::is_met_by` say when a typed preference is met. `gale-match` ties it together: a run is pinned to a store revision and the valid time it reads at (`Pin`, from `--as-of`; that valid time is also the hiring date the eligibility rules are checked on) and reads `GraphSnapshot::known_at`; each applicant and each vacancy filters the other side by `gale_doe::eligible`, scores the rest by a weighted sum of typed-trait preferences, graph features and similarity (`Signals`: Jaccard over typed neighbours, embedding cosine) under a TOML `MatchPolicy` (DOE default `crates/gale-match/policy/doe.toml`; excessed teachers first), ranks schools' exact ties by seniority in the vacancy's license area (`tiebreak = "seniority"`) and then a seeded lottery, and truncates to `--list-len`; a run's summary lists each vacancy left open and why (`no_eligible`, `unclaimed`); `run_match` runs `gale-engine` with a trace, checks stability and stores the run (header, participants, both sides' lists with score parts, trace) in `match_*` tables of the same SQLite file, with their own `match_schema_migrations`; `explain` replays the trace (who rejected whom, for whom) and recomputes eligibility reasons at the pin; `diff_runs` compares the two pinned graphs and links each move to plausible trait changes (own, vacancies, schools, rivals, chains of rivals). excessed teachers first), ranks with a seeded lottery for exact ties, and truncates to `--list-len`; `gale_match::sim` runs simulations on the graph: a `SimPolicyFile` is a match policy plus an optional `[sim]` table (`hts_bonus`, `taste_noise`); `world_of` turns the pinned market into a `gale_sim::World` (vacancies as employers, each applicant's top `DEFAULT_LIST_LEN` eligible vacancies as its pairs, both sides' policy scores as values, no outside options); `run_sim` runs `MonteCarlo` under the policy (and a baseline, which must give the same world) and stores the run (`sim_policy`, `sim_run` with its pin, `sim_result` per matching and metric, `sim_draw` with `keep_draws`); `show_sim` rebuilds the report from those rows and `replay_sim` reruns and compares them bit for bit. `MonteCarlo::welfare_weights` (parsed from `a,s`) weighs each side's normalised utility and is part of the `RunKey`.

## CLI

- `gale version` — version and build info
- `gale db path` — where the database lives: `$GALE_HOME/gale.db`, `GALE_HOME` defaulting to `~/.gale`
- `gale db init` — create `$GALE_HOME/gale.db`, enable WAL mode, and run append-only migrations
- `gale ingest <file.jsonl> [--schema doe]` — ingest nodes, edges, and attributes as one revision, idempotent on `external_id`, optionally validated against the NYC DOE vocabulary
- `gale trait set|unset|show <node> …` — set, close, or inspect edge traits and scalar attributes on a node
- `gale graph show <node> [--as-of <ts>]` — inspect a node's attributes and neighborhood (current or as of a timestamp)
- `gale embed [--all|--since <rev>]` — embed free-text node attributes into `sqlite-vec` (preserving historical vectors for as-of queries)
- `gale similar <node> [--kind vacancy] [-k 10]` — find similar nodes by semantic embeddings and shared typed graph neighbors
- `gale history ingest <file.jsonl> [--source S] [--at TS]` — load dated hiring events as one revision, idempotent on the event `external_id`
- `gale history check` — event counts and date ranges per kind, and what the missing kinds rule out
- `gale seed world --seed N --applicants N [--schools M] [--asof DATE] --out DIR` — write a deterministic mock NYC hiring world (`applicants.jsonl`, `schools.jsonl`, `vacancies.jsonl`, `truth.json`, `manifest.json`)
- `gale seed feed --seed N --from DATE --to DATE --world DIR --out DIR` — replay that world through the hiring calendar: `<date>.jsonl` and `<date>.history.jsonl` per day, and `feed.json`, with hires made by the matcher on the previous day's graph
- `gale seed scenario <name> --out DIR` / `gale seed scenario --list` — write a planted scenario with a known right answer (`ingest.jsonl`, `expect.json`, `truth.json`), or list them
- `gale match [--as-of <ts|rev>] [--proposer applicants|employers] [--policy f] [--seed n] [--list-len n]` — build preferences from the graph, run deferred acceptance, store and summarize the run (policy: `--policy`, else `$GALE_HOME/gale.toml`, else the DOE default)
- `gale runs list|show <id>` — stored runs, and one run's summary and assignments
- `gale explain <run> <applicant|vacancy>` — a participant's ranked list with scores, eligibility reasons, proposals and who rejected them for whom
- `gale diff <run-a> <run-b>` — who moved between two runs and which trait changes plausibly caused it
- `gale watch [--interval secs] [--max-changes n]` — re-run and diff whenever the store revision moves (streams through `ui::Emitter`)
- `gale sim run --policy f [--baseline f] [--as-of <ts|rev>] [--draws N] [--seed S] [--jobs N] [--welfare-weights a,s] [--save|--no-save] [--keep-draws]` — Monte Carlo over the pinned market: applicant-optimal, school-optimal and welfare-max per draw, against a baseline on the same draws; saved in `sim_*` tables
- `gale sim show <run> [--replay] [--jobs N]` — a saved simulation run; `--replay` reruns it from the stored pin, policies, seed and draws and fails unless every result (and kept draw) is bit-for-bit the stored one
- `--plain` (global) — print the op's output as JSON instead of the styled text

## Documentation

- `docs/doe.md` — NYC DOE teacher-hiring model, eligibility rules table, `--schema doe` vocabulary, sources and assumptions
- `docs/ingest.md` — JSONL ingest record format and revision/idempotency semantics
- `docs/walkthrough.md` — seed → ingest → embed → match → change a trait → watch/diff, then seed → feed → watch over a hiring year
- `docs/history.md` — hiring-history event format, kinds, rules (idempotency, corrections, known-at reads) and `gale history check`
- `docs/patterns/` — Cross-cutting conventions, CLI boundaries, success criteria
  - `docs/patterns/cli.md` — the Op pattern: read before adding a command
  - `docs/patterns/conventions.md` — errors, crate boundaries, tests, models
  - `docs/patterns/success-criteria.md` — what "done" means

## Constraints

1. **All CI checks must pass** before creating a PR:
   - `make check` — formatted, no clippy warnings, compiles
   - `make test` — all tests pass
2. **Follow existing patterns** — match style of existing code (see `docs/patterns/conventions.md`)
3. **Write tests** — unit tests in `#[cfg(test)]` modules, integration tests in `tests/`
4. **Tests must read like stories** — named actors (Alice, Bob; P.S. 11), scenario-based names, clear section comments
5. **Update docs** — keep `docs/`, this file and `README.md` in sync with code changes
6. **Op pattern for CLI** — commands return typed data, never print; formatting in Display impls (long-running ops stream typed items through `ui::Emitter`; see `docs/patterns/cli.md`)
7. **Keep the engine pure** — `gale-engine` does no IO
8. **Module per responsibility** — split files > 200 lines with distinct sections

## Do Not

- Push to main directly — create a PR
- Skip clippy warnings — fix them
- Add debug code (`println!`, `dbg!`) to commits
- Use `#[allow(dead_code)]` — remove unused code instead
- Write speculative code without a caller
- Print from `Op::run()` — return data, format in Display
- Add a `--json` flag to the CLI — `--plain` is the JSON output
- Create documentation files unless explicitly asked

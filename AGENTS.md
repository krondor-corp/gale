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
├── gale-sim/      # Pure policy what-ifs: World + PolicyDelta → engine Instance, metrics, Monte Carlo; conditional logit estimator. No IO
├── gale-store/    # SQLite knowledge graph of applicant and employer traits
├── gale-doe/      # Domain: NYC DOE teacher hiring (applicants, schools, traits)
├── gale-seed/     # Deterministic mock NYC hiring worlds (`gale seed world`)
└── gale-wasm/     # The site's simulator: synthetic NYC world + gale-engine, for wasm32

data/              # Vendored NYC school skeleton & NYSED certificate titles (+ SOURCES.md), seed distributions
scripts/           # Utility scripts (`refresh-data.py`; `ref_logit.py`, a uv script: `uv run scripts/ref_logit.py`)
docs/              # Contributor/agent documentation
site/              # GitHub Pages site: static files in src/, built into dist/ by `make site`
```

`gale-store` implements the time-versioned SQLite trait graph (valid-time `GraphSnapshot::at` reads, and bitemporal `GraphSnapshot::known_at(valid_ts, revision)` reads of what was known at a revision) and JSONL ingest (with an optional domain-agnostic `IngestValidator` hook). `gale-semantic` adds `sqlite-vec` embeddings over free-text traits (deterministic hash embedder by default; local `fastembed` behind `--features fastembed`) and graph-derived Jaccard similarity. `gale-engine` implements pure many-to-one deferred acceptance with stability checks and diffs. `gale-doe` models the NYC DOE teacher-hiring domain: vendored NYC schools and NYSED certificate titles (`gale_doe::data`), typed applicants/schools/vacancies/preferences, data-driven hard eligibility rules (`data/doe/license_rules.csv`, `gale_doe::eligible`), and the `DoeSchema` validator for `gale ingest --schema doe`; `gale_doe::Market::from_snapshot` reads typed applicants, schools and vacancies back out of a graph snapshot (leniently: missing hard-rule traits take conservative values, unreadable nodes are left out and reported as `MarketIssue`s), and `ApplicantPreference`/`SchoolPreference::is_met_by` say when a typed preference is met. `gale-match` ties it together: a run is pinned to a store revision and the valid time it reads at (`Pin`, from `--as-of`; that valid time is also the hiring date the eligibility rules are checked on) and reads `GraphSnapshot::known_at`; each applicant and each vacancy filters the other side by `gale_doe::eligible`, scores the rest by a weighted sum of typed-trait preferences, graph features and similarity (`Signals`: Jaccard over typed neighbours, embedding cosine) under a TOML `MatchPolicy` (DOE default `crates/gale-match/policy/doe.toml`; excessed teachers first), ranks with a seeded lottery for exact ties, and truncates to `--list-len`; `run_match` runs `gale-engine` with a trace, checks stability and stores the run (header, participants, both sides' lists with score parts, trace) in `match_*` tables of the same SQLite file, with their own `match_schema_migrations`; `explain` replays the trace (who rejected whom, for whom) and recomputes eligibility reasons at the pin; `diff_runs` compares the two pinned graphs and links each move to plausible trait changes (own, vacancies, schools, rivals, chains of rivals). `gale-sim` is the pure simulation layer (depends on `gale-engine` only; no IO, no clock, seeds always passed in): a `World` of teachers, schools, seats and features plus a `Policy` with typed `PolicyDelta` overrides (`hts_bonus = 1.5`, `excessed_priority = "first"`, `cert_rule.swd_7_12 = "allow-extension"`) becomes an engine `Instance` (utilities `u_ij`/`v_ji`, eligibility as a hard filter, outside options), and `Comparison::run` reports `Metrics` for teacher- and school-proposing matchings. `gale-wasm` ports the `docs/sim/prototype` generator (synthetic applicants, real schools embedded from `data/nyc/schools.csv`), runs the real `gale-engine` on it, and exports `simulate(params)` through `wasm-bindgen`; it depends only on `gale-engine`, because `gale-store`'s bundled SQLite does not build for `wasm32`. Its fixed-seed numbers live in `crates/gale-wasm/tests/fixed_seed.json`, checked natively by `make test` and in wasm by `make site-check`. `gale_sim::estimate` recovers preferences from revealed choices: a conditional logit (McFadden) with an outside option over in-memory `ChoiceSituation`s (exploded logit for multi-seat school hires), fitted by a reusable Newton–Raphson (`maximize` over any `Objective`) into an `Estimate` (`beta_hat`, `Sigma_hat`, clustered covariance, log-likelihood, convergence, choice-set definition, feature names and hash). Its test fixture `crates/gale-sim/tests/fixtures/ref_logit.json` comes from statsmodels via `make ref-fixtures` (uv; never run by `make test`). `gale-store` implements the time-versioned SQLite trait graph and JSONL ingest (with an optional domain-agnostic `IngestValidator` hook). `gale-seed` generates deterministic mock worlds: schools sampled from the skeleton (with coordinates, enrolment and Economic Need Index), vacancies weighted toward SWD, bilingual and STEM, applicants drawn from `data/seed/dist.toml`, and template statements. One ChaCha8 stream per purpose seeded from `(seed, name)`, sequential ids, sorted output and dates from `--asof` make the output byte-identical per seed; a committed hash test guards it. It also writes `truth.json`, the planted utility coefficients, whose feature names are defined in `gale_seed::features`. A `World` lists only each teacher's candidate schools (sparse pairs), so NYC-sized markets fit. `MonteCarlo::run`/`compare` repeat this over seeded draws with Gumbel taste noise (`World::taste_noise`) keyed by `(draw seed, i, j, side)`, so noise does not depend on list order and a baseline and a what-if share it; draws run on `rayon` and are reduced in draw order, so any `jobs` gives byte-identical results; a blocking pair in either DA matching fails the run; results are `MetricsSummary` (mean, 95% interval) plus per-draw deltas, keyed by `RunKey` (`world_hash`, `policy_id`, seed, draws, engine version). See `docs/sim/README.md`.

## CLI

- `gale version` — version and build info
- `gale db path` — where the database lives: `$GALE_HOME/gale.db`, `GALE_HOME` defaulting to `~/.gale`
- `gale db init` — create `$GALE_HOME/gale.db`, enable WAL mode, and run append-only migrations
- `gale ingest <file.jsonl> [--schema doe]` — ingest nodes, edges, and attributes as one revision, idempotent on `external_id`, optionally validated against the NYC DOE vocabulary
- `gale trait set|unset|show <node> …` — set, close, or inspect edge traits and scalar attributes on a node
- `gale graph show <node> [--as-of <ts>]` — inspect a node's attributes and neighborhood (current or as of a timestamp)
- `gale embed [--all|--since <rev>]` — embed free-text node attributes into `sqlite-vec` (preserving historical vectors for as-of queries)
- `gale similar <node> [--kind vacancy] [-k 10]` — find similar nodes by semantic embeddings and shared typed graph neighbors
- `gale seed world --seed N --applicants N [--schools M] [--asof DATE] --out DIR` — write a deterministic mock NYC hiring world (`applicants.jsonl`, `schools.jsonl`, `vacancies.jsonl`, `truth.json`, `manifest.json`)
- `gale match [--as-of <ts|rev>] [--proposer applicants|employers] [--policy f] [--seed n] [--list-len n]` — build preferences from the graph, run deferred acceptance, store and summarize the run (policy: `--policy`, else `$GALE_HOME/gale.toml`, else the DOE default)
- `gale runs list|show <id>` — stored runs, and one run's summary and assignments
- `gale explain <run> <applicant|vacancy>` — a participant's ranked list with scores, eligibility reasons, proposals and who rejected them for whom
- `gale diff <run-a> <run-b>` — who moved between two runs and which trait changes plausibly caused it
- `gale watch [--interval secs] [--max-changes n]` — re-run and diff whenever the store revision moves (streams through `ui::Emitter`)
- `--plain` (global) — print the op's output as JSON instead of the styled text

## Documentation

- `docs/doe.md` — NYC DOE teacher-hiring model, eligibility rules table, `--schema doe` vocabulary, sources and assumptions
- `docs/ingest.md` — JSONL ingest record format and revision/idempotency semantics
- `docs/walkthrough.md` — seed → ingest → embed → match → change a trait → watch/diff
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

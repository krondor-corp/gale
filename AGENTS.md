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
make site                     # Compile the GitHub Pages site into site/dist (one self-contained HTML file per page)
make site-check               # Click through the compiled site in headless Chrome; fails on any script error
make site-data                # Re-export the site's prepared hiring pool (site/src/pool.json)
make site-serve               # Serve site/dist at http://localhost:8000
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
├── gale-match/    # Preferences from the graph, engine runs pinned to a revision, stored runs, explain, diff, compare
├── gale-store/    # SQLite knowledge graph of applicant and employer traits
├── gale-doe/      # Domain: NYC DOE teacher hiring (applicants, schools, traits, eligibility)
└── gale-seed/     # Deterministic mock NYC hiring worlds (`gale seed world`) and planted scenarios (`gale seed scenario`)

data/              # Vendored NYC school skeleton, NYSED certificate titles, NYSED staffing/turnover + DBN crosswalk (+ SOURCES.md), seed distributions
scripts/           # Utility scripts, run with uv (`uv run scripts/…`): `refresh-data.py` + `nysed_staff.py` (refresh needs `mdb-export` from mdbtools), `borough_outlines.py` (the site's map)
docs/              # Contributor/agent documentation, and the built GitHub Pages site (`make pages`)
site/              # GitHub Pages site: sources in src/ (prepared pool in src/pool.json), compiled into dist/ by `make site`
```

How a match is made, in three steps:

1. **The graph (`gale-store`).** Nodes are participants (applicant, school, vacancy) and the traits they can share (certificate, license area, language, grade band, borough). An edge joins a participant to a trait; scalar facts are attributes. Every edge and attribute is a versioned row (`valid_from`/`valid_to`, `created_revision`/`closed_revision`), so `GraphSnapshot::at` reads by valid time and `GraphSnapshot::known_at(valid_ts, revision)` reads what was known at a revision. JSONL ingest loads one file as one revision, idempotent on `external_id`, with an optional domain-agnostic `IngestValidator` hook. The store has no domain rules.
2. **The domain (`gale-doe`).** Vendored NYC schools and NYSED certificate titles (`gale_doe::data`), typed applicants/schools/vacancies/preferences, data-driven hard eligibility rules (`data/doe/license_rules.csv`, `gale_doe::eligible`), and the `DoeSchema` validator for `gale ingest --schema doe`. `gale_doe::Market::from_snapshot` reads typed applicants, schools and vacancies back out of a graph snapshot (leniently: missing hard-rule traits take conservative values, unreadable nodes are left out and reported as `MarketIssue`s; applicants with `seeking: false` are left out), and `ApplicantPreference`/`SchoolPreference::is_met_by` say when a typed preference is met.
3. **Preferences and the run (`gale-match`, `gale-engine`).** A run is pinned to a store revision and the valid time it reads at (`Pin`, from `--as-of`; that valid time is also the hiring date the eligibility rules are checked on). Each applicant and each vacancy filters the other side by `gale_doe::eligible`, scores the rest as a weighted sum of typed traits under a TOML `MatchPolicy` (DOE default `crates/gale-match/policy/doe.toml`; excessed teachers first), ranks schools' exact ties by seniority in the vacancy's license area (`tiebreak = "seniority"`) and then a seeded lottery, and truncates to `--list-len`. `run_match` runs `gale-engine` (pure many-to-one deferred acceptance, either side proposing) with a trace, checks stability and stores the run (header, participants, both sides' lists with score parts, trace) in `match_*` tables of the same SQLite file, with their own `match_schema_migrations`. A run's summary lists each vacancy left open and why (`no_eligible`, `unclaimed`); `explain` replays the trace (who rejected whom, for whom) and recomputes eligibility reasons at the pin; `diff_runs` compares the two pinned graphs and links each move to plausible trait changes (own, vacancies, schools, rivals, chains of rivals).

The comparison (`gale_match::compare`): the same pinned market filled by deferred acceptance and by a random draw among the qualified (`compare/baseline.rs`: applicants in lottery order, each taking a random open seat among the vacancies they are eligible for), each measured against the untruncated preference lists (`Quality`: placed, first choice, mean ranks, mean home-to-school distance, blocking pairs, applicants with a better offer). Each outcome also carries its `rounds` (`compare/rounds.rs`): the changes in who holds what after each round of deferred acceptance, or each turn of the draw. Nothing is stored.

Mock data (`gale-seed`): schools sampled from the skeleton (with coordinates, enrolment and Economic Need Index), vacancies weighted toward SWD, bilingual and STEM, applicants drawn from `data/seed/dist.toml`, and template statements. One ChaCha8 stream per purpose seeded from `(seed, name)`, sequential ids, sorted output and dates from `--asof` make the output byte-identical per seed; a committed hash test guards it. It also writes `truth.json`, the planted utility coefficients, whose feature names are defined in `gale_seed::features`; the DOE default policy's weights are those coefficients. `gale_seed::scenarios` holds the planted scenarios, one file each in `crates/gale-seed/src/scenarios/`: 5–22 hand-written ingest rows, an `expect.json` (as-of, who is matched where, who is not, ineligible pairs with a `gale_doe::Reason` kind, open vacancies with their `OpenReason`, stability) and a `truth.json` of the planted ranked lists (`teacher_prefs`, `school_prefs`); `gale-match`'s `tests/scenarios.rs` is the golden test that matches each from either side and checks all three.

The site (`site/src`): three static pages. Home (`index.html`, `home.js`) shows headline numbers; How (`how.html`, `how.js`) steps through a four-teacher example that `gale-engine/tests/site_walkthrough.rs` checks; Try it (`playground.html`, `playground.js`) draws one prepared pool on a map of NYC and replays how each outcome formed. Selecting a teacher or a seat shows its profile (from the typed `Applicant`, `Vacancy` and `SchoolProfile` that `gale compare` exports), where each outcome put it, and its ranked list. The pool is `site/src/pool.json`, written by `site/scripts/playground.sh` (seed 150 applicants → ingest → `gale --plain compare`) and committed; the pages compute nothing themselves. Borough outlines (`site/src/nyc-boroughs.json`) come from `scripts/borough_outlines.py`. `make site` (`site/scripts/build.mjs`) inlines each page's stylesheet, script and `data("name")` JSON into one HTML file, so a page never loads a stale cached script; `make site-check` (`site/scripts/check-site.mjs`) clicks through the compiled pages in headless Chrome, and `make pages` runs it before publishing into `docs/`. Copy on the site is for non-technical readers: results first, no implementation detail. Run `make site-data` after changing the engine, the policy or the seed data.

Removed on 2027-01-01 to keep the codebase small, and recoverable from git history (the commit before "Simplify gale"): the semantic layer (`gale-semantic`: embeddings, `gale embed`, `gale similar`, the Jaccard and cosine score terms), the simulation layer (`gale-sim`: Monte Carlo, welfare-max, sweeps, the conditional logit estimator, the survival baseline, `gale sim`), hiring-history events (`gale history`, `hist_event`) the hiring-calendar feed (`gale seed feed`), and the site's WebAssembly simulator and results pages with their separate generator (`gale-wasm`, `docs/sim`), which the playground replaces.

## CLI

- `gale version` — version and build info
- `gale db path` — where the database lives: `$GALE_HOME/gale.db`, `GALE_HOME` defaulting to `~/.gale`
- `gale db init` — create `$GALE_HOME/gale.db`, enable WAL mode, and run append-only migrations
- `gale ingest <file.jsonl> [--schema doe]` — ingest nodes, edges, and attributes as one revision, idempotent on `external_id`, optionally validated against the NYC DOE vocabulary
- `gale trait set|unset|show <node> …` — set, close, or inspect edge traits and scalar attributes on a node
- `gale graph show <node> [--as-of <ts>]` — inspect a node's attributes and neighborhood (current or as of a timestamp)
- `gale seed world --seed N --applicants N [--schools M] [--asof DATE] --out DIR` — write a deterministic mock NYC hiring world (`applicants.jsonl`, `schools.jsonl`, `vacancies.jsonl`, `truth.json`, `manifest.json`)
- `gale seed scenario <name> --out DIR` / `gale seed scenario --list` — write a planted scenario with a known right answer (`ingest.jsonl`, `expect.json`, `truth.json`), or list them
- `gale match [--as-of <ts|rev>] [--proposer applicants|employers] [--policy f] [--seed n] [--list-len n]` — build preferences from the graph, run deferred acceptance, store and summarize the run (policy: `--policy`, else `$GALE_HOME/gale.toml`, else the DOE default)
- `gale runs list|show <id>` — stored runs, and one run's summary and assignments
- `gale explain <run> <applicant|vacancy>` — a participant's ranked list with scores, eligibility reasons, proposals and who rejected them for whom
- `gale diff <run-a> <run-b>` — who moved between two runs and which trait changes plausibly caused it
- `gale watch [--interval secs] [--max-changes n]` — re-run and diff whenever the store revision moves (streams through `ui::Emitter`)
- `gale compare [--as-of <ts|rev>] [--policy f] [--seed n]` — fill the market by deferred acceptance and by a random draw among the qualified, and measure both (first choices, mean ranks, blocking pairs); `--plain` is the site's export
- `--plain` (global) — print the op's output as JSON instead of the styled text

## Documentation

- `docs/doe.md` — NYC DOE teacher-hiring model, eligibility rules table, `--schema doe` vocabulary, sources and assumptions
- `docs/ingest.md` — JSONL ingest record format and revision/idempotency semantics
- `docs/walkthrough.md` — seed → ingest → match → change a trait → watch/diff → compare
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

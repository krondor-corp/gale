# gale

**Gale–Shapley matching over a knowledge graph.** gale is a Rust matching engine and CLI. It runs deferred acceptance over a continually updated knowledge graph of applicant and employer traits, kept in SQLite, and is modeled on NYC DOE teacher hiring.

> **Status:** in progress. The store (time-versioned SQLite trait graph), the NYC DOE domain and eligibility rules, the semantic layer (embeddings + graph similarity) and the matching engine are in. The CLI supports `db`, `ingest [--schema doe]`, `trait`, `graph show`, `embed`, `similar`, `seed world` and `seed feed` (deterministic mock data, and a hiring year of dated changes to it), `seed scenario` (planted scenarios with known right answers), `history ingest`/`history check` (dated hiring events), and matching: `match`, `runs`, `explain`, `diff` and `watch`. The CLI supports `db`, `ingest [--schema doe]`, `trait`, `graph show`, `embed`, `similar`, `seed world` (deterministic mock data), `seed scenario` (planted scenarios with known right answers), `history ingest`/`history check` (dated hiring events), matching: `match`, `runs`, `explain`, `diff` and `watch`, and simulation: `sim run`, `sim sweep`, `sim show` and `sim compare`.

## Install

```bash
make install        # release build into ~/.cargo/bin/gale
gale --help
```

## Usage

```bash
gale version                                    # version and build info
gale --plain version                            # the same, as JSON
gale db path                                    # where the database lives: $GALE_HOME/gale.db
gale db init                                    # initialize $GALE_HOME/gale.db (WAL + migrations)
gale ingest feed.jsonl [--schema doe]           # ingest nodes, edges, and attrs as one revision
gale history ingest events.jsonl                # load dated hiring events as one revision
gale history check                              # which event kinds exist, and what is missing
gale trait set alice prefers ps-11 --weight 0.9 # set an edge trait (append-only)
gale trait set alice years_experience --value 5 # set a scalar attribute
gale trait unset alice prefers ps-11            # close an open trait without deleting
gale trait show alice [--history]               # show a node's traits (or full history)
gale graph show alice [--as-of <RFC3339>]       # show a node's neighborhood (current or as-of)
gale embed [--all|--since <rev>]                # embed free-text traits into sqlite-vec
gale similar alice [--kind vacancy] [-k 10]     # rank similar nodes (embeddings + graph Jaccard)
gale seed world --seed 1 --applicants 500 --out world/  # deterministic mock NYC hiring world
gale seed feed --seed 1 --from 2026-03-01 --to 2026-10-31 --world world/ --out feed/  # a day-by-day hiring year
gale seed scenario --list                       # planted scenarios with known right answers
gale match [--as-of <ts|rev>] [--proposer employers]    # build preferences, run deferred acceptance, store the run
gale runs list | gale runs show 1               # stored runs
gale explain 1 app:00042                        # why an applicant (or vacancy) got what it got
gale diff 1 2                                   # who moved, and which trait changes plausibly caused it
gale watch [--interval 2]                       # re-run and diff whenever the graph changes
gale sim run --policy hts.toml --baseline default.toml --draws 200 --seed 7  # Monte Carlo what-if, saved
gale sim sweep --policy default.toml --param hts_bonus=0:4:0.5 --draws 100 --seed 7 --out sweep.csv  # a grid of what-ifs on the same draws
gale sim show 1 [--replay]                      # a saved simulation run or sweep; --replay reruns a run and compares bit for bit
gale sim compare 2 3                            # two saved runs (--keep-draws) diffed per applicant and per vacancy
```

See [`docs/walkthrough.md`](docs/walkthrough.md) for seed → ingest → embed → match → change a trait → watch/diff. Match weights come from a TOML policy: `--policy <file>`, else `$GALE_HOME/gale.toml`, else the DOE default in [`crates/gale-match/policy/doe.toml`](crates/gale-match/policy/doe.toml).

`gale seed world --seed N --applicants N [--schools M] [--asof DATE] --out DIR` writes `applicants.jsonl`, `schools.jsonl` and `vacancies.jsonl` (each goes straight into `gale ingest --schema doe`, in any order), `truth.json` (the planted utility coefficients) and `manifest.json` (seed, version, data hashes, counts, file hashes). The same seed, data and binary give byte-identical files. Distributions are in [`data/seed/dist.toml`](data/seed/dist.toml); feature definitions for `truth.json` are in `crates/gale-seed/src/features.rs`.

`gale seed scenario <name> --out DIR` writes a planted scenario: `ingest.jsonl` (a handful of rows), `expect.json` (the right answer `gale match` must give under the DOE default) and `truth.json` (the ranked lists both sides were planted with). Load it with `gale ingest DIR/ingest.jsonl --schema doe --at <as_of>` and `gale match --as-of <as_of>`, `as_of` from `expect.json`. `--list` lists the scenarios; see [`docs/doe.md`](docs/doe.md#planted-scenarios-gale-seed-scenario). `gale sim run` reads the market at `--as-of`, scores every pair under the policy file's match weights (the same TOML format, plus an optional `[sim]` table: `hts_bonus`, `taste_noise`), and runs `--draws` seeded draws of taste noise, each solved three ways: applicant-optimal, school-optimal and welfare-max (`--welfare-weights a,s`). A `--baseline` runs on the same draws and must score pairs the same way. Runs are saved (`--no-save` skips it; `--keep-draws` also stores every matching) and `gale sim show <run> --replay` reruns one from what was stored. `gale sim sweep` runs a grid of knob overrides (`--param name=start:stop:step` or `name=a,b`, repeated for a cartesian product) on the same draws and saves it as one sweep; `gale sim compare <a> <b>` diffs two saved runs' kept draws applicant by applicant. See [`docs/sim/README.md`](docs/sim/README.md#gale-sim-run-and-gale-sim-show).
`gale seed feed --seed N --from DATE --to DATE --world DIR --out DIR` replays such a world through NYC DOE's hiring calendar ([`data/seed/calendar.toml`](data/seed/calendar.toml)): for each day, `<date>.jsonl` (graph rows, for `gale ingest --schema doe --at <date>T09:00:00Z`) and `<date>.history.jsonl` (events, for `gale history ingest --at …`), plus `feed.json`. Hires are made by the matcher on the previous day's graph, and offer responses are drawn from `truth.json`. See the walkthrough's last section.

`gale seed scenario <name> --out DIR` writes a planted scenario: `ingest.jsonl` (a handful of rows), `expect.json` (the right answer `gale match` must give under the DOE default) and `truth.json` (the ranked lists both sides were planted with). Load it with `gale ingest DIR/ingest.jsonl --schema doe --at <as_of>` and `gale match --as-of <as_of>`, `as_of` from `expect.json`. `--list` lists the scenarios; see [`docs/doe.md`](docs/doe.md#planted-scenarios-gale-seed-scenario). `gale sim run` reads the market at `--as-of`, scores every pair under the policy file's match weights (the same TOML format, plus an optional `[sim]` table: `hts_bonus`, `taste_noise`), and runs `--draws` seeded draws of taste noise, each solved three ways: applicant-optimal, school-optimal and welfare-max (`--welfare-weights a,s`). A `--baseline` runs on the same draws and must score pairs the same way. Runs are saved (`--no-save` skips it; `--keep-draws` also stores every matching) and `gale sim show <run> --replay` reruns one from what was stored. See [`docs/sim/README.md`](docs/sim/README.md#gale-sim-run-and-gale-sim-show).

`GALE_HOME` defaults to `~/.gale`. Every command accepts `--plain` for JSON output. See [`docs/ingest.md`](docs/ingest.md) for the JSONL format, [`docs/history.md`](docs/history.md) for hiring-history events and [`docs/doe.md`](docs/doe.md) for the NYC DOE domain model and eligibility rules.

## Crates

| Crate | What it is |
|-------|------------|
| `gale-cli` | The `gale` binary |
| `gale-engine` | Pure Gale–Shapley (deferred acceptance) matching, no IO |
| `gale-match` | Preferences from the graph (eligibility, typed traits, similarity), engine runs pinned to a revision, stored runs, explain and diff |
| `gale-semantic` | Semantic layer: `sqlite-vec` embeddings, pluggable embedders, semantic + graph similarity |
| `gale-sim` | Pure policy what-ifs: a `World` plus a `PolicyDelta` becomes an engine instance; matching metrics; a seeded, parallel Monte Carlo runner; conditional logit preference estimation; a survival baseline (discrete-time hazard, Kaplan–Meier) for churn; choice situations built from dated hiring events, guarded against rows newer than the fit |
| `gale-store` | The SQLite knowledge graph of applicant and employer traits, and the stored simulation policies, runs and results |
| `gale-doe` | The domain: NYC DOE teacher hiring |
| `gale-seed` | Deterministic mock NYC hiring worlds as ingest JSONL, and a hiring-calendar feed of daily ingest and history files with engine-driven hires |
| `gale-wasm` | The site's in-browser simulator: a synthetic NYC world matched by `gale-engine`, built for WebAssembly |

## Development

| Target | What it does |
|--------|--------------|
| `make help` | List every target |
| `make build` | `cargo build --workspace` |
| `make test` | `cargo test --workspace` |
| `make bench` | `cargo bench --workspace` |
| `make check` | fmt-check + clippy `-D warnings` + `cargo check` (what CI runs) |
| `make lint` | clippy `-D warnings` |
| `make fmt` / `make fmt-check` | Format / check formatting |
| `make refresh-data` | Re-fetch and rebuild vendored CSVs in `data/` (needs `mdb-export` from mdbtools for the NYSED Access databases) |
| `make ref-fixtures` | Regenerate the statsmodels conditional-logit test fixture (dev-only; needs [uv](https://docs.astral.sh/uv/)) |
| `make deps` | `cargo fetch` |
| `make install` / `make install-dev` / `make uninstall` | Install the release binary / symlink the debug build / remove it |
| `make site` / `make site-serve` / `make site-check` | Build the site into `site/dist` / serve it / check the wasm build against the native fixture |
| `make clean` | `cargo clean` and remove `site/dist` |

## Site

The GitHub Pages site lives in `site/`: plain HTML, CSS and JavaScript in `site/src`, with hand-drawn SVG charts, and an interactive simulator that runs `gale-engine` as WebAssembly (`crates/gale-wasm`). It needs `wasm-pack` and the `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`).

```bash
make site          # build the wasm package and the site into site/dist
make site-serve    # serve site/dist at http://localhost:8000 (SITE_PORT=… to change)
make site-check    # run the wasm build in Node: compare with the native fixed-seed fixture, time 1,000 applicants
```

`site/pages.yml.example` is the GitHub Actions workflow that builds the site with `make site` and deploys it with `actions/deploy-pages` on pushes to `main`; it goes in `.github/workflows/pages.yml`.

Contributor and agent docs are in [`AGENTS.md`](AGENTS.md) and [`docs/patterns/`](docs/patterns/index.md).

The live site is served by GitHub Pages from `docs/` on `main`: https://krondor-corp.github.io/gale/. After changing the site or the engine, run `make pages` and commit `docs/` in the same PR.

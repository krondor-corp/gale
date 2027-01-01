# gale

**Gale–Shapley matching over a knowledge graph.** gale is a Rust matching engine and CLI. It runs deferred acceptance over a continually updated knowledge graph of applicant and employer traits, kept in SQLite, and is modeled on NYC DOE teacher hiring.

> **Status:** in progress. The store (time-versioned SQLite trait graph), the NYC DOE domain and eligibility rules, and the matching engine are in. The CLI supports `db`, `ingest [--schema doe]`, `trait`, `graph show`, `seed world` (deterministic mock data), `seed scenario` (planted scenarios with known right answers), and matching: `match`, `runs`, `explain`, `diff`, `watch` and `compare`.

## How it works

1. **The graph.** Applicants, schools and vacancies are nodes. So are the traits they can share: certificates, license areas, languages, grade bands, boroughs. An edge joins a participant to a trait (`holds_license`, `requires_license`), and scalar facts (years of experience, seats, coordinates) are attributes. Every edge and attribute is versioned, so a match reads the graph as it was known at one revision.
2. **Preferences.** For each applicant and vacancy, hard eligibility rules (license, certificate, clearance, posting window) filter the other side. Each side then scores the rest as a weighted sum of typed traits under a TOML policy, and the scores are sorted into strict ranked lists, with ties broken by seniority and a seeded lottery.
3. **Matching.** `gale-engine` runs deferred acceptance (Gale–Shapley) on those lists and checks that the result is stable: no applicant and vacancy would both prefer each other to what they got.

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
gale ingest rows.jsonl [--schema doe]           # ingest nodes, edges, and attrs as one revision
gale trait set alice prefers ps-11 --weight 0.9 # set an edge trait (append-only)
gale trait set alice years_experience --value 5 # set a scalar attribute
gale trait unset alice prefers ps-11            # close an open trait without deleting
gale trait show alice [--history]               # show a node's traits (or full history)
gale graph show alice [--as-of <RFC3339>]       # show a node's neighborhood (current or as-of)
gale seed world --seed 1 --applicants 500 --out world/  # deterministic mock NYC hiring world
gale seed scenario --list                       # planted scenarios with known right answers
gale match [--as-of <ts|rev>] [--proposer employers]    # build preferences, run deferred acceptance, store the run
gale runs list | gale runs show 1               # stored runs
gale explain 1 app:00042                        # why an applicant (or vacancy) got what it got
gale diff 1 2                                   # who moved, and which trait changes plausibly caused it
gale watch [--interval 2]                       # re-run and diff whenever the graph changes
gale compare [--seed 0]                         # the same pool filled by matching and by a random draw, measured
```

See [`docs/walkthrough.md`](docs/walkthrough.md) for seed → ingest → match → change a trait → watch/diff. Match weights come from a TOML policy: `--policy <file>`, else `$GALE_HOME/gale.toml`, else the DOE default in [`crates/gale-match/policy/doe.toml`](crates/gale-match/policy/doe.toml).

`gale seed world --seed N --applicants N [--schools M] [--asof DATE] --out DIR` writes `applicants.jsonl`, `schools.jsonl` and `vacancies.jsonl` (each goes straight into `gale ingest --schema doe`, in any order), `truth.json` (the planted utility coefficients) and `manifest.json` (seed, version, data hashes, counts, file hashes). The same seed, data and binary give byte-identical files. Distributions are in [`data/seed/dist.toml`](data/seed/dist.toml); feature definitions for `truth.json` are in `crates/gale-seed/src/features.rs`.

`gale seed scenario <name> --out DIR` writes a planted scenario: `ingest.jsonl` (a handful of rows), `expect.json` (the right answer `gale match` must give under the DOE default) and `truth.json` (the ranked lists both sides were planted with). Load it with `gale ingest DIR/ingest.jsonl --schema doe --at <as_of>` and `gale match --as-of <as_of>`, `as_of` from `expect.json`. `--list` lists the scenarios; see [`docs/doe.md`](docs/doe.md#planted-scenarios-gale-seed-scenario).

`gale compare` fills the pinned market two ways and measures both against the preferences: deferred acceptance (applicants proposing), and a random draw in which each applicant, in lottery order, takes a random open seat among the vacancies they are qualified for. It reports applicants placed, how many got their first choice, the mean rank each side reached on its list, the mean distance from home to school, and blocking pairs (an applicant and a vacancy who would both rather have each other). Lists are not truncated and nothing is stored. `gale --plain compare` prints the whole comparison: both sides' lists with score parts, each applicant's profile and each posting and school profile, home and school locations, both outcomes with every blocking pair, and the rounds each outcome took to form, which the site replays.

`GALE_HOME` defaults to `~/.gale`. Every command accepts `--plain` for JSON output. See [`docs/ingest.md`](docs/ingest.md) for the JSONL format and [`docs/doe.md`](docs/doe.md) for the NYC DOE domain model and eligibility rules.

## Crates

| Crate | What it is |
|-------|------------|
| `gale-cli` | The `gale` binary |
| `gale-engine` | Pure Gale–Shapley (deferred acceptance) matching, no IO |
| `gale-match` | Preferences from the graph (eligibility, then a weighted sum of typed traits), engine runs pinned to a revision, stored runs, explain and diff |
| `gale-store` | The SQLite knowledge graph of applicant and employer traits |
| `gale-doe` | The domain: NYC DOE teacher hiring |
| `gale-seed` | Deterministic mock NYC hiring worlds as ingest JSONL, and planted scenarios with known right answers |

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
| `make deps` | `cargo fetch` |
| `make install` / `make install-dev` / `make uninstall` | Install the release binary / symlink the debug build / remove it |
| `make site-data` | Re-export the site's prepared hiring pool into `site/src/pool.json` (needs `jq`) |
| `make site` / `make site-check` / `make site-serve` | Compile the site into `site/dist` / click through it in headless Chrome / serve it |
| `make clean` | `cargo clean` and remove `site/dist` |

## Site

The GitHub Pages site lives in `site/`: plain HTML, CSS and JavaScript in `site/src`, three pages.

- **Home** (`index.html`): what gale is for, with headline numbers from the prepared pool.
- **How** (`how.html`): four teachers and three schools, stepped through one round at a time. `crates/gale-engine/tests/site_walkthrough.rs` checks the example against the engine.
- **Try it** (`playground.html`): one mock pool of 150 teachers on a map of the city, matched and at random, replayed round by round.

`make site` compiles each page into one self-contained HTML file, with its stylesheet, script and data inlined (`site/scripts/build.mjs`, Node, no dependencies). A page can then never load a stale cached script, and it opens straight from disk. `make site-check` opens the compiled pages in headless Chrome, clicks through them (replay, selecting a teacher and a school, both outcomes) and fails on any script error.

The pool is prepared by the real CLI: `site/scripts/playground.sh` seeds a world, ingests it, and saves `gale --plain compare` as `site/src/pool.json` (and the home page's few numbers as `headline.json`), both committed. The borough outlines in `site/src/nyc-boroughs.json` come from NYC Open Data through `scripts/borough_outlines.py` (see [`data/SOURCES.md`](data/SOURCES.md)).

```bash
make site-data     # re-export the prepared pool (needs jq)
make site          # compile the pages into site/dist (needs node)
make site-check    # click through them in headless Chrome
make site-serve    # serve site/dist at http://localhost:8000 (SITE_PORT=… to change)
make pages         # check, then publish into docs/
```

`site/pages.yml.example` is the GitHub Actions workflow that builds the site with `make site` and deploys it with `actions/deploy-pages` on pushes to `main`; it goes in `.github/workflows/pages.yml`.

Contributor and agent docs are in [`AGENTS.md`](AGENTS.md) and [`docs/patterns/`](docs/patterns/index.md).

The live site is served by GitHub Pages from `docs/` on `main`: https://krondor-corp.github.io/gale/. After changing the site or the engine, run `make site-data` and `make pages` and commit `docs/` in the same PR.

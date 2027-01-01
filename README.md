# gale

**Gale–Shapley matching over a knowledge graph.** gale is a Rust matching engine and CLI. It runs deferred acceptance over a continually updated knowledge graph of applicant and employer traits, kept in SQLite, and is modeled on NYC DOE teacher hiring.

> **Status:** in progress. The store (time-versioned SQLite trait graph), the NYC DOE domain and eligibility rules, the semantic layer (embeddings + graph similarity) and the matching engine are in. The CLI supports `db`, `ingest [--schema doe]`, `trait`, `graph show`, `embed` and `similar`. Matching commands (`gale match`) and mock data (`gale seed`) come next.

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
gale trait set alice prefers ps-11 --weight 0.9 # set an edge trait (append-only)
gale trait set alice years_experience --value 5 # set a scalar attribute
gale trait unset alice prefers ps-11            # close an open trait without deleting
gale trait show alice [--history]               # show a node's traits (or full history)
gale graph show alice [--as-of <RFC3339>]       # show a node's neighborhood (current or as-of)
gale embed [--all|--since <rev>]                # embed free-text traits into sqlite-vec
gale similar alice [--kind vacancy] [-k 10]     # rank similar nodes (embeddings + graph Jaccard)
```

`GALE_HOME` defaults to `~/.gale`. Every command accepts `--plain` for JSON output. See [`docs/ingest.md`](docs/ingest.md) for the JSONL format and [`docs/doe.md`](docs/doe.md) for the NYC DOE domain model and eligibility rules.

## Crates

| Crate | What it is |
|-------|------------|
| `gale-cli` | The `gale` binary |
| `gale-engine` | Pure Gale–Shapley (deferred acceptance) matching, no IO |
| `gale-semantic` | Semantic layer: `sqlite-vec` embeddings, pluggable embedders, semantic + graph similarity |
| `gale-sim` | Pure policy what-ifs: a `World` plus a `PolicyDelta` becomes an engine instance; matching metrics; conditional logit preference estimator |
| `gale-store` | The SQLite knowledge graph of applicant and employer traits |
| `gale-doe` | The domain: NYC DOE teacher hiring |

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
| `make refresh-data` | Re-fetch and rebuild vendored CSVs in `data/` |
| `make ref-fixtures` | Regenerate the statsmodels conditional-logit test fixture (dev-only; needs [uv](https://docs.astral.sh/uv/)) |
| `make deps` | `cargo fetch` |
| `make install` / `make install-dev` / `make uninstall` | Install the release binary / symlink the debug build / remove it |
| `make clean` | `cargo clean` |

Contributor and agent docs are in [`AGENTS.md`](AGENTS.md) and [`docs/patterns/`](docs/patterns/index.md).

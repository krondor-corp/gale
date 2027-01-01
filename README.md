# gale

**Gale–Shapley matching over a knowledge graph.** gale is a Rust matching engine and CLI. It runs deferred acceptance over a continually updated knowledge graph of applicant and employer traits, kept in SQLite, and is modeled on NYC DOE teacher hiring.

> **Status:** `gale-engine` implements pure many-to-one deferred acceptance with stability checking and diffs. The CLI has `gale version` and a `gale db path` stub; the store, the domain, and the matching commands come next.

## Install

```bash
make install        # release build into ~/.cargo/bin/gale
gale --help
```

## Usage

```bash
gale version            # version and build info
gale --plain version    # the same, as JSON
gale db path            # where the database lives: $GALE_HOME/gale.db
```

`GALE_HOME` defaults to `~/.gale`.

## Crates

| Crate | What it is |
|-------|------------|
| `gale-cli` | The `gale` binary |
| `gale-engine` | Pure Gale–Shapley (deferred acceptance) matching, no IO |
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
| `make deps` | `cargo fetch` |
| `make install` / `make install-dev` / `make uninstall` | Install the release binary / symlink the debug build / remove it |
| `make clean` | `cargo clean` |

Contributor and agent docs are in [`AGENTS.md`](AGENTS.md) and [`docs/patterns/`](docs/patterns/index.md).

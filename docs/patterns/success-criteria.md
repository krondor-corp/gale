# Success Criteria

This document defines what "done" means for agent work. All criteria must be met before creating a PR.

## Golden Rule

**You are not allowed to finish in a state where CI is failing.**

---

## Required Checks

Before considering work complete, run from the project root:

```bash
make check   # cargo fmt --check + clippy -D warnings + cargo check
make test    # cargo test --workspace
```

If you touched the engine, the policy, the seed data or `site/`, also run `make site-data && make pages` and commit `docs/`: the site shows a prepared pool, so it must be re-exported, and `make pages` clicks through the compiled site in headless Chrome before publishing it.

Which is, spelled out:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo check --workspace --all-targets
cargo test --workspace
```

To also verify optional features, pass `CARGO_FEATURES=--all-features`.

---

## CI Pipeline

GitHub Actions CI (`.github/workflows/ci.yml` → `ci-rust.yml`) runs on every push to `main` and every PR. It runs the same Makefile targets, so a green `make check` + `make test` locally means a green CI.

### Checks That Run

| Check | Command | What It Verifies |
|-------|---------|------------------|
| Quality | `make check` | Formatted, no clippy warnings, compiles (all targets) |
| Tests | `make test` | All tests pass |
| Build | `make build` | The workspace builds, and `gale --help` / `gale version` run |

**All checks must pass before merging.**

---

## Testing Your Changes

### Unit Tests

Unit tests live alongside the code in `#[cfg(test)]` modules:

```bash
# Run all tests
make test

# Run tests for a specific crate
cargo test -p gale-engine
cargo test -p gale-cli

# Run a specific test
cargo test gale_home_wins_over_the_user_home
```

### Integration Tests

Integration tests live in `crates/*/tests/`. The CLI's end-to-end tests run the built `gale` binary:

```bash
cargo test -p gale-cli --test cli
```

---

## Fixing Common Issues

### Compile Errors

```bash
cargo build                  # Read the first compiler diagnostic
# Fix errors, then rebuild
```

### Clippy Warnings

```bash
make lint                    # See warnings as errors
# Run cargo clippy --fix only after inspecting the proposed changes.
# Fix remaining warnings manually
```

### Format Issues

```bash
make fmt                     # Auto-fix formatting
git diff                     # Inspect formatting changes before staging
git commit -m "chore: fix formatting"
```

### Test Failures

```bash
cargo test -- --nocapture    # See test output
cargo test test_name         # Run a specific test
# Fix tests, then rerun
```

---

## Documentation Requirements

Agents are responsible for keeping documentation up to date. If your changes affect any of the following, update the relevant docs:

**Update `docs/` when:**
- Adding new patterns or conventions
- Changing project structure
- Adding new crates

**Update `AGENTS.md` and `README.md` when:**
- Adding or renaming crates
- Adding Makefile targets or CLI commands

**Update inline documentation when:**
- Adding new public functions or types
- Changing function signatures or behavior

---

## Pre-Commit Checklist

- [ ] `make check` passes
- [ ] `make test` passes
- [ ] Tests written for new functionality
- [ ] Documentation updated if patterns/structure changed
- [ ] No debug code left behind (`println!`, `dbg!`)
- [ ] Changes are committed with descriptive messages
- [ ] Branch is pushed to remote

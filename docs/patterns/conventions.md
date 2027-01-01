# Rust Patterns

This document describes the architectural patterns and conventions for Rust code in gale. Follow these patterns when adding new functionality or modifying existing code.

## Overview

gale follows idiomatic Rust patterns with:

- **Error handling** via `thiserror` and the `?` operator
- **A pure engine**: matching in `gale-engine` does no IO
- **Storage** in SQLite, behind `gale-store`
- **Serialization** via `serde` (JSON for `--plain` CLI output)

---

## Crate Boundaries

Each crate has one job. Dependencies point toward the engine: `gale-engine` depends on no other gale crate, `gale-cli` may depend on all of them, and nothing depends on `gale-cli`.

| Crate | Owns | Never |
|-------|------|-------|
| `gale-engine` | Gale–Shapley (deferred acceptance) over preference lists | IO: no files, no SQLite, no clock, no env, no printing |
| `gale-store` | The SQLite knowledge graph of applicant and employer traits; simulation policies, runs, results and draws, kept opaque | Matching logic, domain rules, NLP/ML dependencies |
| `gale-semantic` | Free-text embeddings (`sqlite-vec`), `Embedder` backends, semantic + graph similarity | Matching logic, NYC DOE domain rules, terminal output |
| `gale-sim` | Policy what-ifs: `World` + `PolicyDelta` → engine `Instance`, matching metrics, the seeded Monte Carlo runner and parameter sweeps over it, preference estimation (conditional logit, Newton–Raphson), the churn survival baseline (discrete-time hazard on the same Newton, Kaplan–Meier), choice situations from dated hiring events (`observe`, with a leakage guard at the fit time) (later: welfare-max, structural churn) | IO: no files, no SQLite, no clock, no OS RNG (seeds are parameters); depending on any gale crate but `gale-engine` |
| `gale-doe` | The NYC DOE teacher-hiring domain: applicants, schools, traits, how traits become preferences, stored history read as `gale-sim` observation rows | Terminal output |
| `gale-seed` | Deterministic mock worlds: distributions (`data/seed/dist.toml`), template text, ingest JSONL, planted truth; the hiring-calendar feed (`data/seed/calendar.toml`), which hires through a `Matcher` its caller supplies | Wall-clock time, unseeded randomness, terminal output |
| `gale-match` | Preference building from the graph (eligibility, typed traits, similarity under a TOML policy), engine runs pinned to a store revision, stored runs (`match_*` tables), explain, diff; simulation runs and sweeps on the pinned graph (a `gale-sim` `World` from the market, Monte Carlo, stored in `sim_*` tables, replayed, compared) | Terminal output, domain rules (those live in `gale-doe`) |
| `gale-cli` | The `gale` binary: args, ops, presentation | Business logic that belongs in the crates above |
| `gale-wasm` | The site's simulator: a synthetic NYC world matched by `gale-engine`, exported through `wasm-bindgen` | Dependencies that do not build for `wasm32-unknown-unknown` (`gale-store`, `gale-doe`); IO |

Keep `gale-engine` pure so it is deterministic and trivially testable: it takes preferences in and returns a matching. Anything that reads the world (the store, the clock, randomness) happens outside it and is passed in.

---

## Error Handling

### Define Errors with thiserror

Each module defines its own error type using `thiserror`:

```rust
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MatchError {
    #[error("applicant not found: {0}")]
    ApplicantNotFound(ApplicantId),

    #[error("school {0} has no open positions")]
    NoCapacity(SchoolId),

    #[error("store error: {0}")]
    Store(#[from] StoreError),
}
```

### Error Propagation

Use `?` for propagation, `#[from]` for automatic conversion:

```rust
pub fn preferences(applicant: &ApplicantId, store: &Store) -> Result<Vec<SchoolId>, MatchError> {
    let traits = store.traits_of(applicant)?;
    // ...
}
```

### Library vs Application Errors

- **Library code** (`gale-engine`, `gale-store`, `gale-doe`): Use `thiserror`, be specific
- **The CLI** (`gale-cli`): each op has its own `thiserror` enum; `main.rs` formats the chain once (see [CLI](cli.md))

---

## Serialization

### Use serde

Types that cross a boundary (CLI `--plain` JSON, stored blobs) derive `serde`:

```rust
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Applicant {
    id: ApplicantId,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    license: Option<License>,
}
```

Every CLI op output derives `Serialize`: that is the `--plain` form.

---

## Module Organization

### Standard Module Structure

```
module_name/
├── mod.rs           # Public exports and module declaration
├── types.rs         # Type definitions (if many)
├── error.rs         # Error types (if complex)
└── impl.rs          # Implementation (if large)
```

Or for simpler modules, everything in one file:

```rust
// matching.rs

// Types
pub struct Matching { ... }

// Error
#[derive(Debug, Error)]
pub enum MatchError { ... }

// Implementation
impl Matching {
    pub fn stable(...) -> Result<Self, MatchError> { ... }
}

// Tests
#[cfg(test)]
mod tests {
    use super::*;
    // ...
}
```

### Public API via mod.rs / lib.rs

```rust
// lib.rs
mod matching;
mod preferences;

pub use matching::{Matching, MatchError};
pub use preferences::Preferences;
```

---

## Type Patterns

### Method Ordering

Organize `impl` blocks with methods in this order:

1. **Constructors** (`new`, `new_*`, `with_*`, `from_*`)
2. **Getters** (prefixed with `/* Getters */` comment)
3. **Setters/Mutators** (prefixed with `/* Setters */` comment)

```rust
impl Position {
    /// An open position at a school.
    pub fn new(school: SchoolId, license: License) -> Self {
        Self { school, license, filled_by: None }
    }

    /* Getters */

    pub fn school(&self) -> &SchoolId {
        &self.school
    }

    pub fn is_open(&self) -> bool {
        self.filled_by.is_none()
    }

    /* Setters */

    pub fn fill(&mut self, applicant: ApplicantId) {
        self.filled_by = Some(applicant);
    }
}
```

### Predicate Methods

Use `is_*`, `can_*` and `has_*` naming for boolean queries (these go in the getters section):

- `is_*` - checks state or type (`is_open`, `is_matched`, `is_empty`)
- `can_*` - checks capability (`can_teach`, `can_apply`)
- `has_*` - checks presence (`has_license`, `has_offer`)

### Newtypes for Identifiers

Identifiers are newtypes, not raw `String`/`i64`, so an applicant id can't be passed where a school id is expected:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ApplicantId(i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SchoolId(i64);
```

### Views Live Next to Their Type

A view of a type is a smaller struct a listing or the CLI uses in place of the whole thing, such as `ApplicantSummary` or `MatchInfo`. Define it in the same module as the type it views, and build it with a method on that type. Never put views in a module of their own (`info.rs`, `types.rs`, `summary.rs`):

```rust
// applicant.rs
pub struct Applicant { .. }
pub struct ApplicantSummary { .. }     // right below Applicant
impl Applicant {
    pub fn summary(&self) -> ApplicantSummary { .. }
}
```

Before adding a view, reuse an existing type that already has the shape. If you do need a new type, define it once where every consumer can see it, so nobody has to convert between copies.

---

## Testing Patterns

### Tests Read Like Stories

Name tests for the scenario, use named actors (Alice and Bob applying; P.S. 11 and P.S. 42 hiring), and mark sections with comments:

```rust
#[test]
fn alice_and_bob_both_want_ps_11_and_the_school_picks_alice() {
    // P.S. 11 has one opening and ranks Alice above Bob.
    let prefs = Preferences::new()
        .applicant(ALICE, [PS_11, PS_42])
        .applicant(BOB, [PS_11, PS_42])
        .school(PS_11, 1, [ALICE, BOB])
        .school(PS_42, 1, [BOB, ALICE]);

    let matching = Matching::stable(&prefs).unwrap();

    // Alice gets her first choice; Bob falls through to P.S. 42.
    assert_eq!(matching.school_of(ALICE), Some(PS_11));
    assert_eq!(matching.school_of(BOB), Some(PS_42));
}
```

### Unit Tests in Same File

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_position_is_open() {
        let position = Position::new(PS_11, License::Math);
        assert!(position.is_open());
    }
}
```

### Integration Tests in tests/

For tests that need multiple modules or external resources. The CLI's run the real binary (`env!("CARGO_BIN_EXE_gale")`) with `$GALE_HOME` pointed at a temp dir:

```rust
// crates/gale-cli/tests/cli.rs
#[test]
fn alice_finds_the_database_under_gale_home() {
    let home = tempfile::tempdir().unwrap();
    let out = gale(home.path(), &["db", "path", "--plain"]);
    // ...
}
```

### Keep the Process Env Out of Unit Tests

Tests run in parallel in one process, so a test that sets an env var races every other test. Split a function that reads the env into a thin wrapper and a pure half that takes the values, and test the pure half (see `context::paths::resolve_home`).

### Test Helpers

Keep test setup DRY with helper functions:

```rust
fn store_with_alice_and_ps_11() -> (Store, TempDir) {
    let dir = TempDir::new().unwrap();
    let store = Store::open(&dir.path().join("gale.db")).unwrap();
    // ... seed
    (store, dir)
}
```

---

## API Design

### CLI Flag Hygiene

Prefer fewer, well-designed CLI flags over many granular ones:

**Principles:**
- Where state lives is set by `$GALE_HOME`, not by a flag on every command
- Runtime choices (which run to show, how many results) can be flags
- Combine related params into one structured value rather than a flag each
- No `--json` flag: `--plain` is the machine-readable output (see [CLI](cli.md))

### Config Locality

Configuration should be set where it makes sense:
- `$GALE_HOME`: where the database (and later, config) lives
- Config file: persisted settings that rarely change
- Flags: per-invocation choices

---

## Module Size

### Keep Files Focused

Each file should have one clear responsibility. Signs a file needs splitting:

- **Multiple "setup" functions** for different subsystems
- **Mix of concerns** (config parsing + state management + business logic)
- **> 200 lines** with distinct logical sections

**Good** - Separate modules for each responsibility:
```
gale-store/src/
├── database/      # Opening, migrations
│   ├── mod.rs
│   └── migrate.rs
├── models/        # One file per model, each owning its queries
│   ├── applicant.rs
│   └── school.rs
└── lib.rs
```

### Follow Existing Patterns

When adding new subsystems, check how existing ones are structured:
- Does `models/` have a pattern? Follow it for the next model
- Does the crate have a module per subsystem? Don't inline.

---

## Avoiding Dead Code

### Only Write What's Needed

Don't write speculative code. Every public method should have a caller.

**Bad** - Methods "for future use":
```rust
impl Store {
    pub fn connection(&self) -> &Connection { &self.conn }  // Never called
    pub fn into_inner(self) -> Connection { self.conn }     // Actually used
}
```

**Good** - Only what's needed:
```rust
impl Store {
    pub fn into_inner(self) -> Connection { self.conn }
}
```

**Before adding code, ask:**
1. Is there a caller for this right now?
2. Am I adding this "just in case"?
3. Will this show up as a dead_code warning?

If `#[allow(dead_code)]` is needed, the code probably shouldn't exist yet.

---

## Database Models

### Models Own Their Query Behavior

Database models are structs that define their own query methods, taking the database handle as a parameter. Do **not** add `impl Database` methods in separate files.

```rust
// Bad — spreading queries across impl Database blocks
impl Database {
    pub fn get_applicant(&self, id: &ApplicantId) -> Result<Applicant, StoreError> { ... }
}

// Good — the model owns its queries
impl Applicant {
    pub fn get(id: &ApplicantId, db: &Database) -> Result<Option<Self>, StoreError> { ... }
    pub fn create(name: &str, db: &Database) -> Result<Self, StoreError> { ... }
}
```

### Append-Only Tables Use INSERT OR IGNORE

Log-like tables (observed traits, match runs) are append-only. Use `INSERT OR IGNORE`, not `INSERT OR REPLACE` — if the key exists, the data hasn't changed:

```rust
// Bad — overwrites existing entries
"INSERT OR REPLACE INTO trait_log ..."

// Good — no-op if key exists
"INSERT OR IGNORE INTO trait_log ..."
```

Name the write method `log()`, not `upsert()` or `insert()`, to signal append-only semantics.

### Never Use Raw Strings for Structured Data

Model fields use domain types (`ApplicantId`, `License`, an enum for a closed set of tags), not raw `String`. Where SQLite needs a different encoding, a wrapper type does the conversion, and it never appears on a public struct: the public struct uses the domain type, and a private `Row` handles ser/de:

```rust
// Bad — raw strings lose type safety and allow invalid data
pub struct Application {
    pub applicant: String,
    pub license: String,
}

// Good — public struct uses domain types, internal Row handles ser/de
pub struct Application {
    pub applicant: ApplicantId,
    pub license: License,
}

struct Row {
    applicant: i64,
    license: String,
}

impl TryFrom<Row> for Application { ... }
```

### Model Methods Take Typed Parameters

Model methods accept domain types, not strings. Convert internally for binding:

```rust
// Bad
pub fn for_applicant(applicant: &str, db: &Database) { ... }

// Good
pub fn for_applicant(applicant: &ApplicantId, db: &Database) -> Result<Vec<Self>, StoreError> { ... }
```

---

## Imports

### Import, Don't Inline Paths

If you use a type more than once, import it. Don't repeat full paths:

```rust
// Bad
fn rank(a: gale_doe::ApplicantId) -> gale_doe::ApplicantId { ... }

// Good
use gale_doe::ApplicantId;
fn rank(a: ApplicantId) -> ApplicantId { ... }
```

### Shared Dependencies Live in the Workspace

Versions of shared dependencies are declared once in the root `Cargo.toml` under `[workspace.dependencies]`; crates use `dep = { workspace = true }`. Every crate opts into the workspace lints with `[lints] workspace = true`.

---

## Quick Reference

| Pattern | Example |
|---------|---------|
| Error type | `#[derive(Debug, Error)] pub enum FooError` |
| Error variant | `#[error("message: {0}")] Variant(String)` |
| From conversion | `#[error("inner")] Inner(#[from] InnerError)` |
| Serialize | `#[derive(Serialize, Deserialize)]` |
| Option field | `#[serde(skip_serializing_if = "Option::is_none")]` |
| Public export | `pub use module::Type;` |
| Method order | constructors → `/* Getters */` → `/* Setters */` |
| Predicate names | `is_*`, `can_*`, `has_*` |
| Workspace dep | `serde = { workspace = true }` |

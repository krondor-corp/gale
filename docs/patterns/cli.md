# CLI Architecture: The Op Pattern and the Formatting Boundary

## The Problem

CLI tools tend to accumulate formatting logic inside command handlers. A command parses args, does work, builds a string with `format!()`, and prints it. This works until you want to change how output looks — then you're editing business logic to fix presentation. Colors, tables and error formatting all end up tangled with the actual operation.

The solution is a clean split: **ops do work and return data, formatting is a separate concern at the boundary.**

## Layout

```
crates/gale-cli/src/
├── main.rs            # The boundary: parse, run, print, exit code
├── lib.rs             # Top-level command_enum! (the `Command` enum)
├── version.rs         # BuildInfo, populated by build.rs
├── context/
│   └── paths.rs       # $GALE_HOME and the database path
└── cli/
    ├── args.rs        # Global args (`--plain`) + the subcommand
    ├── op.rs          # The Op trait + command_enum! macro
    ├── ops/           # One file (or module) per command
    │   ├── version.rs
    │   └── db/        # `gale db <subcommand>`
    │       ├── mod.rs
    │       └── path.rs
    └── ui/            # Presentation helpers, used by Display impls
        ├── mod.rs     # Plain mode
        ├── colors.rs  # Semantic colorers
        ├── output.rs  # Key/value lines, error chain formatter
        └── stream.rs  # Emitter: items streamed by long-running ops
```

## The Op Pattern

Every CLI command is a struct that implements the `Op` trait (`cli/op.rs`):

```rust
#[async_trait]
pub trait Op {
    type Context;
    type Error: Error + Send + Sync + 'static;
    type Output: Display + serde::Serialize + Send;

    async fn build_context(&self) -> Result<Self::Context, Self::Error>;
    async fn run(&self, ctx: Self::Context) -> Result<Self::Output, Self::Error>;
}
```

An op builds the context it needs, does its work, and returns typed data or a typed error. That's it. The op never prints, never colors, never touches the terminal.

### Context

Each op declares its own `Context` type. `build_context` resolves it — reading `$GALE_HOME`, opening the store — and errors there are setup-time failures (no home directory, a database that won't open). `run` then takes the context by value:

- `gale version` has `Context = ()`: it needs nothing.
- `gale db path` has `Context = PathBuf`: the resolved `$GALE_HOME`.

Ops that open the database will take a store handle as their context.

### Anatomy of an Op

Here's the full pattern for a single command. Every op file follows this structure:

```rust
// 1. The command struct — clap parses args into this
#[derive(Args, Debug, Clone)]
pub struct Path;

// 2. The output struct — Serialize for `--plain`, Display for humans
#[derive(Debug, serde::Serialize)]
pub struct PathOutput {
    pub home: PathBuf,
    pub db: PathBuf,
    pub exists: bool,
}

// 3. The error enum — one variant per failure mode
#[derive(Debug, thiserror::Error)]
pub enum PathError {
    #[error(transparent)]
    Paths(#[from] PathsError),
}

// 4. The Op impl — does work, returns data
#[async_trait]
impl Op for Path {
    type Context = PathBuf;
    type Output = PathOutput;
    type Error = PathError;

    async fn build_context(&self) -> Result<PathBuf, Self::Error> {
        Ok(paths::home_dir()?)
    }

    async fn run(&self, home: PathBuf) -> Result<Self::Output, Self::Error> {
        let db = paths::db_path(&home);
        let exists = db.exists();
        Ok(PathOutput { home, db, exists })
    }
}

// 5. The Display impl — all presentation
impl fmt::Display for PathOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", ui::ident(self.db.display().to_string()))?;
        if !self.exists {
            write!(f, " {}", ui::dim("(not created yet)"))?;
        }
        Ok(())
    }
}
```

### The `command_enum!` Macro

Clap needs a single enum of all subcommands. Writing the dispatch by hand for every command is boilerplate. The `command_enum!` macro (in `cli/op.rs`, used in `lib.rs`) generates it:

```rust
crate::command_enum! {
    /// Inspect the SQLite knowledge graph.
    #[command(subcommand)] (Db, ops::Db),
    /// Show version and build information.
    (Version, ops::Version),
}
```

This expands to:

1. **`Command`** — a clap `#[derive(Subcommand)]` enum with a variant per op
2. **`OpOutput`** — an `#[serde(untagged)]` enum wrapping each op's `Output` type
3. **`OpError`** — an enum wrapping each op's `Error` type (with `#[error(transparent)]`)
4. **`Op` impl for `Command`** — dispatches each variant through its own `build_context → run`
5. **`Display` impl for `OpOutput`** — delegates to each variant's `Display`

Doc comments and clap attributes before an entry land on its `Command` variant, so `///` lines become the `--help` text.

Adding a new command is: write the struct + output + error + `Op` impl, then add one line to the `command_enum!`.

### Profile-gated commands

An entry can be gated to a build profile with an optional leading `cfg(<predicate>):` prefix. The macro threads the `#[cfg(<predicate>)]` onto every generated site for that entry — the `Command` variant, its `OpOutput`/`OpError` variants, and the dispatch arms — so the command is wholly present or wholly absent:

```rust
command_enum! {
    (Version, ops::Version),
    cfg(debug_assertions): (Clean, ops::Clean),   // debug builds only
}
```

The prefix is a bare `cfg(...):`, **not** `#[cfg(...)]` — a `#[cfg(...)]` would be ambiguous with the clap `#[…]` attribute repetition that follows. Gate the op's `pub mod` / re-export in `ops/mod.rs` with the same `#[cfg(...)]` so the unused code is compiled out too.

### Nesting

Subcommand groups (like `gale db path`) are a clap `Subcommand` enum that itself implements `Op`, with its own output and error enums:

```rust
// cli/ops/db/mod.rs
#[derive(Subcommand, Debug, Clone)]
pub enum Db {
    /// Print where the database lives: `$GALE_HOME/gale.db`.
    Path(path::Path),
}

#[derive(Debug, serde::Serialize)]
#[serde(untagged)]
pub enum DbOutput {
    Path(path::PathOutput),
}

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error(transparent)]
    Path(#[from] path::PathError),
}

#[async_trait]
impl Op for Db {
    type Context = ();
    type Output = DbOutput;
    type Error = DbError;

    async fn build_context(&self) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn run(&self, _ctx: ()) -> Result<Self::Output, Self::Error> {
        Ok(match self {
            Db::Path(c) => DbOutput::Path(c.run(c.build_context().await?).await?),
        })
    }
}
```

The top-level `command_enum!` then includes `#[command(subcommand)] (Db, ops::Db)`.

## The Formatting Boundary

The boundary is `main.rs`. It is deliberately thin:

```rust
#[tokio::main]
async fn main() -> ExitCode {
    let args = Args::parse();

    ui::set_plain(args.plain);
    if args.plain || !std::io::stdout().is_terminal() {
        owo_colors::set_override(false);
    }

    match args.command.run(()).await {
        Ok(output) => {
            if args.plain {
                let json = serde_json::to_string_pretty(&output)
                    .expect("OpOutput serialize never fails");
                if json != "null" && json != "{}" {
                    println!("{json}");
                }
            } else {
                print!("{output}");          // <-- Display does all formatting
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", ui::format_error(&e));
            ExitCode::from(1)
        }
    }
}
```

All presentation logic lives in `Display` impls on the output types; the JSON form comes from `Serialize` on the same types. The boundary picks one.

### Where Each Concern Lives

```
┌─────────────────┐     ┌───────────────┐     ┌──────────────────┐
│   main.rs       │     │ Op::run       │     │ Display impl     │
│   (boundary)    │────>│ (pure logic)  │────>│ (presentation)   │
│                 │     │               │     │                  │
│ • parse args    │     │ • store reads │     │ • colors         │
│ • --plain/JSON  │     │ • engine runs │     │ • layout         │
│ • println!()    │     │ • validation  │     │ • human-readable │
│ • error chain   │     │ • returns     │     │   formatting     │
│ • exit codes    │     │   typed data  │     │                  │
└─────────────────┘     └───────────────┘     └──────────────────┘
```

**Ops never:**
- Print to stdout/stderr
- Use color or styling
- Check terminal width or TTY status

**Display impls own:**
- All color and styling, through `ui::` helpers
- Human-readable formatting of ids, paths, scores and timestamps

**The boundary owns:**
- Arg parsing
- Calling the op and printing via `Display` or JSON
- Error formatting (colored error chain to stderr)
- Exit codes (0 success, 1 error)

## Streaming Ops

An op that runs until interrupted (`gale watch`) cannot hand its output to `main.rs` at the end. Such an op takes a `ui::Emitter` in its `Context` and passes it typed items as they happen; its `run` still returns a final `Output` when it stops (for `watch`, after `--max-changes`).

```rust
type Context = (SemanticStore, MatchPolicy, Emitter);

emitter.emit(&Tick::Changed { run, diff });   // typed data, never a string
```

The emitter applies the boundary's rules, so the op still formats nothing: each item prints through its `Display` impl, or under `--plain` as one compact JSON object per line (JSON Lines). Use it only for ops that stream; everything else returns its output.

## The `ui` Module

All formatting helpers live in `cli/ui/`. Display impls use these instead of calling `owo-colors` directly:

```rust
ui::ident(path)              // cyan — identifiers: paths, applicant and school ids
ui::dim("(not created yet)") // dimmed — secondary info, hints
ui::label("db", path)        // `db: <value>` with the label dimmed
ui::format_error(&err)       // ✗ msg \n  caused by: ...  (stderr, boundary only)
```

Each colorer names *what the text is*, not what color it gets, so the palette stays swappable in one place. Add a helper when a second Display impl needs the same styling; until then keep the module to what has callers.

### Error Chains

Error formatting is handled by `ui::format_error()` at the boundary. It prints the error, then a `caused by:` line per `source()` in the chain. Individual ops keep using `thiserror` — nothing changes about how errors are defined or propagated.

### `--plain` Mode and Color Control

The global `--plain` flag (defined in `cli/args.rs`, accepted before or after the subcommand) does three things:

1. Prints the op's output as pretty JSON (`Serialize`) instead of `Display`. Unit-shaped outputs (`null`, `{}`) print nothing.
2. Calls `owo_colors::set_override(false)` — strips ANSI codes globally.
3. Calls `ui::set_plain(true)` — `ui::` helpers return undecorated text, and errors print as `error: …`.

Colors are also suppressed when `NO_COLOR` is set or stdout is not a TTY.

Because `--plain` is the JSON output, there is no separate `--json` flag. Every op's `Output` must derive `Serialize`; the trait bound enforces it.

## Adding a New Command

1. Create `crates/gale-cli/src/cli/ops/<name>.rs` (or `ops/<group>/<name>.rs`)
2. Define the arg struct with `#[derive(Args)]`
3. Define the output struct with `#[derive(Serialize)]` and a `Display` impl
4. Define the error enum with `#[derive(thiserror::Error)]`
5. Implement `Op` — resolve the context in `build_context`, return the output from `run`, never print
6. Add the variant to the parent `command_enum!` (or group enum), with a `///` doc comment for `--help`
7. Add an end-to-end test in `crates/gale-cli/tests/cli.rs`

## Reference Projects

Other Rust CLIs using variants of the execution/formatting split:

- **cargo** — commands return structured results, formatting happens in the `shell` module. Colors via `anstyle`.
- **ripgrep** — the `Printer` trait separates search execution from output formatting. Different printers handle text, JSON, and summary modes.
- **eza** — file metadata collection is separate from grid/table/long-format rendering.
- **rustup** — operations return results, the `term2` module handles all terminal interaction.

The common thread: commands are pure functions from input to structured output. A separate layer decides how to render that output for humans.

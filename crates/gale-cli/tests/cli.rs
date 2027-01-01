//! End-to-end: run the built `gale` binary the way a user would.

use std::path::Path;
use std::process::{Command, Output};

/// Run `gale` with `$GALE_HOME` pointed at `home`.
fn gale(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gale"))
        .args(args)
        .env("GALE_HOME", home)
        .env_remove("NO_COLOR")
        .output()
        .expect("gale runs")
}

fn stdout(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("utf-8 stdout")
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("utf-8 stderr")
}

fn parse_json(out: &Output) -> serde_json::Value {
    assert!(
        out.status.success(),
        "command failed:\nstdout: {}\nstderr: {}",
        stdout(out),
        stderr(out)
    );
    serde_json::from_str(&stdout(out)).expect("valid JSON output")
}

#[test]
fn alice_asks_for_help_and_sees_every_command() {
    let home = tempfile::tempdir().unwrap();
    let out = gale(home.path(), &["--help"]);
    assert!(out.status.success());
    let help = stdout(&out);
    for needle in ["version", "db", "ingest", "trait", "graph", "--plain"] {
        assert!(help.contains(needle), "help is missing {needle}:\n{help}");
    }
}

#[test]
fn alice_reads_the_version_as_text_and_as_json() {
    let home = tempfile::tempdir().unwrap();

    // Pretty form: one line naming the crate version.
    let out = gale(home.path(), &["version"]);
    assert!(out.status.success());
    assert!(stdout(&out).starts_with(&format!("gale {}", env!("CARGO_PKG_VERSION"))));

    // `--plain`: JSON with the same version.
    let out = gale(home.path(), &["--plain", "version"]);
    let json = parse_json(&out);
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
    assert!(json["git_hash"].is_string());
}

#[test]
fn alice_finds_and_initializes_the_database_under_gale_home() {
    let home = tempfile::tempdir().unwrap();
    let db = home.path().join("gale.db");

    // Nothing there yet: `db path` reports it as missing without creating it.
    let out = gale(home.path(), &["db", "path"]);
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(text.contains(&db.display().to_string()));
    assert!(text.contains("not created yet"));
    assert!(!db.exists());

    // Querying the graph before `db init` fails with a helpful message.
    let out = gale(home.path(), &["graph", "show", "alice"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("gale db init"));

    // First `db init` creates the database and runs migrations.
    let out = gale(home.path(), &["db", "init", "--plain"]);
    let json = parse_json(&out);
    assert_eq!(json["db"], db.display().to_string());
    assert_eq!(json["created"], true);
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["revision"], 0);
    assert!(db.exists());

    // Second `db init` is idempotent and reports `created: false`.
    let out = gale(home.path(), &["db", "init", "--plain"]);
    let json = parse_json(&out);
    assert_eq!(json["created"], false);
    assert_eq!(json["schema_version"], 1);

    // `db path --plain` now reports `exists: true`.
    let out = gale(home.path(), &["db", "path", "--plain"]);
    let json = parse_json(&out);
    assert_eq!(json["db"], db.display().to_string());
    assert_eq!(json["home"], home.path().display().to_string());
    assert_eq!(json["exists"], true);
}

#[test]
fn alice_ingests_a_doe_feed_updates_traits_and_queries_the_graph_as_of_past_times() {
    let home = tempfile::tempdir().unwrap();
    assert!(gale(home.path(), &["db", "init"]).status.success());

    // Write a JSONL feed with Alice, P.S. 11, P.S. 42, and initial traits.
    let feed_path = home.path().join("doe.jsonl");
    std::fs::write(
        &feed_path,
        r#"
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice Rivera"}
{"type": "node", "kind": "employer", "external_id": "ps-11", "label": "P.S. 11"}
{"type": "node", "kind": "employer", "external_id": "ps-42", "label": "P.S. 42"}
{"type": "edge", "src": "alice", "rel": "prefers", "dst": "ps-11", "weight": 0.9, "source": "portal"}
{"type": "attr", "node": "alice", "key": "years_experience", "value": 4, "source": "doe-hr"}
"#,
    )
    .unwrap();
    let feed_str = feed_path.to_str().unwrap();

    // T1 (09:00): initial ingest creates revision 1.
    let out = gale(
        home.path(),
        &[
            "ingest",
            feed_str,
            "--at",
            "2026-04-01T09:00:00Z",
            "--plain",
        ],
    );
    let json = parse_json(&out);
    assert_eq!(json["revision"], 1);
    assert_eq!(json["changed"], true);
    assert_eq!(json["nodes_created"], 3);
    assert_eq!(json["edges_created"], 1);
    assert_eq!(json["attrs_created"], 1);

    // Re-ingesting the same file is idempotent and stays on revision 1.
    let out = gale(
        home.path(),
        &[
            "ingest",
            feed_str,
            "--at",
            "2026-04-01T09:30:00Z",
            "--plain",
        ],
    );
    let json = parse_json(&out);
    assert_eq!(json["revision"], 1);
    assert_eq!(json["changed"], false);
    assert_eq!(json["unchanged"], 5);

    // T2 (10:00): update Alice's preference weight for P.S. 11, add P.S. 42, and bump experience.
    let out = gale(
        home.path(),
        &[
            "trait",
            "set",
            "alice",
            "prefers",
            "ps-11",
            "--weight",
            "0.4",
            "--source",
            "portal",
            "--at",
            "2026-04-01T10:00:00Z",
            "--plain",
        ],
    );
    let json = parse_json(&out);
    assert_eq!(json["revision"], 2);
    assert_eq!(json["outcome"], "replaced");
    assert_eq!(json["trait_kind"], "edge");

    let out = gale(
        home.path(),
        &[
            "trait",
            "set",
            "alice",
            "prefers",
            "ps-42",
            "--weight",
            "0.95",
            "--value",
            r#"{"rank": 1}"#,
            "--at",
            "2026-04-01T10:00:00Z",
            "--plain",
        ],
    );
    let json = parse_json(&out);
    assert_eq!(json["revision"], 3);
    assert_eq!(json["outcome"], "created");

    let out = gale(
        home.path(),
        &[
            "trait",
            "set",
            "alice",
            "years_experience",
            "--value",
            "5",
            "--at",
            "2026-04-01T10:00:00Z",
            "--plain",
        ],
    );
    let json = parse_json(&out);
    assert_eq!(json["revision"], 4);
    assert_eq!(json["outcome"], "replaced");
    assert_eq!(json["trait_kind"], "attr");

    // T3 (11:00): Alice withdraws her preference for P.S. 11.
    let out = gale(
        home.path(),
        &[
            "trait",
            "unset",
            "alice",
            "prefers",
            "ps-11",
            "--at",
            "2026-04-01T11:00:00Z",
            "--plain",
        ],
    );
    let json = parse_json(&out);
    assert_eq!(json["revision"], 5);
    assert_eq!(json["changed"], true);
    assert!(json["closed"]["valid_to"].is_string());

    // `gale graph show alice --as-of 2026-04-01T09:00:00Z` shows T1 state.
    let out = gale(
        home.path(),
        &[
            "graph",
            "show",
            "alice",
            "--as-of",
            "2026-04-01T09:00:00Z",
            "--plain",
        ],
    );
    let json = parse_json(&out);
    assert_eq!(json["revision"], 1);
    assert_eq!(json["attrs"][0]["value"], 4);
    assert_eq!(json["outgoing"].as_array().unwrap().len(), 1);
    assert_eq!(json["outgoing"][0]["node"]["external_id"], "ps-11");
    assert_eq!(json["outgoing"][0]["edge"]["weight"], 0.9);

    // `gale graph show alice` (current) shows only P.S. 42 and 5 years experience.
    let out = gale(home.path(), &["graph", "show", "alice", "--plain"]);
    let json = parse_json(&out);
    assert_eq!(json["revision"], 5);
    assert_eq!(json["attrs"][0]["value"], 5);
    assert_eq!(json["outgoing"].as_array().unwrap().len(), 1);
    assert_eq!(json["outgoing"][0]["node"]["external_id"], "ps-42");

    // `gale graph show ps-42` shows Alice as an incoming `prefers` neighbor.
    let out = gale(home.path(), &["graph", "show", "ps-42", "--plain"]);
    let json = parse_json(&out);
    assert_eq!(json["incoming"].as_array().unwrap().len(), 1);
    assert_eq!(json["incoming"][0]["node"]["external_id"], "alice");

    // `gale trait show alice --history` preserves every closed and open row.
    let out = gale(
        home.path(),
        &["trait", "show", "alice", "--history", "--plain"],
    );
    let json = parse_json(&out);
    assert_eq!(json["attrs"].as_array().unwrap().len(), 2);
    assert_eq!(json["edges"].as_array().unwrap().len(), 3);

    // Human-readable output runs cleanly without `--plain`.
    for cmd in [
        &["trait", "show", "alice"][..],
        &["graph", "show", "alice"][..],
        &["graph", "show", "ps-42"][..],
    ] {
        let out = gale(home.path(), cmd);
        assert!(out.status.success(), "cmd {cmd:?} failed: {}", stderr(&out));
        assert!(!stdout(&out).trim().is_empty());
    }
}

#[test]
fn bob_unsets_a_scalar_attribute_and_bad_trait_flags_fail_cleanly() {
    let home = tempfile::tempdir().unwrap();
    assert!(gale(home.path(), &["db", "init"]).status.success());

    let feed = home.path().join("bob.jsonl");
    std::fs::write(
        &feed,
        r#"{"type": "node", "kind": "applicant", "external_id": "bob", "label": "Bob Chen"}"#,
    )
    .unwrap();
    assert!(gale(home.path(), &["ingest", feed.to_str().unwrap()])
        .status
        .success());

    // Setting a scalar attribute and then unsetting it closes the row.
    let out = gale(
        home.path(),
        &[
            "trait",
            "set",
            "bob",
            "bilingual",
            "--value",
            "true",
            "--plain",
        ],
    );
    let set_json = parse_json(&out);
    assert_eq!(set_json["outcome"], "created");
    assert_eq!(set_json["attr"]["value"], true);

    let out = gale(
        home.path(),
        &["trait", "unset", "bob", "bilingual", "--plain"],
    );
    let unset_json = parse_json(&out);
    assert_eq!(unset_json["changed"], true);
    assert_eq!(unset_json["trait_kind"], "attr");
    assert!(unset_json["closed"]["valid_to"].is_string());

    // Missing both `<dst>` and `--value` fails with an actionable error.
    let out = gale(home.path(), &["trait", "set", "bob", "bilingual"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("--value"));

    // `--weight` without `<dst>` fails cleanly.
    let out = gale(
        home.path(),
        &[
            "trait",
            "set",
            "bob",
            "bilingual",
            "--value",
            "true",
            "--weight",
            "1.0",
        ],
    );
    assert!(!out.status.success());
    assert!(stderr(&out).contains("--weight"));

    // Invalid JSON in `--value` fails cleanly.
    let out = gale(
        home.path(),
        &["trait", "set", "bob", "notes", "--value", "{bad"],
    );
    assert!(!out.status.success());
    assert!(stderr(&out).contains("invalid JSON"));
}

#[test]
fn an_unknown_command_fails() {
    let home = tempfile::tempdir().unwrap();
    let out = gale(home.path(), &["nope"]);
    assert!(!out.status.success());
}

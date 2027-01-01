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
    for needle in [
        "version", "db", "ingest", "trait", "graph", "embed", "similar", "seed", "history",
        "--plain",
    ] {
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
    assert_eq!(json["schema_version"], 3);
    assert_eq!(json["revision"], 0);
    assert!(db.exists());

    // Second `db init` is idempotent and reports `created: false`.
    let out = gale(home.path(), &["db", "init", "--plain"]);
    let json = parse_json(&out);
    assert_eq!(json["created"], false);
    assert_eq!(json["schema_version"], 3);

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
fn alice_embeds_free_text_traits_queries_similar_vacancies_and_re_embeds_on_change() {
    let home = tempfile::tempdir().unwrap();
    assert!(gale(home.path(), &["db", "init"]).status.success());

    let feed_path = home.path().join("semantic-doe.jsonl");
    std::fs::write(
        &feed_path,
        r#"
{"type": "node", "kind": "credential", "external_id": "cert-math", "label": "Mathematics 7-12"}
{"type": "node", "kind": "credential", "external_id": "cert-art", "label": "Visual Arts K-12"}
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice Rivera"}
{"type": "node", "kind": "vacancy", "external_id": "vac-math", "label": "Math Teacher (P.S. 11)"}
{"type": "node", "kind": "vacancy", "external_id": "vac-art", "label": "Studio Art Teacher (P.S. 42)"}

{"type": "edge", "src": "alice", "rel": "holds", "dst": "cert-math", "source": "nysed"}
{"type": "edge", "src": "vac-math", "rel": "requires", "dst": "cert-math", "source": "doe-hr"}
{"type": "edge", "src": "vac-art", "rel": "requires", "dst": "cert-art", "source": "doe-hr"}

{"type": "attr", "node": "alice", "key": "years_experience", "value": 5, "source": "doe-hr"}
{"type": "attr", "node": "alice", "key": "statement", "value": "Bilingual algebra geometry and calculus mathematics teacher for high schools", "source": "portal"}
{"type": "attr", "node": "vac-math", "key": "description", "value": "Seeking bilingual high school mathematics teacher for algebra geometry and calculus", "source": "doe-hr"}
{"type": "attr", "node": "vac-art", "key": "description", "value": "Elementary ceramics sculpture watercolor painting and studio art instructor", "source": "doe-hr"}
"#,
    )
    .unwrap();
    let feed_str = feed_path.to_str().unwrap();

    // 1. Ingest at 09:00 (revision 1).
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
    let ingest = parse_json(&out);
    assert_eq!(ingest["revision"], 1);

    // 2. `gale embed --plain` embeds the 3 free-text attrs (skipping numeric years_experience).
    let out = gale(home.path(), &["embed", "--plain"]);
    let emb1 = parse_json(&out);
    assert_eq!(emb1["scanned"], 3);
    assert_eq!(emb1["embedded"], 3);
    assert_eq!(emb1["skipped"], 0);
    assert_eq!(emb1["dimensions"], 384);

    // Re-running `gale embed` is idempotent.
    let out = gale(home.path(), &["embed", "--plain"]);
    let emb_repeat = parse_json(&out);
    assert_eq!(emb_repeat["embedded"], 0);
    assert_eq!(emb_repeat["skipped"], 3);

    // 3. `gale similar alice --kind vacancy -k 2 --plain` ranks vac-math #1 with both semantic & graph scores.
    let out = gale(
        home.path(),
        &[
            "similar", "alice", "--kind", "vacancy", "-k", "2", "--rel", "holds", "--rel",
            "requires", "--plain",
        ],
    );
    let sim1 = parse_json(&out);
    assert_eq!(sim1["query"]["external_id"], "alice");
    assert_eq!(sim1["matches"].as_array().unwrap().len(), 2);
    assert_eq!(sim1["matches"][0]["node"]["external_id"], "vac-math");
    assert_eq!(sim1["matches"][0]["score"]["graph"], 1.0);
    assert_eq!(
        sim1["matches"][0]["score"]["shared_neighbors"][0],
        "cert-math"
    );
    assert!(sim1["matches"][0]["score"]["semantic"].as_f64().unwrap() > 0.5);

    // Pretty output renders cleanly too.
    let out = gale(
        home.path(),
        &["similar", "alice", "--kind", "vacancy", "-k", "1"],
    );
    assert!(out.status.success());
    let pretty = stdout(&out);
    assert!(pretty.contains("vac-math"));
    assert!(pretty.contains("score:"));

    // 4. At 11:00 (revision 2), Alice pivots her statement and credential to studio art.
    assert!(gale(
        home.path(),
        &[
            "trait",
            "set",
            "alice",
            "statement",
            "--value",
            "\"Elementary ceramics sculpture watercolor painting and studio art instructor\"",
            "--at",
            "2026-04-01T11:00:00Z",
        ],
    )
    .status
    .success());
    assert!(gale(
        home.path(),
        &[
            "trait",
            "unset",
            "alice",
            "holds",
            "cert-math",
            "--at",
            "2026-04-01T11:00:00Z",
        ],
    )
    .status
    .success());
    assert!(gale(
        home.path(),
        &[
            "trait",
            "set",
            "alice",
            "holds",
            "cert-art",
            "--at",
            "2026-04-01T11:00:00Z",
        ],
    )
    .status
    .success());

    // 5. `gale embed --since 1 --plain` embeds only Alice's new statement.
    let out = gale(home.path(), &["embed", "--since", "1", "--plain"]);
    let emb2 = parse_json(&out);
    assert_eq!(emb2["scanned"], 1);
    assert_eq!(emb2["embedded"], 1);

    // Current `gale similar` now ranks vac-art #1.
    let out = gale(
        home.path(),
        &[
            "similar", "alice", "--kind", "vacancy", "-k", "2", "--plain",
        ],
    );
    let sim_now = parse_json(&out);
    assert_eq!(sim_now["matches"][0]["node"]["external_id"], "vac-art");

    // Historical `gale similar --as-of 2026-04-01T10:00:00Z` still uses Alice's old rev-1 vector and ranks vac-math #1.
    let out = gale(
        home.path(),
        &[
            "similar",
            "alice",
            "--kind",
            "vacancy",
            "-k",
            "2",
            "--as-of",
            "2026-04-01T10:00:00Z",
            "--plain",
        ],
    );
    let sim_past = parse_json(&out);
    assert_eq!(sim_past["matches"][0]["node"]["external_id"], "vac-math");

    // `--all` and `--since` are mutually exclusive.
    let out = gale(home.path(), &["embed", "--all", "--since", "1"]);
    assert!(!out.status.success());

    // `gale graph show alice` continues to work on the same SQLite database after vec0 tables exist.
    let out = gale(home.path(), &["graph", "show", "alice", "--plain"]);
    let view = parse_json(&out);
    assert_eq!(view["node"]["external_id"], "alice");
}

#[test]
fn alice_seeds_a_world_twice_gets_the_same_bytes_and_ingests_it_under_schema_doe() {
    let home = tempfile::tempdir().unwrap();
    let first = home.path().join("world-a");
    let second = home.path().join("world-b");
    let seed = |out: &Path| {
        let out = out.to_str().unwrap().to_string();
        gale(
            home.path(),
            &[
                "seed",
                "world",
                "--seed",
                "1",
                "--applicants",
                "50",
                "--out",
                &out,
                "--plain",
            ],
        )
    };

    // `--plain` reports the manifest: counts, data hashes and every file.
    let json = parse_json(&seed(&first));
    assert_eq!(json["seed"], 1);
    assert_eq!(json["asof"], "2026-06-01");
    assert_eq!(json["counts"]["applicants"], 50);
    for name in [
        "applicants.jsonl",
        "schools.jsonl",
        "vacancies.jsonl",
        "truth.json",
    ] {
        assert!(json["files"][name]["sha256"].is_string(), "{name} missing");
    }
    assert!(json["data"]["data/seed/dist.toml"].is_string());

    // A second run writes identical bytes.
    parse_json(&seed(&second));
    for name in [
        "applicants.jsonl",
        "schools.jsonl",
        "vacancies.jsonl",
        "truth.json",
        "manifest.json",
    ] {
        let a = std::fs::read(first.join(name)).unwrap();
        let b = std::fs::read(second.join(name)).unwrap();
        assert_eq!(a, b, "{name} differs between runs");
    }

    // Every file goes straight into `gale ingest --schema doe`.
    assert!(gale(home.path(), &["db", "init"]).status.success());
    for name in ["schools.jsonl", "vacancies.jsonl", "applicants.jsonl"] {
        let file = first.join(name);
        let out = gale(
            home.path(),
            &[
                "ingest",
                file.to_str().unwrap(),
                "--schema",
                "doe",
                "--plain",
            ],
        );
        assert_eq!(parse_json(&out)["changed"], true, "{name}");
    }

    // The first applicant has a template statement for the semantic layer.
    let out = gale(home.path(), &["graph", "show", "app:00001", "--plain"]);
    assert!(stdout(&out).contains("applicant_statement"));
}

#[test]
fn an_unknown_command_fails() {
    let home = tempfile::tempdir().unwrap();
    let out = gale(home.path(), &["nope"]);
    assert!(!out.status.success());
}

#[test]
fn alice_ingests_a_doe_feed_with_schema_doe_and_invalid_vocabulary_is_rejected() {
    let home = tempfile::tempdir().unwrap();
    assert!(gale(home.path(), &["db", "init"]).status.success());

    // A valid NYC DOE feed passes `--schema doe`.
    let valid_feed = home.path().join("valid-doe.jsonl");
    std::fs::write(
        &valid_feed,
        r#"
{"type": "node", "kind": "borough", "external_id": "boro-m", "label": "Manhattan"}
{"type": "node", "kind": "school", "external_id": "01M015", "label": "P.S. 015 Roberto Clemente"}
{"type": "node", "kind": "vacancy", "external_id": "vac-01m015-swd", "label": "SWD 1-6 ICT"}
{"type": "node", "kind": "license_area", "external_id": "lic-swd-1-6", "label": "SWD 1-6"}
{"type": "node", "kind": "certificate", "external_id": "cert-9014", "label": "Students with Disabilities (grades 1-6)"}
{"type": "node", "kind": "applicant", "external_id": "alice", "label": "Alice Rivera"}
{"type": "edge", "src": "01M015", "rel": "located_in", "dst": "boro-m"}
{"type": "edge", "src": "01M015", "rel": "has_vacancy", "dst": "vac-01m015-swd"}
{"type": "edge", "src": "vac-01m015-swd", "rel": "requires_license", "dst": "lic-swd-1-6"}
{"type": "edge", "src": "alice", "rel": "holds_certificate", "dst": "cert-9014"}
{"type": "edge", "src": "alice", "rel": "prefers", "dst": "boro-m", "weight": 0.9}
{"type": "attr", "node": "alice", "key": "clearance", "value": "cleared"}
{"type": "attr", "node": "vac-01m015-swd", "key": "setting", "value": "ict"}
"#,
    )
    .unwrap();

    let out = gale(
        home.path(),
        &[
            "ingest",
            valid_feed.to_str().unwrap(),
            "--schema",
            "doe",
            "--plain",
        ],
    );
    let json = parse_json(&out);
    assert_eq!(json["schema"], "doe");
    assert_eq!(json["revision"], 1);
    assert_eq!(json["nodes_created"], 6);
    assert_eq!(json["edges_created"], 5);
    assert_eq!(json["attrs_created"], 2);

    // An invalid relation or node kind under `--schema doe` fails with the line
    // number and rolls back the batch atomically.
    let bad_feed = home.path().join("bad-doe.jsonl");
    std::fs::write(
        &bad_feed,
        r#"{"type": "node", "kind": "applicant", "external_id": "bob"}
{"type": "edge", "src": "01M015", "rel": "holds_certificate", "dst": "cert-9014"}
"#,
    )
    .unwrap();

    let out = gale(
        home.path(),
        &["ingest", bad_feed.to_str().unwrap(), "--schema", "doe"],
    );
    assert!(!out.status.success());
    let err_text = stderr(&out);
    assert!(
        err_text.contains("line 2") && err_text.contains("holds_certificate"),
        "expected DOE schema error on line 2, got:\n{err_text}"
    );

    // Rollback verified: `bob` was not inserted.
    let out = gale(home.path(), &["graph", "show", "bob"]);
    assert!(!out.status.success());
}

#[test]
fn alice_loads_her_hiring_history_twice_and_checks_which_kinds_are_missing() {
    let home = tempfile::tempdir().unwrap();
    assert!(gale(home.path(), &["db", "init"]).status.success());

    // Alice and P.S. 15 arrive through `gale ingest`.
    let roster = home.path().join("roster.jsonl");
    std::fs::write(
        &roster,
        r#"
{"type": "node", "kind": "applicant", "external_id": "t-00412", "label": "Alice Rivera"}
{"type": "node", "kind": "school", "external_id": "01M015", "label": "P.S. 15"}
"#,
    )
    .unwrap();
    assert!(gale(home.path(), &["ingest", roster.to_str().unwrap()])
        .status
        .success());

    // Her history at P.S. 15: an opening, her application, her acceptance and her exit.
    let history = home.path().join("hires-2024.jsonl");
    std::fs::write(
        &history,
        r#"
{"external_id":"ev-1","kind":"vacancy_open","at":"2024-03-01T00:00:00Z","school":"01M015","vacancy":"v-88","payload":{"area":"swd-7-12","seats":1}}
{"external_id":"ev-2","kind":"application","at":"2024-03-09T00:00:00Z","teacher":"t-00412","school":"01M015","vacancy":"v-88"}
{"external_id":"ev-4","kind":"offer_response","at":"2024-04-05T00:00:00Z","teacher":"t-00412","school":"01M015","vacancy":"v-88","outcome":"accepted"}
{"external_id":"ev-5","kind":"exit","at":"2026-06-30T00:00:00Z","teacher":"t-00412","school":"01M015","outcome":"left","payload":{"by":"teacher"}}
"#,
    )
    .unwrap();
    let file = history.to_str().unwrap();

    // First load: four events in revision 2, sourced from the file name.
    let json = parse_json(&gale(home.path(), &["--plain", "history", "ingest", file]));
    assert_eq!(json["changed"], true);
    assert_eq!(json["revision"], 2);
    assert_eq!(json["events_created"], 4);
    assert_eq!(json["source"], "doe:hires-2024.jsonl");

    // Second load: nothing changes.
    let out = gale(home.path(), &["history", "ingest", file]);
    assert!(out.status.success());
    assert!(stdout(&out).contains("no changes (revision 2)"));
    let json = parse_json(&gale(home.path(), &["--plain", "history", "ingest", file]));
    assert_eq!(json["changed"], false);
    assert_eq!(json["events_created"], 0);
    assert_eq!(json["unchanged"], 4);

    // `check` lists every kind and says what the missing offers rule out.
    let out = gale(home.path(), &["history", "check"]);
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(
        text.contains("4 events, 2024-03-01 to 2026-06-30"),
        "{text}"
    );
    assert!(text.contains("no offer-based"), "{text}");

    let json = parse_json(&gale(home.path(), &["--plain", "history", "check"]));
    assert_eq!(json["total"], 4);
    assert_eq!(json["kinds"].as_array().unwrap().len(), 8);
    assert_eq!(json["kinds"][2]["kind"], "application");
    assert_eq!(json["kinds"][2]["count"], 1);
    let missing: Vec<&str> = json["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["kind"].as_str().unwrap())
        .collect();
    assert_eq!(missing, ["vacancy_close", "offer", "hire", "transfer"]);

    // A file naming Bob, who is not in the graph, fails and writes nothing.
    let bad = home.path().join("bob.jsonl");
    std::fs::write(
        &bad,
        r#"{"external_id":"ev-9","kind":"hire","at":"2024-04-05T00:00:00Z","teacher":"t-bob","school":"01M015"}"#,
    )
    .unwrap();
    let out = gale(home.path(), &["history", "ingest", bad.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("unknown teacher node `t-bob`"));
    let json = parse_json(&gale(home.path(), &["--plain", "history", "check"]));
    assert_eq!(json["total"], 4);
}

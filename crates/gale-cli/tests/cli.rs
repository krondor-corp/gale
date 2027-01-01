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
        "match", "runs", "explain", "diff", "watch", "sim", "--plain",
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
fn alice_writes_the_nobody_licensed_scenario_and_the_match_leaves_its_seat_open() {
    let home = tempfile::tempdir().unwrap();

    // `--list` names every planted scenario.
    let list = parse_json(&gale(
        home.path(),
        &["seed", "scenario", "--list", "--plain"],
    ));
    let names: Vec<&str> = list["scenarios"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 7);
    assert!(names.contains(&"nobody-licensed"));

    // Writing one gives its rows, expect.json and truth.json.
    let dir = home.path().join("nobody-licensed");
    let out = dir.to_str().unwrap();
    let written = parse_json(&gale(
        home.path(),
        &[
            "seed",
            "scenario",
            "nobody-licensed",
            "--out",
            out,
            "--plain",
        ],
    ));
    assert_eq!(written["scenario"]["name"], "nobody-licensed");
    let expect: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("expect.json")).unwrap()).unwrap();
    let truth: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("truth.json")).unwrap()).unwrap();
    assert_eq!(truth["scenario"], "nobody-licensed");
    let as_of = expect["as_of"].as_str().unwrap();

    // Ingested and matched at its as-of, the vacancy stays open: no_eligible.
    assert!(gale(home.path(), &["db", "init"]).status.success());
    let rows = dir.join("ingest.jsonl");
    let rows = rows.to_str().unwrap();
    let ingest = gale(
        home.path(),
        &["ingest", rows, "--schema", "doe", "--at", as_of, "--plain"],
    );
    assert_eq!(parse_json(&ingest)["changed"], true);
    let run = parse_json(&gale(home.path(), &["match", "--as-of", as_of, "--plain"]));
    let open = &run["run"]["summary"]["open_vacancies"];
    assert_eq!(open, &expect["open"]);

    // An unknown scenario is an error.
    let nope = gale(home.path(), &["seed", "scenario", "nope", "--out", out]);
    assert!(!nope.status.success());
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

// --- The walkthrough: seed → ingest → embed → match → change → diff/watch ---

/// Run `gale --plain <args>` and parse its JSON.
fn plain(home: &Path, args: &[&str]) -> serde_json::Value {
    let mut all = vec!["--plain"];
    all.extend_from_slice(args);
    parse_json(&gale(home, &all))
}

/// Check stability from the stored lists alone: no applicant and vacancy
/// that list each other both prefer each other to what they got.
fn assert_stored_matching_is_stable(home: &Path, run: &str) {
    let shown = plain(home, &["runs", "show", run]);
    let got: std::collections::HashMap<String, Option<String>> = shown["applicants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            (
                a["applicant"].as_str().unwrap().to_string(),
                a["vacancy"].as_str().map(str::to_string),
            )
        })
        .collect();
    let list = |id: &str| -> Vec<String> {
        plain(home, &["explain", run, id])["list"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["candidate"].as_str().unwrap().to_string())
            .collect()
    };
    let vacancy_lists: std::collections::HashMap<String, (Vec<String>, u64)> = shown["vacancies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let id = v["vacancy"].as_str().unwrap();
            (id.to_string(), (list(id), v["seats"].as_u64().unwrap()))
        })
        .collect();

    for (applicant, assigned) in &got {
        let own = list(applicant);
        // Individual rationality: a match is on both lists.
        if let Some(v) = assigned {
            assert!(own.contains(v), "{applicant} got {v}, not on its list");
            assert!(vacancy_lists[v].0.contains(applicant));
        }
        // Every vacancy it prefers to its match must not want it more.
        let better = own.iter().take_while(|v| Some(*v) != assigned.as_ref());
        for v in better {
            let (vlist, seats) = &vacancy_lists[v];
            let Some(my_rank) = vlist.iter().position(|a| a == applicant) else {
                continue;
            };
            let holders: Vec<usize> = got
                .iter()
                .filter(|(_, held)| held.as_deref() == Some(v.as_str()))
                .map(|(a, _)| vlist.iter().position(|x| x == a).unwrap())
                .collect();
            let full = holders.len() as u64 >= *seats;
            assert!(
                full && holders.iter().all(|&r| r < my_rank),
                "{applicant} and {v} block run {run}"
            );
        }
    }
}

#[test]
fn alice_walks_through_seed_ingest_embed_match_change_and_diff_on_fifty_applicants() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let world = h.join("world");
    let world_s = world.to_str().unwrap();

    // Seed a 50-applicant world, ingest it as of June 1, and embed.
    let out = gale(
        h,
        &[
            "seed",
            "world",
            "--seed",
            "42",
            "--applicants",
            "50",
            "--out",
            world_s,
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(gale(h, &["db", "init"]).status.success());
    for file in ["schools.jsonl", "vacancies.jsonl", "applicants.jsonl"] {
        let path = world.join(file);
        let out = gale(
            h,
            &[
                "ingest",
                path.to_str().unwrap(),
                "--schema",
                "doe",
                "--at",
                "2026-06-01T09:00:00Z",
            ],
        );
        assert!(out.status.success(), "{}", stderr(&out));
    }
    assert!(gale(h, &["embed"]).status.success());

    // Match: stored, pinned to revision 3, stable, and every applicant accounted for.
    let first = plain(h, &["match"]);
    let run = &first["run"];
    assert_eq!(run["id"], 1);
    assert_eq!(run["pin"]["revision"], 3);
    assert_eq!(run["proposer"], "applicants");
    assert_eq!(run["stability"]["stable"], true);
    assert_eq!(run["policy_name"], "doe-default");
    assert_eq!(first["issues"].as_array().unwrap().len(), 0);
    let s = &run["summary"];
    assert_eq!(s["applicants"], 50);
    let matched = s["matched"].as_u64().unwrap();
    let nothing = s["eligible_for_nothing"].as_array().unwrap().len() as u64;
    let lost = s["lost_out"].as_array().unwrap().len() as u64;
    assert!(matched > 0);
    assert_eq!(matched + nothing + lost, 50);
    assert!(s["mean_applicant_rank"].as_f64().unwrap() >= 1.0);
    assert_stored_matching_is_stable(h, "1");

    // The pretty form names the headline numbers.
    let text = stdout(&gale(h, &["runs", "show", "1"]));
    for needle in [
        "stable",
        "matched",
        "eligible for nothing",
        "lost out",
        "unfilled seats",
        "mean rank",
    ] {
        assert!(text.contains(needle), "missing {needle}:\n{text}");
    }

    // Explain someone who matched: their list, and their last proposal held.
    let shown = plain(h, &["runs", "show", "1"]);
    let winner = shown["applicants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["vacancy"].is_string())
        .unwrap();
    let id = winner["applicant"].as_str().unwrap();
    let why = plain(h, &["explain", "1", id]);
    assert_eq!(why["side"], "applicant");
    assert_eq!(why["matched"][0], winner["vacancy"]);
    let last = why["proposals"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["outcome"], "held");
    assert_eq!(last["to"], winner["vacancy"]);
    assert!(why["list"][0]["parts"].is_object());

    // Watch in the background while the graph changes: the winner's
    // fingerprint clearance lapses on June 2.
    let mut watcher = std::process::Command::new(env!("CARGO_BIN_EXE_gale"))
        .args([
            "--plain",
            "watch",
            "--interval",
            "0.2",
            "--max-changes",
            "1",
        ])
        .env("GALE_HOME", h)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines =
        std::io::BufRead::lines(std::io::BufReader::new(watcher.stdout.take().unwrap()));
    let mut next_event = || -> serde_json::Value {
        let line = lines.next().expect("watch prints an event").unwrap();
        serde_json::from_str(&line).expect("one JSON object per line")
    };
    // Wait for the baseline before changing anything.
    let baseline = next_event();
    assert_eq!(baseline["event"], "baseline");
    assert_eq!(baseline["run"]["run"]["pin"]["revision"], 3);
    let out = gale(
        h,
        &[
            "trait",
            "set",
            id,
            "clearance",
            "--value",
            "\"pending\"",
            "--at",
            "2026-06-02T09:00:00Z",
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let changed = next_event();
    assert_eq!(changed["event"], "changed");
    assert_eq!(changed["run"]["run"]["pin"]["revision"], 4);
    assert_eq!(changed["run"]["run"]["stability"]["stable"], true);
    assert!(!changed["diff"]["moves"].as_array().unwrap().is_empty());
    assert!(watcher.wait().unwrap().success());

    // Re-run explicitly and diff against the first run: the winner lost
    // their seat because of their own trait.
    let second = plain(h, &["match"]);
    let second_id = second["run"]["id"].to_string();
    assert_stored_matching_is_stable(h, &second_id);
    let diff = plain(h, &["diff", "1", &second_id]);
    assert_eq!(diff["changes"].as_array().unwrap().len(), 1);
    assert_eq!(diff["changes"][0]["trait"], "clearance");
    let moved = diff["moves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["applicant"] == id)
        .unwrap();
    assert_eq!(moved["kind"], "lost");
    assert_eq!(moved["causes"][0]["link"], "own");

    // Every run is listed, and a run can be pinned to a past revision.
    let runs = plain(h, &["runs", "list"]);
    assert_eq!(runs["runs"].as_array().unwrap().len(), 4);
    let past = plain(h, &["match", "--as-of", "3", "--proposer", "employers"]);
    assert_eq!(past["run"]["pin"]["revision"], 3);
    assert_eq!(past["run"]["stability"]["stable"], true);
    assert_eq!(past["run"]["proposer"], "employers");
}

#[test]
fn bob_matches_an_empty_store_and_explains_a_missing_run_and_both_fail_cleanly() {
    let home = tempfile::tempdir().unwrap();
    assert!(gale(home.path(), &["db", "init"]).status.success());

    let out = gale(home.path(), &["match"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("ingest something first"));

    let out = gale(home.path(), &["explain", "7", "app:00001"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("run 7 not found"));

    let out = gale(home.path(), &["match", "--as-of", "yesterday"]);
    assert!(!out.status.success());

    let out = gale(home.path(), &["runs", "list"]);
    assert!(stdout(&out).contains("no runs yet"));
}

#[test]
fn carol_scores_with_her_own_policy_file_and_a_bad_one_is_rejected() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    assert!(gale(h, &["db", "init"]).status.success());
    let feed = h.join("feed.jsonl");
    std::fs::write(
        &feed,
        r#"{"type":"node","kind":"applicant","external_id":"app:carol","label":"Carol"}"#,
    )
    .unwrap();
    assert!(gale(h, &["ingest", feed.to_str().unwrap()])
        .status
        .success());

    // `$GALE_HOME/gale.toml` is picked up without a flag.
    std::fs::write(
        h.join("gale.toml"),
        "name = \"carols\"\n[school]\nexcessed_priority = \"none\"\n",
    )
    .unwrap();
    let run = plain(h, &["match"]);
    assert_eq!(run["run"]["policy_name"], "carols");

    let bad = h.join("bad.toml");
    std::fs::write(&bad, "[applicant]\nnot_a_weight = 1\n").unwrap();
    let out = gale(h, &["match", "--policy", bad.to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("policy"));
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

// --- Simulation: gale sim run / show / replay ---

/// Seed a 60-applicant world into `h` as of June 1 and write two policies:
/// the DOE default and an HTS incentive.
fn seeded_sim_home(h: &Path) {
    let world = h.join("world");
    let out = gale(
        h,
        &[
            "seed",
            "world",
            "--seed",
            "42",
            "--applicants",
            "60",
            "--out",
            world.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(gale(h, &["db", "init"]).status.success());
    for file in ["schools.jsonl", "vacancies.jsonl", "applicants.jsonl"] {
        let path = world.join(file);
        let out = gale(
            h,
            &[
                "ingest",
                path.to_str().unwrap(),
                "--schema",
                "doe",
                "--at",
                "2026-06-01T09:00:00Z",
            ],
        );
        assert!(out.status.success(), "{}", stderr(&out));
    }
    std::fs::write(h.join("default.toml"), "name = \"default\"\n").unwrap();
    std::fs::write(
        h.join("hts-incentive.toml"),
        "name = \"hts-incentive\"\n[sim]\nhts_bonus = 1.5\n",
    )
    .unwrap();
}

/// `gale [--plain] sim run` under the HTS incentive against the default,
/// 12 draws, seed 7, plus `extra`.
fn sim_run(h: &Path, plain_json: bool, extra: &[&str]) -> Output {
    let policy = h.join("hts-incentive.toml");
    let baseline = h.join("default.toml");
    let mut args = vec![
        "sim",
        "run",
        "--policy",
        policy.to_str().unwrap(),
        "--baseline",
        baseline.to_str().unwrap(),
        "--draws",
        "12",
        "--seed",
        "7",
    ];
    if plain_json {
        args.insert(0, "--plain");
    }
    args.extend_from_slice(extra);
    gale(h, &args)
}

#[test]
fn alice_simulates_an_hts_incentive_saves_it_shows_it_and_replays_it_bit_for_bit() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    seeded_sim_home(h);

    // The pretty form: all three matchings side by side, then the delta.
    let out = sim_run(h, false, &["--jobs", "1"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    for needle in [
        "run 1  policy=hts-incentive  baseline=default  draws=12  seed=7  as-of=",
        "applicant-opt  school-opt  welfare-max",
        "placed ",
        "hard-to-staff fill ",
        "other fill ",
        "welfare (sum utility)  1.000",
        "blocking pairs (mean)  0              0",
        "applicants who differ  -",
        "(vs applicant-opt)",
        "baseline delta (placed, hts fill): ",
        "(95% over draws: [",
        "gale sim show 1 --replay",
    ] {
        assert!(text.contains(needle), "missing {needle:?}:\n{text}");
    }

    // `--plain` is the same run as JSON, and `sim show` gives it back whole.
    let run = parse_json(&sim_run(h, true, &["--jobs", "8"]));
    assert_eq!(run["run"], 2);
    assert_eq!(run["policy"]["name"], "hts-incentive");
    assert_eq!(run["baseline"]["policy"]["name"], "default");
    assert_eq!(run["as_of_revision"], 3);
    assert_eq!(run["teachers"], 60);
    assert_eq!(run["key"]["seed"], 7);
    assert_eq!(run["key"]["draws"], 12);
    assert_eq!(run["key"]["welfare_max"], true);
    let summary = &run["summary"];
    for matching in ["applicant_opt", "school_opt"] {
        assert_eq!(summary[matching]["blocking_pairs"]["hi"], 0.0);
    }
    assert!(summary["welfare_max"]["placed_pct"]["mean"].is_number());
    assert!(run["baseline"]["delta"]["applicant_opt"]["hts_fill_pct"]["mean"].is_number());

    let mut shown = plain(h, &["sim", "show", "2"]);
    let mut fresh = run.clone();
    fresh.as_object_mut().unwrap().remove("issues");
    assert_eq!(shown, fresh);

    // One job and eight give the same saved results.
    let first = plain(h, &["sim", "show", "1"]);
    assert_eq!(first["summary"], shown["summary"]);
    assert_eq!(first["baseline"], shown["baseline"]);
    assert_eq!(first["key"], shown["key"]);

    // Replay reruns from the stored pin, policies, seed and draws.
    let replayed = plain(h, &["sim", "show", "2", "--replay", "--jobs", "3"]);
    assert_eq!(replayed["replay"]["results"], 63);
    assert_eq!(replayed["replay"]["draws"], 0);
    shown
        .as_object_mut()
        .unwrap()
        .insert("replay".into(), replayed["replay"].clone());
    assert_eq!(replayed, shown);
    let text = stdout(&gale(h, &["sim", "show", "2", "--replay"]));
    assert!(text.contains("replay identical: 63 results and 0 kept draws"));
    assert!(text.starts_with("run 2  policy=hts-incentive"));
}

#[test]
fn bob_simulates_with_heavier_school_welfare_kept_draws_a_pinned_revision_and_no_save() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    seeded_sim_home(h);

    // Heavier school welfare and kept draws, pinned to revision 3.
    let run = parse_json(&sim_run(
        h,
        true,
        &[
            "--welfare-weights",
            "1,2",
            "--keep-draws",
            "--as-of",
            "3",
            "--save",
        ],
    ));
    assert_eq!(run["run"], 1);
    assert_eq!(run["key"]["welfare_weights"]["school"], 2.0);
    assert_eq!(run["keep_draws"], true);
    let replayed = plain(h, &["sim", "show", "1", "--replay"]);
    // 12 draws × three matchings.
    assert_eq!(replayed["replay"]["draws"], 36);
    assert_eq!(replayed["key"]["welfare_weights"]["school"], 2.0);

    // `--no-save` reports the run without storing it.
    let unsaved = parse_json(&sim_run(h, true, &["--no-save"]));
    assert!(unsaved["run"].is_null());
    let out = sim_run(h, false, &["--no-save"]);
    assert!(stdout(&out).starts_with("run (not saved)"));
    let out = gale(h, &["sim", "show", "2"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("sim run 2 not found"));

    // Bad weights and a baseline that scores pairs differently fail cleanly.
    let out = sim_run(h, false, &["--welfare-weights", "1"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("welfare weights `a,s`"));
    std::fs::write(
        h.join("far.toml"),
        "name = \"far\"\n[applicant]\ndistance_km = -1.0\n",
    )
    .unwrap();
    let far = h.join("far.toml");
    let out = gale(
        h,
        &[
            "sim",
            "run",
            "--policy",
            h.join("hts-incentive.toml").to_str().unwrap(),
            "--baseline",
            far.to_str().unwrap(),
            "--draws",
            "2",
        ],
    );
    assert!(!out.status.success());
    assert!(stderr(&out).contains("score pairs differently"));
}

// --- Simulation: gale sim sweep / compare ---

#[test]
fn alice_sweeps_the_hts_bonus_writes_csv_and_shows_the_sweep_again() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    seeded_sim_home(h);
    let policy = h.join("default.toml");
    let csv = h.join("sweep.csv");

    // The issue's sweep, on fewer draws: a table, one row per bonus.
    let out = gale(
        h,
        &[
            "sim",
            "sweep",
            "--policy",
            policy.to_str().unwrap(),
            "--param",
            "hts_bonus=0:4:0.5",
            "--draws",
            "10",
            "--seed",
            "7",
            "--out",
            csv.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.starts_with("sweep 1  policy=default  draws=10  seed=7"));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[1].split_whitespace().collect::<Vec<_>>(),
        ["hts_bonus", "hts_fill", "other_fill", "placed"]
    );
    assert!(lines[2].starts_with("0.0 "));
    assert!(lines[10].starts_with("4.0 "));
    assert!(text.contains("wrote "));
    assert!(text.contains("show with `gale sim show 1`"));

    // The CSV: a header and nine points, no welfare-max columns.
    let written = std::fs::read_to_string(&csv).unwrap();
    let rows: Vec<&str> = written.lines().collect();
    assert_eq!(rows.len(), 1 + 9);
    assert!(rows[0].starts_with("hts_bonus,applicant_opt.placed_pct,"));
    assert!(!rows[0].contains("welfare_max."));
    assert!(rows[9].starts_with("4.0,"));

    // `gale sim show` gives the saved sweep back, as text and as JSON.
    let shown = stdout(&gale(h, &["sim", "show", "1"]));
    assert_eq!(shown.lines().nth(1), Some(lines[1]));
    let json = plain(h, &["sim", "show", "1"]);
    assert_eq!(json["params"][0]["spec"], "hts_bonus=0:4:0.5");
    assert_eq!(json["points"].as_array().unwrap().len(), 9);
    assert_eq!(json["points"][8]["params"]["hts_bonus"], 4.0);
    // A sweep is not replayed.
    let out = gale(h, &["sim", "show", "1", "--replay"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("sim run 1 is a sweep, not a run"));
}

#[test]
fn bob_sweeps_a_two_parameter_grid_as_json_and_bad_params_fail_cleanly() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    seeded_sim_home(h);
    let policy = h.join("default.toml");
    let csv = h.join("grid.csv");
    let sweep = |extra: &[&str]| {
        let mut args = vec![
            "sim",
            "sweep",
            "--policy",
            policy.to_str().unwrap(),
            "--draws",
            "4",
        ];
        args.extend_from_slice(extra);
        gale(h, &args)
    };

    let out = sweep(&[
        "--param",
        "hts_bonus=0:1:1",
        "--param",
        "excessed_priority=none,first",
        "--welfare-max",
        "--out",
        csv.to_str().unwrap(),
        "--no-save",
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    let written = std::fs::read_to_string(&csv).unwrap();
    let rows: Vec<&str> = written.lines().collect();
    assert_eq!(rows.len(), 1 + 4);
    assert!(rows[0].starts_with("hts_bonus,excessed_priority,applicant_opt.placed_pct,"));
    assert!(rows[0].contains("welfare_max.placed_pct"));
    assert!(rows[2].starts_with("0.0,first,"));

    let mut args = vec!["--plain"];
    let policy_arg = policy.to_str().unwrap();
    args.extend([
        "sim",
        "sweep",
        "--policy",
        policy_arg,
        "--draws",
        "4",
        "--param",
        "hts_bonus=0:1:1",
        "--param",
        "excessed_priority=none,first",
    ]);
    let json = parse_json(&gale(h, &args));
    assert_eq!(json["run"], 1);
    let points = json["points"].as_array().unwrap();
    assert_eq!(points.len(), 4);
    assert_eq!(points[3]["params"]["hts_bonus"], 1.0);
    assert_eq!(points[3]["params"]["excessed_priority"], "first");
    assert!(points[0]["summary"]["applicant_opt"]["hts_fill_pct"]["mean"].is_number());
    assert!(json["csv"].is_null());

    for (param, needle) in [
        ("hts_bonsu=0:1:1", "unknown policy key `hts_bonsu`"),
        ("hts_bonus=0:1:0", "step must be positive"),
        ("hts_bonus", "expected `name=start:stop:step`"),
    ] {
        let out = sweep(&["--param", param]);
        assert!(!out.status.success(), "{param}");
        assert!(stderr(&out).contains(needle), "{param}: {}", stderr(&out));
    }
    let out = sweep(&["--param", "hts_bonus=0,1", "--param", "hts_bonus=2"]);
    assert!(stderr(&out).contains("`hts_bonus` is swept twice"));
}

#[test]
fn carol_compares_the_default_with_the_hts_incentive_applicant_by_applicant() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    seeded_sim_home(h);
    let run = |policy: &str, keep: bool| {
        let path = h.join(policy);
        let mut args = vec![
            "sim",
            "run",
            "--policy",
            path.to_str().unwrap(),
            "--draws",
            "6",
            "--seed",
            "7",
        ];
        if keep {
            args.push("--keep-draws");
        }
        let out = gale(h, &args);
        assert!(out.status.success(), "{}", stderr(&out));
    };
    run("default.toml", true);
    run("hts-incentive.toml", true);
    run("default.toml", false);

    // The text: who moved, gained or lost, and which vacancies changed.
    let out = gale(h, &["sim", "compare", "1", "2"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    for needle in [
        "run 1 (default) → run 2 (hts-incentive)  applicant_opt  6 draws, same seed",
        "per draw: ",
        "(of 60 applicants)",
        "applicant",
        "usual a → usual b",
        "vacancy",
        "departures",
    ] {
        assert!(text.contains(needle), "missing {needle:?}:\n{text}");
    }

    // `--plain`: per-draw totals add up, and every listed applicant changed.
    let json = plain(h, &["sim", "compare", "1", "2", "--matching", "school-opt"]);
    assert_eq!(json["matching"], "school_opt");
    assert_eq!(json["draws"], 6);
    assert_eq!(json["same_seed"], true);
    let d = &json["per_draw"];
    let sum: f64 = ["moved", "gained", "lost", "unchanged"]
        .iter()
        .map(|k| d[k].as_f64().unwrap())
        .sum();
    assert!((sum - 60.0).abs() < 1e-9);
    let applicants = json["applicants"].as_array().unwrap();
    assert!(!applicants.is_empty(), "a bonus of 1.5 moves someone");
    for a in applicants {
        let changed = ["moved", "gained", "lost"]
            .iter()
            .map(|k| a[k].as_u64().unwrap())
            .sum::<u64>();
        assert!(changed > 0);
    }
    assert!(json["vacancy_changes"][0]["hard_to_staff"].is_boolean());

    // Run 3 kept no draws, so there is nothing to compare.
    let out = gale(h, &["sim", "compare", "1", "3"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("sim run 3 kept no applicant_opt draws"));
}

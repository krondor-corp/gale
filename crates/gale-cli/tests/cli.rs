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
        "version", "db", "ingest", "trait", "graph", "seed", "match", "runs", "explain", "diff",
        "watch", "compare", "--plain",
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

    // The first applicant has a template statement.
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
fn dana_compares_matching_with_a_random_draw_on_two_seats_and_three_teachers() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();

    // --- P.S. 11 has two seats; Alice (10 years), Bob (5) and Carol (0) apply ---
    let dir = h.join("capacity-two");
    let out = dir.to_str().unwrap();
    assert!(gale(h, &["seed", "scenario", "capacity-two", "--out", out])
        .status
        .success());
    assert!(gale(h, &["db", "init"]).status.success());
    let rows = dir.join("ingest.jsonl");
    let at = "2026-06-15T09:00:00Z";
    let ingest = gale(
        h,
        &[
            "ingest",
            rows.to_str().unwrap(),
            "--schema",
            "doe",
            "--at",
            at,
        ],
    );
    assert!(ingest.status.success());

    // --- Matching seats Alice and Bob, and nobody would rather move ---
    let c = plain(h, &["compare"]);
    let matched = &c["deferred_acceptance"];
    assert_eq!(matched["quality"]["matched"], 2);
    assert_eq!(matched["quality"]["blocking_pairs"], 0);
    assert_eq!(matched["placements"][2]["applicant"], "app:carol");
    assert!(matched["placements"][2]["vacancy"].is_null());

    // --- A random draw also fills both seats, whoever it picks ---
    for seed in ["0", "1", "2", "3"] {
        let c = plain(h, &["compare", "--seed", seed]);
        let random = &c["random"];
        assert_eq!(random["quality"]["matched"], 2);
        // It leaves a blocking pair exactly when it seats Carol: P.S. 11
        // would rather have whoever she displaced.
        let carol_seated = !random["placements"][2]["vacancy"].is_null();
        let blocking = random["quality"]["blocking_pairs"].as_u64().unwrap();
        assert_eq!(blocking > 0, carol_seated, "seed {seed}");
    }

    // --- The styled table names both outcomes ---
    let text = stdout(&gale(h, &["compare"]));
    for needle in [
        "matched",
        "random",
        "blocking pairs",
        "3 applicants, 2 seats",
    ] {
        assert!(text.contains(needle), "missing {needle}:\n{text}");
    }

    // Comparing does not store a run.
    assert_eq!(
        plain(h, &["runs", "list"])["runs"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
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

// --- The walkthrough: seed → ingest → match → change → diff/watch ---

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
fn alice_walks_through_seed_ingest_match_change_and_diff_on_fifty_applicants() {
    let home = tempfile::tempdir().unwrap();
    let h = home.path();
    let world = h.join("world");
    let world_s = world.to_str().unwrap();

    // Seed a 50-applicant world and ingest it as of June 1.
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

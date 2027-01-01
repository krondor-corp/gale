//! End-to-end: seed a 200-applicant world, feed it from March to October,
//! replay every day into a store, and diff two named days.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, Output};

use chrono::NaiveDate;

/// What `gale diff` between June 22 and June 26 must say: who moved.
const EXPECTED_DIFF: &str = include_str!("fixtures/feed_diff_2026-06-22_2026-06-26.json");

/// Run `gale` with `$GALE_HOME` pointed at `home`.
fn gale(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gale"))
        .args(args)
        .env("GALE_HOME", home)
        .output()
        .expect("gale runs")
}

/// Run `gale --plain …`, which must succeed, and parse its JSON.
fn plain(home: &Path, args: &[&str]) -> serde_json::Value {
    let mut all = vec!["--plain"];
    all.extend_from_slice(args);
    let out = gale(home, &all);
    assert!(
        out.status.success(),
        "gale {args:?} failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).expect("valid JSON output")
}

fn str_of(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

#[test]
fn alice_feeds_a_seeded_world_from_march_to_october_replays_it_and_diffs_two_june_days() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let world = work.path().join("world");
    let feed = work.path().join("feed");
    let arg = |p: &Path| p.display().to_string();

    // A 200-applicant world, fed through the 2026 hiring calendar.
    plain(
        home.path(),
        &[
            "seed",
            "world",
            "--seed",
            "42",
            "--applicants",
            "200",
            "--out",
            &arg(&world),
        ],
    );
    let manifest = plain(
        home.path(),
        &[
            "seed",
            "feed",
            "--seed",
            "7",
            "--from",
            "2026-03-01",
            "--to",
            "2026-10-31",
            "--world",
            &arg(&world),
            "--out",
            &arg(&feed),
        ],
    );
    assert_eq!(manifest["days"], 245);
    let source = str_of(&manifest["source"]);
    assert!(source.starts_with("mock:gale-seed@"));

    // Replay every day: its graph, then its history, both stamped with the day.
    plain(home.path(), &["db", "init"]);
    let mut revision = 0;
    let mut day = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
    let last = NaiveDate::from_ymd_opt(2026, 10, 31).unwrap();
    let (mut graph_revisions, mut history_revisions) = (0, 0);
    while day <= last {
        let at = format!("{day}T09:00:00Z");
        let graph = arg(&feed.join(format!("{day}.jsonl")));
        let out = plain(
            home.path(),
            &["ingest", &graph, "--schema", "doe", "--at", &at],
        );
        if out["changed"] == true {
            graph_revisions += 1;
            revision += 1;
        }
        assert_eq!(out["revision"], revision, "{graph}");

        let history = arg(&feed.join(format!("{day}.history.jsonl")));
        let out = plain(
            home.path(),
            &[
                "history", "ingest", &history, "--source", &source, "--at", &at,
            ],
        );
        if out["changed"] == true {
            history_revisions += 1;
            revision += 1;
        }
        assert_eq!(out["revision"], revision, "{history}");
        day = day.succ_opt().unwrap();
    }

    // One revision per non-empty file, as the feed's manifest says.
    assert_eq!(graph_revisions, manifest["graph_days"]);
    assert_eq!(history_revisions, manifest["history_days"]);
    assert!(graph_revisions > 150 && history_revisions > 100);

    // Every kind of hiring event is there.
    let check = plain(home.path(), &["history", "check"]);
    assert_eq!(check["gaps"], serde_json::json!([]));
    for kind in check["kinds"].as_array().unwrap() {
        assert!(kind["count"].as_u64().unwrap() > 0, "{kind}");
        assert_eq!(
            kind["count"],
            manifest["events"][kind["kind"].as_str().unwrap()],
            "{kind}"
        );
    }

    // Every hire follows an accepted offer for the same teacher, school and vacancy.
    let mut accepted = BTreeSet::new();
    let mut hires = 0;
    let mut day = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
    while day <= last {
        let body = std::fs::read_to_string(feed.join(format!("{day}.history.jsonl"))).unwrap();
        for line in body.lines() {
            let e: serde_json::Value = serde_json::from_str(line).unwrap();
            let key = (
                str_of(&e["teacher"]),
                str_of(&e["school"]),
                str_of(&e["vacancy"]),
            );
            match e["kind"].as_str().unwrap() {
                "offer_response" if e["outcome"] == "accepted" => {
                    accepted.insert(key);
                }
                "hire" => {
                    assert!(accepted.contains(&key), "hire without acceptance: {line}");
                    hires += 1;
                }
                _ => {}
            }
        }
        day = day.succ_opt().unwrap();
    }
    assert!(hires > 50, "{hires} hires");

    // Match on June 22 and on June 26, after two hiring days, and diff them.
    for at in ["2026-06-22T09:00:00Z", "2026-06-26T09:00:00Z"] {
        let run = plain(home.path(), &["match", "--as-of", at]);
        assert_eq!(run["run"]["stability"]["stable"], true);
    }
    let diff = plain(home.path(), &["diff", "1", "2"]);
    let moves: Vec<BTreeMap<&str, String>> = diff["moves"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            BTreeMap::from([
                ("applicant", str_of(&m["applicant"])),
                ("kind", str_of(&m["kind"])),
                ("from", str_of(&m["from"])),
                ("to", str_of(&m["to"])),
            ])
        })
        .collect();
    let actual = serde_json::to_string_pretty(&moves).unwrap() + "\n";
    assert_eq!(
        actual, EXPECTED_DIFF,
        "the June 22 → June 26 diff changed; if that is intended, update the fixture"
    );
}

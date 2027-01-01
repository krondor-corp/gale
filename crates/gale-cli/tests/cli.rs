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

#[test]
fn alice_asks_for_help_and_sees_every_command() {
    let home = tempfile::tempdir().unwrap();
    let out = gale(home.path(), &["--help"]);
    assert!(out.status.success());
    let help = stdout(&out);
    for needle in ["version", "db", "--plain"] {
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
    assert!(out.status.success());
    let json: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
    assert!(json["git_hash"].is_string());
}

#[test]
fn alice_finds_the_database_under_gale_home() {
    let home = tempfile::tempdir().unwrap();
    let db = home.path().join("gale.db");

    // Nothing there yet: the path is printed, and flagged as missing.
    let out = gale(home.path(), &["db", "path"]);
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(text.contains(&db.display().to_string()));
    assert!(text.contains("not created yet"));

    // The stub never creates the file.
    assert!(!db.exists());

    // `--plain` works after the subcommand too (it's global).
    let out = gale(home.path(), &["db", "path", "--plain"]);
    assert!(out.status.success());
    let json: serde_json::Value = serde_json::from_str(&stdout(&out)).unwrap();
    assert_eq!(json["db"], db.display().to_string());
    assert_eq!(json["home"], home.path().display().to_string());
    assert_eq!(json["exists"], false);
}

#[test]
fn an_unknown_command_fails() {
    let home = tempfile::tempdir().unwrap();
    let out = gale(home.path(), &["nope"]);
    assert!(!out.status.success());
}

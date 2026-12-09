//! End-to-end: build a database from a small dump and query it.

use std::path::{Path, PathBuf};
use std::process::Command;

fn wordtrail(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_wordtrail")).args(args).output().unwrap();
    (out.status.success(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
}

fn build(dir: &Path) -> PathBuf {
    let db = dir.join("w.db");
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/sample.jsonl");
    let (ok, out, err) = wordtrail(&["build", "--input", sample, "--db", db.to_str().unwrap(), "--source", "fixture"]);
    assert!(ok, "{err}");
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["entries"], 8);
    db
}

#[test]
fn trail_relate_descend_flows_stats() {
    let dir = tempfile::tempdir().unwrap();
    let db = build(dir.path());
    let db = db.to_str().unwrap();

    let (ok, out, err) = wordtrail(&["trail", "--db", db, "en:crow"]);
    assert!(ok, "{err}");
    assert_eq!(
        out,
        "English crow\n  ← inherited Middle English crowe\n    ← inherited Old English crawe\n      ← inherited Proto-Germanic *krēǭ\n"
    );

    let (ok, out, _) = wordtrail(&["relate", "--db", db, "en:crow", "de:Krähe"]);
    assert!(ok);
    assert_eq!(out, "Proto-Germanic *krēǭ — 3 step(s) from en:crow, 2 from de:Krähe\n");

    let (ok, out, _) = wordtrail(&["descend", "--db", db, "gem-pro:*krēǭ", "--depth", "1"]);
    assert!(ok);
    assert!(
        out.contains("→ inherited Old English crawe") && out.contains("→ inherited Old High German krāwa"),
        "{out}"
    );

    let (ok, out, _) = wordtrail(&["flows", "--db", db, "--into", "en"]);
    assert!(ok);
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines[1].trim_start().starts_with("2  English") && lines[1].ends_with("← Anglo-Norman"), "{out}");

    // The Ottoman Turkish source of French kiosque, written with Arabic vowel marks or without.
    let (ok, out, _) = wordtrail(&["trail", "--db", db, "en:kiosk"]);
    assert!(ok);
    assert!(out.contains("← borrowed Ottoman Turkish كوشك"), "{out}");

    let (ok, out, _) = wordtrail(&["stats", "--db", db]);
    assert!(ok);
    assert!(out.contains("source: fixture") && out.contains("edges: "), "{out}");

    let (ok, _, err) = wordtrail(&["trail", "--db", db, "crow"]);
    assert!(!ok && err.contains("language-code:word"), "{err}");
    let (ok, _, err) = wordtrail(&["trail", "--db", db, "en:nonexistent"]);
    assert!(!ok && err.contains("not in the graph"), "{err}");
}

#[test]
fn refuses_to_overwrite() {
    let dir = tempfile::tempdir().unwrap();
    let db = build(dir.path());
    let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/sample.jsonl");
    let (ok, _, err) = wordtrail(&["build", "--input", sample, "--db", db.to_str().unwrap()]);
    assert!(!ok && err.contains("already exists"), "{err}");
}

#[test]
fn coverage_and_sample() {
    let dir = tempfile::tempdir().unwrap();
    let db = build(dir.path());
    let db = db.to_str().unwrap();
    let (ok, out, err) = wordtrail(&["coverage", "--db", db]);
    assert!(ok, "{err}");
    assert!(out.lines().any(|l| l.starts_with("English") && l.ends_with("100.0%")), "{out}");

    let sheet = dir.path().join("sample.csv");
    let (ok, out, err) = wordtrail(&["sample", "--db", db, "--per-stratum", "2", "--out", sheet.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert!(out.contains("edges in"), "{out}");
    let csv = std::fs::read_to_string(&sheet).unwrap();
    assert!(csv.starts_with("stratum,child,relation,parent,stated_by,page,verdict,note\n"));
    assert!(csv.contains("https://en.wiktionary.org/wiki/"), "{csv}");
}

//! Tests of the SigmaSync module's command line, with the mock sigma-rs.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["SigmaSync", "-h"]);
    contains_all(&help.out, &["SigmaSync class", " c <grammar>", " s <grammar> <sigmaExe> <db>", " m <db>"]);
    assert_eq!(help.out, run(&["SigmaSync"]).out);
}

#[test]
fn check() {
    assert!(run(&["SigmaSync", "-c", &tiny_grammar()]).out.starts_with("current:"));
}

#[test]
fn sync_and_manifest() {
    let dir = TempDir::new("sync");
    let db = dir.file("db");
    let first = run(&["SigmaSync", "-s", &tiny_grammar(), mock_sigma(), &db]);
    contains_all(&first.err, &["sigma-rs now has the grammar's 1 SUMO files"]);
    let second = run(&["SigmaSync", "-s", &tiny_grammar(), mock_sigma(), &db]);
    contains_all(&second.out, &["have the same 1 .kif files"]);
    assert!(!second.err.contains("now has"), "{}", second);
    let manifest = run(&["SigmaSync", "-m", &db]);
    assert!(manifest.out.starts_with("sumo\tMerge.kif\t"), "{}", manifest);
}

#[test]
fn no_manifest() {
    let dir = TempDir::new("sync");
    assert!(run(&["SigmaSync", "-m", &dir.file("never")]).out.starts_with("no stamp file"));
}

//! Tests of the SigmaRs module's command line, with the mock sigma-rs.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["SigmaRs", "-h"]);
    contains_all(&help.out, &["SigmaRs class", " V <sigmaExe>", " v <sigmaExe> <db> \"<formula>\"", " c <sigmaExe> <db> \"<formula>\"", " a <sigmaExe> <db> \"<conjecture>\"", " b <prover>"]);
    assert_eq!(help.out, run(&["SigmaRs"]).out);
}

#[test]
fn version() {
    contains_all(&run(&["SigmaRs", "-V", mock_sigma()]).out, &["0.0.0-mock"]);
}

#[test]
fn validate() {
    let dir = TempDir::new("sigma");
    let db = dir.0.to_string_lossy().to_string();
    assert_eq!("0 errors, 0 warnings\n", run(&["SigmaRs", "-v", mock_sigma(), &db, "(part MyWheel MyCar)"]).out);
    let bad = run(&["SigmaRs", "-v", mock_sigma(), &db, "(part MyWheel"]);
    assert!(bad.out.starts_with("1 error"), "{}", bad);
}

#[test]
fn contradiction() {
    let dir = TempDir::new("sigma");
    let output = run(&["SigmaRs", "-c", mock_sigma(), &dir.0.to_string_lossy(), "(and (instance Bob Man) (instance Bob Woman))"]);
    assert!(output.out.starts_with("CONTRADICTION"), "{}", output);
}

#[test]
fn ask() {
    let dir = TempDir::new("sigma");
    let db = dir.folder("db");
    std::fs::write(db.join("mock-facts.json"), "{\"/statements.kif\": \"(part MyWheel MyCar)\"}").unwrap();
    let db = db.to_string_lossy().to_string();
    assert!(run(&["SigmaRs", "-a", mock_sigma(), &db, "(part ?X MyCar)"]).out.starts_with("PROVED"));
    assert!(!run(&["SigmaRs", "-a", mock_sigma(), &db, "(part ?X MyWheel)"]).out.starts_with("PROVED"));
}

#[test]
fn backend() {
    assert_eq!("subprocess\n", run(&["SigmaRs", "-b", "vampire"]).out);
    assert!(!run(&["SigmaRs", "-b", "native"]).out.trim().is_empty());
}

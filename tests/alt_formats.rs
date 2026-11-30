//! Tests of the AltFormats module's command line, and the alt-formats command.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["AltFormats", "-h"]);
    contains_all(&help.out, &["AltFormats class", " c <grammar> <candidates.kif> <report.tsv>", " s <grammar> <relation> <n>"]);
    assert_eq!(help.out, run(&["AltFormats"]).out);
}

#[test]
fn check() {
    let dir = TempDir::new("alt");
    let grammar = dir.file("c.grammar");
    run(&["build", &grammar, "tests/data/tiny.kif", "tests/data/candidates.kif", "--wordnet", "tests/data/WordNetMappings"]);
    let report = dir.file("report.tsv");
    let output = run(&["AltFormats", "-c", &grammar, "tests/data/candidates.kif", &report]);
    assert_eq!(0, output.exit, "{}", output);
    let text = std::fs::read_to_string(&report).unwrap();
    assert!(text.starts_with("status\tkind\trelation\tformat"), "{}", text);
    contains_all(&text, &["candidate\tpart\t%1 is %n one of the parts of %2\tpos", "\tneg\t"]);
}

#[test]
fn samples() {
    let output = run(&["AltFormats", "-s", sumo_grammar(), "part", "1"]);
    assert!(output.out.starts_with("Sample[phrase="), "{}", output);
}

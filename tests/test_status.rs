//! Tests of the TestStatus module's command line, and the status command.
mod common;
use common::*;

const TESTS: &str = "tests/data/tests.txt";

#[test]
fn help() {
    let help = run(&["TestStatus", "-h"]);
    contains_all(&help.out, &["TestStatus class", " r <testfile>", " t <grammar> \"<sentence>\" \"<expected formula>\"", " s <grammar> [testfile...] [status options]"]);
    assert_eq!(help.out, run(&["TestStatus"]).out);
}

#[test]
fn read() {
    contains_all(&run(&["TestStatus", "-r", TESTS]).out, &["Small\tmy wheel is a part of my car\t=> (part MyWheel MyCar)", "Small\tIs my wheel a part of my car?"]);
}

#[test]
fn one() {
    let pass = run(&["TestStatus", "-t", sumo_grammar(), "my wheel is a part of my car", "(part MyWheel MyCar)"]);
    assert!(pass.out.starts_with("Pass"), "{}", pass);
    let wrong = run(&["TestStatus", "-t", sumo_grammar(), "my car is a part of my wheel", "(part MyWheel MyCar)"]);
    assert!(wrong.out.starts_with("Wrong translation"), "{}", wrong);
}

#[test]
fn status() {
    let dir = TempDir::new("status");
    let page = dir.file("status.html");
    let baseline = dir.file("baseline.txt");
    let output = run(&["TestStatus", "-s", &tiny_grammar(), TESTS, "-o", &page, "--process-types", "none", "--baseline", &baseline, "--sigma", mock_sigma(), "--sigma-db", &dir.file("db"), "--vampire", mock_vampire(), "--timeout", "60"]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&output.out, &["Pass                         2", "Wrong translation            1"]);
    contains_all(&std::fs::read_to_string(&page).unwrap(), &["<html"]);
    contains_all(&std::fs::read_to_string(&baseline).unwrap(), &["=> (part MyCar MyWheel)"]);
}

#[test]
fn status_selftest() {
    let dir = TempDir::new("status");
    let page = dir.file("status.html");
    let output = run(&["TestStatus", "-s", &tiny_grammar(), TESTS, "--selftest", "-o", &page, "--process-types", "none"]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&output.out, &["Pass                         3", "Unchecked                    1"]);
}

#[test]
fn language_to_logic_tests() {
    // the project's test problems: every translation test passes or fails as the Java NL2KIF's
    // did (205 pass with the toy provers), plus the 28 generic, demonstrative, collection,
    // color, purpose, parthood and discourse tests added since: 233 with the grammar of SUMO
    // of 2026-11-25, 225 with SUMO master of 2026-12-28, which made Girl, Boy, HumanChild, Ice
    // and Field attributes and reworded some formats (doc/baseline-20261228.md); 226 with the vaccination
    // tests corrected and one added (doc/phase1-20261228.md);
    // the page is written to target/status.html
    let page = "target/status.html";
    let output = run(&["status", sumo_grammar(), "--sigma", mock_sigma(), "--vampire", mock_vampire(), "-o", page]);
    assert_eq!(0, output.exit, "{}", output);
    let count = |status: &str| output.out.lines().find(|line| line.trim_start().starts_with(status)).and_then(|line| line.split_whitespace().last()).and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
    assert_eq!(226, count("Pass "), "{}", output);
    assert_eq!(0, count("Error "), "{}", output);
    assert_eq!(0, count("Timed out "), "{}", output);
    assert!(std::path::Path::new(page).exists());
}

#[test]
fn template_round_trips() {
    // the selftest of the full grammar: 2287 template round trips passed, as with the Java
    // NL2KIF, with SUMO of 2026-11-25; SUMO master of 2026-12-28 has more templates (2858
    // passed), and 12 more pass since SUMO's own names outrank WordNet's and no relation name
    // stands as a plain argument; SUMO master of 2026-12-30 adds MedicalConditions.kif's
    // condition relations, with distinct format strings since SUMO PR 812 (2876 passed)
    let output = run(&["selftest", sumo_grammar()]);
    let last = output.out.lines().last().unwrap_or("");
    assert!(last.starts_with("2876 passed, 74 share their wording with another relation, 75 read better as another template"), "{}", last);
}

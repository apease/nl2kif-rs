//! Tests of the Transcript module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Transcript", "-h"]);
    contains_all(&help.out, &["Transcript class", " f - ", " r <file> \"<sentence>\" \"<formula>\"...", " a <file> \"<sentence>\" \"<formula>\"..."]);
    assert_eq!(help.out, run(&["Transcript"]).out);
}

#[test]
fn default_file() {
    let output = run(&["Transcript", "-f"]);
    assert!(output.out.trim().ends_with("transcript.txt"), "{}", output);
    contains_all(&output.out, &[".nl2kif"]);
}

#[test]
fn record() {
    let dir = TempDir::new("transcript");
    let file = dir.file("transcript.txt");
    contains_all(&run(&["Transcript", "-r", &file, "John walks.", "(walks John)", "(runs John)"]).out, &["1 translation added"]);
    contains_all(&std::fs::read_to_string(&file).unwrap(), &["# note: not judged", "# reading 2: (runs John)\nJohn walks.\n"]);
}

#[test]
fn ask() {
    let dir = TempDir::new("transcript");
    let file = dir.file("transcript.txt");
    contains_all(&run_input("1\n", &["Transcript", "-a", &file, "Mary walks.", "(walks Mary)", "(runs Mary)"]).out, &["Which translations are correct?"]);
    contains_all(&std::fs::read_to_string(&file).unwrap(), &["=> (walks Mary)", "!> (runs Mary)"]);
}

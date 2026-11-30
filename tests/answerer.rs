//! Tests of the Answerer module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Answerer", "-h"]);
    contains_all(&help.out, &["Answerer class", " a <grammar> <sigmaExe> <db> \"<question>\" \"<statement>\"...", " s \"<expected>\" \"<answer>\""]);
    assert_eq!(help.out, run(&["Answerer"]).out);
}

#[test]
fn answer() {
    let dir = TempDir::new("answerer");
    let db = dir.file("db");
    let grammar = tiny_grammar();
    let yes = run(&["Answerer", "-a", &grammar, mock_sigma(), &db, "Is my wheel a part of my car?", "My wheel is a part of my car."]);
    contains_all(&yes.out, &["(part MyWheel MyCar)", "yes (Proved)"]);
    let what = run(&["Answerer", "-a", &grammar, mock_sigma(), &db, "What is a part of my car?", "My wheel is a part of my car."]);
    contains_all(&what.out, &["MyWheel (Proved)"]);
}

#[test]
fn same() {
    assert_eq!("the same\n", run(&["Answerer", "-s", "John", "john."]).out);
    assert_eq!("different\n", run(&["Answerer", "-s", "John", "Mary"]).out);
}

//! Tests of the Discourse module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Discourse", "-h"]);
    contains_all(&help.out, &["Discourse class", " r <grammar> \"<sentence>\"... \"<last sentence>\"", " p \"<sentence>\""]);
    assert_eq!(help.out, run(&["Discourse"]).out);
}

#[test]
fn resolve() {
    let output = run(&["Discourse", "-r", sumo_grammar(), "John owns a car.", "He drives it."]);
    contains_all(&output.out, &["read as: John drives the car.", "He = x1 = John"]);
}

#[test]
fn pronouns() {
    assert_eq!("0\n2\n", run(&["Discourse", "-p", "He drives it."]).out);
}

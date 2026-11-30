//! Tests of the VampireQa module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["VampireQa", "-h"]);
    contains_all(&help.out, &["VampireQa class", " k \"<TPTP term>\"", " o \"<conjecture>\"", " p <vampireOutput.txt> \"<conjecture>\"", " v <vampire>"]);
    assert_eq!(help.out, run(&["VampireQa"]).out);
}

#[test]
fn kif_of_tptp() {
    assert_eq!("June\n", run(&["VampireQa", "-k", "s__June"]).out);
}

#[test]
fn outer_variables() {
    assert_eq!("[?X, ?Y]\n", run(&["VampireQa", "-o", "(exists (?X ?Y) (part ?X ?Y))"]).out);
}

#[test]
fn parse_output() {
    let output = run(&["VampireQa", "-p", "tests/data/vampire-answer.txt", "(exists (?X) (part ?X MyCar))"]);
    assert!(output.out.starts_with("PROVED"), "{}", output);
    contains_all(&output.out, &["?X=MyWheel"]);
}

#[test]
fn version() {
    contains_all(&run(&["VampireQa", "-v", mock_vampire()]).out, &["0.0.0-mock"]);
}

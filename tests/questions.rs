//! Tests of the Questions module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Questions", "-h"]);
    contains_all(&help.out, &["Questions class", " l \"<text>\"", " r \"<question>\"", " q <grammar> \"<question>\""]);
    assert_eq!(help.out, run(&["Questions"]).out);
}

#[test]
fn looks_like_question() {
    assert_eq!("a question\n", run(&["Questions", "-l", "Where did John go?"]).out);
    assert_eq!("not a question\n", run(&["Questions", "-l", "John went home."]).out);
    // a leading "When" clause of a statement (B12)
    assert_eq!("not a question\n", run(&["Questions", "-l", "When she arrived, she had a fever."]).out);
    assert_eq!("a question\n", run(&["Questions", "-l", "When did she arrive"]).out);
}

#[test]
fn rewrite() {
    let output = run(&["Questions", "-r", "Where did John go?"]);
    assert!(output.out.starts_with("WH ?WHERE"), "{}", output);
    contains_all(&output.out, &["John go to ?WHERE"]);
}

#[test]
fn conjectures() {
    contains_all(&run(&["Questions", "-q", sumo_grammar(), "What is a part of my car?"]).out, &["(exists (?WHAT) (part ?WHAT MyCar))"]);
}

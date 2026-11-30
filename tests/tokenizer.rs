//! Tests of the Tokenizer module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Tokenizer", "-h"]);
    contains_all(&help.out, &["Tokenizer class", " h - ", " t \"<text>\"", " n \"<text>\"", " k \"<text>\""]);
    assert_eq!(help.out, run(&["Tokenizer"]).out);
}

#[test]
fn tokens() {
    assert_eq!("John's\ndog\ndoesn't\nbark\n", run(&["Tokenizer", "-t", "John's dog doesn't bark."]).out);
}

#[test]
fn normalized() {
    contains_all(&run(&["Tokenizer", "-n", "The Dog barks."]).out, &["The\tthe\n", "Dog\tdog\n"]);
}

#[test]
fn key() {
    assert_eq!("the big dog\n", run(&["Tokenizer", "-k", "The Big  Dog"]).out);
}

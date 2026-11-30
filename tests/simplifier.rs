//! Tests of the Simplifier module's command line.
mod common;
use common::*;

const MODEL: &str = "command:echo John walks to a store.";

#[test]
fn help() {
    let help = run(&["Simplifier", "-h"]);
    contains_all(&help.out, &["Simplifier class", " s <grammar> <llmSpec> \"<sentence>\"", " a <grammar> <llmSpec> \"<sentence>\"", " x \"<text>\"", " c \"<reply>\""]);
    assert_eq!(help.out, run(&["Simplifier"]).out);
}

#[test]
fn simplify_if_needed() {
    let output = run(&["Simplifier", "-s", sumo_grammar(), MODEL, "My wheel is a part of my car."]);
    contains_all(&output.out, &["chosen: My wheel is a part of my car.", "(part MyWheel MyCar)"]);
    assert!(!output.out.contains("(simplified)"), "{}", output);
}

#[test]
fn simplify_always() {
    contains_all(&run(&["Simplifier", "-a", sumo_grammar(), MODEL, "John, who is tall, strolls to the shop."]).out, &["chosen: John walks to a store. (simplified)", "(instance ?W Walking)"]);
}

#[test]
fn sentences() {
    assert_eq!("John walks.\nMary runs!\nDoes Bob swim?\n", run(&["Simplifier", "-x", "John walks. Mary runs! Does Bob swim?"]).out);
}

#[test]
fn clean() {
    assert_eq!("John walks.\n", run(&["Simplifier", "-c", "Output: \"John walks.\""]).out);
}

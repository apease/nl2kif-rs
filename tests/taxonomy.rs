//! Tests of the Taxonomy module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Taxonomy", "-h"]);
    contains_all(&help.out, &["Taxonomy class", " s <grammar> <Class>", " c <grammar> <term>", " d <grammar> <relation> <n>", " f <grammar> <relation> <n> <constant>", " r <grammar> <relation>"]);
    assert_eq!(help.out, run(&["Taxonomy"]).out);
}

#[test]
fn superclasses() {
    let output = run(&["Taxonomy", "-s", sumo_grammar(), "Automobile"]);
    assert!(output.out.starts_with("[Automobile, "), "{}", output);
    contains_all(&output.out, &["Vehicle", "Entity]"]);
}

#[test]
fn classes_of_term() {
    contains_all(&run(&["Taxonomy", "-c", sumo_grammar(), "DenverColorado"]).out, &["City"]);
}

#[test]
fn domain() {
    assert_eq!("domain Object, domainSubclass null\n", run(&["Taxonomy", "-d", sumo_grammar(), "part", "1"]).out);
}

#[test]
fn fit() {
    assert_eq!("1\n", run(&["Taxonomy", "-f", sumo_grammar(), "part", "1", "MyWheel"]).out);
}

#[test]
fn subrelations() {
    contains_all(&run(&["Taxonomy", "-r", sumo_grammar(), "part"]).out, &["properPart"]);
}

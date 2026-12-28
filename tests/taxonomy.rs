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

#[test]
fn breaks_domain() {
    let breaks = |rel: &str, arg: &str, constant: &str| run(&["Taxonomy", "-b", sumo_grammar(), rel, arg, constant]).out;
    // an attribute where a RelationalAttribute, or an Object, belongs
    assert_eq!("true\n", breaks("windRelativePosition", "2", "Fever"));
    assert_eq!("true\n", breaks("possesses", "2", "Fever"));
    assert_eq!("false\n", breaks("part", "1", "MyWheel"));
    // a process class where a Formula belongs is coerced into "some smoking"
    assert_eq!("false\n", breaks("prohibits", "2", "Smoking"));
    // a domainSubclass: an attribute is not a class at all; DiseaseOrSyndrome is a class of
    // attributes, not of processes; Smoking is a class of processes
    assert_eq!("true\n", breaks("propertyAmenity", "2", "Fever"));
    assert_eq!("true\n", breaks("preventsSubclass", "2", "DiseaseOrSyndrome"));
    assert_eq!("false\n", breaks("preventsSubclass", "2", "Smoking"));
    // a constant of unknown type breaks nothing
    assert_eq!("false\n", breaks("possesses", "2", "Glorpness"));
}

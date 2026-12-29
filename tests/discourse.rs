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

#[test]
fn case_report_references() {
    // "the patient" is the person the case is about
    let patient = run(&["Discourse", "-r", sumo_grammar(), "A woman has a fever.", "The patient has jaundice."]);
    contains_all(&patient.out, &["read as: The woman has jaundice.", "the patient = x1 = the woman"]);
    // a finding with no bearer is the patient's; a sentence with no finding is not changed
    let finding = run(&["Discourse", "-r", sumo_grammar(), "A woman has a fever.", "There was no lymphadenopathy."]);
    assert!(finding.out.contains("read as: The woman had no lymphadenopathy."), "{}", finding);
    let car = run(&["Discourse", "-r", sumo_grammar(), "A woman has a fever.", "There was a car."]);
    assert!(car.out.contains("no pronoun resolved"), "{}", car);
    // a sentence-initial "Her" before a noun that is also a verb is possessive
    let father = run(&["Discourse", "-r", sumo_grammar(), "A woman has a fever.", "Her father had hypertension."]);
    assert!(father.out.contains("Her = x1 = the woman"), "{}", father);
}

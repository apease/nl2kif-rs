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

#[test]
fn attributive_ages_are_joined() {
    assert_eq!("A\n45-year-old\nman\n", run(&["Tokenizer", "-t", "A 45 year old man."]).out);
    assert_eq!("a\n3-month-old\n,\na\ntwo-year-old\n", run(&["Tokenizer", "-t", "a 3-month old, a two year-old"]).out);
    // a plural unit is predicative, not an attributive age
    assert_eq!("Mary\nis\n45\nyears\nold\n", run(&["Tokenizer", "-t", "Mary is 45 years old."]).out);
}

#[test]
fn typography_and_units() {
    // typographic apostrophes, quotes and dashes are folded to ASCII; a degree sign before C
    // is dropped; a number glued to its unit is split
    assert_eq!("The\npatient's\ntemperature\nwas\n38.8\nC\n", run(&["Tokenizer", "-t", "The patient\u{2019}s temperature was 38.8\u{b0}C."]).out);
    assert_eq!("a\n2\ncm\nlump\n-\nred\n", run(&["Tokenizer", "-t", "a 2cm lump \u{2013} \u{201c}red\u{201d}"]).out);
    // a unit-like suffix that is not a clinical unit stays: "4g"
    assert_eq!("4g\n", run(&["Tokenizer", "-t", "4g"]).out);
}

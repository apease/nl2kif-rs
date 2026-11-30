//! Tests of the NamedEntities module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["NamedEntities", "-h"]);
    contains_all(&help.out, &["NamedEntities class", " w <word>", " i \"<name>\"", " c <word>"]);
    assert_eq!(help.out, run(&["NamedEntities"]).out);
}

#[test]
fn word_lists() {
    assert_eq!("inc: company suffix\n", run(&["NamedEntities", "-w", "inc"]).out);
    assert_eq!("zzz: in none of the lists\n", run(&["NamedEntities", "-w", "zzz"]).out);
}

#[test]
fn initials() {
    assert_eq!("RC\n", run(&["NamedEntities", "-i", "Roaring Creek"]).out);
}

#[test]
fn capitalized() {
    assert_eq!("McDonald is capitalized like a name\n", run(&["NamedEntities", "-c", "McDonald"]).out);
    assert_eq!("mcdonald is not capitalized like a name\n", run(&["NamedEntities", "-c", "mcdonald"]).out);
}

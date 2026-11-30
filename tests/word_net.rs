//! Tests of the WordNet module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["WordNet", "-h"]);
    contains_all(&help.out, &["WordNet class", " l <WordNetMappingsDir>", " c <word>"]);
    assert_eq!(help.out, run(&["WordNet"]).out);
}

#[test]
fn load() {
    contains_all(&run(&["WordNet", "-l", "tests/data/WordNetMappings"]).out, &["nounPhrases=1", "verbs=1", "firstNames=2"]);
}

#[test]
fn camel() {
    assert_eq!("AlbertEinstein\n", run(&["WordNet", "-c", "Albert_Einstein"]).out);
}

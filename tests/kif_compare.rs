//! Tests of the KifCompare module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["KifCompare", "-h"]);
    contains_all(&help.out, &["KifCompare class", " c \"<formula>\"", " e \"<formula>\" \"<formula>\"", " d \"<expected>\" \"<actual>\""]);
    assert_eq!(help.out, run(&["KifCompare"]).out);
}

#[test]
fn canonical() {
    assert_eq!("(and (a ?V01) (b ?V02))\n", run(&["KifCompare", "-c", "(and (b ?X) (a ?Y))"]).out);
}

#[test]
fn equivalent() {
    assert_eq!("equivalent\n", run(&["KifCompare", "-e", "(exists (?A) (p ?A))", "(exists (?B) (p ?B))"]).out);
    assert_eq!("different\n", run(&["KifCompare", "-e", "(p A)", "(p B)"]).out);
}

#[test]
fn difference() {
    contains_all(&run(&["KifCompare", "-d", "(and (p A) (q B))", "(and (p A) (r C))"]).out, &["missing: (q B)", "extra:   (r C)"]);
}

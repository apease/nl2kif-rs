//! Tests of the Progress module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Progress", "-h"]);
    contains_all(&help.out, &["Progress class", " s <seconds>", " t <seconds>", " l <level> \"<message>\""]);
    assert_eq!(help.out, run(&["Progress"]).out);
}

#[test]
fn spinner() {
    contains_all(&run(&["Progress", "-s", "0.2"]).out, &["done"]);
}

#[test]
fn time() {
    assert_eq!("1 min 15 s\n", run(&["Progress", "-t", "75"]).out);
}

#[test]
fn level() {
    contains_all(&run(&["Progress", "-l", "0", "always"]).err, &["always"]);
    assert!(!run(&["Progress", "-l", "2", "hidden"]).err.contains("hidden"));
    contains_all(&run(&["Progress", "-vv", "-l", "2", "shown"]).err, &["shown"]);
}

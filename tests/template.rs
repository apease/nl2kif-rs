//! Tests of the Template module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Template", "-h"]);
    contains_all(&help.out, &["Template class", " e <relation> \"<format>\""]);
    assert_eq!(help.out, run(&["Template"]).out);
}

#[test]
fn elements() {
    contains_all(&run(&["Template", "-e", "part", "%1 is %n a &%part of %2"]).out, &["arity 2", "positive: [%1, is, a, part, of, %2]", "negated:  [%1, is, not, a, part, of, %2]"]);
}

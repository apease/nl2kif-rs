//! Tests of the Json module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Json", "-h"]);
    contains_all(&help.out, &["Json class", " q \"<text>\"", " p '<json>'", " g '<json>'"]);
    assert_eq!(help.out, run(&["Json"]).out);
}

#[test]
fn quote() {
    assert_eq!("\"say \\\"hi\\\"\"\n", run(&["Json", "-q", "say \"hi\""]).out);
}

#[test]
fn parse() {
    assert_eq!("{a=[1.0, 2.0, {b=c}]}\n", run(&["Json", "-p", "{\"a\":[1,2,{\"b\":\"c\"}]}"]).out);
}

#[test]
fn get() {
    assert_eq!("c\n", run(&["Json", "-g", "{\"a\":[1,2,{\"b\":\"c\"}]}", "a", "2", "b"]).out);
}

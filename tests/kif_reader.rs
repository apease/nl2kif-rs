//! Tests of the KifReader module's command line.
mod common;
use common::*;

const TINY: &str = "tests/data/tiny.kif";

#[test]
fn help() {
    let help = run(&["KifReader", "-h"]);
    contains_all(&help.out, &["KifReader class", " c <file.kif>...", " f <file.kif> <relation>", " t <file.kif> <term>", " w <file.kif>..."]);
    assert_eq!(help.out, run(&["KifReader"]).out);
}

#[test]
fn count() {
    contains_all(&run(&["KifReader", "-c", TINY]).out, &["1 format, 6 termFormat", "0 warnings"]);
}

#[test]
fn formats() {
    assert_eq!("%1 is %n a &%part of %2\n", run(&["KifReader", "-f", TINY, "part"]).out);
}

#[test]
fn term_formats() {
    assert_eq!("my wheel\n", run(&["KifReader", "-t", TINY, "MyWheel"]).out);
}

#[test]
fn warnings() {
    assert_eq!("", run(&["KifReader", "-w", TINY]).out);
    let dir = TempDir::new("kifreader");
    let bad = dir.file("bad.kif");
    std::fs::write(&bad, "(termFormat EnglishLanguage Foo \"foo)\n").unwrap();
    assert!(!run(&["KifReader", "-w", &bad]).out.trim().is_empty());
}

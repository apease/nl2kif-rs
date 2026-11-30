//! Tests of the KifOut module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["KifOut", "-h"]);
    contains_all(&help.out, &["KifOut class", " d <file.kif>"]);
    assert_eq!(help.out, run(&["KifOut"]).out);
}

#[test]
fn demonstration() {
    let dir = TempDir::new("kifout");
    let file = dir.file("demo.kif");
    contains_all(&run(&["KifOut", "-d", &file]).out, &["2 sentences: 0 translated, 1 not, 1 question"]);
    contains_all(&std::fs::read_to_string(&file).unwrap(), &["; sentence 1: The glorp flies.", "; sentence 2: Who owns a car?"]);
}

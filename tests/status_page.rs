//! Tests of the StatusPage module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["StatusPage", "-h"]);
    contains_all(&help.out, &["StatusPage class", " d <out.html>", " m <milliseconds>"]);
    assert_eq!(help.out, run(&["StatusPage"]).out);
}

#[test]
fn demonstration() {
    let dir = TempDir::new("page");
    let page = dir.file("demo.html");
    contains_all(&run(&["StatusPage", "-d", &page]).out, &[&format!("written to {}", page)]);
    let html = std::fs::read_to_string(&page).unwrap();
    assert!(html.starts_with("<!DOCTYPE html>") || html.contains("<html"));
}

#[test]
fn milliseconds() {
    assert_eq!("65 s\n", run(&["StatusPage", "-m", "65432"]).out);
}

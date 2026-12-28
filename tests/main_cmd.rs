//! Tests of NL2KIF's commands (the Main module's command line): build, selftest,
//! chat, status, alt-formats, sync-sigma, kb-check, dump, and the verbosity options.
mod common;
use common::*;

//=======================================
/// The version in the source (main_cmd.rs's VERSION).
fn version() -> String {
    let source = include_str!("../src/main_cmd.rs");
    let start = source.find("pub const VERSION: &str = \"").unwrap() + "pub const VERSION: &str = \"".len();
    source[start..start + source[start..].find('"').unwrap()].to_string()
}

#[test]
fn help() {
    let help = run(&["-h"]);
    contains_all(&help.out, &["--version", "build <out.grammar>", "translate <grammar>", "selftest <grammar>", "chat <grammar>", "status <grammar>", "alt-formats <grammar>", "sync-sigma <grammar>", "kb-check <grammar>", "dump <grammar>"]);
    assert_eq!(help.out, run(&["Main", "-h"]).out);
    let usage = run(&[]);
    assert_eq!(1, usage.exit, "{}", usage);
    contains_all(&format!("{}{}", usage.out, usage.err), &["--strict"]);
}

#[test]
fn version_option() {
    assert_eq!(format!("nl2kif {}\n", version()), run(&["--version"]).out);
}

#[test]
fn build() {
    let dir = TempDir::new("main");
    let grammar = dir.file("b.grammar");
    let output = run(&["build", &grammar, "tests/data/tiny.kif", "--wordnet", "tests/data/WordNetMappings"]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&format!("{}{}", output.out, output.err), &["1 templates"]);
    // (part Crater Leech) would be ill-typed: Crater and Leech are classes, part takes Objects
    assert!(run(&["Parser", "-p", &grammar, "My wheel is a part of my car."]).out.starts_with("(part MyWheel MyCar)"));
}

#[test]
fn build_without_word_net() {
    let dir = TempDir::new("main");
    let grammar = dir.file("n.grammar");
    let output = run(&["build", &grammar, "tests/data/tiny.kif", "--no-wordnet"]);
    assert_eq!(0, output.exit, "{}", output);
    assert!(!format!("{}{}", output.out, output.err).contains("WordNet ("), "{}", output);
}

#[test]
fn selftest() {
    let output = run(&["selftest", &tiny_grammar()]);
    contains_all(&output.out, &["PASS crater is a part of leech", "2 passed"]);
}

#[test]
fn chat() {
    let dir = TempDir::new("main");
    let output = run_input("My wheel is a part of my car.\nIs my wheel a part of my car?\n/quit\n", &["chat", &tiny_grammar(), "--name", "main", "--sigma", mock_sigma(), "--sigma-db", &dir.file("db"), "--vampire", mock_vampire(), "--chat-dir", &dir.file("chats"), "--process-types", "none"]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&output.out, &["asserted: (part MyWheel MyCar)", "Yes."]);
}

#[test]
fn status() {
    let dir = TempDir::new("main");
    let page = dir.file("status.html");
    let output = run(&["status", &tiny_grammar(), "tests/data/tests.txt", "-o", &page, "--process-types", "none"]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&output.out, &["Wrong translation            1"]);
    assert!(std::path::Path::new(&page).exists());
}

#[test]
fn alt_formats() {
    let dir = TempDir::new("main");
    let grammar = dir.file("c.grammar");
    run(&["build", &grammar, "tests/data/tiny.kif", "tests/data/candidates.kif", "--wordnet", "tests/data/WordNetMappings"]);
    let report = dir.file("report.tsv");
    let output = run(&["alt-formats", &grammar, "tests/data/candidates.kif", &report]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&std::fs::read_to_string(&report).unwrap(), &["one of the parts of"]);
}

#[test]
fn sync_sigma() {
    let dir = TempDir::new("main");
    let output = run(&["sync-sigma", &tiny_grammar(), "--sigma", mock_sigma(), "--sigma-db", &dir.file("db")]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&format!("{}{}", output.out, output.err), &["have the same 1 .kif files"]);
}

#[test]
fn kb_check() {
    let output = run(&["kb-check", &tiny_grammar()]);
    assert!(output.out.starts_with("current: 1 .kif files"), "{}", output);
}

#[test]
fn dump() {
    let output = run(&["dump", &tiny_grammar()]);
    assert!(output.out.starts_with("q0"), "{}", output);
}

#[test]
fn verbosity() {
    let output = run(&["-vv", "kb-check", &tiny_grammar()]);
    assert!(output.out.starts_with("current:"), "{}", output);
    let quiet = run(&["--verbosity", "0", "kb-check", &tiny_grammar()]);
    assert!(quiet.out.starts_with("current:"), "{}", quiet);
}

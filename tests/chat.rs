//! Tests of the Chat module's command line, and chat mode.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Chat", "-h"]);
    contains_all(&help.out, &["Chat class", " c <grammar> [chat options]", " f <chat.kif>", " n <chat.kif> <constant>"]);
    assert_eq!(help.out, run(&["Chat"]).out);
}

#[test]
fn chat() {
    let dir = TempDir::new("chat");
    let input = "My wheel is a part of my car.\nIs my wheel a part of my car?\nWhat is a part of my car?\n/quit\n";
    let output = run_input(input, &["Chat", "-c", &tiny_grammar(), "--name", "test", "--sigma", mock_sigma(), "--sigma-db", &dir.file("db"), "--vampire", mock_vampire(), "--chat-dir", &dir.file("chats"), "--process-types", "none"]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&output.out, &["#1 asserted: (part MyWheel MyCar)", "Yes.", "MyWheel."]);
    let kb = std::fs::read_to_string(dir.0.join("chats/test.kif")).unwrap();
    contains_all(&kb, &["(part MyWheel MyCar)"]);
}

#[test]
fn commands() {
    let dir = TempDir::new("chat");
    let input = "My wheel is a part of my car.\n/facts\n/timeout 7\n/timeout\n/drs\n/proofs\n/bogus\n/retract 1\n/retract 9\n/forget\n/help\n/quit\n";
    let output = run_input(input, &["chat", &tiny_grammar(), "--sigma", mock_sigma(), "--sigma-db", &dir.file("db"), "--chat-dir", &dir.file("chats"), "--process-types", "none", "--no-frontier"]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&output.out, &["#1  My wheel is a part of my car.", "Time limit set to 7 s.", "The prover's time limit is 7 s.", "DRS of sentence 1", "Proofs are written to ", "Unknown command /bogus.", "Retracted #1", "There is no statement #9.", "Retracted all 0 statements.", "/retract N"]);
}

#[test]
fn facts() {
    let output = run(&["Chat", "-f", "tests/data/chat.kif"]);
    assert!(output.out.starts_with("#1 Kim owns a car.\n"), "{}", output);
    contains_all(&output.out, &["#2 My wheel is a part of my car.\n    (part MyWheel MyCar)"]);
}

#[test]
fn name_of() {
    assert_eq!("Kim\n", run(&["Chat", "-n", "tests/data/chat.kif", "Kim"]).out);
    contains_all(&run(&["Chat", "-n", "tests/data/chat.kif", "MyWheel"]).out, &["has no name"]);
}

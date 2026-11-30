//! Tests of the LlmClient module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["LlmClient", "-h"]);
    contains_all(&help.out, &["LlmClient interface", " d <spec>", " c <spec> \"<message>\"", " s \"<text>\""]);
    assert_eq!(help.out, run(&["LlmClient"]).out);
}

#[test]
fn describe() {
    assert_eq!("Ollama qwen at http://localhost:11434\n", run(&["LlmClient", "-d", "ollama:qwen"]).out);
    assert!(run(&["LlmClient", "-d", "command:echo hi"]).out.starts_with("command echo hi"));
    assert!(run(&["LlmClient", "-d", "frontier:test-model"]).out.starts_with("Frontier model LLM test-model (API"));
}

#[test]
fn chat() {
    let output = run(&["LlmClient", "-c", "command:echo hello there", "Say hello"]);
    assert_eq!("hello there\n", output.out, "{}", output);
}

#[test]
fn chat_frontier() {
    let dir = TempDir::new("llm");
    let home = authorized_home(&dir.0.join("home"));
    let mock = mock_frontier("0.1", false, None);
    let output = run_at(&home, Some(&mock.url), "", &["LlmClient", "-c", "frontier:test-model", "Simplify this."]);
    assert_eq!("John walks to a store.\n", output.out, "{}", output);
}

#[test]
fn strip_thinking() {
    assert_eq!("The answer\n", run(&["LlmClient", "-s", "<think>hmm</think>The answer"]).out);
}

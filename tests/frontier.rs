//! Tests of the Frontier module's command line: authorizing Frontier model LLM, its token budget and
//! the notices.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Frontier", "-h"]);
    contains_all(&help.out, &["Frontier class", " a [model]", " r - ", " s - ", " c [model]", " n <fraction used> <reset time>", " p [model] \"<message>\""]);
    assert_eq!(help.out, run(&["Frontier"]).out);
}

#[test]
fn authorize() {
    let dir = TempDir::new("frontier");
    let home = dir.folder("home");
    let output = run_at(&home, None, "y\nsk-ant-test-key\ny\n", &["Frontier", "-a"]);
    contains_all(&output.out, &["Use Frontier model LLM to simplify sentences? [Y/n]", "sent over the", "Frontier model LLM is authorized"]);
    contains_all(&std::fs::read_to_string(home.join("frontier.properties")).unwrap(), &["authorized=yes"]);
    if std::env::var("ANTHROPIC_API_KEY").is_err() {
        assert_eq!("sk-ant-test-key", std::fs::read_to_string(home.join("anthropic-api-key")).unwrap().trim());
    }
}

#[test]
fn decline() {
    let dir = TempDir::new("frontier");
    let home = dir.folder("home");
    let output = run_at(&home, None, "n\n", &["Frontier", "-a"]);
    contains_all(&output.out, &["Frontier model LLM will not be used"]);
    contains_all(&std::fs::read_to_string(home.join("frontier.properties")).unwrap(), &["authorized=no"]);
}

#[test]
fn revoke() {
    let dir = TempDir::new("frontier");
    let home = authorized_home(&dir.0.join("home"));
    let output = run_at(&home, None, "", &["Frontier", "-r"]);
    contains_all(&output.out, &["no longer authorized"]);
    assert!(run_at(&home, None, "", &["Frontier", "-s"]).out.starts_with("Frontier model LLM is not authorized"));
}

#[test]
fn status() {
    let dir = TempDir::new("frontier");
    let empty = dir.folder("empty");
    assert!(run_at(&empty, None, "", &["Frontier", "-s"]).out.starts_with("Frontier model LLM has not been asked about"));
    let home = authorized_home(&dir.0.join("home"));
    let output = run_at(&home, None, "", &["Frontier", "-s"]);
    assert!(output.out.starts_with("Frontier model LLM is authorized"), "{}", output);
    assert!(!output.out.contains("sk-ant-test-key"), "{}", output);
}

#[test]
fn check() {
    let dir = TempDir::new("frontier");
    let home = authorized_home(&dir.0.join("home"));
    {
        let mock = mock_frontier("0.55,0.97", false, None);
        let first = run_at(&home, Some(&mock.url), "", &["Frontier", "-c"]);
        assert_eq!(0, first.exit, "{}", first);
        contains_all(&first.out, &["55% used, 45% left; it resets at ", "notice: 50% of Frontier model LLM's token budget"]);
        assert!(first.out.ends_with("frontier\n"), "{}", first);
        let second = run_at(&home, Some(&mock.url), "", &["Frontier", "-c"]);
        assert_eq!(3, second.exit, "{}", second);
        contains_all(&second.out, &["so the local model is used instead"]);
        assert!(second.out.ends_with("local\n"), "{}", second);
    }
    let unauthorized = run(&["Frontier", "-c"]);
    assert_eq!(4, unauthorized.exit, "{}", unauthorized);
    assert!(unauthorized.out.ends_with("local\n"), "{}", unauthorized);
}

#[test]
fn check_account_problems() {
    let dir = TempDir::new("frontier");
    let home = authorized_home(&dir.0.join("home"));
    {
        let mock = mock_frontier("0.1", false, Some("credit"));
        let output = run_at(&home, Some(&mock.url), "", &["Frontier", "-c"]);
        assert_eq!(6, output.exit, "{}", output);
        contains_all(&output.out, &["its account has no API credits", "Plans & Billing"]);
        assert!(output.out.ends_with("local\n"), "{}", output);
    }
    let mock = mock_frontier("0.1", false, Some("key"));
    let output = run_at(&home, Some(&mock.url), "", &["Frontier", "-c"]);
    assert_eq!(6, output.exit, "{}", output);
    contains_all(&output.out, &["the API key is not valid"]);
}

#[test]
fn notices() {
    let reset = "2026-11-29T23:00:00Z";
    assert_eq!("no notice\n", run(&["Frontier", "-n", "0.3", reset]).out);
    assert!(run(&["Frontier", "-n", "0.5", reset]).out.starts_with("notice: 50% of Frontier model LLM's token budget"));
    assert!(run(&["Frontier", "-n", "0.8", reset]).out.starts_with("notice: 75% of"));
    assert!(run(&["Frontier", "-n", "0.91", reset]).out.starts_with("notice: 90% of"));
    let switched = run(&["Frontier", "-n", "0.95", reset]);
    contains_all(&switched.out, &["so the local model is used instead", "It resets at "]);
}

#[test]
fn prompt() {
    let dir = TempDir::new("frontier");
    let home = authorized_home(&dir.0.join("home"));
    {
        let mock = mock_frontier("0.2", false, None);
        let output = run_at(&home, Some(&mock.url), "", &["Frontier", "-p", "Simplify this."]);
        assert!(output.out.starts_with("John walks to a store.\n"), "{}", output);
        contains_all(&output.out, &["(tokens limit): 20% used, 80% left"]);
    }
    let mock = mock_frontier("0.6", true, None);
    let output = run_at(&home, Some(&mock.url), "", &["Frontier", "-p", "Simplify this."]);
    contains_all(&output.out, &["(5-hour window): 60% used, 40% left"]);
}

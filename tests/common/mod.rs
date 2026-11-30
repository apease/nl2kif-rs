//! Support for the tests of the command lines (the port of the Java tests' Cli class): runs
//! the nl2kif binary with arguments and standard input, captures what it prints, and makes
//! the files the tests read.
//!
//! The tests are run from the project's folder (cargo test does this), so the project's files
//! are found by relative paths: sumo.grammar, data/, tools/ and tests/data/. Fixtures:
//! [`sumo_grammar`] is the project's full grammar; [`mini_sumo`] is a folder made once per test
//! program that holds a tiny knowledge base (tests/data/tiny.kif, as Merge.kif) and a grammar
//! built from it with the tiny WordNet files of tests/data/WordNetMappings. Every run uses an
//! empty folder as NL2KIF's home (NL2KIF_HOME), so that the user's own answer about Frontier model LLM,
//! and an API key kept in ~/.nl2kif, are never used by the tests.

#![allow(dead_code)]

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// What a command printed: standard output, standard error and the exit status.
pub struct Output {
    pub out: String,
    pub err: String,
    pub exit: i32,
}

impl std::fmt::Display for Output {
    //=======================================
    /// Show the output, for a failed assertion's message.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "exit {}\n--- out:\n{}\n--- err:\n{}", self.exit, self.out, self.err)
    }
}

//=======================================
/// A temporary folder, removed when it is dropped.
pub struct TempDir(pub PathBuf);

impl TempDir {
    //=======================================
    /// Make an empty temporary folder.
    ///
    /// * `prefix` - the start of its name
    ///
    /// Returns the folder.
    pub fn new(prefix: &str) -> TempDir {
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("{}-{}-{}-{}", prefix, std::process::id(), count, nanos));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    //=======================================
    /// A path in the folder.
    ///
    /// * `name` - the name
    ///
    /// Returns the path, as a string.
    pub fn file(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().to_string()
    }

    //=======================================
    /// A new folder in the folder.
    ///
    /// * `name` - the name
    ///
    /// Returns its path.
    pub fn folder(&self, name: &str) -> PathBuf {
        let dir = self.0.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}

impl Drop for TempDir {
    //=======================================
    /// Remove the folder.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

//=======================================
/// The empty folder used as NL2KIF's home by every run.
///
/// Returns its path.
pub fn home() -> &'static Path {
    static HOME: OnceLock<PathBuf> = OnceLock::new();
    HOME.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("nl2kif-test-home-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    })
}

//=======================================
/// Run nl2kif with arguments and no input.
///
/// * `args` - the arguments
///
/// Returns what it printed.
pub fn run(args: &[&str]) -> Output {
    run_with(&[], "", args)
}

//=======================================
/// Run nl2kif with arguments and standard input.
///
/// * `input` - the input
/// * `args` - the arguments
///
/// Returns what it printed.
pub fn run_input(input: &str, args: &[&str]) -> Output {
    run_with(&[], input, args)
}

//=======================================
/// Run nl2kif with environment variables (NL2KIF_HOME is the test home unless given),
/// standard input and arguments. Side effect: fails the test if it runs for more than five
/// minutes.
///
/// * `env` - the variables
/// * `input` - the input
/// * `args` - the arguments
///
/// Returns what it printed.
pub fn run_with(env: &[(&str, &str)], input: &str, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nl2kif"));
    command.args(args).env("NL2KIF_HOME", home()).env_remove("ANTHROPIC_BASE_URL").env("NL2KIF_NO_SPINNER", "1");
    for (key, value) in env {
        command.env(key, value);
    }
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("nl2kif did not start");
    let mut stdin = child.stdin.take().unwrap();
    let text = input.to_string();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(text.as_bytes()); // the program need not read its input
    });
    let output = child.wait_with_output().expect("nl2kif did not finish");
    let _ = writer.join();
    Output { out: String::from_utf8_lossy(&output.stdout).to_string(), err: String::from_utf8_lossy(&output.stderr).trim().to_string(), exit: output.status.code().unwrap_or(-1) }
}

//=======================================
/// Run nl2kif with another home and the provider's API at a URL.
///
/// * `home` - NL2KIF's home
/// * `url` - the API's URL, if any
/// * `input` - the input
/// * `args` - the arguments
///
/// Returns what it printed.
pub fn run_at(home: &Path, url: Option<&str>, input: &str, args: &[&str]) -> Output {
    let home = home.to_string_lossy().to_string();
    let mut env = vec![("NL2KIF_HOME", home.as_str())];
    if let Some(url) = url {
        env.push(("ANTHROPIC_BASE_URL", url));
    }
    run_with(&env, input, args)
}

/// A mock of the provider's API (tools/mock_frontier_server.py), stopped when dropped.
pub struct MockFrontier {
    process: std::process::Child,
    pub url: String,
}

impl Drop for MockFrontier {
    //=======================================
    /// Stop the server.
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

//=======================================
/// Start the mock of the provider's API on a free port.
///
/// * `used` - the fractions of the token budget its answers report, in turn ("0.55,0.97")
/// * `unified` - whether it reports the unified 5-hour limit headers
/// * `error` - the account problem it reports ("credit", "key"), if any
///
/// Returns the server.
pub fn mock_frontier(used: &str, unified: bool, error: Option<&str>) -> MockFrontier {
    let mut command = Command::new("python3");
    command.args(["tools/mock_frontier_server.py", "0"]).env("MOCK_FRONTIER_USED", used).stdout(Stdio::piped()).stderr(Stdio::null());
    if unified {
        command.env("MOCK_FRONTIER_UNIFIED", "1");
    }
    if let Some(error) = error {
        command.env("MOCK_FRONTIER_ERROR", error);
    }
    let mut process = command.spawn().expect("python3 did not start");
    let mut line = String::new();
    std::io::BufReader::new(process.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let port = line.strip_prefix("listening on ").unwrap_or_else(|| panic!("the mock Frontier model LLM server did not start: {}", line)).trim().to_string();
    MockFrontier { process, url: format!("http://127.0.0.1:{}", port) }
}

//=======================================
/// Make a home in which Frontier model LLM is authorized, with a test API key.
///
/// * `dir` - the folder
///
/// Returns the folder.
pub fn authorized_home(dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("frontier.properties"), "provider=frontier\nmodel=test-model\nauthorized=yes\n").unwrap();
    std::fs::write(dir.join("anthropic-api-key"), "sk-ant-test-key\n").unwrap();
    dir.to_path_buf()
}

//=======================================
/// The project's full grammar.
pub fn sumo_grammar() -> &'static str {
    "sumo.grammar"
}

//=======================================
/// The mock sigma-rs.
pub fn mock_sigma() -> &'static str {
    "tools/mock_sigma.py"
}

//=======================================
/// The mock Vampire.
pub fn mock_vampire() -> &'static str {
    "tools/mock_vampire.py"
}

//=======================================
/// The folder with a tiny SUMO (Merge.kif) and the grammar built from it, made once.
///
/// Returns the folder.
pub fn mini_sumo() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("nl2kif-mini-sumo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::copy("tests/data/tiny.kif", dir.join("Merge.kif")).unwrap();
        let grammar = dir.join("t.grammar");
        let built = run(&["build", grammar.to_str().unwrap(), dir.to_str().unwrap(), "--wordnet", "tests/data/WordNetMappings"]);
        assert!(grammar.exists(), "the tiny grammar was not built:\n{}", built);
        dir
    })
}

//=======================================
/// The tiny grammar.
pub fn tiny_grammar() -> String {
    mini_sumo().join("t.grammar").to_string_lossy().to_string()
}

//=======================================
/// Check that a text contains each of some strings.
///
/// * `text` - the text
/// * `parts` - the strings
pub fn contains_all(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "missing {:?} in:\n{}", part, text);
    }
}

//=======================================
/// A free TCP port.
///
/// Returns the port.
pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// The mock local LLM server (tools/mock_llm_server.py: Ollama's and OpenAI's APIs with
/// canned answers), stopped when dropped.
pub struct MockLlm {
    process: std::process::Child,
    pub url: String,
}

impl Drop for MockLlm {
    //=======================================
    /// Stop the server.
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

//=======================================
/// Start the mock local LLM server on a free port, and wait until it listens.
///
/// Returns the server.
pub fn mock_llm() -> MockLlm {
    let port = free_port();
    let process = Command::new("python3").args(["tools/mock_llm_server.py", &port.to_string()]).stderr(Stdio::null()).spawn().expect("python3 did not start");
    for _ in 0..200 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return MockLlm { process, url: format!("http://127.0.0.1:{}", port) };
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    panic!("the mock LLM server did not start on port {}", port);
}

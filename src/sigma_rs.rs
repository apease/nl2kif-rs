//! Check translations and answer questions with the sigma-rs program (`sumo`), the port of
//! SigmaRs.java: validate a formula against the knowledge base, look for a contradiction
//! with SUMO (an audit), load statements, and ask the prover (directly, or through Vampire's
//! answer literals, see [`crate::vampire_qa`]).
//!
//! Major items: [`SigmaRs`], [`Validation`], [`Consistency`], [`AskResult`], [`Answer`],
//! [`Output`], [`run_process`]. Used by the translate, chat, status and selftest commands.

use crate::grammar::Grammar;
use crate::jre::jstr;
use crate::jre::regex::{self, Regex};
use crate::json::{self, Value};
use crate::kb_files;
use crate::progress;
use crate::vampire_qa::{Skolem, VampireQa};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What validating a formula found: errors, warnings, the messages, or why it did not run.
#[derive(Clone, Debug, PartialEq)]
pub struct Validation {
    pub errors: usize,
    pub warnings: usize,
    pub messages: Vec<String>,
    pub failure: Option<String>,
}

impl Validation {
    //=======================================
    /// Whether sigma-rs ran.
    ///
    /// Returns true if it did.
    pub fn ran(&self) -> bool {
        self.failure.is_none()
    }

    //=======================================
    /// The unknown symbols the messages name.
    ///
    /// Returns them, without repeats.
    pub fn unknown_symbols(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let pattern = Regex::cached("(?i)unknown[- ]symbol[^']*'([^']+)'|'([^']+)' is not declared");
        for message in &self.messages {
            for found in pattern.find_all(message) {
                let sym = found.get(1).or_else(|| found.get(2)).unwrap_or("").to_string();
                if !out.contains(&sym) {
                    out.push(sym);
                }
            }
        }
        out
    }

    //=======================================
    /// The counts in words.
    ///
    /// Returns "N errors, M warnings", or "not validated".
    pub fn summary(&self) -> String {
        if !self.ran() {
            return "not validated".to_string();
        }
        format!("{}, {}", plural(self.errors, "error"), plural(self.warnings, "warning"))
    }
}

/// The verdict of a consistency check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    NoContradictionFound,
    Contradiction,
    Error,
}

impl std::fmt::Display for Verdict {
    //=======================================
    /// Write the verdict as the Java enum's name.
    ///
    /// * `f` - the formatter
    ///
    /// Returns the result of writing.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            match self {
                Verdict::NoContradictionFound => "NO_CONTRADICTION_FOUND",
                Verdict::Contradiction => "CONTRADICTION",
                Verdict::Error => "ERROR",
            }
        )
    }
}

/// An axiom of a contradiction: its file and line, and its KIF.
#[derive(Clone, Debug, PartialEq)]
pub struct Axiom {
    pub file: String,
    pub line: i64,
    pub kif: String,
}

impl std::fmt::Display for Axiom {
    //=======================================
    /// Write "file:line  kif" ("the translation  kif").
    ///
    /// * `f` - the formatter
    ///
    /// Returns the result of writing.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.file == "the translation" {
            write!(f, "{}  {}", self.file, self.kif)
        } else {
            write!(f, "{}:{}  {}", self.file, self.line, self.kif)
        }
    }
}

/// What a consistency check found.
#[derive(Clone, Debug)]
pub struct Consistency {
    pub verdict: Verdict,
    pub contradictions: Vec<Vec<Axiom>>,
    pub detail: String,
}

/// A run of sigma-rs: its exit status and output, or why it did not run.
#[derive(Clone, Debug)]
pub struct Output {
    pub exit: i32,
    pub stdout: String,
    pub stderr: String,
    pub failure: Option<String>,
}

impl Output {
    //=======================================
    /// Whether the program ran.
    ///
    /// Returns true if it did.
    pub fn ran(&self) -> bool {
        self.failure.is_none()
    }

    //=======================================
    /// The output, with the messages after it.
    ///
    /// Returns the text.
    pub fn text(&self) -> String {
        if jstr::is_blank(&self.stderr) {
            self.stdout.clone()
        } else {
            format!("{}\n--- messages ---\n{}", self.stdout, self.stderr)
        }
    }
}

/// The prover's answer to a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Proved,
    Disproved,
    Timeout,
    Unknown,
    InputError,
    Error,
}

impl std::fmt::Display for Answer {
    //=======================================
    /// Write the answer as the Java enum's name.
    ///
    /// * `f` - the formatter
    ///
    /// Returns the result of writing.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            match self {
                Answer::Proved => "PROVED",
                Answer::Disproved => "DISPROVED",
                Answer::Timeout => "TIMEOUT",
                Answer::Unknown => "UNKNOWN",
                Answer::InputError => "INPUT_ERROR",
                Answer::Error => "ERROR",
            }
        )
    }
}

/// The prover's answer, the values of the question's variables, its output, a detail, and
/// what each Skolem constant in the values stands for.
#[derive(Clone, Debug)]
pub struct AskResult {
    pub answer: Answer,
    pub bindings: Vec<(String, String)>,
    pub transcript: String,
    pub detail: String,
    pub skolems: Vec<(String, Skolem)>,
}

impl AskResult {
    //=======================================
    /// An answer with no Skolem constants.
    ///
    /// * `answer` - the answer
    /// * `bindings` - the values
    /// * `transcript` - the output
    /// * `detail` - the detail
    ///
    /// Returns the result.
    pub fn new(answer: Answer, bindings: Vec<(String, String)>, transcript: &str, detail: &str) -> AskResult {
        AskResult { answer, bindings, transcript: transcript.to_string(), detail: detail.to_string(), skolems: Vec::new() }
    }

    //=======================================
    /// The values as Java's Map.toString ("{?X=a, ?Y=b}").
    ///
    /// Returns the text.
    pub fn bindings_text(&self) -> String {
        format!("{{{}}}", self.bindings.iter().map(|(k, v)| format!("{}={}", k, v)).collect::<Vec<_>>().join(", "))
    }
}

/// The sigma-rs program, its global arguments (--db), its prover, and the prover's time
/// limit.
pub struct SigmaRs {
    executable: String,
    global_args: Vec<String>,
    backend: Option<String>,
    timeout_secs: u64,
    work_dir: PathBuf,
    counter: std::cell::Cell<u64>,
    qa: Option<VampireQa>,
}

/// What makes a sigma-rs program: it can be sent to another thread.
#[derive(Clone, Debug)]
pub struct SigmaSettings {
    pub executable: String,
    pub global_args: Vec<String>,
    pub backend: Option<String>,
    pub timeout_secs: u64,
}

impl SigmaSettings {
    //=======================================
    /// Make the program. Side effect: makes a work folder.
    ///
    /// Returns the program, or an error message.
    pub fn open(&self) -> Result<SigmaRs, String> {
        SigmaRs::new(&self.executable, &self.global_args, self.backend.as_deref(), self.timeout_secs)
    }
}

impl Drop for SigmaRs {
    //=======================================
    /// Remove the work folder.
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.work_dir);
    }
}

impl SigmaRs {
    //=======================================
    /// A sigma-rs program. Side effect: makes a work folder.
    ///
    /// * `executable` - the program
    /// * `global_args` - its global arguments
    /// * `backend` - its prover backend, or None for its default
    /// * `timeout_secs` - the prover's time limit
    ///
    /// Returns the program, or an error message.
    pub fn new(executable: &str, global_args: &[String], backend: Option<&str>, timeout_secs: u64) -> Result<SigmaRs, String> {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let work_dir = std::env::temp_dir().join(format!("nl2kif-sigma{}-{}", std::process::id(), nanos));
        std::fs::create_dir_all(&work_dir).map_err(|e| format!("{}: {}", work_dir.display(), e))?;
        Ok(SigmaRs { executable: executable.to_string(), global_args: global_args.to_vec(), backend: backend.map(str::to_string), timeout_secs, work_dir, counter: std::cell::Cell::new(0), qa: None })
    }

    //=======================================
    /// The settings to make another sigma-rs program like this one in another thread
    /// (without the question answerer).
    ///
    /// Returns the settings.
    pub fn settings(&self) -> SigmaSettings {
        SigmaSettings { executable: self.executable.clone(), global_args: self.global_args.clone(), backend: self.backend.clone(), timeout_secs: self.timeout_secs }
    }

    //=======================================
    /// A fresh file name in the work folder.
    ///
    /// * `prefix` - the name's start
    /// * `suffix` - its end
    ///
    /// Returns the path.
    fn temp_file(&self, prefix: &str, suffix: &str) -> PathBuf {
        self.counter.set(self.counter.get() + 1);
        self.work_dir.join(format!("{}{}{}", prefix, self.counter.get(), suffix))
    }

    //=======================================
    /// The -f arguments for the project's .kif files the grammar was built with (or those
    /// in data/ for an older grammar).
    ///
    /// * `grammar` - the grammar
    /// * `grammar_file` - its file
    ///
    /// Returns the arguments.
    pub fn project_files(grammar: &Grammar, grammar_file: &Path) -> Vec<String> {
        let mut out = Vec::new();
        for entry in grammar.kb_files() {
            if entry.role == "project" && entry.path.is_file() {
                out.push("-f".to_string());
                out.push(entry.path.to_string_lossy().to_string());
            }
        }
        if !out.is_empty() || !grammar.kb_files().is_empty() {
            return out;
        }
        let parent = kb_files::absolute(grammar_file).parent().map(Path::to_path_buf);
        for name in kb_files::PROJECT {
            let mut candidates = vec![Path::new("data").join(name)];
            if let Some(parent) = &parent {
                candidates.push(parent.join("data").join(name));
            }
            if let Some(found) = candidates.into_iter().find(|candidate| candidate.is_file()) {
                out.push("-f".to_string());
                out.push(found.to_string_lossy().to_string());
            }
        }
        out
    }

    //=======================================
    /// sigma-rs's backend name of a prover.
    ///
    /// * `prover` - native, vampire, eprover or embedded
    ///
    /// Returns the name, or an error for an unknown prover.
    pub fn backend_name(prover: &str) -> Result<String, String> {
        Ok(match jstr::lower(prover).as_str() {
            "vampire" | "subprocess" => "subprocess",
            "e" | "eprover" => "eprover",
            "native" | "supr" => "native",
            "embedded" | "vampire-embedded" => "embedded",
            _ => return Err(format!("unknown prover \"{}\": use native, vampire, eprover or embedded", prover)),
        }
        .to_string())
    }

    //=======================================
    /// The program and its global arguments.
    ///
    /// Returns the description.
    pub fn describe(&self) -> String {
        if self.global_args.is_empty() {
            self.executable.clone()
        } else {
            format!("{} {}", self.executable, self.global_args.join(" "))
        }
    }

    //=======================================
    /// The prover's time limit.
    ///
    /// Returns the seconds.
    pub fn timeout_secs(&self) -> u64 {
        self.timeout_secs
    }

    // ------------------------------------------------------------------ validate

    //=======================================
    /// Validate a formula against the knowledge base.
    ///
    /// * `kif` - the formula
    ///
    /// Returns what was found.
    pub fn validate(&self, kif: &str) -> Validation {
        let mut command = self.command("validate");
        command.push(kif.to_string());
        let result = match self.run(&command, 60 + self.timeout_secs) {
            Ok(result) => result,
            Err(error) => return Validation { errors: 0, warnings: 0, messages: Vec::new(), failure: Some(error) },
        };
        let Some(found) = Regex::cached("(?m)Validated formula: .*: (\\d+) errors?, (\\d+) warnings?\\s*$").find(&result.stdout) else {
            return Validation {
                errors: 0,
                warnings: 0,
                messages: Vec::new(),
                failure: Some(format!("sigma-rs did not report on the formula (exit {}): {}", result.exit, first_lines(if jstr::is_blank(&result.stderr) { &result.stdout } else { &result.stderr }, 3, " | "))),
            };
        };
        Validation { errors: found.group(1).parse().unwrap_or(0), warnings: found.group(2).parse().unwrap_or(0), messages: diagnostics(&result.stderr), failure: None }
    }

    // ------------------------------------------------------------------ consistency

    //=======================================
    /// Look for a contradiction between a formula and the knowledge base (an audit).
    ///
    /// * `kif` - the formula
    /// * `note` - the test's note
    ///
    /// Returns the verdict.
    pub fn check_consistency(&self, kif: &str, note: &str) -> Consistency {
        let bundle = self.temp_file("sentence-", ".kif.tq");
        if let Err(error) = std::fs::write(&bundle, format!("(note {})\n{}\n", json::quote(note), kif)) {
            return Consistency { verdict: Verdict::Error, contradictions: Vec::new(), detail: format!("cannot write a test bundle: {}", error) };
        }
        let mut command = self.command("audit");
        command.push(bundle.to_string_lossy().to_string());
        command.extend(["--json".to_string(), "--timeout".to_string(), self.timeout_secs.to_string()]);
        if let Some(backend) = &self.backend {
            command.extend(["--backend".to_string(), backend.clone()]);
        }
        let result = self.run(&command, 120 + self.timeout_secs);
        let _ = std::fs::remove_file(&bundle);
        let result = match result {
            Ok(result) => result,
            Err(error) => return Consistency { verdict: Verdict::Error, contradictions: Vec::new(), detail: error },
        };
        let parsed = result.stdout.find('{').ok_or_else(|| "no JSON".to_string()).and_then(|start| json::parse(jstr::strip(&result.stdout[start..])));
        let Ok(parsed) = parsed else {
            return Consistency {
                verdict: Verdict::Error,
                contradictions: Vec::new(),
                detail: format!("sigma-rs audit gave no report (exit {}): {}", result.exit, first_lines(if jstr::is_blank(&result.stderr) { &result.stdout } else { &result.stderr }, 3, " | ")),
            };
        };
        let found = contradictions(&parsed, &bundle);
        let inconsistent = parsed.key("inconsistent") == Some(&Value::Bool(true)) || !found.is_empty();
        if inconsistent {
            return Consistency { verdict: Verdict::Contradiction, contradictions: found, detail: "the prover derived a contradiction".to_string() };
        }
        Consistency { verdict: Verdict::NoContradictionFound, contradictions: Vec::new(), detail: format!("no contradiction found within {} s (this does not prove consistency)", self.timeout_secs) }
    }

    // ------------------------------------------------------------------ chat: tell, ask, proofs

    //=======================================
    /// Load a .kif file into the knowledge base.
    ///
    /// * `kif_file` - the file
    ///
    /// Returns the run.
    pub fn load(&self, kif_file: &Path) -> Output {
        let mut command = self.command("load");
        let at = command.len() - 1;
        command.insert(at, "-f".to_string());
        command.insert(at + 1, kif_file.to_string_lossy().to_string());
        self.run_safely(&command, 600)
    }

    //=======================================
    /// Use Vampire's answer literals for questions.
    ///
    /// * `qa` - the question answerer
    pub fn set_question_answering(&mut self, qa: Option<VampireQa>) {
        self.qa = qa;
    }

    //=======================================
    /// The question answerer, if any.
    ///
    /// Returns it.
    pub fn question_answering(&self) -> Option<&VampireQa> {
        self.qa.as_ref()
    }

    //=======================================
    /// Write the TPTP problem of a conjecture (sumo ask ... -k FILE).
    ///
    /// * `conjecture` - the conjecture
    /// * `timeout` - the prover's time limit
    /// * `extra_files` - more .kif files to load
    ///
    /// Returns the problem's file, or an error message.
    pub fn write_problem(&self, conjecture: &str, timeout: u64, extra_files: &[PathBuf]) -> Result<PathBuf, String> {
        let file = self.temp_file("question-", ".p");
        let mut command = self.command("ask");
        for path in extra_files {
            let at = command.len() - 1;
            command.insert(at, "-f".to_string());
            command.insert(at + 1, path.to_string_lossy().to_string());
        }
        command.push(conjecture.to_string());
        command.extend(["--timeout".to_string(), timeout.to_string(), "-k".to_string(), file.to_string_lossy().to_string()]);
        let output = self.run_safely(&command, 600);
        if let Some(failure) = output.failure {
            return Err(failure);
        }
        if !file.is_file() || std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0) == 0 {
            return Err(format!("sigma-rs did not write the TPTP problem (sumo ask ... -k FILE, exit {}): {}", output.exit, first_lines(if jstr::is_blank(&output.stderr) { &output.stdout } else { &output.stderr }, 3, " | ")));
        }
        Ok(file)
    }

    //=======================================
    /// Run a command with the environment sigma-rs is run with.
    ///
    /// * `command` - the command
    /// * `limit_secs` - the time limit
    ///
    /// Returns the run.
    pub fn exec(&self, command: &[String], limit_secs: u64) -> Output {
        self.run_safely(command, limit_secs)
    }

    //=======================================
    /// Ask the prover to prove a conjecture.
    ///
    /// * `conjecture` - the conjecture
    /// * `timeout` - the time limit
    /// * `extra_files` - more .kif files to load
    ///
    /// Returns the answer.
    pub fn ask(&self, conjecture: &str, timeout: u64, extra_files: &[PathBuf]) -> AskResult {
        if let Some(qa) = &self.qa {
            let result = qa.ask(self, conjecture, timeout, extra_files);
            return AskResult { skolems: result.skolems, ..result.ask };
        }
        let mut command = self.command("ask");
        for path in extra_files {
            let at = command.len() - 1;
            command.insert(at, "-f".to_string());
            command.insert(at + 1, path.to_string_lossy().to_string());
        }
        command.push(conjecture.to_string());
        command.extend(["--timeout", &timeout.to_string(), "--proof", "kif", "--want-proof", "true"].iter().map(|s| s.to_string()));
        if let Some(backend) = &self.backend {
            command.extend(["--backend".to_string(), backend.clone()]);
        }
        let output = self.run_safely(&command, timeout + 120);
        if let Some(failure) = &output.failure {
            return AskResult::new(Answer::Error, Vec::new(), "", failure);
        }
        let Some(found) = Regex::cached("(?m)^Result:\\s*(.+?)\\s*$").find(&output.stdout) else {
            return AskResult::new(Answer::Error, Vec::new(), &output.text(), &format!("sigma-rs gave no result (exit {}): {}", output.exit, first_lines(if jstr::is_blank(&output.stderr) { &output.stdout } else { &output.stderr }, 3, " | ")));
        };
        let verdict = jstr::lower(found.group(1));
        let mut bindings: Vec<(String, String)> = Vec::new();
        let binding = Regex::cached("^\\s+(\\??[A-Za-z][\\w-]*)\\s*=\\s*(.+?)\\s*$");
        for line in regex::split(&output.stdout[found.end()..], "\\R") {
            if jstr::is_blank(&line) {
                if !bindings.is_empty() {
                    break;
                }
                continue;
            }
            let Some(m) = binding.full_captures(&line) else { break };
            let key = m.group(1).to_string();
            let value = m.group(2).to_string();
            match bindings.iter_mut().find(|(name, _)| *name == key) {
                Some(entry) => entry.1 = value,
                None => bindings.push((key, value)),
            }
        }
        let answer = if verdict.starts_with("proved") {
            Answer::Proved
        } else if verdict.starts_with("disproved") {
            Answer::Disproved
        } else if verdict.starts_with("timeout") {
            Answer::Timeout
        } else if verdict.starts_with("input") {
            Answer::InputError
        } else {
            Answer::Unknown
        };
        AskResult::new(answer, bindings, &output.text(), found.group(1))
    }

    //=======================================
    /// The derivation of a contradiction between a formula and the knowledge base.
    ///
    /// * `kif` - the formula
    /// * `note` - the test's note
    ///
    /// Returns the prover's output.
    pub fn contradiction_proof(&self, kif: &str, note: &str) -> String {
        let bundle = self.temp_file("proof-", ".kif.tq");
        if let Err(error) = std::fs::write(&bundle, format!("(note {})\n{}\n", json::quote(note), kif)) {
            return format!("(could not write a test bundle: {})", error);
        }
        let mut command = self.command("audit");
        command.push(bundle.to_string_lossy().to_string());
        command.extend(["--proof", "kif", "--timeout", &self.timeout_secs.to_string()].iter().map(|s| s.to_string()));
        if let Some(backend) = &self.backend {
            command.extend(["--backend".to_string(), backend.clone()]);
        }
        let output = self.run_safely(&command, 120 + self.timeout_secs);
        let _ = std::fs::remove_file(&bundle);
        match &output.failure {
            None => output.text().replace(&bundle.to_string_lossy().to_string(), "the statement"),
            Some(failure) => format!("(no derivation: {})", failure),
        }
    }

    //=======================================
    /// sigma-rs's version.
    ///
    /// Returns it, or None if it did not run.
    pub fn version(&self) -> Option<String> {
        let output = self.run_safely(&[self.executable.clone(), "--version".to_string()], 30);
        if output.ran() && output.exit == 0 {
            Some(jstr::strip(&output.stdout).to_string())
        } else {
            None
        }
    }

    //=======================================
    /// Run a command, turning a failure into an output.
    ///
    /// * `command` - the command
    /// * `limit` - the time limit
    ///
    /// Returns the run.
    fn run_safely(&self, command: &[String], limit: u64) -> Output {
        match self.run(command, limit) {
            Ok(result) => Output { exit: result.exit, stdout: result.stdout, stderr: result.stderr, failure: None },
            Err(error) => Output { exit: -1, stdout: String::new(), stderr: String::new(), failure: Some(error) },
        }
    }

    // ------------------------------------------------------------------ process plumbing

    //=======================================
    /// The words of a sigma-rs subcommand.
    ///
    /// * `sub` - the subcommand
    ///
    /// Returns the words so far.
    fn command(&self, sub: &str) -> Vec<String> {
        let mut words = vec![self.executable.clone(), "--ugly".to_string()];
        words.extend(self.global_args.iter().cloned());
        words.push(sub.to_string());
        words
    }

    //=======================================
    /// Run a command, logging it.
    ///
    /// * `command` - the command
    /// * `limit_secs` - the time limit
    ///
    /// Returns the run, or an error message.
    fn run(&self, command: &[String], limit_secs: u64) -> Result<Run, String> {
        let sub = command.iter().find(|word| matches!(word.as_str(), "validate" | "ask" | "audit" | "load")).cloned().unwrap_or_default();
        progress::log(2, &format!("running: {}", command.iter().map(|word| shell_quote(word)).collect::<Vec<_>>().join(" ")));
        let _task = progress::start(&format!("sigma-rs {}", sub));
        let result = run_process(command, limit_secs, &self.executable)?;
        progress::log(2, &format!("sigma-rs {} exited with {}", sub, result.exit));
        if progress::verbosity() >= 3 {
            if !jstr::is_blank(&result.stdout) {
                progress::log(3, &format!("sigma-rs stdout:\n{}", indent(jstr::strip(&result.stdout))));
            }
            if !jstr::is_blank(&result.stderr) {
                progress::log(3, &format!("sigma-rs stderr:\n{}", indent(jstr::strip(&result.stderr))));
            }
        }
        Ok(result)
    }
}

/// A finished process: its exit status and output.
pub struct Run {
    pub exit: i32,
    pub stdout: String,
    pub stderr: String,
}

//=======================================
/// Each line of a text indented by four spaces.
///
/// * `text` - the text
///
/// Returns it indented.
fn indent(text: &str) -> String {
    text.lines().map(|line| format!("    {}", line)).collect::<Vec<_>>().join("\n").trim_end().to_string()
}

//=======================================
/// An argument quoted for a shell, if it needs it.
///
/// * `arg` - the argument
///
/// Returns it quoted.
fn shell_quote(arg: &str) -> String {
    if regex::matches(arg, "[\\w./:=@%+,-]+") {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', "'\\''"))
    }
}

//=======================================
/// sigma-rs's home folder: NL2KIF_SIGMA_HOME, or ~/.nl2kif/sigma/home if it exists.
///
/// Returns the folder, or None.
pub fn sigma_home() -> Option<String> {
    if let Ok(home) = std::env::var("NL2KIF_SIGMA_HOME") {
        if !jstr::is_blank(&home) {
            return Some(home);
        }
    }
    let path = PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".nl2kif").join("sigma").join("home");
    if path.is_dir() {
        Some(path.to_string_lossy().to_string())
    } else {
        None
    }
}

//=======================================
/// Run a program with no input and a time limit, collecting its output (without ANSI
/// styling). sigma-rs is run with NO_PAGER, NO_COLOR and SIGMA_HOME.
///
/// * `command` - the program and its arguments
/// * `limit_secs` - the time limit
/// * `executable` - the program's name, for messages
///
/// Returns the run, or an error message.
pub fn run_process(command: &[String], limit_secs: u64, executable: &str) -> Result<Run, String> {
    let mut builder = std::process::Command::new(&command[0]);
    builder.args(&command[1..]).env("NO_PAGER", "1").env("NO_COLOR", "1");
    let home = sigma_home();
    if let Some(home) = &home {
        builder.env("SIGMA_HOME", home);
    }
    builder.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = builder.spawn().map_err(|e| format!("cannot run sigma-rs ({}): {} -- install it or give its path with --sigma", executable, java_io_message(&command[0], &e)))?;
    let mut out_pipe = child.stdout.take().unwrap();
    let mut err_pipe = child.stderr.take().unwrap();
    let out_thread = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = out_pipe.read_to_end(&mut bytes);
        bytes
    });
    let err_thread = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = err_pipe.read_to_end(&mut bytes);
        bytes
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if start.elapsed() > Duration::from_secs(limit_secs) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("sigma-rs took longer than {} s", limit_secs));
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(error) => return Err(error.to_string()),
        }
    };
    let ansi = Regex::cached("\u{1B}\\[[0-9;]*[A-Za-z]");
    let stdout = ansi.replace_all(&String::from_utf8_lossy(&out_thread.join().unwrap_or_default()), "");
    let stderr = ansi.replace_all(&String::from_utf8_lossy(&err_thread.join().unwrap_or_default()), "");
    let exit = status.code().unwrap_or_else(|| {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            128 + status.signal().unwrap_or(0)
        }
        #[cfg(not(unix))]
        {
            1
        }
    });
    let run = Run { exit, stdout, stderr };
    if run.exit != 0 && format!("{}{}", run.stderr, run.stdout).contains("Error parsing config.xml") {
        let where_home = home.clone().unwrap_or_else(|| std::env::var("SIGMA_HOME").unwrap_or_else(|_| "~/.sigmakee".to_string()));
        return Err(format!(
            "sigma-rs could not read the SigmaKEE config.xml in {}/KBs ({}). nl2kif does not use that file: set NL2KIF_SIGMA_HOME to an empty directory (start.sh uses ~/.nl2kif/sigma/home), or fix the file",
            where_home,
            first_line(&format!("{}\n{}", run.stderr, run.stdout), "config")
        ));
    }
    Ok(run)
}

//=======================================
/// The message Java gives for a program that cannot be started.
///
/// * `program` - the program
/// * `error` - the error
///
/// Returns the message.
pub fn java_io_message(program: &str, error: &std::io::Error) -> String {
    let reason = match error.kind() {
        std::io::ErrorKind::NotFound => "error=2, No such file or directory".to_string(),
        std::io::ErrorKind::PermissionDenied => "error=13, Permission denied".to_string(),
        _ => error.to_string(),
    };
    format!("Cannot run program \"{}\": {}", program, reason)
}

//=======================================
/// The first line of a text containing a word (or the whole text).
///
/// * `text` - the text
/// * `containing` - the word
///
/// Returns the line.
fn first_line(text: &str, containing: &str) -> String {
    for line in regex::split(text, "\\R") {
        if line.contains(containing) {
            return jstr::strip(&line).to_string();
        }
    }
    jstr::strip(text).to_string()
}

//=======================================
/// The diagnostics of sigma-rs's messages: its blocks (not INFO lines), each on one line.
///
/// * `stderr` - the messages
///
/// Returns them.
fn diagnostics(stderr: &str) -> Vec<String> {
    let mut out = Vec::new();
    for block in regex::split(stderr, "\\R\\s*\\R") {
        let body = jstr::strip(&block);
        if body.is_empty() || body.starts_with('[') && body.contains("INFO") {
            continue;
        }
        out.push(regex::replace_all(body, "\\R\\s*", " | "));
    }
    out
}

//=======================================
/// The contradictions of an audit's report.
///
/// * `parsed` - the report
/// * `bundle` - the test bundle (its axioms are "the translation")
///
/// Returns the contradictions' axioms.
fn contradictions(parsed: &Value, bundle: &Path) -> Vec<Vec<Axiom>> {
    let mut found = Vec::new();
    let bundle_text = bundle.to_string_lossy().to_string();
    let bundle_name = bundle.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if let Some(list) = parsed.key("contradictions").and_then(Value::as_array) {
        for contradiction in list {
            let mut axioms = Vec::new();
            if let Some(axiom_list) = contradiction.key("axioms").and_then(Value::as_array) {
                for axiom in axiom_list {
                    let mut form = axiom.key("file").map(value_text).unwrap_or_else(|| "?".to_string());
                    if form == bundle_text || form.ends_with(&bundle_name) {
                        form = "the translation".to_string();
                    }
                    let line = match axiom.key("line") {
                        Some(Value::Num(number)) => *number as i64,
                        _ => 0,
                    };
                    axioms.push(Axiom { file: form, line, kif: axiom.key("kif").map(value_text).unwrap_or_default() });
                }
            }
            found.push(axioms);
        }
    }
    found
}

//=======================================
/// A JSON value's text, as Java's toString of the parsed value.
///
/// * `value` - the value
///
/// Returns the text.
pub fn value_text(value: &Value) -> String {
    match value {
        Value::Str(text) => text.clone(),
        Value::Num(number) => crate::jre::jfmt::double(*number),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => "null".to_string(),
        other => format!("{:?}", other),
    }
}

//=======================================
/// The first lines of a text, joined.
///
/// * `text` - the text
/// * `count` - how many
/// * `separator` - the separator
///
/// Returns them.
pub fn first_lines(text: &str, count: usize, separator: &str) -> String {
    let lines = regex::split(jstr::strip(text), "\\R");
    lines[..count.min(lines.len())].join(separator)
}

//=======================================
/// A count with its noun.
///
/// * `count` - the count
/// * `noun` - the noun
///
/// Returns "1 error", "2 errors".
fn plural(count: usize, noun: &str) -> String {
    format!("{} {}{}", count, noun, if count == 1 { "" } else { "s" })
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("SigmaRs class: check translations and answer questions with the sigma-rs program");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  V <sigmaExe> - print sigma-rs's version");
    println!("  v <sigmaExe> <db> \"<formula>\" - validate a formula against the knowledge base");
    println!("  c <sigmaExe> <db> \"<formula>\" - look for a contradiction between a formula and SUMO");
    println!("  a <sigmaExe> <db> \"<conjecture>\" - ask the prover to prove a conjecture");
    println!("  b <prover> - print sigma-rs's backend name for a prover (native, vampire, eprover, embedded)");
}

//=======================================
/// The command line: version, validate, check, ask, or a backend's name.
///
/// * `args` - the arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    if args[0] == "-b" {
        println!("{}", SigmaRs::backend_name(&args[1])?);
        return Ok(0);
    }
    if args[0] == "-V" {
        let version = SigmaRs::new(&args[1], &[], None, 30)?.version();
        println!("{}", version.unwrap_or_else(|| format!("{} --version did not run", args[1])));
        return Ok(0);
    }
    if args.len() < 4 {
        show_help();
        return Ok(0);
    }
    let sigma = SigmaRs::new(&args[1], &["--db".to_string(), args[2].clone()], None, 60)?;
    match args[0].as_str() {
        "-v" => {
            let validation = sigma.validate(&args[3]);
            println!("{}", if validation.ran() { validation.summary() } else { format!("not validated: {}", validation.failure.clone().unwrap_or_default()) });
            for message in &validation.messages {
                println!("  {}", message);
            }
        }
        "-c" => {
            let consistency = sigma.check_consistency(&args[3], "from the command line");
            println!("{}: {}", consistency.verdict, consistency.detail);
            for axioms in &consistency.contradictions {
                for axiom in axioms {
                    println!("  {}", axiom);
                }
            }
        }
        "-a" => {
            let result = sigma.ask(&args[3], 60, &[]);
            println!("{} ({}) {}", result.answer, result.detail, result.bindings_text());
        }
        _ => show_help(),
    }
    Ok(0)
}

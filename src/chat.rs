//! Chat mode (the port of Chat.java): a conversation in English with a sigma-rs knowledge
//! base. Statements are translated, checked by sigma-rs, asserted to the knowledge base
//! (kept in ~/.nl2kif/chat/NAME.kif) and checked for contradictions with SUMO in the
//! background; questions are answered by a theorem prover, with the proofs in files;
//! pronouns refer back to the people and things of earlier statements (Discourse).
//!
//! Major items: [`chat_command`], [`Chat`], [`Kb`]. Used by the command line.

use crate::answerer;
use crate::discourse::{self, Discourse, Resolution, Rewrite as DRewrite};
use crate::frontier;
use crate::jre::jmap::JMap;
use crate::jre::regex::{self, Regex};
use crate::jre::time::LocalDateTime;
use crate::jre::jstr;
use crate::json::{self, Value};
use crate::llm_client;
use crate::main_cmd;
use crate::parser::{self, ParseResult, Parser, TenseMode};
use crate::progress;
use crate::questions::{self, Kind as QKind, Reading, Rewrite};
use crate::sigma_rs::{Answer, AskResult, SigmaRs, SigmaSettings, Verdict};
use crate::sigma_sync;
use crate::simplifier::{self, Simplifier};
use crate::vampire_qa::{Skolem, VampireQa};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

// ------------------------------------------------------------------ the chat's statements

/// A statement: its number, time, English and SUO-KIF.
#[derive(Clone, Debug)]
pub struct Fact {
    pub id: usize,
    pub time: String,
    pub english: String,
    pub kif: String,
}

/// The chat's statements, kept in a .kif file.
pub struct Kb {
    pub file: PathBuf,
    pub facts: Vec<Fact>,
    pub next_id: usize,
}

impl Kb {
    //=======================================
    /// Read a chat's knowledge base (empty if the file does not exist).
    ///
    /// * `file` - the file
    ///
    /// Returns the knowledge base, or an error message.
    pub fn new(file: &Path) -> Result<Kb, String> {
        let mut kb = Kb { file: file.to_path_buf(), facts: Vec::new(), next_id: 1 };
        if file.exists() {
            let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {}", file.display(), e))?;
            let lines: Vec<&str> = text.lines().collect();
            let head = Regex::cached(r"^; #(\d+) (\S+) (.*)$");
            for index in 0..lines.len() {
                let Some(found) = head.full_captures(lines[index]) else { continue };
                if index + 1 >= lines.len() {
                    continue;
                }
                let id: usize = found.group(1).parse().map_err(|_| format!("For input string: \"{}\"", found.group(1)))?;
                kb.facts.push(Fact { id, time: found.group(2).to_string(), english: unquote(found.group(3)), kif: jstr::strip(lines[index + 1]).to_string() });
                kb.next_id = kb.next_id.max(id + 1);
            }
        }
        Ok(kb)
    }

    //=======================================
    /// Write the statements to the file (atomically).
    ///
    /// Returns nothing, or an error message.
    pub fn write(&self) -> Result<(), String> {
        let absolute = crate::kb_files::absolute(&self.file);
        if let Some(parent) = absolute.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {}", parent.display(), e))?;
        }
        let mut sb = String::from("; NL2KIF chat knowledge base: statements made in chat mode, asserted to sigma-rs.\n; Each statement: a comment with its number, time and English, then its SUO-KIF.\n");
        for fact in &self.facts {
            sb.push_str(&format!("; #{} {} {}\n{}\n", fact.id, fact.time, json::quote(&fact.english), fact.kif));
        }
        let tmp = PathBuf::from(format!("{}.tmp", self.file.display()));
        std::fs::write(&tmp, sb).map_err(|e| format!("{}: {}", tmp.display(), e))?;
        std::fs::rename(&tmp, &self.file).map_err(|e| format!("{}: {}", self.file.display(), e))
    }

    //=======================================
    /// The statement with a number.
    ///
    /// * `id` - the number
    ///
    /// Returns it, or None.
    pub fn find(&self, id: usize) -> Option<&Fact> {
        self.facts.iter().find(|fact| fact.id == id)
    }

    //=======================================
    /// The English name a statement gives a constant ((names "John" John)).
    ///
    /// * `constant` - the constant
    ///
    /// Returns the name, or None.
    pub fn name_of(&self, constant: &str) -> Option<String> {
        let pattern = Regex::new(&format!("\\(names \"([^\"]*)\" {}\\)", regex::quote(constant))).ok()?;
        self.facts.iter().find_map(|fact| pattern.find(&fact.kif).map(|found| found.group(1).to_string()))
    }
}

//=======================================
/// A JSON string's text.
///
/// * `text` - the quoted text
///
/// Returns its text, or the text itself if it is not a JSON string.
fn unquote(text: &str) -> String {
    match json::parse(text) {
        Ok(Value::Str(value)) => value,
        _ => text.to_string(),
    }
}

// ------------------------------------------------------------------ console with asynchronous messages

const PROMPT: &str = "nl2kif> ";

/// The console, shared with the background checks: the lock for writing, and whether the
/// user is at the prompt.
struct Console {
    out: Mutex<()>,
    at_prompt: AtomicBool,
}

impl Console {
    //=======================================
    /// Write a line.
    ///
    /// * `text` - the line
    fn say(&self, text: &str) {
        let _lock = self.out.lock().unwrap();
        progress::println(text);
    }

    //=======================================
    /// Write a message from the background, over the prompt (which is written again).
    ///
    /// * `text` - the message
    fn announce(&self, text: &str) {
        let _lock = self.out.lock().unwrap();
        let at_prompt = self.at_prompt.load(Ordering::SeqCst);
        if at_prompt {
            print!("\r\n");
        }
        progress::println(text);
        if at_prompt {
            print!("{}", PROMPT);
        }
        let _ = std::io::stdout().flush();
    }

    //=======================================
    /// Read a line after a prompt.
    ///
    /// * `prompt` - the prompt
    ///
    /// Returns the line, or None at the end of the input.
    fn read(&self, prompt: &str) -> Option<String> {
        {
            let _lock = self.out.lock().unwrap();
            print!("{}", prompt);
            let _ = std::io::stdout().flush();
            self.at_prompt.store(true, Ordering::SeqCst);
        }
        let mut line = String::new();
        let read = std::io::stdin().lock().read_line(&mut line);
        self.at_prompt.store(false, Ordering::SeqCst);
        match read {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(line.trim_end_matches(['\n', '\r']).to_string()),
        }
    }
}

//=======================================
/// The time as yyyyMMdd-HHmmss, for file names.
///
/// * `time` - the time
///
/// Returns the stamp.
fn stamp(time: &LocalDateTime) -> String {
    format!("{:04}{:02}{:02}-{:02}{:02}{:02}", time.year, time.month, time.day, time.hour, time.minute, time.second)
}

//=======================================
/// Write a file, making its folder.
///
/// * `file` - the file
/// * `text` - the text
///
/// Returns the file's name, or why it could not be written.
fn write_file(file: &Path, text: &str) -> String {
    let result = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(file, text));
    match result {
        Ok(()) => file.display().to_string(),
        Err(error) => format!("(could not write {}: {})", file.display(), error),
    }
}

// ------------------------------------------------------------------ contradiction checks (background)

/// A contradiction check to run in the background.
struct Check {
    fact: Fact,
}

/// The background checks: two worker threads.
struct Checks {
    sender: Option<mpsc::Sender<Check>>,
    workers: Vec<std::thread::JoinHandle<()>>,
    pending: Arc<AtomicUsize>,
}

impl Checks {
    //=======================================
    /// Start the workers.
    ///
    /// * `settings` - how to make sigma-rs
    /// * `describe` - sigma-rs's description, for the proof files
    /// * `kb` - the statements
    /// * `proof_dir` - where proofs are written
    /// * `console` - the console
    ///
    /// Returns the checks.
    fn new(settings: SigmaSettings, describe: String, kb: Arc<Mutex<Kb>>, proof_dir: PathBuf, console: Arc<Console>) -> Checks {
        let (sender, receiver) = mpsc::channel::<Check>();
        let receiver = Arc::new(Mutex::new(receiver));
        let pending = Arc::new(AtomicUsize::new(0));
        let mut workers = Vec::new();
        for _ in 0..2 {
            let (receiver, settings, describe, kb, proof_dir, console, pending) = (receiver.clone(), settings.clone(), describe.clone(), kb.clone(), proof_dir.clone(), console.clone(), pending.clone());
            let worker = std::thread::Builder::new().name("nl2kif-contradiction-check".to_string()).spawn(move || loop {
                let check = match receiver.lock().unwrap().recv() {
                    Ok(check) => check,
                    Err(_) => return,
                };
                match settings.open() {
                    Ok(sigma) => contradiction_check(&sigma, &describe, &check.fact, &kb, &proof_dir, &console),
                    Err(error) => console.announce(&format!("\n  (The contradiction check for #{} could not run: {})", check.fact.id, error)),
                }
                pending.fetch_sub(1, Ordering::SeqCst);
            });
            if let Ok(worker) = worker {
                workers.push(worker);
            }
        }
        Checks { sender: Some(sender), workers, pending }
    }

    //=======================================
    /// Check a statement in the background.
    ///
    /// * `fact` - the statement
    fn submit(&self, fact: Fact) {
        self.pending.fetch_add(1, Ordering::SeqCst);
        if let Some(sender) = &self.sender {
            let _ = sender.send(Check { fact });
        }
    }

    //=======================================
    /// The checks not yet finished.
    ///
    /// Returns their count.
    fn running(&self) -> usize {
        self.pending.load(Ordering::SeqCst)
    }

    //=======================================
    /// Wait for the checks to finish.
    fn finish(mut self) {
        self.sender = None;
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

//=======================================
/// Check a statement for a contradiction with SUMO and the earlier statements; announce one,
/// with the proof in a file. Side effects: may write a file and a message.
fn contradiction_check(sigma: &SigmaRs, describe: &str, fact: &Fact, kb: &Mutex<Kb>, proof_dir: &Path, console: &Console) {
    let consistency = sigma.check_consistency(&fact.kif, &format!("chat statement #{}: {}", fact.id, fact.english));
    match consistency.verdict {
        Verdict::Contradiction => {
            let now = LocalDateTime::now();
            let file = proof_dir.join(format!("contradiction-{}-{}.txt", fact.id, stamp(&now)));
            let mut sb = format!("Contradiction found for chat statement #{}\nEnglish:  {}\nSUO-KIF:  {}\nChecked:  {} with {}\n\n", fact.id, fact.english, fact.kif, LocalDateTime::now(), describe);
            for (count, axioms) in consistency.contradictions.iter().enumerate() {
                sb.push_str(&format!("Contradiction {} follows from:\n", count + 1));
                for axiom in axioms {
                    sb.push_str(&format!("  {}\n", axiom));
                }
                sb.push('\n');
            }
            sb.push_str(&format!("Derivation (sumo audit --proof kif):\n\n{}\n", sigma.contradiction_proof(&fact.kif, &fact.english)));
            let where_ = write_file(&file, &sb);
            let (many, still) = {
                let kb = kb.lock().unwrap();
                (kb.facts.len() > 1, kb.find(fact.id).is_some())
            };
            console.announce(&format!(
                "\n  !! Statement #{} (\"{}\") contradicts SUMO{}.\n    Proof: {}\n{}",
                fact.id,
                fact.english,
                if many { " and/or earlier statements" } else { "" },
                where_,
                if still { format!("    /retract {} withdraws it.", fact.id) } else { "    (It has since been retracted.)".to_string() }
            ));
        }
        Verdict::NoContradictionFound => {} // quiet: no news is good news
        Verdict::Error => console.announce(&format!("\n  (The contradiction check for #{} could not run: {})", fact.id, consistency.detail)),
    }
}

// ------------------------------------------------------------------ state

/// The translation chosen for a statement: its SUO-KIF, sigma-rs's warnings, and the
/// variables' head words.
struct Chosen {
    kif: String,
    warnings: usize,
    heads: Rc<JMap<String, String>>,
}

/// A question to ask the prover: the reading's sentence, its body, and the conjecture.
struct AskItem {
    sentence: String,
    body: String,
    conjecture: String,
}

/// A chat.
pub struct Chat {
    parser: Parser,
    sigma: SigmaRs,
    kb: Arc<Mutex<Kb>>,
    proof_dir: PathBuf,
    simplifier: Option<Simplifier>,
    timeout: u64,
    candidates: usize,
    questions: usize,
    console: Arc<Console>,
    checks: Checks,
    discourse: Discourse,
    current: Option<DRewrite>,
    current_tense: String,
}

const HELP: &str = include_str!("chat_help.txt");

impl Chat {
    //=======================================
    /// A chat.
    ///
    /// * `parser` - the parser
    /// * `sigma` - sigma-rs
    /// * `kb` - the statements
    /// * `proof_dir` - where proofs are written
    /// * `simplifier` - the simplifier, if any
    /// * `timeout` - the prover's time limit
    /// * `candidates` - the readings to validate
    ///
    /// Returns the chat.
    pub fn new(parser: Parser, sigma: SigmaRs, kb: Kb, proof_dir: PathBuf, simplifier: Option<Simplifier>, timeout: u64, candidates: usize) -> Chat {
        let console = Arc::new(Console { out: Mutex::new(()), at_prompt: AtomicBool::new(false) });
        let kb = Arc::new(Mutex::new(kb));
        let checks = Checks::new(sigma.settings(), sigma.describe(), kb.clone(), proof_dir.clone(), console.clone());
        let discourse = Discourse::new(parser.grammar().clone());
        Chat { parser, sigma, kb, proof_dir, simplifier, timeout, candidates, questions: 0, console, checks, discourse, current: None, current_tense: "present".to_string() }
    }

    //=======================================
    /// Write a line.
    fn say(&self, text: &str) {
        self.console.say(text);
    }

    // ------------------------------------------------------------------ the loop

    //=======================================
    /// Run the conversation until /quit or the end of the input. Side effects: reads standard
    /// input; writes the knowledge base, proofs and messages.
    pub fn run(mut self) {
        let (count, file) = {
            let kb = self.kb.lock().unwrap();
            (kb.facts.len(), kb.file.clone())
        };
        self.say(&format!("Chat with SUMO{}. Make statements, ask questions (end them with ?), or type /help.", if count == 0 { String::new() } else { format!(" ({} earlier statements in {})", count, file.display()) }));
        loop {
            let Some(line) = self.console.read(PROMPT) else {
                self.say("");
                break;
            };
            let line = jstr::strip(&line).to_string();
            if line.is_empty() {
                continue;
            }
            let result = if line.starts_with('/') {
                match self.command(&line) {
                    Ok(false) => break,
                    other => other.map(|_| ()),
                }
            } else if questions::looks_like_question(&line) {
                self.question(&line)
            } else {
                self.statement(&line)
            };
            if let Err(error) = result {
                self.say(&format!("  Something went wrong: {}", error));
            }
        }
        let running = self.checks.running();
        if running > 0 {
            self.say(&format!("Waiting for {} contradiction check(s) to finish (Ctrl-C to stop)...", running));
            self.checks.finish();
        }
    }

    //=======================================
    /// Run a /command.
    ///
    /// * `line` - the command
    ///
    /// Returns false to leave.
    fn command(&mut self, line: &str) -> Result<bool, String> {
        let words = regex::split(line, "\\s+");
        match jstr::lower(&words[0]).as_str() {
            "/quit" | "/exit" | "/q" => return Ok(false),
            "/help" | "/?" => self.say(HELP),
            "/facts" | "/kb" => {
                let facts = self.kb.lock().unwrap().facts.clone();
                if facts.is_empty() {
                    self.say("  No statements yet.");
                }
                for fact in facts {
                    self.say(&format!("  #{}  {}\n       {}", fact.id, fact.english, fact.kif));
                }
            }
            "/retract" => {
                if words.len() < 2 {
                    self.say("  Usage: /retract N   (N from /facts)");
                    return Ok(true);
                }
                let Ok(id) = words[1].replace('#', "").parse::<usize>() else {
                    self.say(&format!("  Not a number: {}", words[1]));
                    return Ok(true);
                };
                let fact = self.kb.lock().unwrap().find(id).cloned();
                let Some(fact) = fact else {
                    self.say(&format!("  There is no statement #{}.", id));
                    return Ok(true);
                };
                self.kb.lock().unwrap().facts.retain(|f| f.id != id);
                if self.commit()? {
                    self.say(&format!("  Retracted #{}: {}", id, fact.english));
                } else {
                    let mut kb = self.kb.lock().unwrap();
                    kb.facts.push(fact);
                    kb.facts.sort_by_key(|f| f.id);
                    kb.write()?;
                }
            }
            "/forget" => {
                let removed = std::mem::take(&mut self.kb.lock().unwrap().facts);
                if self.commit()? {
                    self.say(&format!("  Retracted all {} statements.", removed.len()));
                    self.discourse.clear();
                } else {
                    let mut kb = self.kb.lock().unwrap();
                    kb.facts.extend(removed);
                    kb.write()?;
                }
            }
            "/timeout" => {
                if words.len() < 2 {
                    self.say(&format!("  The prover's time limit is {} s.", self.timeout));
                    return Ok(true);
                }
                match words[1].parse::<i64>() {
                    Ok(value) => {
                        self.timeout = value.max(1) as u64;
                        self.say(&format!("  Time limit set to {} s.", self.timeout));
                    }
                    Err(_) => self.say(&format!("  Not a number: {}", words[1])),
                }
            }
            "/proofs" => self.say(&format!("  Proofs are written to {}", self.proof_dir.display())),
            "/drs" => {
                if self.discourse.boxes().is_empty() {
                    self.say("  The discourse is empty: no statement has been made in this chat yet.");
                }
                for index in 0..self.discourse.boxes().len() {
                    self.say(&format!("  {}", self.discourse.show(index)));
                    for &referent in &self.discourse.boxes()[index].referents {
                        self.say(&format!("      {}", self.discourse.referent(referent).describe()));
                    }
                }
            }
            _ => self.say(&format!("  Unknown command {}. Type /help.", words[0])),
        }
        Ok(true)
    }

    // ------------------------------------------------------------------ statements

    //=======================================
    /// Translate a statement and assert it.
    ///
    /// * `english` - the statement
    fn statement(&mut self, english: &str) -> Result<(), String> {
        // co-reference: pronouns resolved against the discourse's DRSs, by agreement, SUMO's types and salience
        let tense = discourse::tense_of(english, &self.parser);
        let resolved = {
            let _task = progress::start("resolving references");
            self.discourse.resolve(english, &mut self.parser, &tense)
        };
        let mut text = english.to_string();
        if let Some(resolved) = &resolved {
            self.show_resolutions(resolved);
            if resolved.sentence != english {
                text = resolved.sentence.clone();
                self.say(&format!("  (read as: {})", text));
            }
        }
        self.current = resolved;
        self.current_tense = tense;
        let mut results = {
            let _task = progress::start("translating");
            self.parser.parse(&text)
        };
        if let Some(resolved) = &self.current {
            results = discourse::keeping(results, &resolved.resolutions, &self.discourse); // the referents stay what they are
        }
        main_cmd::report_readings(&results, &self.parser.rejections());
        let mut sentence = text.clone();
        let poor = results.is_empty() || !parser::invented(&results[0]).is_empty();
        if poor && self.simplifier.is_some() {
            let outcome = self.simplifier.as_mut().unwrap().process(&mut self.parser, &text);
            if outcome.simplified && outcome.chosen.sentences.len() == 1 {
                sentence = outcome.chosen.sentences[0].sentence.clone();
                results = outcome.chosen.sentences[0].results.clone();
                self.say(&format!("  (simplified: {})", sentence));
            } else if outcome.simplified {
                self.say(&format!("  (simplified into {} sentences; asserting each)", outcome.chosen.sentences.len()));
                for parsed in &outcome.chosen.sentences {
                    self.assert_readings(english, &parsed.sentence, &parsed.results)?;
                }
                return Ok(());
            }
        }
        self.assert_readings(english, &sentence, &results)
    }

    //=======================================
    /// Assert the best reading sigma-rs accepts, and check it in the background.
    fn assert_readings(&mut self, english: &str, _sentence: &str, results: &[ParseResult]) -> Result<(), String> {
        if results.is_empty() {
            let unknown = self.parser.unknown_words();
            self.say(&format!("  I can't translate that{} Nothing was asserted.", if unknown.is_empty() { ".".to_string() } else { format!(": I don't know {}.", unknown.join(", ")) }));
            return Ok(());
        }
        let Some(mut chosen) = self.choose(results) else { return Ok(()) };
        if regex::matches(&chosen.kif, "(?s).*\\?(WHO|WHAT|WHERE)\\b.*") {
            self.say("  That looks like a question; end it with \"?\".");
            return Ok(());
        }
        if let Some(current) = &self.current {
            // possessives: "his car" -> the referent's car
            match self.discourse.apply_possessives(&chosen.kif, &current.resolutions) {
                None => self.say("  (a possessive's referent does not fit the relations it is in, so it is left unresolved)"),
                Some(with_refs) => chosen.kif = with_refs,
            }
        }
        let fact = {
            let mut kb = self.kb.lock().unwrap();
            let fact = Fact { id: kb.next_id, time: LocalDateTime::now().to_string(), english: english.to_string(), kif: chosen.kif.clone() };
            kb.facts.push(fact.clone());
            fact
        };
        if !self.commit()? {
            let mut kb = self.kb.lock().unwrap();
            kb.facts.retain(|f| f.id != fact.id);
            kb.write()?;
            return Ok(());
        }
        self.kb.lock().unwrap().next_id += 1;
        self.say(&format!("  #{} asserted: {}{}", fact.id, fact.kif, if chosen.warnings > 0 { format!("   ({} sigma-rs warning{})", chosen.warnings, if chosen.warnings == 1 { "" } else { "s" }) } else { String::new() }));
        // the statement's DRS: its entities become discourse referents
        let resolutions: Vec<Resolution> = self.current.as_ref().map_or(Vec::new(), |c| c.resolutions.clone());
        let tense = self.current_tense.clone();
        if let Some(index) = self.discourse.add(fact.id, english, &fact.kif, &chosen.heads, &tense, &self.parser, &resolutions) {
            for &referent in &self.discourse.boxes()[index].referents.clone() {
                let r = self.discourse.referent(referent);
                if self.discourse.mentioned().contains(&referent) {
                    self.say(&format!("     DRS: {} ({}) mentioned again", r.label, r.phrase()));
                } else {
                    self.say(&format!("     DRS: + {}", r.describe()));
                }
            }
        }
        self.say("     checking it against SUMO in the background...");
        self.checks.submit(fact);
        Ok(())
    }

    //=======================================
    /// Write the statements and load them into sigma-rs.
    ///
    /// Returns whether it worked (if not, it is reported).
    fn commit(&self) -> Result<bool, String> {
        let file = {
            let kb = self.kb.lock().unwrap();
            kb.write()?;
            kb.file.clone()
        };
        let output = self.sigma.load(&file);
        if output.ran() && output.exit == 0 {
            return Ok(true);
        }
        self.say("  sigma-rs could not commit the statement to the knowledge base, so nothing changed.");
        let message = match &output.failure {
            Some(failure) => failure.clone(),
            None => {
                if jstr::is_blank(&output.stderr) {
                    output.stdout.clone()
                } else {
                    output.stderr.clone()
                }
            }
        };
        for line in regex::split(jstr::strip(&message), "\\R") {
            if !jstr::is_blank(&line) {
                self.say(&format!("    {}", line));
            }
        }
        Ok(false)
    }

    //=======================================
    /// The reading to assert: the first that sigma-rs finds no errors in, with the fewest
    /// warnings.
    ///
    /// * `results` - the readings
    ///
    /// Returns it, or None (reported).
    fn choose(&self, results: &[ParseResult]) -> Option<Chosen> {
        let mut best: Option<Chosen> = None;
        let mut first_errors = None;
        let mut first_kif = String::new();
        for result in &results[..self.candidates.min(results.len())] {
            let validation = self.sigma.validate(&result.kif);
            if !validation.ran() {
                self.say(&format!("  sigma-results could not check the translation: {}", validation.failure.clone().unwrap_or_else(|| "null".to_string())));
                return None;
            }
            if validation.errors == 0 {
                if best.as_ref().map_or(true, |b| validation.warnings < b.warnings) {
                    best = Some(Chosen { kif: result.kif.clone(), warnings: validation.warnings, heads: result.heads.clone() });
                }
                if validation.warnings == 0 {
                    break;
                }
            } else if first_errors.is_none() {
                first_errors = Some(validation);
                first_kif = result.kif.clone();
            }
        }
        if best.is_none() {
            self.say("  The translation fails sigma-results's checks, so it was not used:");
            self.say(&format!("    {}", first_kif));
            for message in first_errors.map(|v| v.messages).unwrap_or_default() {
                self.say(&format!("    {}", message));
            }
        }
        best
    }

    // ------------------------------------------------------------------ questions

    //=======================================
    /// Answer a question.
    ///
    /// * `english` - the question
    fn question(&mut self, english: &str) -> Result<(), String> {
        let english = self.resolve_question(english);
        let mut rewrite = questions::rewrite(&english);
        if rewrite.kind == QKind::Unsupported {
            self.say(&format!("  {}", rewrite.message.clone().unwrap_or_default()));
            return Ok(());
        }
        if rewrite.kind == QKind::NotAQuestion {
            return self.statement(&english);
        }
        // the best readings that mention the answer variable and invent nothing
        let mut readings = questions::readings(&mut self.parser, &rewrite, 3);
        if readings.is_empty() && self.simplifier.is_some() {
            // the LLM may simplify it, keeping it a question
            let outcome = self.simplifier.as_mut().unwrap().process(&mut self.parser, &english);
            if outcome.simplified {
                let simpler = questions::rewrite(&outcome.chosen.text);
                if simpler.kind == rewrite.kind {
                    readings = questions::readings(&mut self.parser, &simpler, 3);
                    if !readings.is_empty() {
                        rewrite = simpler;
                        self.say(&format!("  (simplified: {})", outcome.chosen.text));
                    }
                }
            }
        }
        if readings.is_empty() {
            self.say("  I can't translate that question. Try rephrasing it, e.g. \"Does John own a car?\" or \"Who owns a car?\"");
            return Ok(());
        }
        let when = rewrite.kind == QKind::When;
        let Some(asks) = self.asks(&rewrite, &readings, when) else { return Ok(()) };
        if asks.is_empty() {
            self.say("  The question's translations all fail sigma-rs's checks.");
            return Ok(());
        }
        for (pos, ask) in asks.iter().enumerate() {
            let last = pos == asks.len() - 1;
            if self.answer(&english, &rewrite, ask, when, last) {
                return Ok(());
            }
        }
        Ok(())
    }

    //=======================================
    /// Resolve a question's pronouns: "Where did he go?" -> "Where did John go?".
    ///
    /// * `english` - the question
    ///
    /// Returns the question, resolved.
    fn resolve_question(&mut self, english: &str) -> String {
        let tense = discourse::tense_of(english, &self.parser);
        let resolved = {
            let _task = progress::start("resolving references");
            let mut scorer = |parser: &mut Parser, trial: &str, referent: &discourse::Referent| -> f64 {
                let rewrite = questions::rewrite(trial);
                if rewrite.kind == QKind::Unsupported || rewrite.kind == QKind::NotAQuestion {
                    return f64::NAN;
                }
                for reading in questions::readings(parser, &rewrite, 3) {
                    if discourse::keeps(&reading.result.kif, referent) {
                        return reading.result.score;
                    }
                }
                f64::NAN
            };
            self.discourse.resolve_with(english, &mut self.parser, &tense, &mut scorer)
        };
        match resolved {
            Some(resolved) if resolved.sentence != english => {
                self.show_resolutions(&resolved);
                self.say(&format!("  (read as: {})", resolved.sentence));
                resolved.sentence
            }
            _ => english.to_string(),
        }
    }

    //=======================================
    /// The questions to ask the prover: each reading sigma-rs accepts (for "when", first
    /// the time it was during).
    ///
    /// Returns them, or None if sigma-rs could not check them (reported).
    fn asks(&self, rewrite: &Rewrite, readings: &[Reading], when: bool) -> Option<Vec<AskItem>> {
        let mut asks = Vec::new();
        for (index, reading) in readings.iter().enumerate() {
            let conj = questions::conjecture(&self.parser, rewrite, &reading.result.kif);
            let validation = self.sigma.validate(&conj);
            if !validation.ran() {
                self.say(&format!("  sigma-rs could not check the question: {}", validation.failure.clone().unwrap_or_else(|| "null".to_string())));
                return None;
            }
            if validation.errors > 0 {
                if asks.is_empty() && index == readings.len() - 1 {
                    self.say(&format!("  The question's translation fails sigma-rs's checks:\n    {}", conj));
                    for message in &validation.messages {
                        self.say(&format!("    {}", message));
                    }
                    return None;
                }
                continue;
            }
            if when {
                if let Some(during) = questions::when_during_conjecture(&self.parser, &reading.result.kif) {
                    // the time it was during, and its class
                    asks.push(AskItem { sentence: reading.sentence.clone(), body: reading.result.kif.clone(), conjecture: during });
                }
            }
            asks.push(AskItem { sentence: reading.sentence.clone(), body: reading.result.kif.clone(), conjecture: conj });
        }
        Some(asks)
    }

    //=======================================
    /// Ask the prover a question's conjecture, and say the answer (for yes/no, also whether
    /// the opposite holds; on a time-out, offer more time).
    ///
    /// Returns whether it was answered (false: try the next reading).
    fn answer(&mut self, english: &str, rewrite: &Rewrite, ask: &AskItem, when: bool, last: bool) -> bool {
        self.questions += 1;
        let number = self.questions;
        self.say(&format!("  read as \"{}\": {}", ask.sentence, ask.conjecture));
        let mut limit = self.timeout;
        loop {
            if progress::verbosity() >= 1 {
                self.say(&format!("  asking the prover (up to {} s)...", limit));
            }
            let result = {
                let _task = progress::start(&format!("asking the prover (up to {} s)", limit));
                self.sigma.ask(&ask.conjecture, limit, &[])
            };
            progress::log(1, &format!("prover: {}{}", result.detail, if result.bindings.is_empty() { String::new() } else { format!(" {}", result.bindings_text()) }));
            let mut opposite = None;
            if rewrite.kind == QKind::YesNo && !matches!(result.answer, Answer::Proved | Answer::Error | Answer::InputError) {
                let negated = {
                    let _task = progress::start("asking the prover whether the opposite holds");
                    self.sigma.ask(&format!("(not {})", ask.body), limit, &[]) // can it prove the opposite?
                };
                progress::log(1, &format!("prover, negated: {}", negated.detail));
                opposite = Some(negated);
            }
            if result.answer == Answer::Proved {
                self.say_proved(number, english, rewrite, &ask.sentence, &ask.conjecture, &result, when);
                return true;
            }
            if let Some(opposite) = opposite.as_ref().filter(|o| o.answer == Answer::Proved) {
                let file = self.proof_file(number, english, &ask.sentence, &format!("(not {})", ask.body), opposite, "no");
                self.say("  No.");
                self.say(&format!("    Proof: {}", file.display()));
                return true;
            }
            let timed_out = result.answer == Answer::Timeout || opposite.as_ref().is_some_and(|o| o.answer == Answer::Timeout);
            if matches!(result.answer, Answer::Error | Answer::InputError) {
                self.say(&format!("  The prover could not run: {}", result.detail));
                return true;
            }
            if !timed_out {
                if !last {
                    progress::log(1, &format!("no proof for \"{}\"; trying the next reading", ask.sentence));
                    return false;
                }
                self.say(&format!(
                    "  I don't know: the prover found no proof{} from SUMO and what you have told me ({}).",
                    if rewrite.kind == QKind::YesNo { " either way" } else { "" },
                    result.detail
                ));
                self.proof_file(number, english, &ask.sentence, &ask.conjecture, &result, "unknown");
                return true;
            }
            let longer = limit * 4;
            let reply = self.console.read(&format!("  The prover ran out of time after {} s. Try again for {} s? [y/N] ", limit, longer));
            if !reply.is_some_and(|r| jstr::lower(jstr::strip(&r)).starts_with('y')) {
                self.say("  OK, left unanswered.");
                return true;
            }
            limit = longer;
        }
    }

    //=======================================
    /// Say a proved answer: yes, the time, or the values.
    fn say_proved(&self, number: usize, english: &str, rewrite: &Rewrite, best_sentence: &str, conjecture: &str, result: &AskResult, when: bool) {
        let file = self.proof_file(number, english, best_sentence, conjecture, result, "yes");
        let class = class_of(&result.bindings);
        if rewrite.kind == QKind::YesNo {
            self.say("  Yes.");
        } else if when && class.is_some() {
            self.say(&format!("  During {}.", class.unwrap()));
        } else if when && result.bindings.is_empty() {
            self.say("  It did happen, but the prover did not say when.");
        } else if result.bindings.is_empty() {
            self.say("  Yes, something fits, but the prover did not say what (try another prover with --prover).");
        } else {
            self.say(&format!("  {}", self.answers(&result.bindings, rewrite.variable.as_deref(), &result.skolems)));
        }
        self.say(&format!("    Proof: {}", file.display()));
    }

    // ------------------------------------------------------------------ discourse

    //=======================================
    /// Say what each pronoun was taken to refer to.
    ///
    /// * `resolved` - the resolutions
    fn show_resolutions(&self, resolved: &DRewrite) {
        for resolution in &resolved.resolutions {
            let referent = self.discourse.referent(resolution.referent);
            self.say(&format!(
                "  \"{}\" refers to {} ({}), from the {}",
                resolution.pronoun,
                referent.label,
                referent.phrase(),
                resolution.drs.map_or("discourse".to_string(), |drs| self.discourse.show(drs))
            ));
            if !resolution.rivals.is_empty() {
                let mut others: Vec<String> = Vec::new();
                for &rival in &resolution.rivals {
                    let r = self.discourse.referent(rival);
                    let shown = format!("{} ({})", r.label, r.phrase());
                    if rival != resolution.referent && !others.contains(&shown) {
                        others.push(shown);
                    }
                }
                if !others.is_empty() {
                    self.say(&format!("    (also possible, but less likely: {})", others.join(", ")));
                }
            }
        }
    }

    //=======================================
    /// The answer's values in English: names, and what the prover's Skolem constants stand
    /// for.
    ///
    /// * `bindings` - the values
    /// * `variable` - the question's variable
    /// * `skolems` - the Skolem constants
    ///
    /// Returns the answer.
    fn answers(&self, bindings: &[(String, String)], variable: Option<&str>, skolems: &[(String, Skolem)]) -> String {
        let kb = self.kb.lock().unwrap();
        let mut parts = Vec::new();
        let is_main = |key: &str| variable.is_some_and(|v| jstr::eq_ignore_case(&key.replace('?', ""), &v.replace('?', "")));
        for (key, value) in bindings {
            if let Some((_, skolem)) = skolems.iter().find(|(symbol, _)| symbol == value) {
                // from Vampire's proof: its type, name and statement
                let facts: Vec<(String, String)> = kb.facts.iter().map(|fact| (format!("#{} {}", fact.id, fact.english), fact.kif.clone())).collect();
                let from = answerer::statement_of(skolem, &facts);
                let shown = format!("{}{}", skolem.describe(), from.map_or(String::new(), |f| format!(" (from {})", f)));
                parts.push(if is_main(key) || bindings.len() == 1 { shown } else { format!("{} = {}", key, shown) });
                continue;
            }
            let name = kb.name_of(value);
            let mut shown = match &name {
                None => value.clone(),
                Some(name) if name.replace(' ', "") == *value => name.clone(),
                Some(name) => format!("{} ({})", name, value),
            };
            if name.is_none() && regex::matches(value, "(?i)e?sk\\w*|\\$\\w+") {
                // a Skolem constant: an unnamed something
                shown = format!("something not named in the knowledge base (the prover's {})", value);
            }
            parts.push(if is_main(key) || bindings.len() == 1 { shown } else { format!("{} = {}", key, shown) });
        }
        format!("{}.", parts.join(", "))
    }

    //=======================================
    /// Write a question's proof (or the prover's output) to a file.
    ///
    /// Returns the file.
    fn proof_file(&self, number: usize, english: &str, sentence: &str, conjecture: &str, ask_result: &AskResult, verdict: &str) -> PathBuf {
        let file = self.proof_dir.join(format!("question-{}-{}.txt", number, stamp(&LocalDateTime::now())));
        let text = format!(
            "Question {}: {}\nRead as:     {}\nConjecture:  {}\nAnswer:      {}{}\nProver:      {}\nAsked:       {}\n\nsigma-rs output:\n\n{}\n",
            number,
            english,
            sentence,
            conjecture,
            verdict,
            if ask_result.bindings.is_empty() { String::new() } else { format!("  {}", ask_result.bindings_text()) },
            self.sigma.describe(),
            LocalDateTime::now(),
            ask_result.transcript
        );
        write_file(&file, &text);
        file
    }
}

//=======================================
/// The class a "when" answer gives (the value of ?CLASS).
///
/// * `bindings` - the values
///
/// Returns it, or None.
fn class_of(bindings: &[(String, String)]) -> Option<String> {
    bindings.iter().find(|(key, _)| jstr::eq_ignore_case(&key.replace('?', ""), "CLASS")).map(|(_, value)| value.clone())
}

// ------------------------------------------------------------------ command line

/// The chat command's options.
struct Options {
    grammar_file: PathBuf,
    home: PathBuf,
    name: String,
    sigma_exe: String,
    prover: Option<String>,
    sheet_arg: Option<String>,
    llm_spec: Option<String>,
    llm_url: Option<String>,
    vampire_path: Option<String>,
    vampire_options: Option<String>,
    no_vampire_qa: bool,
    named: bool,
    sigma_args: Vec<String>,
    timeout: u64,
    candidates: usize,
    tense: TenseMode,
    frontier: frontier::Settings,
}

//=======================================
/// Exit with a usage error. Side effect: exits with status 2.
///
/// * `message` - the message
fn fail(message: &str) -> ! {
    eprintln!("{}", message);
    let _ = std::io::stdout().flush();
    std::process::exit(2);
}

//=======================================
/// Read the chat command's options. Side effect: exits on an unknown option.
///
/// * `args` - the arguments
///
/// Returns the options, or an error message.
fn parse_options(args: &[String]) -> Result<Options, String> {
    let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_default().join(".nl2kif").join("chat");
    let mut options = Options {
        grammar_file: PathBuf::from(&args[1]),
        home,
        name: "chat".to_string(),
        sigma_exe: "sumo".to_string(),
        prover: None,
        sheet_arg: None,
        llm_spec: None,
        llm_url: None,
        vampire_path: None,
        vampire_options: None,
        no_vampire_qa: false,
        named: false,
        sigma_args: Vec::new(),
        timeout: 30,
        candidates: 5,
        tense: TenseMode::Ignore,
        frontier: frontier::Settings::default(),
    };
    let mut index = 2;
    while index < args.len() {
        let words = options.frontier.parse(args, index); // --frontier, --no-frontier, --frontier-model ...
        if words > 0 {
            index += words;
            continue;
        }
        let value = || -> Result<String, String> { args.get(index + 1).cloned().ok_or_else(|| format!("Index {} out of bounds for length {}", index + 1, args.len())) };
        let number = |text: String| -> Result<u64, String> { text.parse::<u64>().map_err(|_| format!("For input string: \"{}\"", text)) };
        let mut takes = true;
        match args[index].as_str() {
            "--name" => options.name = regex::replace_all(&value()?, "[^A-Za-z0-9_-]", "_"),
            "--sigma" => options.sigma_exe = value()?,
            "--sigma-db" => {
                options.sigma_args.push("--db".to_string());
                options.sigma_args.push(value()?);
            }
            "--sigma-arg" => options.sigma_args.push(value()?),
            "--prover" => options.prover = Some(value()?),
            "--prover-timeout" => options.timeout = number(value()?)?,
            "--validate-candidates" => options.candidates = number(value()?)? as usize,
            "--tense" => {
                let text = value()?;
                options.tense = TenseMode::of(&text).ok_or_else(|| format!("--tense {}: use ignore, now or clock", &text))?;
            }
            "--process-types" => options.sheet_arg = Some(value()?),
            "--llm" => options.llm_spec = Some(value()?),
            "--llm-url" => options.llm_url = Some(value()?),
            "--chat-dir" => options.home = PathBuf::from(value()?),
            "--vampire" => options.vampire_path = Some(value()?),
            "--vampire-options" => options.vampire_options = Some(value()?),
            "--no-vampire-qa" => {
                options.no_vampire_qa = true;
                takes = false;
            }
            "--named-individuals" => {
                options.named = true;
                takes = false;
            }
            other => fail(&format!("chat: unknown option {}", other)),
        }
        index += if takes { 2 } else { 1 };
    }
    Ok(options)
}

//=======================================
/// The chat command: start a chat. Side effects: reads standard input, writes the
/// knowledge base and proofs; exits if sigma-rs does not run.
///
/// * `args` - "chat", the grammar, then options
///
/// Returns the exit status, or an error message.
pub fn chat_command(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 {
        fail("usage: chat GRAMMAR [--name NAME] [--sigma PATH] [--sigma-db DIR] [--sigma-arg ARG]... [--prover NAME] [--prover-timeout S] [--tense ...] [--process-types FILE|none] [--llm SPEC]");
    }
    let mut options = parse_options(args)?;
    let backend = match &options.prover {
        None => None,
        Some(prover) => match SigmaRs::backend_name(prover) {
            Ok(name) => Some(name),
            Err(error) => fail(&format!("error: {}", error)),
        },
    };
    let grammar = Rc::new(main_cmd::load_grammar(&options.grammar_file)?);
    // the same .kif files as the grammar: SUMO's in the database, the project's with -f
    sigma_sync::ensure_or_exit(&options.sigma_exe, &options.sigma_args, &grammar);
    options.sigma_args.extend(SigmaRs::project_files(&grammar, &options.grammar_file));
    let mut sigma = SigmaRs::new(&options.sigma_exe, &options.sigma_args, backend.as_deref(), options.timeout)?;
    let Some(version) = sigma.version() else {
        eprintln!("error: chat mode needs sigma-rs, and '{} --version' did not run.\n  -> install it (./start.sh does), or give its path with --sigma PATH", options.sigma_exe);
        let _ = std::io::stdout().flush();
        std::process::exit(1);
    };
    let sheet = main_cmd::load_process_types(options.sheet_arg.as_deref(), &options.grammar_file)?.map(Rc::new);
    let mut parser = Parser::new(grammar.clone());
    parser.allow_unknown_terms(true).max_results(options.candidates.max(5)).tense_mode(options.tense).process_types(sheet).named_individuals(options.named);
    VampireQa::configure(&mut sigma, options.vampire_path.as_deref(), options.vampire_options.as_deref(), options.no_vampire_qa, backend.as_deref(), parser.types());
    let local = match &options.llm_spec {
        None => None,
        Some(spec) => Some(llm_client::of(spec, options.llm_url.as_deref(), Duration::from_secs(120))?),
    };
    let mut simplifier = None;
    if let Some(llm) = frontier::client(&options.frontier, local) {
        // Frontier model LLM when authorized, else the local model
        let description = llm.describe();
        simplifier = Some(Simplifier::new(llm, &simplifier::load_prompt(None, &options.grammar_file)?));
        eprintln!("simplifying with {}", description);
    }
    let kb = Kb::new(&options.home.join(format!("{}.kif", options.name)))?;
    eprintln!("sigma-rs: {} ({})", version, sigma.describe());
    if !kb.facts.is_empty() {
        // make sure the knowledge base has this chat's statements
        let output = sigma.load(&kb.file);
        if !output.ran() || output.exit != 0 {
            eprintln!("warning: could not commit {} to the knowledge base: {}", kb.file.display(), if output.ran() { jstr::strip(&output.stderr).to_string() } else { output.failure.clone().unwrap_or_default() });
        }
    }
    let chat = Chat::new(parser, sigma, kb, options.home.join("proofs"), simplifier, options.timeout, options.candidates);
    chat.run();
    Ok(0)
}

//=======================================
/// Print this module's command-line options.
pub fn show_help() {
    println!("Chat class: a conversation in English with a sigma-rs knowledge base");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  c <grammar> [chat options] - start a chat (options: --name NAME, --sigma PATH,");
    println!("      --sigma-db DIR, --prover NAME, --prover-timeout S, --tense MODE,");
    println!("      --process-types FILE|none, --llm SPEC, --chat-dir DIR, --no-frontier,");
    println!("      --frontier-model MODEL, --frontier-url URL)");
    println!("  f <chat.kif> - print the statements of a chat's knowledge base file");
    println!("  n <chat.kif> <constant> - print the English name of a constant in a chat's statements");
}

//=======================================
/// The module's command line.
///
/// * `args` - the options
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    match args[0].as_str() {
        "-c" => {
            let mut command = args.to_vec();
            command[0] = "chat".to_string();
            chat_command(&command)
        }
        "-f" => {
            let kb = Kb::new(Path::new(&args[1]))?;
            for fact in &kb.facts {
                println!("#{} {}\n    {}", fact.id, fact.english, fact.kif);
            }
            Ok(0)
        }
        "-n" => {
            if args.len() < 3 {
                show_help();
                return Ok(0);
            }
            let name = Kb::new(Path::new(&args[1]))?.name_of(&args[2]);
            println!("{}", name.unwrap_or_else(|| format!("{} has no name in {}", args[2], args[1])));
            Ok(0)
        }
        _ => {
            show_help();
            Ok(0)
        }
    }
}

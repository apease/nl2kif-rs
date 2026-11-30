//! Answer a question from SUMO and some statements with sigma-rs's prover (the port of
//! Answerer.java): each reading of the question is asked in turn ("when" questions first
//! as "during what"); a yes/no question that is not proved is asked the opposite way; a
//! value that is a Skolem constant is described, or its name asked for.
//!
//! Major items: [`Answer`], [`Kind`], [`Ask`], [`asks`], [`answer`], [`bindings`],
//! [`same_answer`], [`write_facts`]. Used by the chat command and the status command's
//! question tests.

use crate::jre::jstr;
use crate::jre::regex::{self, Regex};
use crate::parser::Parser;
use crate::progress;
use crate::questions::{self, Kind as QKind, Reading, Rewrite};
use crate::sigma_rs::{self, AskResult, SigmaRs};
use crate::vampire_qa::Skolem;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The kind of an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Yes,
    No,
    Value,
    Unknown,
    Timeout,
    Error,
}

/// An answer: its kind, its text, the prover's detail, and the reading and conjecture that
/// gave it.
#[derive(Clone, Debug)]
pub struct Answer {
    pub kind: Kind,
    pub text: String,
    pub detail: String,
    pub reading: Option<String>,
    pub conjecture: Option<String>,
}

impl Answer {
    //=======================================
    /// Whether the prover proved the answer.
    ///
    /// Returns true for yes, no or a value.
    pub fn proved(&self) -> bool {
        matches!(self.kind, Kind::Yes | Kind::No | Kind::Value)
    }
}

/// One way to ask: the statement form, its reading, its conjecture, and for "when" the
/// "during what" conjecture.
#[derive(Clone, Debug)]
pub struct Ask {
    pub form: String,
    pub body: String,
    pub conjecture: String,
    pub during: Option<String>,
}

//=======================================
/// The ways to ask a question's readings.
///
/// * `parser` - the parser
/// * `rewrite` - the question's rewrite
/// * `readings` - its readings
///
/// Returns the asks.
pub fn asks(parser: &Parser, rewrite: &Rewrite, readings: &[Reading]) -> Vec<Ask> {
    readings
        .iter()
        .map(|reading| Ask {
            form: reading.sentence.clone(),
            body: reading.result.kif.clone(),
            conjecture: questions::conjecture(parser, rewrite, &reading.result.kif),
            during: if rewrite.kind == QKind::When { questions::when_during_conjecture(parser, &reading.result.kif) } else { None },
        })
        .collect()
}

//=======================================
/// Write the statements for the questions as a .kif file (each with its sentence as a
/// comment).
///
/// * `file` - the file
/// * `facts` - (sentence, KIF) pairs
///
/// Returns nothing, or an error message.
pub fn write_facts(file: &Path, facts: &[(String, String)]) -> Result<(), String> {
    let mut text = String::from("; statements for nl2kif's questions\n");
    for (sentence, kif) in facts {
        text.push_str(&format!("; {}\n{}\n", sentence.replace('\n', " "), kif));
    }
    std::fs::write(file, text).map_err(|e| format!("{}: {}", file.display(), e))
}

//=======================================
/// Answer a question: ask each reading, then for yes/no the opposite.
///
/// * `sigma` - sigma-rs
/// * `rewrite` - the question's rewrite
/// * `asks` - the ways to ask
/// * `facts` - the statements
/// * `facts_file` - their .kif file, if any
/// * `timeout` - the prover's time limit
/// * `log` - where to log the prover's work, if anywhere
///
/// Returns the answer.
pub fn answer(sigma: &SigmaRs, rewrite: &Rewrite, asks: &[Ask], facts: &[(String, String)], facts_file: Option<&Path>, timeout: u64, log: Option<&mut dyn Write>) -> Answer {
    let mut session = Session { sigma, rewrite, facts, extra: facts_file.map(|f| vec![f.to_path_buf()]).unwrap_or_default(), timeout, log, timed_out: false, last_detail: "no reading to ask".to_string() };
    for ask in asks {
        let mut found = if ask.during.is_some() { session.ask_when(ask) } else { None };
        if found.is_none() {
            found = session.ask_reading(ask);
        }
        if let Some(found) = found {
            return found;
        }
    }
    if rewrite.kind == QKind::YesNo && !asks.is_empty() {
        if let Some(opposite) = session.ask_opposite(&asks[0]) {
            return opposite;
        }
    }
    let first = asks.first().map(|a| a.form.clone());
    let conjecture = asks.first().map(|a| a.conjecture.clone());
    if session.timed_out {
        Answer { kind: Kind::Timeout, text: "unknown".to_string(), detail: format!("the prover ran out of time after {} s", timeout), reading: first, conjecture }
    } else {
        Answer { kind: Kind::Unknown, text: "unknown".to_string(), detail: format!("the prover found no proof ({})", session.last_detail), reading: first, conjecture }
    }
}

/// The state of answering one question.
struct Session<'a, 'w> {
    sigma: &'a SigmaRs,
    rewrite: &'a Rewrite,
    facts: &'a [(String, String)],
    extra: Vec<PathBuf>,
    timeout: u64,
    log: Option<&'w mut (dyn Write + 'w)>,
    timed_out: bool,
    last_detail: String,
}

//=======================================
/// Whether a value is a Skolem constant or a prover's symbol.
///
/// * `value` - the value
///
/// Returns true if it is.
fn is_skolem(value: &str) -> bool {
    Regex::cached("(?i)e?sk\\w*|\\$\\w+").is_match_full(value)
}

//=======================================
/// Each line of a text indented.
///
/// * `text` - the text
/// * `count` - the spaces
///
/// Returns it.
fn indent(text: &str, count: usize) -> String {
    let pad = " ".repeat(count);
    text.lines().map(|line| format!("{}{}", pad, line)).collect::<Vec<_>>().join("\n").trim_end().to_string()
}

impl Session<'_, '_> {
    //=======================================
    /// Write a line to the log.
    ///
    /// * `text` - the line
    fn log(&mut self, text: &str) {
        if let Some(log) = self.log.as_mut() {
            let _ = writeln!(log, "{}", text);
        }
    }

    //=======================================
    /// The values' text for the log.
    ///
    /// * `result` - the prover's answer
    ///
    /// Returns " {..}" or nothing.
    fn bound(result: &AskResult) -> String {
        if result.bindings.is_empty() {
            String::new()
        } else {
            format!(" {}", result.bindings_text())
        }
    }

    //=======================================
    /// Ask "during what" for a "when" question.
    ///
    /// * `ask` - the way to ask
    ///
    /// Returns the answer, or None.
    fn ask_when(&mut self, ask: &Ask) -> Option<Answer> {
        let during = ask.during.clone()?;
        let result = {
            let _task = progress::start(&format!("asking the prover when (up to {} s)", self.timeout));
            self.sigma.ask(&during, self.timeout, &self.extra)
        };
        self.log(&format!("   prover, \"{}\", when: {}{}", ask.form, result.detail, Session::bound(&result)));
        if result.answer == sigma_rs::Answer::Proved {
            let cls = value_of(&result.bindings, "CLASS");
            let when = value_of(&result.bindings, "WHEN");
            if let Some(cls) = cls {
                return Some(Answer { kind: Kind::Value, text: format!("during {}", cls), detail: result.detail, reading: Some(ask.form.clone()), conjecture: Some(during) });
            }
            if let Some(when) = when.filter(|w| !is_skolem(w)) {
                return Some(Answer { kind: Kind::Value, text: format!("during {}", when), detail: result.detail, reading: Some(ask.form.clone()), conjecture: Some(during) });
            }
        }
        self.timed_out |= result.answer == sigma_rs::Answer::Timeout;
        None
    }

    //=======================================
    /// Ask a reading's conjecture.
    ///
    /// * `ask` - the way to ask
    ///
    /// Returns the answer, or None.
    fn ask_reading(&mut self, ask: &Ask) -> Option<Answer> {
        let result = {
            let _task = progress::start(&format!("asking the prover (up to {} s)", self.timeout));
            self.sigma.ask(&ask.conjecture, self.timeout, &self.extra)
        };
        self.log(&format!("   prover, \"{}\": {}{}", ask.form, result.detail, Session::bound(&result)));
        self.log(&indent(jstr::strip(&result.transcript), 6));
        self.last_detail = result.detail.clone();
        match result.answer {
            sigma_rs::Answer::Proved => return Some(self.proved(ask, &result)),
            sigma_rs::Answer::Timeout => self.timed_out = true,
            sigma_rs::Answer::Error | sigma_rs::Answer::InputError => {
                return Some(Answer { kind: Kind::Error, text: "unknown".to_string(), detail: format!("the prover could not run: {}", result.detail), reading: Some(ask.form.clone()), conjecture: Some(ask.conjecture.clone()) });
            }
            _ => {}
        }
        None
    }

    //=======================================
    /// The answer of a proved reading: yes, or the values (named, described, or asked
    /// for their names).
    ///
    /// * `ask` - the way to ask
    /// * `result` - the prover's answer
    ///
    /// Returns the answer.
    fn proved(&mut self, ask: &Ask, result: &AskResult) -> Answer {
        let make = |kind: Kind, text: String| Answer { kind, text, detail: result.detail.clone(), reading: Some(ask.form.clone()), conjecture: Some(ask.conjecture.clone()) };
        if self.rewrite.kind == QKind::YesNo {
            return make(Kind::Yes, "yes".to_string());
        }
        for (_, skolem) in &result.skolems {
            let line = format!(
                "   {}: {}{} of {}; in [{}]",
                skolem.symbol,
                skolem.describe(),
                skolem.variable.as_ref().map_or(String::new(), |v| format!(", {}", v)),
                skolem.source.as_deref().unwrap_or("?"),
                skolem.atoms.join(", ")
            );
            self.log(&line);
        }
        let named = if result.skolems.is_empty() { self.name_of_skolem(&ask.body, &result.bindings) } else { None };
        if let Some(named) = named {
            return make(Kind::Value, named);
        }
        if result.bindings.is_empty() {
            return make(Kind::Value, if self.rewrite.kind == QKind::When { "it did happen, but the prover did not say when" } else { "something fits, but the prover did not say what" }.to_string());
        }
        make(Kind::Value, bindings(&result.bindings, self.rewrite.variable.as_deref(), self.facts, &result.skolems))
    }

    //=======================================
    /// Ask whether the opposite of a yes/no question holds.
    ///
    /// * `ask` - the way to ask
    ///
    /// Returns "no", or None.
    fn ask_opposite(&mut self, ask: &Ask) -> Option<Answer> {
        let opposite = format!("(not {})", ask.body);
        let result = {
            let _task = progress::start("asking the prover whether the opposite holds");
            self.sigma.ask(&opposite, self.timeout, &self.extra)
        };
        self.log(&format!("   prover, the opposite: {}", result.detail));
        if result.answer == sigma_rs::Answer::Proved {
            return Some(Answer { kind: Kind::No, text: "no".to_string(), detail: result.detail, reading: Some(ask.form.clone()), conjecture: Some(opposite) });
        }
        self.timed_out |= result.answer == sigma_rs::Answer::Timeout;
        None
    }

    //=======================================
    /// Ask the name of a Skolem constant that answers a wh-question.
    ///
    /// * `body` - the reading
    /// * `found` - the values
    ///
    /// Returns "someone named N", or None.
    fn name_of_skolem(&mut self, body: &str, found: &[(String, String)]) -> Option<String> {
        let var = self.rewrite.variable.clone()?;
        if self.rewrite.kind != QKind::Wh {
            return None;
        }
        let value = main_value(found, &var)?;
        if !is_skolem(&value) {
            return None;
        }
        let query = format!("(exists ({} ?NAME) (and {} (names ?NAME {})))", var, body, var);
        let result = {
            let _task = progress::start("asking the prover for its name");
            self.sigma.ask(&query, self.timeout, &self.extra)
        };
        self.log(&format!("   prover, its name: {}{}", result.detail, Session::bound(&result)));
        if result.answer != sigma_rs::Answer::Proved {
            return None;
        }
        main_value(&result.bindings, "?NAME").map(|name| format!("someone named {}", name))
    }
}

//=======================================
/// The value of a variable (by name, with or without "?").
///
/// * `found` - the values
/// * `var` - the variable's name
///
/// Returns the value, or None.
fn value_of(found: &[(String, String)], var: &str) -> Option<String> {
    found.iter().find(|(key, _)| jstr::eq_ignore_case(&key.replace('?', ""), var)).map(|(_, value)| value.clone())
}

//=======================================
/// The value of the question's variable (or the only value).
///
/// * `found` - the values
/// * `var` - the variable
///
/// Returns the value, or None.
fn main_value(found: &[(String, String)], var: &str) -> Option<String> {
    if let Some(value) = value_of(found, &var.replace('?', "")) {
        return Some(value);
    }
    if found.len() == 1 {
        Some(found[0].1.clone())
    } else {
        None
    }
}

//=======================================
/// The values of an answer in words: names for constants, descriptions of Skolem
/// constants (with the statement they came from); the question's variable first.
///
/// * `found` - the values
/// * `variable` - the question's variable, if any
/// * `facts` - the statements
/// * `skolems` - what each Skolem constant stands for
///
/// Returns the text.
pub fn bindings(found: &[(String, String)], variable: Option<&str>, facts: &[(String, String)], skolems: &[(String, Skolem)]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (key, value) in found {
        let main = variable.is_some_and(|v| jstr::eq_ignore_case(&key.replace('?', ""), &v.replace('?', "")));
        if let Some((_, skolem)) = skolems.iter().find(|(symbol, _)| symbol == value) {
            let from = statement_of(skolem, facts);
            let shown = format!("{}{}", skolem.describe(), from.map_or(String::new(), |f| format!(" (from \"{}\")", f)));
            if main || found.len() == 1 {
                parts.insert(0, shown);
            } else {
                parts.push(format!("{} = {}", key, shown));
            }
            continue;
        }
        let pattern = Regex::cached(&format!("\\(names \"([^\"]*)\" {}\\)", regex::quote(value)));
        let name = facts.iter().find_map(|(_, kif)| pattern.find(kif).map(|m| m.group(1).to_string()));
        let mut shown = match &name {
            None => value.clone(),
            Some(name) if name.replace(' ', "") == *value => name.clone(),
            Some(name) => format!("{} ({})", name, value),
        };
        if name.is_none() && is_skolem(value) {
            shown = format!("something not named (the prover's {})", value);
        }
        if main || found.len() == 1 {
            parts.insert(0, shown);
        } else {
            parts.push(format!("{} = {}", key, shown));
        }
    }
    parts.join(", ")
}

//=======================================
/// The statement a Skolem constant came from.
///
/// * `skolem` - the constant
/// * `facts` - the statements
///
/// Returns the sentence, or None.
pub fn statement_of(skolem: &Skolem, facts: &[(String, String)]) -> Option<String> {
    let variable = skolem.variable.as_ref()?;
    let var = Regex::cached(&format!("{}(?![\\w-])", regex::quote(variable)));
    let mut best = None;
    for (sentence, kif) in facts {
        if !var.is_match(kif) {
            continue;
        }
        if let Some(cls) = &skolem.cls {
            if kif.contains(&format!("(instance {} {})", variable, cls)) {
                return Some(sentence.clone());
            }
        }
        let all = skolem.atoms.iter().all(|atom| {
            let rel = regex::replace_first(atom, "^\\((\\S+).*", "$1");
            kif.contains(&format!("({} ", rel))
        });
        if all && best.is_none() {
            best = Some(sentence.clone());
        }
    }
    best
}

//=======================================
/// Whether two answers are the same, compared loosely (case, quotes, final punctuation,
/// spaces, where an unnamed answer came from).
///
/// * `expected` - the expected answer
/// * `got` - the answer
///
/// Returns true if they are.
pub fn same_answer(expected: &str, got: &str) -> bool {
    norm(expected) == norm(got)
}

//=======================================
/// An answer normalized for comparing.
///
/// * `text` - the answer
///
/// Returns it.
fn norm(text: &str) -> String {
    let text = regex::replace_first(text, "\\s*\\(from [^()]*\\)\\s*$", "");
    let text = jstr::lower(&text).replace('"', "");
    let text = regex::replace_all(&text, "[.!]+$", "");
    jstr::strip(&regex::replace_all(&text, "\\s+", " ")).to_string()
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("Answerer class: answer a question from SUMO and some statements, with sigma-rs's prover");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  a <grammar> <sigmaExe> <db> \"<question>\" \"<statement>\"... - translate the statements,");
    println!("      read the question, and print the prover's answer");
    println!("  s \"<expected>\" \"<answer>\" - say whether two answers are the same, compared loosely");
}

//=======================================
/// The command line: answer a question, or compare answers.
///
/// * `args` - the arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 3 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    if args[0] == "-s" {
        println!("{}", if same_answer(&args[1], &args[2]) { "the same" } else { "different" });
        return Ok(0);
    }
    if args[0] != "-a" || args.len() < 5 {
        show_help();
        return Ok(0);
    }
    let grammar_file = Path::new(&args[1]);
    let grammar = std::rc::Rc::new(crate::main_cmd::load_grammar(grammar_file)?);
    let mut parser = Parser::new(grammar.clone());
    let mut facts = Vec::new();
    for statement in &args[5..] {
        let results = parser.parse(statement);
        let Some(best) = results.first() else {
            println!("no translation of: {}", statement);
            return Ok(0);
        };
        facts.push((statement.clone(), best.kif.clone()));
        println!("{}\n  {}", statement, best.kif);
    }
    let mut sigma_args = vec!["--db".to_string(), args[3].clone()];
    sigma_args.extend(SigmaRs::project_files(&grammar, grammar_file));
    let sigma = SigmaRs::new(&args[2], &sigma_args, None, 60)?;
    let rewrite = questions::rewrite(&args[4]);
    let readings = questions::readings(&mut parser, &rewrite, 3);
    if readings.is_empty() {
        println!("no reading of the question: {}", args[4]);
        return Ok(0);
    }
    let facts_file = std::env::temp_dir().join(format!("nl2kif-answer-{}.kif", std::process::id()));
    write_facts(&facts_file, &facts)?;
    let reply = answer(&sigma, &rewrite, &asks(&parser, &rewrite, &readings), &facts, Some(&facts_file), 60, None);
    println!("{}\n  {} ({})", args[4], reply.text, reply.detail);
    let _ = std::fs::remove_file(&facts_file);
    Ok(0)
}

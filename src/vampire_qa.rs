//! Question answering with Vampire's answer literals (the port of VampireQa.java): sigma-rs
//! writes the TPTP problem of a conjecture, Vampire proves it with
//! `--question_answering answer_literal`, and its answer tuple gives the values of the
//! question's variables. A Skolem constant in the answer is described from the proof: the
//! step that introduced it, its class or name, and the statement it came from.
//!
//! Major items: [`VampireQa`], [`Skolem`], [`QaResult`], [`kif`], [`outer_variables`]. Used by
//! the sigma-rs wrapper, the answerer and the chat command.

use crate::jre::jstr;
use crate::jre::regex::{self, Regex};
use crate::kif_compare::{self, Term as Kif};
use crate::parser::ParserTypes;
use crate::sigma_rs::{Answer, AskResult, SigmaRs};
use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;

/// What a Skolem constant of an answer stands for: its symbol, class, name, the variable it
/// replaced, the statement it came from, and the atoms about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Skolem {
    pub symbol: String,
    pub cls: Option<String>,
    pub name: Option<String>,
    pub variable: Option<String>,
    pub source: Option<String>,
    pub atoms: Vec<String>,
}

impl Skolem {
    //=======================================
    /// The constant in words: "someone named "Mary"", "an unnamed Car".
    ///
    /// Returns the description.
    pub fn describe(&self) -> String {
        if let Some(name) = &self.name {
            let who = match &self.cls {
                None => "someone".to_string(),
                Some(cls) if cls == "Human" => "someone".to_string(),
                Some(cls) => format!("{} {}", article(cls), cls),
            };
            return format!("{} named \"{}\"", who, name);
        }
        match &self.cls {
            Some(cls) => format!("an unnamed {}", cls),
            None => "something unnamed".to_string(),
        }
    }
}

//=======================================
/// The article of a word.
///
/// * `text` - the word
///
/// Returns "a" or "an".
fn article(text: &str) -> &'static str {
    if "AEIOU".contains(jstr::upper(&jstr::first_char(text).to_string()).as_str()) {
        "an"
    } else {
        "a"
    }
}

/// The answer, and what its Skolem constants stand for.
pub struct QaResult {
    pub ask: AskResult,
    pub skolems: Vec<(String, Skolem)>,
}

pub const DEFAULT_OPTIONS: [&str; 2] = ["--question_answering", "answer_literal"];

/// Vampire, its options, and the taxonomy's types (for the classes of Skolem constants).
pub struct VampireQa {
    vampire: String,
    options: Vec<String>,
    types: Option<ParserTypes>,
}

impl VampireQa {
    //=======================================
    /// A question answerer.
    ///
    /// * `vampire` - the program
    /// * `options` - its options
    /// * `types` - the taxonomy's types, if any
    ///
    /// Returns the answerer.
    pub fn new(vampire: &str, options: &[String], types: Option<ParserTypes>) -> VampireQa {
        VampireQa { vampire: vampire.to_string(), options: options.to_vec(), types }
    }

    //=======================================
    /// Set up question answering for sigma-rs: Vampire (given, on the PATH, or in
    /// ~/.sigmakee/bin) if it runs, else sigma-rs's own ask. Side effect: says on standard
    /// error which is used.
    ///
    /// * `sigma` - sigma-rs
    /// * `vampire_path` - Vampire's path, if given
    /// * `option_string` - its options, if given
    /// * `off` - true to use sigma-rs's ask
    /// * `backend` - sigma-rs's prover backend, if given
    /// * `types` - the taxonomy's types
    ///
    /// Returns whether Vampire is used.
    pub fn configure(sigma: &mut SigmaRs, vampire_path: Option<&str>, option_string: Option<&str>, off: bool, backend: Option<&str>, types: ParserTypes) -> bool {
        if off {
            return false;
        }
        if let Some(backend) = backend.filter(|b| *b != "subprocess") {
            eprintln!("note: question answering with answer literals needs Vampire; the {} prover is used for questions as before", backend);
            return false;
        }
        let option_list: Vec<String> = match option_string {
            None => DEFAULT_OPTIONS.iter().map(|s| s.to_string()).collect(),
            Some(text) => regex::split(jstr::strip(text), "\\s+"),
        };
        let candidates: Vec<String> = match vampire_path {
            Some(path) => vec![path.to_string()],
            None => vec!["vampire".to_string(), PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".sigmakee").join("bin").join("vampire").to_string_lossy().to_string()],
        };
        for candidate in &candidates {
            let qa = VampireQa::new(candidate, &option_list, Some(types.clone()));
            if let Some(value) = qa.version(sigma) {
                eprintln!("questions: {} with {} ({})", value, option_list.join(" "), candidate);
                sigma.set_question_answering(Some(qa));
                return true;
            }
        }
        eprintln!(
            "note: Vampire {}did not run, so questions are asked through sigma-rs's ask without answer literals{}",
            vampire_path.map_or(String::new(), |p| format!("({}) ", p)),
            if vampire_path.is_none() { " (put vampire on the PATH, or give --vampire PATH)" } else { "" }
        );
        false
    }

    //=======================================
    /// The program and its options.
    ///
    /// Returns the description.
    pub fn describe(&self) -> String {
        format!("{} {}", self.vampire, self.options.join(" "))
    }

    //=======================================
    /// Vampire's version (the first line of --version).
    ///
    /// * `sigma` - sigma-rs, to run it with
    ///
    /// Returns the version, or None if it did not run.
    pub fn version(&self, sigma: &SigmaRs) -> Option<String> {
        let output = sigma.exec(&[self.vampire.clone(), "--version".to_string()], 30);
        if output.ran() && output.exit == 0 && !jstr::is_blank(&output.stdout) {
            regex::split(jstr::strip(&output.stdout), "\\R").into_iter().next()
        } else {
            None
        }
    }

    //=======================================
    /// Ask a question: write its problem with sigma-rs, prove it with Vampire.
    ///
    /// * `sigma` - sigma-rs
    /// * `conjecture` - the conjecture
    /// * `timeout` - the time limit
    /// * `extra_files` - more .kif files to load
    ///
    /// Returns the answer.
    pub fn ask(&self, sigma: &SigmaRs, conjecture: &str, timeout: u64, extra_files: &[PathBuf]) -> QaResult {
        let problem = match sigma.write_problem(conjecture, timeout, extra_files) {
            Ok(problem) => problem,
            Err(error) => return QaResult { ask: AskResult::new(Answer::Error, Vec::new(), "", &error), skolems: Vec::new() },
        };
        let mut command = vec![self.vampire.clone()];
        command.extend(self.options.iter().cloned());
        if !self.options.iter().any(|o| o == "-t" || o == "--time_limit") {
            command.extend(["-t".to_string(), timeout.to_string()]);
        }
        if !self.options.iter().any(|o| o == "--proof" || o == "-p") {
            command.extend(["--proof".to_string(), "tptp".to_string()]);
        }
        command.push(problem.to_string_lossy().to_string());
        let output = sigma.exec(&command, timeout + 60);
        let _ = std::fs::remove_file(&problem);
        if let Some(failure) = &output.failure {
            return QaResult { ask: AskResult::new(Answer::Error, Vec::new(), "", &format!("cannot run Vampire ({}): {}", self.vampire, failure)), skolems: Vec::new() };
        }
        let text = format!("{}{}", output.stdout, if jstr::is_blank(&output.stderr) { String::new() } else { format!("\n{}", output.stderr) });
        self.parse(conjecture, &text)
    }

    //=======================================
    /// Read Vampire's output for a conjecture: the SZS status, the answer tuple's values
    /// (by the conjecture's outer variables), and what each Skolem constant stands for.
    ///
    /// * `conjecture` - the conjecture
    /// * `output` - Vampire's output
    ///
    /// Returns the answer.
    pub fn parse(&self, conjecture: &str, output: &str) -> QaResult {
        let status = Regex::cached("(?m)^% SZS status (\\w+)").find(output).map(|m| m.group(1).to_string());
        let answer = match status.as_deref() {
            None => {
                if output.contains("Time limit reached") {
                    Answer::Timeout
                } else {
                    Answer::Error
                }
            }
            Some("Theorem" | "Unsatisfiable" | "ContradictoryAxioms") => Answer::Proved,
            Some("CounterSatisfiable" | "Satisfiable") => Answer::Disproved,
            Some("Timeout" | "ResourceOut") => Answer::Timeout,
            Some("InputError" | "SyntaxError" | "TypeError") => Answer::InputError,
            Some(_) => Answer::Unknown,
        };
        let mut detail = status.clone().unwrap_or_else(|| first_lines(output, 3));
        let mut bindings: Vec<(String, String)> = Vec::new();
        let mut skolems: Vec<(String, Skolem)> = Vec::new();
        let answers = Regex::cached("(?m)^% SZS answers Tuple \\[(.*)\\] for ").find(output);
        if answer == Answer::Proved && answers.is_some() {
            let found = answers.unwrap();
            let vars = outer_variables(conjecture);
            let tuple = first_tuple(found.group(1));
            let proof = Proof::read(output);
            for (index, entry) in tuple.iter().enumerate() {
                let mut var = vars.get(index).cloned();
                let mut value = entry.clone();
                if let Some(arrow) = top_level_arrow(entry) {
                    // X->value: the variable is named
                    let chars: Vec<char> = entry.chars().collect();
                    let left: String = chars[..arrow].iter().collect();
                    let mut named = format!("?{}", regex::replace_first(jstr::strip(&left), "^V__", ""));
                    for candidate in &vars {
                        if jstr::eq_ignore_case(candidate, &named) {
                            named = candidate.clone();
                        }
                    }
                    if vars.contains(&named) || var.is_none() {
                        var = Some(named);
                    }
                    value = jstr::strip(&chars[arrow + 2..].iter().collect::<String>()).to_string();
                }
                let Some(var) = var else { continue };
                if value == "_" || value.is_empty() {
                    continue;
                }
                let answer_value = jstr::strip(&value).to_string();
                let entry_value = if Regex::cached("^sK\\d+(?:\\(.*\\))?$|^\\$?sk\\w*$").is_match_full(&answer_value) {
                    let skolem = proof.skolem(&answer_value, self.types.as_ref());
                    put(&mut skolems, answer_value.clone(), skolem);
                    answer_value
                } else {
                    kif(&answer_value)
                };
                put(&mut bindings, var, entry_value);
            }
            detail.push_str(&format!(", answer {}", regex::replace_first(&regex::replace_first(found.group(0), "^% SZS answers ", ""), " for .*$", "")));
        } else if answer == Answer::Proved {
            detail.push_str(" (no answer tuple: is --question_answering answer_literal set?)");
        }
        QaResult { ask: AskResult::new(answer, bindings, output, &detail), skolems }
    }
}

//=======================================
/// Put a value in an ordered map (a Java LinkedHashMap's put: an old key keeps its place).
///
/// * `map` - the map
/// * `key` - the key
/// * `value` - the value
pub fn put<V>(map: &mut Vec<(String, V)>, key: String, value: V) {
    match map.iter_mut().find(|(name, _)| *name == key) {
        Some(entry) => entry.1 = value,
        None => map.push((key, value)),
    }
}

//=======================================
/// The outermost existential variables of a conjecture, in order.
///
/// * `conjecture` - the conjecture
///
/// Returns the variables.
pub fn outer_variables(conjecture: &str) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(mut term) = kif_compare::parse(conjecture) else { return out };
    loop {
        let Kif::List(list) = &term else { break };
        if list.len() != 3 || !list[0].is("exists") {
            break;
        }
        let Kif::List(vars) = &list[1] else { break };
        for value in vars {
            out.push(kif_compare::str(value));
        }
        let next = list[2].clone();
        term = next;
    }
    out
}

//=======================================
/// The first tuple of an answer's list ("[[a, b]|_]" -> a, b).
///
/// * `text` - the list
///
/// Returns the tuple's items.
pub fn first_tuple(text: &str) -> Vec<String> {
    let chars: Vec<char> = jstr::strip(text).chars().collect();
    let Some(open) = chars.iter().position(|&c| c == '[') else { return Vec::new() };
    let mut depth = 0;
    let mut end = None;
    for (index, &ch) in chars.iter().enumerate().skip(open) {
        if ch == '[' || ch == '(' {
            depth += 1;
        } else if ch == ']' || ch == ')' {
            depth -= 1;
            if depth == 0 {
                end = Some(index);
                break;
            }
        }
    }
    let Some(end) = end else { return Vec::new() };
    split_top(&chars[open + 1..end].iter().collect::<String>())
}

//=======================================
/// Split a text at its top-level commas (not inside brackets or quotes).
///
/// * `text` - the text
///
/// Returns the parts, stripped.
fn split_top(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    let (mut in_single, mut in_double) = (false, false);
    for (index, &ch) in chars.iter().enumerate() {
        if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if ch == '"' && !in_single {
            in_double = !in_double;
        } else if in_single || in_double {
            continue;
        } else if ch == '(' || ch == '[' {
            depth += 1;
        } else if ch == ')' || ch == ']' {
            depth -= 1;
        } else if ch == ',' && depth == 0 {
            out.push(jstr::strip(&chars[start..index].iter().collect::<String>()).to_string());
            start = index + 1;
        }
    }
    if start < chars.len() || !out.is_empty() {
        out.push(jstr::strip(&chars[start..].iter().collect::<String>()).to_string());
    }
    out
}

//=======================================
/// Where a top-level "->" is.
///
/// * `text` - the text
///
/// Returns its character index, or None.
fn top_level_arrow(text: &str) -> Option<usize> {
    let chars: Vec<char> = text.chars().collect();
    let mut depth = 0;
    for index in 0..chars.len().saturating_sub(1) {
        let ch = chars[index];
        if ch == '(' || ch == '[' {
            depth += 1;
        } else if ch == ')' || ch == ']' {
            depth -= 1;
        } else if depth == 0 && ch == '-' && chars[index + 1] == '>' {
            return Some(index);
        }
    }
    None
}

// ------------------------------------------------------------------ TPTP terms back to KIF

//=======================================
/// A TPTP term as KIF (s__June -> June, V__X -> ?X).
///
/// * `tptp` - the term
///
/// Returns the KIF.
pub fn kif(tptp: &str) -> String {
    match TTerm::parse(tptp) {
        None => symbol(jstr::strip(tptp)),
        Some(term) => term.kif(),
    }
}

//=======================================
/// A TPTP symbol as KIF.
///
/// * `text` - the symbol
///
/// Returns the KIF symbol.
pub fn symbol(text: &str) -> String {
    let mut text = text.to_string();
    if text.starts_with('\'') && text.ends_with('\'') && text.chars().count() > 1 {
        text = text[1..text.len() - 1].to_string();
    }
    if let Some(rest) = text.strip_prefix("V__") {
        return format!("?{}", rest);
    }
    if let Some(rest) = text.strip_prefix("s__") {
        text = rest.to_string();
    }
    if let Some(rest) = text.strip_suffix("__m") {
        text = rest.to_string();
    }
    text
}

/// A TPTP term: its name and arguments.
#[derive(Clone, Debug, PartialEq)]
struct TTerm {
    name: String,
    args: Vec<TTerm>,
}

impl TTerm {
    //=======================================
    /// The term as KIF.
    ///
    /// Returns the KIF.
    fn kif(&self) -> String {
        if self.args.is_empty() {
            return if self.name.starts_with('"') { self.name.clone() } else { symbol(&self.name) };
        }
        let mut out = format!("({}", symbol(&self.name));
        for term in &self.args {
            out.push(' ');
            out.push_str(&term.kif());
        }
        out.push(')');
        out
    }

    //=======================================
    /// Parse a term.
    ///
    /// * `text` - the text
    ///
    /// Returns the term, or None.
    fn parse(text: &str) -> Option<TTerm> {
        let chars: Vec<char> = text.chars().collect();
        let mut pos = 0;
        term(&chars, &mut pos)
    }

    //=======================================
    /// The applications (terms with arguments) of a formula, nested ones too.
    ///
    /// * `formula` - the formula
    ///
    /// Returns them.
    fn applications(formula: &str) -> Vec<TTerm> {
        let chars: Vec<char> = formula.chars().collect();
        let mut out = Vec::new();
        let mut pos = 0;
        while pos < chars.len() {
            let ch = chars[pos];
            if jstr::is_letter(ch) || ch == '$' {
                if let Some(parsed) = term(&chars, &mut pos) {
                    collect(&parsed, &mut out);
                }
            } else if ch == '\'' || ch == '"' {
                term(&chars, &mut pos);
            } else {
                pos += 1;
            }
        }
        out
    }

    //=======================================
    /// The term as TPTP text.
    ///
    /// Returns the text.
    fn raw(&self) -> String {
        if self.args.is_empty() {
            return self.name.clone();
        }
        format!("{}({})", self.name, self.args.iter().map(TTerm::raw).collect::<Vec<_>>().join(","))
    }
}

//=======================================
/// Collect a term's applications.
///
/// * `term` - the term
/// * `out` - the applications
fn collect(term: &TTerm, out: &mut Vec<TTerm>) {
    if term.args.is_empty() {
        return;
    }
    out.push(term.clone());
    for arg in &term.args {
        collect(arg, out);
    }
}

//=======================================
/// Skip white space.
///
/// * `chars` - the text
/// * `pos` - the position, moved
fn skip(chars: &[char], pos: &mut usize) {
    while *pos < chars.len() && chars[*pos].is_whitespace() {
        *pos += 1;
    }
}

//=======================================
/// Parse a term at a position: a quoted symbol, or a name with arguments.
///
/// * `chars` - the text
/// * `pos` - the position, moved past the term
///
/// Returns the term, or None.
fn term(chars: &[char], pos: &mut usize) -> Option<TTerm> {
    skip(chars, pos);
    if *pos >= chars.len() {
        return None;
    }
    let start = *pos;
    let ch = chars[start];
    if ch == '\'' || ch == '"' {
        let find = |from: usize| chars.iter().skip(from).position(|&c| c == ch).map(|p| p + from);
        let mut end = find(start + 1);
        while let Some(e) = end {
            if e > 0 && chars[e - 1] == '\\' {
                end = find(e + 1);
            } else {
                break;
            }
        }
        *pos = match end {
            None => chars.len(),
            Some(e) => e + 1,
        };
        return Some(TTerm { name: chars[start..*pos].iter().collect(), args: Vec::new() });
    }
    while *pos < chars.len() && (jstr::is_letter_or_digit(chars[*pos]) || "_$.-".contains(chars[*pos])) {
        *pos += 1;
    }
    if *pos == start {
        *pos += 1;
        return None;
    }
    let name: String = chars[start..*pos].iter().collect();
    skip(chars, pos);
    let mut args = Vec::new();
    if *pos < chars.len() && chars[*pos] == '(' {
        *pos += 1;
        while *pos < chars.len() {
            if let Some(arg) = term(chars, pos) {
                args.push(arg);
            }
            skip(chars, pos);
            if *pos >= chars.len() {
                break;
            }
            let next = chars[*pos];
            *pos += 1;
            if next == ')' {
                break;
            }
            if next != ',' {
                return Some(TTerm { name, args: Vec::new() });
            }
        }
    }
    Some(TTerm { name, args })
}

// ------------------------------------------------------------------ the proof

/// A step of a TPTP proof.
#[derive(Clone, Debug)]
struct Step {
    id: String,
    role: String,
    formula: String,
    inference: Option<String>,
    parents: Vec<String>,
    new_symbols: Vec<String>,
}

/// A TPTP proof's steps, by name.
struct Proof {
    steps: Vec<(String, Step)>,
}

impl Proof {
    //=======================================
    /// Read the fof/tff/cnf steps of Vampire's output (after "% SZS output start").
    ///
    /// * `output` - the output
    ///
    /// Returns the proof.
    fn read(output: &str) -> Proof {
        let mut proof = Proof { steps: Vec::new() };
        let text = match output.find("% SZS output start") {
            None => output,
            Some(start) => &output[start..],
        };
        let mut pending: Option<String> = None;
        for line in regex::split(text, "\\R") {
            let trimmed = jstr::strip(&line).to_string();
            if pending.is_none() && (trimmed.starts_with("fof(") || trimmed.starts_with("tff(") || trimmed.starts_with("cnf(")) {
                pending = Some(String::new());
            }
            let Some(buffer) = pending.as_mut() else { continue };
            buffer.push_str(&trimmed);
            buffer.push(' ');
            if trimmed.ends_with(").") {
                let done = jstr::strip(buffer).to_string();
                proof.add(&done);
                pending = None;
            }
        }
        proof
    }

    //=======================================
    /// Add a step: its name, role, formula, inference, parents and new Skolem symbols.
    ///
    /// * `fof` - the step's text
    fn add(&mut self, fof: &str) {
        let chars: Vec<char> = fof.chars().collect();
        if chars.len() < 6 {
            return;
        }
        let body: String = chars[4..chars.len() - 2].iter().collect();
        let parts = split_top(&body);
        if parts.len() < 3 {
            return;
        }
        let (id, role, formula) = (parts[0].clone(), parts[1].clone(), parts[2].clone());
        let annotation = if parts.len() > 3 { parts[3..].join(",") } else { String::new() };
        let mut inference = None;
        let mut parents = Vec::new();
        let mut symbols = Vec::new();
        if let Some(rest) = annotation.strip_prefix("inference(") {
            let inner = &rest[..rest.rfind(')').unwrap_or(rest.len())];
            let fields = split_top(inner);
            inference = fields.first().cloned();
            if fields.len() >= 3 {
                let parent_list = regex::replace_all(&fields[fields.len() - 1], "^\\[|\\]$", "");
                for parent in split_top(&parent_list) {
                    if !jstr::is_blank(&parent) {
                        parents.push(jstr::strip(&parent).to_string());
                    }
                }
            }
            for found in Regex::cached("new_symbols\\(skolem,\\[([^\\]]*)\\]\\)").find_all(&annotation) {
                for item in found.group(1).split(',') {
                    if !jstr::is_blank(item) {
                        symbols.push(jstr::strip(item).to_string());
                    }
                }
            }
        }
        let step = Step { id: id.clone(), role, formula, inference, parents, new_symbols: symbols };
        put(&mut self.steps, id, step);
    }

    //=======================================
    /// The step that introduced a symbol.
    ///
    /// * `symbol` - the symbol
    ///
    /// Returns the step, or None.
    fn introducing(&self, symbol: &str) -> Option<&Step> {
        let steps = || self.steps.iter().map(|(_, step)| step);
        steps()
            .find(|step| step.new_symbols.iter().any(|s| s == symbol))
            .or_else(|| steps().find(|step| step.inference.as_deref().is_some_and(|i| i.starts_with("skolem")) && mentions(&step.formula, symbol)))
            .or_else(|| steps().find(|step| mentions(&step.formula, symbol)))
    }

    //=======================================
    /// The input step a step derives from (breadth first).
    ///
    /// * `step` - the step
    ///
    /// Returns the input step, or None.
    fn input<'a>(&'a self, step: &'a Step) -> Option<&'a Step> {
        let mut seen = HashSet::new();
        let mut todo: VecDeque<&Step> = VecDeque::from([step]);
        while let Some(current) = todo.pop_front() {
            if !seen.insert(current.id.clone()) {
                continue;
            }
            if current.inference.is_none() && current.role != "plain" {
                return Some(current);
            }
            for parent in &current.parents {
                if let Some((_, parent_step)) = self.steps.iter().find(|(id, _)| id == parent) {
                    todo.push_back(parent_step);
                }
            }
        }
        None
    }

    //=======================================
    /// What a Skolem constant stands for, from the step that introduced it.
    ///
    /// * `value` - the constant (maybe applied)
    /// * `types` - the taxonomy's types, if any
    ///
    /// Returns the description.
    fn skolem(&self, value: &str, types: Option<&ParserTypes>) -> Skolem {
        let symbol_name = match value.find('(') {
            Some(open) => &value[..open],
            None => value,
        };
        let Some(intro) = self.introducing(symbol_name) else {
            return Skolem { symbol: symbol_name.to_string(), cls: None, name: None, variable: None, source: None, atoms: Vec::new() };
        };
        let mut atoms = Vec::new();
        let mut classes: Vec<String> = Vec::new();
        let mut domains: Vec<String> = Vec::new();
        let mut name = None;
        for application in TTerm::applications(&intro.formula) {
            for pos in 0..application.args.len() {
                if application.args[pos].name != symbol_name {
                    continue;
                }
                let rel = symbol(&application.name);
                atoms.push(application.kif().replace(&application.args[pos].kif(), symbol_name));
                let args = &application.args;
                if rel == "instance" && pos == 0 && args.len() == 2 && args[1].args.is_empty() {
                    let cls = symbol(&args[1].name);
                    if !classes.contains(&cls) {
                        classes.push(cls);
                    }
                } else if rel == "names" && pos == 1 && args[0].name.starts_with('"') {
                    let chars: Vec<char> = args[0].name.chars().collect();
                    name = Some(if chars.len() >= 2 { chars[1..chars.len() - 1].iter().collect() } else { String::new() });
                } else if let Some(types) = types {
                    if let Some(domain) = types.domain(&rel, pos + 1) {
                        if !domains.contains(&domain) {
                            domains.push(domain);
                        }
                    }
                }
            }
        }
        let cls = most_specific(&classes, types).or_else(|| most_specific(&domains, types));
        let origin = self.input(intro);
        let source = origin.map(|o| kif_formula(&o.formula));
        let variable = origin.and_then(|o| replaced_variable(&intro.formula, &o.formula, symbol_name));
        Skolem { symbol: symbol_name.to_string(), cls, name, variable, source, atoms }
    }
}

//=======================================
/// Whether a formula mentions a symbol.
///
/// * `formula` - the formula
/// * `symbol` - the symbol
///
/// Returns true if it does.
fn mentions(formula: &str, symbol: &str) -> bool {
    Regex::cached(&format!("(?<![\\w$]){}(?![\\w])", regex::quote(symbol))).is_match(formula)
}

//=======================================
/// The variable of the input statement that a Skolem constant replaced.
///
/// * `with_symbol` - the step with the constant
/// * `original` - the input statement
/// * `symbol_name` - the constant
///
/// Returns the variable, or None.
fn replaced_variable(with_symbol: &str, original: &str, symbol_name: &str) -> Option<String> {
    let originals = TTerm::applications(original);
    for application in TTerm::applications(with_symbol) {
        for pos in 0..application.args.len() {
            if application.args[pos].name != symbol_name {
                continue;
            }
            for term in &originals {
                if term.name != application.name || term.args.len() != application.args.len() {
                    continue;
                }
                let candidate = &term.args[pos];
                let looks_variable = candidate.name.starts_with("V__") || jstr::is_upper(jstr::first_char(&candidate.name)) && !candidate.name.starts_with("s__");
                if !candidate.args.is_empty() || !looks_variable {
                    continue;
                }
                let mut same_rest = true;
                for end in 0..term.args.len() {
                    if !same_rest {
                        break;
                    }
                    if end != pos && term.args[end].raw() != application.args[end].raw() && !(term.args[end].args.is_empty() && term.args[end].name.starts_with("V__")) {
                        same_rest = false;
                    }
                }
                if same_rest {
                    let converted = symbol(&candidate.name);
                    return Some(if converted.starts_with('?') { converted } else { format!("?{}", candidate.name) });
                }
            }
        }
    }
    None
}

//=======================================
/// The most specific of some classes (the first, unless a later one is its subclass).
///
/// * `classes` - the classes
/// * `types` - the taxonomy's types, if any
///
/// Returns the class, or None.
fn most_specific(classes: &[String], types: Option<&ParserTypes>) -> Option<String> {
    let mut best: Option<String> = None;
    for cls in classes {
        match &best {
            None => best = Some(cls.clone()),
            Some(current) => {
                if types.is_some_and(|t| t.is_subclass(cls, current)) {
                    best = Some(cls.clone());
                }
            }
        }
    }
    best
}

//=======================================
/// A TPTP formula with its terms as KIF.
///
/// * `tptp` - the formula
///
/// Returns the text.
fn kif_formula(tptp: &str) -> String {
    let chars: Vec<char> = tptp.chars().collect();
    let mut out = String::new();
    let mut pos = 0;
    while pos < chars.len() {
        let ch = chars[pos];
        if jstr::is_letter(ch) || ch == '\'' || ch == '"' {
            let start = pos;
            match term(&chars, &mut pos) {
                Some(found) => out.push_str(&found.kif()),
                None => out.extend(chars[start..pos].iter()),
            }
        } else {
            out.push(ch);
            pos += 1;
        }
    }
    jstr::strip(&regex::replace_all(&out, "\\s+", " ")).to_string()
}

//=======================================
/// The first lines of a text, joined with " / ".
///
/// * `text` - the text
/// * `count` - how many
///
/// Returns them.
fn first_lines(text: &str, count: usize) -> String {
    let lines = regex::split(jstr::strip(text), "\\R");
    lines[..count.min(lines.len())].join(" / ")
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("VampireQa class: question answering with Vampire's answer literals");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  k \"<TPTP term>\" - print a TPTP term as SUO-KIF (s__June -> June)");
    println!("  o \"<conjecture>\" - print the conjecture's outermost existential variables");
    println!("  p <vampireOutput.txt> \"<conjecture>\" - read Vampire's output for a conjecture and print");
    println!("      the answer, the values found and what each Skolem constant stands for");
    println!("  v <vampire> - print Vampire's version");
}

//=======================================
/// The command line: convert a term, list variables, read an output, or a version.
///
/// * `args` - the arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    let defaults: Vec<String> = DEFAULT_OPTIONS.iter().map(|s| s.to_string()).collect();
    match args[0].as_str() {
        "-k" => println!("{}", kif(&args[1])),
        "-o" => println!("[{}]", outer_variables(&args[1]).join(", ")),
        "-p" => {
            if args.len() < 3 {
                show_help();
                return Ok(0);
            }
            let output = std::fs::read_to_string(&args[1]).map_err(|e| format!("{}: {}", args[1], e))?;
            let result = VampireQa::new("vampire", &defaults, None).parse(&args[2], &output);
            println!("{} ({}) {}", result.ask.answer, result.ask.detail, result.ask.bindings_text());
            for (_, skolem) in &result.skolems {
                println!("  {}: {}{}", skolem.symbol, skolem.describe(), skolem.source.as_ref().map_or(String::new(), |s| format!(", from {}", s)));
            }
        }
        "-v" => {
            let sigma = SigmaRs::new("sumo", &[], None, 30)?;
            let version = VampireQa::new(&args[1], &defaults, None).version(&sigma);
            println!("{}", version.unwrap_or_else(|| format!("{} --version did not run", args[1])));
        }
        _ => show_help(),
    }
    Ok(0)
}

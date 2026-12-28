//! Run test problems and report how each translation compares with the expected one (the
//! port of TestStatus.java): test files of sentences with expected ("=>"), wrong ("!>") and
//! answer ("?>") lines, statements for questions ("+") and earlier sentences of a discourse
//! ("&"); the template round trips of the selftest; each test's status and the reason; the
//! HTML page ([`crate::status_page`]) and a baseline file.
//!
//! Major items: [`Test`], [`Status`], [`Outcome`], [`read_tests`], [`selftest_cases`],
//! [`TestStatus`], [`status_command`]. Used by the status command.

use crate::answerer;
use crate::discourse::{self, Discourse};
use crate::grammar::Grammar;
use crate::jre::jfmt;
use crate::jre::jstr;
use crate::jre::regex;
use crate::jre::time::LocalDateTime;
use crate::kif_compare;
use crate::parser::{invented, ParseResult, Parser, TenseMode};
use crate::process_types::ProcessTypes;
use crate::progress;
use crate::questions::{self, Kind as QKind};
use crate::sigma_rs::SigmaRs;
use crate::sigma_sync;
use crate::vampire_qa::VampireQa;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

/// A test problem: where it is, its category and options, the sentence, the expected and
/// wrong translations, a note, whether another relation prints the same English, and the
/// statements, answers and discourse of a question or discourse test.
#[derive(Clone, Debug)]
pub struct Test {
    pub file: String,
    pub line: usize,
    pub category: String,
    pub options: String,
    pub sentence: String,
    pub expected: Vec<String>,
    pub note: Option<String>,
    pub shared_wording: bool,
    pub wrong: Vec<String>,
    pub facts: Vec<String>,
    pub answers: Vec<String>,
    pub discourse: Vec<String>,
}

impl Test {
    //=======================================
    /// A test with no statements, answers or discourse.
    #[allow(clippy::too_many_arguments)]
    pub fn simple(file: &str, line: usize, category: &str, options: &str, sentence: &str, expected: Vec<String>, note: Option<String>, shared_wording: bool) -> Test {
        Test {
            file: file.to_string(),
            line,
            category: category.to_string(),
            options: options.to_string(),
            sentence: sentence.to_string(),
            expected,
            note,
            shared_wording,
            wrong: Vec::new(),
            facts: Vec::new(),
            answers: Vec::new(),
            discourse: Vec::new(),
        }
    }

    //=======================================
    /// Whether the test is a question.
    ///
    /// Returns true if it is.
    pub fn question(&self) -> bool {
        !self.facts.is_empty() || !self.answers.is_empty() || (jstr::strip(&self.sentence).ends_with('?') && questions::rewrite(&self.sentence).kind != QKind::NotAQuestion)
    }
}

/// The status of a test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Ranked,
    Wrong,
    NoReading,
    ShouldFail,
    WrongAnswer,
    Timeout,
    Error,
    Unchecked,
}

/// The statuses, in order.
pub const STATUSES: [Status; 9] = [Status::Pass, Status::Ranked, Status::Wrong, Status::NoReading, Status::ShouldFail, Status::WrongAnswer, Status::Timeout, Status::Error, Status::Unchecked];

impl Status {
    //=======================================
    /// The status in words.
    ///
    /// Returns the label.
    pub fn label(&self) -> &'static str {
        match self {
            Status::Pass => "Pass",
            Status::Ranked => "Ranked lower",
            Status::Wrong => "Wrong translation",
            Status::NoReading => "No translation",
            Status::ShouldFail => "Should have no translation",
            Status::WrongAnswer => "Wrong answer",
            Status::Timeout => "Timed out",
            Status::Error => "Error",
            Status::Unchecked => "Unchecked",
        }
    }

    //=======================================
    /// The status's style on the page.
    ///
    /// Returns the CSS class.
    pub fn css(&self) -> &'static str {
        match self {
            Status::Pass => "pass",
            Status::Ranked => "warn",
            Status::Wrong | Status::NoReading | Status::ShouldFail | Status::WrongAnswer => "fail",
            Status::Timeout | Status::Error => "error",
            Status::Unchecked => "info",
        }
    }

    //=======================================
    /// The status's name (as the Java enum's).
    ///
    /// Returns the name.
    pub fn name(&self) -> &'static str {
        match self {
            Status::Pass => "PASS",
            Status::Ranked => "RANKED",
            Status::Wrong => "WRONG",
            Status::NoReading => "NO_READING",
            Status::ShouldFail => "SHOULD_FAIL",
            Status::WrongAnswer => "WRONG_ANSWER",
            Status::Timeout => "TIMEOUT",
            Status::Error => "ERROR",
            Status::Unchecked => "UNCHECKED",
        }
    }
}

/// A test's outcome: its status, time, readings, the reason, the sheet's rejections, the
/// expected reading's rank, the statements' translations, and the prover's answer.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub test: Test,
    pub status: Status,
    pub millis: f64,
    pub readings: Vec<ParseResult>,
    pub reason: String,
    pub rejections: Vec<String>,
    pub rank: usize,
    pub facts: Vec<(String, String)>,
    pub answer: Option<String>,
}

//=======================================
/// An outcome with no statements or answer.
fn outcome(test: &Test, status: Status, millis: f64, readings: Vec<ParseResult>, reason: &str, rejections: Vec<String>, rank: usize) -> Outcome {
    Outcome { test: test.clone(), status, millis, readings, reason: reason.to_string(), rejections, rank, facts: Vec::new(), answer: None }
}

// ------------------------------------------------------------------ test files

//=======================================
/// Read a test file.
///
/// * `file` - the file
///
/// Returns its tests, or an error message.
pub fn read_tests(file: &Path) -> Result<Vec<Test>, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {}", file.display(), e))?;
    let lines: Vec<&str> = text.lines().collect();
    let mut reader = TestFileReader::new(file);
    for index in 0..=lines.len() {
        let line = if index < lines.len() { jstr::strip(lines[index]).to_string() } else { "## end".to_string() };
        reader.line(&line, index + 1)?;
    }
    Ok(reader.out)
}

/// The state of reading a test file.
struct TestFileReader {
    file: String,
    out: Vec<Test>,
    category: String,
    options: String,
    note: Option<String>,
    sentence: Option<String>,
    sentence_line: usize,
    expected: Vec<String>,
    wrong: Vec<String>,
    facts: Vec<String>,
    answers: Vec<String>,
    discourse: Vec<String>,
}

impl TestFileReader {
    //=======================================
    /// A reader of a file.
    ///
    /// * `file` - the file
    ///
    /// Returns the reader.
    fn new(file: &Path) -> TestFileReader {
        TestFileReader {
            file: file.to_string_lossy().to_string(),
            out: Vec::new(),
            category: file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            options: String::new(),
            note: None,
            sentence: None,
            sentence_line: 0,
            expected: Vec::new(),
            wrong: Vec::new(),
            facts: Vec::new(),
            answers: Vec::new(),
            discourse: Vec::new(),
        }
    }

    //=======================================
    /// Read a line.
    ///
    /// * `raw` - the line, stripped
    /// * `number` - its number
    ///
    /// Returns nothing, or an error message.
    fn line(&mut self, raw: &str, number: usize) -> Result<(), String> {
        let expectation = raw.starts_with("=>") || raw.starts_with("!>") || raw.starts_with("?>");
        if self.sentence.is_some() && !expectation {
            self.finish_test();
        }
        if let Some(rest) = raw.strip_prefix("& ") {
            self.discourse.push(jstr::strip(rest).to_string());
            return Ok(());
        }
        if raw.starts_with("+ ") || raw == "+" {
            if raw.len() > 2 {
                self.facts.push(jstr::strip(&raw[2..]).to_string());
            }
            return Ok(());
        }
        if let Some(rest) = raw.strip_prefix("?>") {
            if self.sentence.is_none() {
                return Err(format!("{}:{}: ?> with no question before it", self.file, number));
            }
            self.answers.push(jstr::strip(rest).to_string());
            return Ok(());
        }
        if raw.is_empty() {
            return Ok(());
        }
        if let Some(rest) = raw.strip_prefix("## category:") {
            if !self.facts.is_empty() {
                return Err(format!("{}:{}: \"+\" statements with no question after them", self.file, number));
            }
            self.category = jstr::strip(rest).to_string();
            self.options = String::new();
            return Ok(());
        }
        if let Some(rest) = raw.strip_prefix("## options:") {
            self.options = jstr::strip(rest).to_string();
            return Ok(());
        }
        if let Some(rest) = raw.strip_prefix("# note:") {
            self.note = Some(jstr::strip(rest).to_string());
            return Ok(());
        }
        if raw.starts_with('#') {
            return Ok(());
        }
        if expectation {
            if self.sentence.is_none() {
                return Err(format!("{}:{}: {} with no sentence before it", self.file, number, &raw[..2]));
            }
            let value = jstr::strip(&raw[2..]).to_string();
            if raw.starts_with("!>") {
                self.wrong.push(value);
            } else {
                self.expected.push(value);
            }
            return Ok(());
        }
        self.sentence = Some(raw.to_string());
        self.sentence_line = number;
        Ok(())
    }

    //=======================================
    /// Finish the current test.
    fn finish_test(&mut self) {
        self.out.push(Test {
            file: self.file.clone(),
            line: self.sentence_line,
            category: self.category.clone(),
            options: self.options.clone(),
            sentence: self.sentence.take().unwrap_or_default(),
            expected: std::mem::take(&mut self.expected),
            note: self.note.take(),
            shared_wording: false,
            wrong: std::mem::take(&mut self.wrong),
            facts: std::mem::take(&mut self.facts),
            answers: std::mem::take(&mut self.answers),
            discourse: std::mem::take(&mut self.discourse),
        });
    }
}

//=======================================
/// The template round trips: English written from every template with known terms, and
/// the atom expected back.
///
/// * `grammar` - the grammar
///
/// Returns the tests.
pub fn selftest_cases(grammar: &Grammar) -> Vec<Test> {
    let mut out = Vec::new();
    let cases = crate::main_cmd::selftest_cases(grammar);
    for case in &cases {
        let shared = cases.iter().filter(|other| other.english == case.english).map(|other| other.relation.clone()).collect::<std::collections::HashSet<_>>().len() > 1;
        out.push(Test::simple("selftest", 0, "Template round trips (selftest)", "--tense ignore --strict --process-types none --no-type-check", &case.english, vec![case.expected.clone()], Some(format!("template of {}", case.relation)), shared));
    }
    out
}

// ------------------------------------------------------------------ running

/// The test runner: the grammar, the default sheet, the time limit, a parser for each set
/// of options, the sheets loaded, and sigma-rs for question tests.
pub struct TestStatus {
    grammar: Rc<Grammar>,
    default_sheet: Option<String>,
    timeout_secs: u64,
    parsers: HashMap<String, Parser>,
    sheets: HashMap<String, Option<Rc<ProcessTypes>>>,
    sigma: Option<SigmaRs>,
    prover_timeout: u64,
}

const READINGS: usize = 10;

//=======================================
/// The milliseconds since a start.
///
/// * `start` - the start
///
/// Returns the milliseconds.
fn ms(start: Instant) -> f64 {
    start.elapsed().as_nanos() as f64 / 1e6
}

impl TestStatus {
    //=======================================
    /// A runner.
    ///
    /// * `grammar` - the grammar
    /// * `default_sheet` - the default ProcessTypes sheet's file, or "none"
    /// * `timeout_secs` - the time limit of a test
    ///
    /// Returns the runner.
    pub fn new(grammar: Rc<Grammar>, default_sheet: Option<String>, timeout_secs: u64) -> TestStatus {
        TestStatus { grammar, default_sheet, timeout_secs, parsers: HashMap::new(), sheets: HashMap::new(), sigma: None, prover_timeout: 30 }
    }

    //=======================================
    /// The parser for a test's options (made once).
    ///
    /// * `options` - the options
    ///
    /// Returns the parser, or an error message.
    fn parser(&mut self, options: &str) -> Result<&mut Parser, String> {
        if !self.parsers.contains_key(options) {
            let args: Vec<String> = if jstr::is_blank(options) { Vec::new() } else { regex::split(jstr::trim(options), "\\s+") };
            let mut tense = TenseMode::Ignore;
            let mut clock = LocalDateTime { year: 2026, month: 11, day: 25, hour: 16, minute: 23, second: 0 };
            let (mut strict, mut named, mut type_check) = (false, false, true);
            let mut sheet = self.default_sheet.clone();
            let mut index = 0;
            while index < args.len() {
                let value = args.get(index + 1).cloned();
                match args[index].as_str() {
                    "--tense" => {
                        tense = TenseMode::of(&value.clone().unwrap_or_default()).ok_or_else(|| format!("--tense {}: use ignore, now or clock", &value.clone().unwrap_or_default()))?;
                        index += 1;
                    }
                    "--now" => {
                        clock = LocalDateTime::parse(&value.clone().unwrap_or_default())?;
                        index += 1;
                    }
                    "--strict" => strict = true,
                    "--named-individuals" => named = true,
                    "--no-type-check" => type_check = false,
                    "--process-types" => {
                        sheet = value.clone();
                        index += 1;
                    }
                    other => return Err(format!("unknown test option {}", other)),
                }
                index += 1;
            }
            let mut types = None;
            if let Some(sheet) = sheet.filter(|s| !jstr::eq_ignore_case(s, "none")) {
                if !self.sheets.contains_key(&sheet) {
                    let loaded = Rc::new(ProcessTypes::load(Path::new(&sheet))?);
                    self.sheets.insert(sheet.clone(), Some(loaded));
                }
                types = self.sheets[&sheet].clone();
            }
            let mut parser = Parser::new(self.grammar.clone());
            parser.allow_unknown_terms(!strict).max_results(READINGS).tense_mode(tense).clock(Some(clock)).process_types(types).named_individuals(named).type_check(type_check);
            self.parsers.insert(options.to_string(), parser);
        }
        Ok(self.parsers.get_mut(options).unwrap())
    }

    //=======================================
    /// Run a test.
    ///
    /// * `test` - the test
    ///
    /// Returns its outcome.
    pub fn run(&mut self, test: &Test) -> Outcome {
        if let Err(error) = self.parser(&test.options) {
            return outcome(test, Status::Error, 0.0, Vec::new(), &format!("bad options: {}", error), Vec::new(), 0);
        }
        if !test.discourse.is_empty() {
            return self.run_discourse(test);
        }
        if test.question() {
            return self.run_question(test);
        }
        let start = Instant::now();
        let parser = self.parsers.get_mut(&test.options).unwrap();
        let results = parser.parse(&test.sentence);
        let rejections = parser.rejections();
        if start.elapsed().as_secs() >= self.timeout_secs {
            self.parsers.remove(&test.options);
            return outcome(test, Status::Timeout, self.timeout_secs as f64 * 1000.0, Vec::new(), &format!("no answer within {} s", self.timeout_secs), Vec::new(), 0);
        }
        let millis = ms(start);
        let parser = self.parsers.get(&test.options).unwrap();
        judge(test, results, rejections, millis, parser)
    }

    //=======================================
    /// Whether work took longer than the time limit (and then forget the parser, as Java
    /// does after a timed-out parse).
    ///
    /// * `test` - the test
    /// * `start` - when the work started
    ///
    /// Returns true if it did.
    fn too_long(&mut self, test: &Test, start: Instant) -> bool {
        if start.elapsed().as_secs() >= self.timeout_secs {
            self.parsers.remove(&test.options);
            return true;
        }
        false
    }

    //=======================================
    /// Run a question test: translate its statements, read the question, judge the
    /// conjecture, and ask the prover.
    ///
    /// * `test` - the test
    ///
    /// Returns its outcome.
    fn run_question(&mut self, test: &Test) -> Outcome {
        let start = Instant::now();
        let mut facts: Vec<(String, String)> = Vec::new();
        let rewrite = questions::rewrite(&test.sentence);
        let with_facts = |status: Status, millis: f64, readings: Vec<ParseResult>, reason: &str, facts: &[(String, String)]| Outcome { facts: facts.to_vec(), ..outcome(test, status, millis, readings, reason, Vec::new(), 0) };
        for form in &test.facts {
            let piece = Instant::now();
            let results = self.parsers.get_mut(&test.options).unwrap().parse(form);
            if self.too_long(test, piece) {
                return with_facts(Status::Timeout, ms(start), Vec::new(), &format!("translating the statement \"{}\" took longer than {} s", form, self.timeout_secs), &facts);
            }
            let Some(best) = results.first() else {
                return with_facts(Status::NoReading, ms(start), Vec::new(), &format!("The statement \"{}\" has no translation, so the question cannot be answered from it.", form), &facts);
            };
            facts.push((form.clone(), best.kif.clone()));
        }
        if rewrite.kind == QKind::Unsupported || rewrite.kind == QKind::NotAQuestion {
            let reason = if rewrite.kind == QKind::Unsupported { rewrite.message.clone().unwrap_or_default() } else { "This is not read as a question.".to_string() };
            return with_facts(Status::NoReading, ms(start), Vec::new(), &reason, &facts);
        }
        let piece = Instant::now();
        let readings = questions::readings(self.parsers.get_mut(&test.options).unwrap(), &rewrite, 3);
        if self.too_long(test, piece) {
            return with_facts(Status::Timeout, ms(start), Vec::new(), &format!("reading the question took longer than {} s", self.timeout_secs), &facts);
        }
        let parser = self.parsers.get(&test.options).unwrap();
        let conj: Vec<ParseResult> = readings.iter().map(|r| ParseResult::new(questions::conjecture(parser, &rewrite, &r.result.kif), r.result.score, r.result.unknown_terms.clone())).collect();
        if conj.is_empty() {
            let unknown = parser.unknown_words();
            let reason = format!("No statement form of the question has a reading{}", if unknown.is_empty() { ".".to_string() } else { format!("; not in the lexicon: {}.", unknown.join(", ")) });
            return with_facts(Status::NoReading, ms(start), conj, &reason, &facts);
        }
        let (status, rank, why) = judge_conjecture(test, &conj);
        self.answer_question(test, &rewrite, &readings, conj, facts, status, rank, why, start)
    }

    //=======================================
    /// Ask the prover a question test's question and judge the answer.
    #[allow(clippy::too_many_arguments)]
    fn answer_question(&mut self, test: &Test, rewrite: &questions::Rewrite, readings: &[questions::Reading], conj: Vec<ParseResult>, facts: Vec<(String, String)>, status: Status, rank: usize, mut why: String, start: Instant) -> Outcome {
        let make = |status: Status, reason: &str, rank: usize, answer: Option<String>, conj: Vec<ParseResult>| Outcome { test: test.clone(), status, millis: ms(start), readings: conj, reason: reason.to_string(), rejections: Vec::new(), rank, facts: facts.clone(), answer };
        if test.answers.is_empty() {
            if test.expected.is_empty() {
                return make(Status::Unchecked, "no expected conjecture or answer given", 0, None, conj);
            }
            return make(status, jstr::strip(&why), rank, None, conj);
        }
        let Some(sigma) = &self.sigma else {
            why.push_str("The answer was not checked: give status --sigma PATH (and --sigma-db DIR) to ask sigma-rs's prover, or --sigma tools/mock_sigma.py for the toy prover.");
            return make(if status == Status::Pass { Status::Unchecked } else { status }, jstr::strip(&why), rank, None, conj);
        };
        let parser = self.parsers.get(&test.options).unwrap();
        let mut kb = None;
        if !facts.is_empty() {
            let file = std::env::temp_dir().join(format!("nl2kif-test-{}-{}.kif", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
            if let Err(error) = answerer::write_facts(&file, &facts) {
                return make(Status::Error, &format!("could not write the statements: {}", error), rank, None, conj);
            }
            kb = Some(file);
        }
        let answer = answerer::answer(sigma, rewrite, &answerer::asks(parser, rewrite, readings), &facts, kb.as_deref(), self.prover_timeout, None);
        if let Some(file) = &kb {
            let _ = std::fs::remove_file(file);
        }
        let right = test.answers.iter().any(|expr| answerer::same_answer(expr, &answer.text));
        if answer.kind == answerer::Kind::Error {
            return make(Status::Error, &format!("{}{}", why, answer.detail), rank, Some(answer.text.clone()), conj);
        }
        if answer.kind == answerer::Kind::Timeout && !right {
            return make(Status::Timeout, &format!("{}No answer: {}.", why, answer.detail), rank, Some(answer.text.clone()), conj);
        }
        if !right {
            why.push_str(&format!(
                "Expected the answer {}; the prover's answer is \"{}\"{}",
                test.answers.iter().map(|item| format!("\"{}\"", item)).collect::<Vec<_>>().join(" or "),
                answer.text,
                if answer.proved() { format!(" (proved from \"{}\").", answer.reading.clone().unwrap_or_default()) } else { format!(" ({}).", answer.detail) }
            ));
            return make(if status == Status::Wrong { Status::Wrong } else { Status::WrongAnswer }, jstr::strip(&why), rank, Some(answer.text.clone()), conj);
        }
        if answer.proved() && status != Status::Wrong {
            why.push_str(&format!("Answered from \"{}\".", answer.reading.clone().unwrap_or_default()));
        }
        make(status, jstr::strip(&why), rank, Some(answer.text.clone()), conj)
    }

    //=======================================
    /// Run a discourse test: translate the earlier sentences into a discourse, resolve the
    /// last sentence's references, and judge its translation.
    ///
    /// * `test` - the test
    ///
    /// Returns its outcome.
    fn run_discourse(&mut self, test: &Test) -> Outcome {
        let start = Instant::now();
        let mut discourse = Discourse::new(self.grammar.clone());
        let mut facts: Vec<(String, String)> = Vec::new();
        let with_facts = |status: Status, reason: &str, facts: &[(String, String)]| Outcome { facts: facts.to_vec(), ..outcome(test, status, ms(start), Vec::new(), reason, Vec::new(), 0) };
        for (count, earlier) in test.discourse.iter().enumerate() {
            let piece = Instant::now();
            let parser = self.parsers.get_mut(&test.options).unwrap();
            let results = parser.parse(earlier);
            let tense = discourse::tense_of(earlier, parser);
            if self.too_long(test, piece) || results.is_empty() {
                return with_facts(Status::NoReading, &format!("The earlier sentence \"{}\" has no translation.", earlier), &facts);
            }
            facts.push((earlier.clone(), results[0].kif.clone()));
            let parser = self.parsers.get(&test.options).unwrap();
            discourse.add(count + 1, earlier, &results[0].kif, &results[0].heads, &tense, parser, &[]);
        }
        let piece = Instant::now();
        let parser = self.parsers.get_mut(&test.options).unwrap();
        let tense = discourse::tense_of(&test.sentence, parser);
        let rewrite = discourse.resolve(&test.sentence, parser, &tense);
        if self.too_long(test, piece) {
            return with_facts(Status::NoReading, &format!("The earlier sentence \"{}\" has no translation.", test.sentence), &facts);
        }
        let text = rewrite.as_ref().map_or(test.sentence.clone(), |r| r.sentence.clone());
        let piece = Instant::now();
        let parser = self.parsers.get_mut(&test.options).unwrap();
        let mut results = parser.parse(&text);
        let rejections = parser.rejections();
        if self.too_long(test, piece) {
            return with_facts(Status::Timeout, "timed out", &facts);
        }
        if let Some(rewrite) = &rewrite {
            results = discourse::keeping(results, &rewrite.resolutions, &discourse);
            results = results.into_iter().filter_map(|result| discourse.apply_possessives(&result.kif, &rewrite.resolutions).map(|kif| ParseResult::new(kif, result.score, result.unknown_terms.clone()))).collect();
        }
        let parser = self.parsers.get(&test.options).unwrap();
        let judged = judge(test, results, rejections, ms(start), parser);
        let how = match &rewrite {
            None => "No pronoun was resolved.".to_string(),
            Some(rewrite) => {
                let parts: Vec<String> = rewrite.resolutions.iter().map(|r| format!("{} = {}", r.pronoun, discourse.referent(r.referent).phrase())).collect();
                format!("Read as \"{}\"{}.", text, if parts.is_empty() { String::new() } else { format!(" ({})", parts.join(", ")) })
            }
        };
        Outcome { reason: jstr::strip(&format!("{} {}", how, judged.reason)).to_string(), facts, ..judged }
    }

    //=======================================
    /// Set up sigma-rs (and Vampire) for question tests. Side effect: may exit.
    ///
    /// * `options` - the status options
    ///
    /// Returns nothing, or an error message.
    fn set_up_prover(&mut self, options: &mut Options) -> Result<(), String> {
        let backend = match &options.prover {
            None => None,
            Some(prover) => match SigmaRs::backend_name(prover) {
                Ok(name) => Some(name),
                Err(error) => {
                    eprintln!("error: {}", error);
                    std::process::exit(2);
                }
            },
        };
        let exe = options.sigma_exe.clone().unwrap();
        sigma_sync::ensure_or_exit(&exe, &options.sigma_args, &self.grammar);
        options.sigma_args.extend(SigmaRs::project_files(&self.grammar, &options.grammar_file));
        let mut sigma = SigmaRs::new(&exe, &options.sigma_args, backend.as_deref(), options.prover_timeout)?;
        let Some(version) = sigma.version() else {
            eprintln!("error: '{} --version' did not run; question answers need sigma-rs", exe);
            std::process::exit(1);
        };
        eprintln!("answering question tests with {} ({})", version, sigma.describe());
        let types = self.parser("")?.types();
        VampireQa::configure(&mut sigma, options.vampire_path.as_deref(), options.vampire_options.as_deref(), options.no_vampire_qa, backend.as_deref(), types);
        self.sigma = Some(sigma);
        Ok(())
    }

    //=======================================
    /// Run the tests, logging each.
    ///
    /// * `tests` - the tests
    ///
    /// Returns their outcomes.
    fn run_all(&mut self, tests: &[Test]) -> Vec<Outcome> {
        let mut outcomes = Vec::new();
        let task = progress::start(&format!("running {} tests", tests.len()));
        for (count, test) in tests.iter().enumerate() {
            task.update(&format!("{}/{}: {}", count + 1, tests.len(), crate::main_cmd::abbreviate(&test.sentence, 40)));
            let result = self.run(test);
            progress::log(
                if result.status == Status::Pass { 2 } else { 1 },
                &format!("{:<26} {:>7}  {}{}", result.status.label(), crate::status_page::ms(result.millis), test.sentence, if jstr::is_blank(&result.reason) || result.status == Status::Pass { String::new() } else { format!("  -- {}", result.reason) }),
            );
            if progress::verbosity() >= 3 {
                crate::main_cmd::report_readings(&result.readings, &result.rejections);
            }
            outcomes.push(result);
            if (count + 1) % 100 == 0 || count + 1 == tests.len() {
                progress::log(0, &format!("  {}/{} tests", count + 1, tests.len()));
            }
        }
        drop(task);
        outcomes
    }
}

//=======================================
/// Judge a test's readings.
fn judge(test: &Test, results: Vec<ParseResult>, rejections: Vec<String>, millis: f64, parser: &Parser) -> Outcome {
    if test.expected.is_empty() {
        return judge_unexpected(test, results, rejections, millis);
    }
    let expect_none = test.expected.len() == 1 && test.expected[0] == "(none)";
    if expect_none {
        if results.is_empty() {
            return outcome(test, Status::Pass, millis, results, "", rejections, 0);
        }
        let mut why = String::from("A translation was produced where none should be.");
        if !rejections.is_empty() {
            why.push_str(&format!(" The ProcessTypes sheet rejected {}{}, but another reading was still accepted.", rejections.len(), if rejections.len() == 1 { " interpretation" } else { " interpretations" }));
        }
        return outcome(test, Status::ShouldFail, millis, results, &why, rejections, 0);
    }
    if results.is_empty() {
        let unknown = parser.unknown_words();
        let mut why = if unknown.is_empty() { "Every word is in the lexicon, but no template, copula, event clause or connective pattern covers the sentence.".to_string() } else { format!("Not in the lexicon: {}.", unknown.join(", ")) };
        if !rejections.is_empty() {
            why.push_str(&format!(" The ProcessTypes sheet also rejected {} interpretation(s).", rejections.len()));
        }
        return outcome(test, Status::NoReading, millis, results, &why, rejections, 0);
    }
    judge_readings(test, results, rejections, millis)
}

//=======================================
/// Judge a test with no expected translation (only wrong ones, or none).
fn judge_unexpected(test: &Test, results: Vec<ParseResult>, rejections: Vec<String>, millis: f64) -> Outcome {
    if let Some(top) = results.first() {
        for wrong in &test.wrong {
            if kif_compare::equivalent(wrong, &top.kif) {
                return outcome(test, Status::Wrong, millis, results, "This translation was marked wrong (a \"!>\" line), and no correct translation is recorded.", rejections, 0);
            }
        }
    }
    let why = if results.is_empty() {
        "no translation"
    } else if test.wrong.is_empty() {
        "no expected translation given"
    } else {
        "no expected translation given; the translation differs from the one(s) marked wrong"
    };
    outcome(test, Status::Unchecked, millis, results, why, rejections, 0)
}

//=======================================
/// Judge readings against the expected translations: the rank of the first that matches.
fn judge_readings(test: &Test, results: Vec<ParseResult>, rejections: Vec<String>, millis: f64) -> Outcome {
    let mut rank = 0;
    let mut matched = None;
    'outer: for (index, result) in results.iter().enumerate() {
        for expr in &test.expected {
            if kif_compare::equivalent(expr, &result.kif) {
                rank = index + 1;
                matched = Some(expr.clone());
                break 'outer;
            }
        }
    }
    let top = &results[0];
    if rank == 1 || (rank > 1 && results[rank - 1].score == top.score) {
        let why = if rank > 1 || (results.len() > 1 && results[1].score == top.score) {
            format!("Tied with another reading of equal score{}", if test.shared_wording { " (another relation prints the same English)." } else { "." })
        } else {
            String::new()
        };
        return outcome(test, Status::Pass, millis, results, &why, rejections, rank);
    }
    if rank > 1 {
        let mut why = format!(
            "The expected translation is reading {} (score {}); the translator preferred one scoring {}. {}",
            rank,
            jfmt::fixed(results[rank - 1].score, 1),
            jfmt::fixed(top.score, 1),
            describe(matched.as_deref().unwrap_or(""), &top.kif)
        );
        if test.shared_wording {
            why.push_str(" Another relation prints the same English.");
        }
        return outcome(test, Status::Ranked, millis, results, &why, rejections, rank);
    }
    let best = &test.expected[0];
    let mut why = format!("The expected translation is not among the {}{} found. ", results.len(), if results.len() == 1 { " reading" } else { " readings" });
    why.push_str(&describe(best, &top.kif));
    let made_up = invented(top);
    if !made_up.is_empty() {
        why.push_str(&format!(" The top reading invents new terms: {}.", made_up.join(", ")));
    }
    if !rejections.is_empty() {
        why.push_str(&format!(" The ProcessTypes sheet rejected {}{}", rejections.len(), if rejections.len() == 1 { " interpretation." } else { " interpretations." }));
    }
    outcome(test, Status::Wrong, millis, results, &why, rejections, 0)
}

//=======================================
/// Judge a question's conjectures against the expected one.
///
/// * `test` - the test
/// * `conj` - the conjectures
///
/// Returns (status, rank, reason so far).
fn judge_conjecture(test: &Test, conj: &[ParseResult]) -> (Status, usize, String) {
    let mut status = Status::Pass;
    let mut rank = 0;
    let mut why = String::new();
    if test.expected.is_empty() {
        return (status, rank, why);
    }
    'outer: for (index, reading) in conj.iter().enumerate() {
        for expr in &test.expected {
            if kif_compare::equivalent(expr, &reading.kif) {
                rank = index + 1;
                break 'outer;
            }
        }
    }
    if rank == 0 {
        status = Status::Wrong;
        why.push_str(&format!("The expected conjecture is not among the {} readings of the question. {} ", conj.len(), describe(&test.expected[0], &conj[0].kif)));
    } else if rank > 1 {
        status = Status::Ranked;
        why.push_str(&format!("The expected conjecture is reading {} of the question (the prover tries them in order). ", rank));
    }
    (status, rank, why)
}

//=======================================
/// How a translation differs from the expected one.
///
/// * `expected` - the expected translation
/// * `got` - the translation
///
/// Returns the difference in words.
fn describe(expected: &str, got: &str) -> String {
    let (missing, extra) = match kif_compare::difference(expected, got) {
        Ok(diff) => diff,
        Err(error) => return format!("(The expected translation does not parse as KIF: {})", error),
    };
    if missing.is_empty() && extra.is_empty() {
        return "It has the same statements, arranged differently (quantifier scope, grouping or variable sharing).".to_string();
    }
    let mut out = String::new();
    if !missing.is_empty() {
        out.push_str(&format!("Missing: {}. ", missing.join(" ")));
    }
    if !extra.is_empty() {
        out.push_str(&format!("Instead: {}.", extra.join(" ")));
    }
    jstr::strip(&out).to_string()
}

// ------------------------------------------------------------------ command

/// The status command's options.
pub struct Options {
    grammar_file: PathBuf,
    files: Vec<PathBuf>,
    out: PathBuf,
    baseline: Option<PathBuf>,
    selftest: bool,
    no_vampire_qa: bool,
    timeout: u64,
    prover_timeout: u64,
    sheet_arg: Option<String>,
    sigma_exe: Option<String>,
    prover: Option<String>,
    vampire_path: Option<String>,
    vampire_options: Option<String>,
    sigma_args: Vec<String>,
}

//=======================================
/// The status command: run the tests, write the page (and a baseline), print the counts.
///
/// * `args` - the arguments (the first is the command's name)
///
/// Returns the exit status, or an error message.
pub fn status_command(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 {
        eprintln!("usage: status GRAMMAR [TESTFILE...] [-o status.html] [--selftest] [--timeout S] [--process-types FILE|none] [--baseline OUT] [--sigma PATH [--sigma-db DIR] [--prover NAME] [--prover-timeout S]]");
        return Ok(2);
    }
    let mut options = parse_options(args)?;
    let load_start = Instant::now();
    let grammar = Rc::new(crate::main_cmd::load_grammar(&options.grammar_file)?);
    let load_ms = ms(load_start);
    let default_sheet = crate::main_cmd::load_process_types(options.sheet_arg.as_deref(), &options.grammar_file)?;
    let sheet = default_sheet.as_ref().map_or("none".to_string(), |s| s.file.to_string_lossy().to_string());
    let mut tests = Vec::new();
    for path in &options.files {
        tests.extend(read_tests(path)?);
    }
    if options.selftest {
        tests.extend(selftest_cases(&grammar));
    }
    if tests.is_empty() {
        eprintln!("no tests: give a test file, or --selftest");
        return Ok(2);
    }
    let mut runner = TestStatus::new(grammar, Some(sheet.clone()), options.timeout);
    runner.prover_timeout = options.prover_timeout;
    runner.sheets.insert(sheet.clone(), default_sheet.map(Rc::new));
    if options.sigma_exe.is_some() {
        runner.set_up_prover(&mut options)?;
    } else if tests.iter().any(|t| !t.answers.is_empty()) {
        eprintln!("note: answers of question tests are not checked without --sigma PATH (they are reported unchecked)");
    }
    // warm up the grammar's caches, so the first test's time is not mostly start-up
    if let Ok(parser) = runner.parser("") {
        parser.parse("A man walks to a store.");
    }
    let run_start = Instant::now();
    let outcomes = runner.run_all(&tests);
    let run_ms = ms(run_start);
    report(&outcomes, &options, &sheet, load_ms, run_ms)?;
    Ok(0)
}

//=======================================
/// Read the status command's options.
///
/// * `args` - the arguments
///
/// Returns the options, or an error message.
fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        grammar_file: PathBuf::from(&args[1]),
        files: Vec::new(),
        out: PathBuf::from("status.html"),
        baseline: None,
        selftest: false,
        no_vampire_qa: false,
        timeout: 60,
        prover_timeout: 30,
        sheet_arg: None,
        sigma_exe: None,
        prover: None,
        vampire_path: None,
        vampire_options: None,
        sigma_args: Vec::new(),
    };
    let mut index = 2;
    let value = |index: usize| -> Result<String, String> { args.get(index + 1).cloned().ok_or_else(|| format!("{} needs a value", args[index])) };
    let number = |text: String| -> Result<u64, String> { text.parse::<u64>().map_err(|_| format!("For input string: \"{}\"", text)) };
    while index < args.len() {
        match args[index].as_str() {
            "-o" => {
                options.out = PathBuf::from(value(index)?);
                index += 1;
            }
            "--selftest" => options.selftest = true,
            "--timeout" => {
                options.timeout = number(value(index)?)?;
                index += 1;
            }
            "--process-types" => {
                options.sheet_arg = Some(value(index)?);
                index += 1;
            }
            "--baseline" => {
                options.baseline = Some(PathBuf::from(value(index)?));
                index += 1;
            }
            "--sigma" => {
                options.sigma_exe = Some(value(index)?);
                index += 1;
            }
            "--sigma-db" => {
                options.sigma_args.push("--db".to_string());
                options.sigma_args.push(value(index)?);
                index += 1;
            }
            "--sigma-arg" => {
                options.sigma_args.push(value(index)?);
                index += 1;
            }
            "--prover" => {
                options.prover = Some(value(index)?);
                index += 1;
            }
            "--prover-timeout" => {
                options.prover_timeout = number(value(index)?)?;
                index += 1;
            }
            "--vampire" => {
                options.vampire_path = Some(value(index)?);
                index += 1;
            }
            "--vampire-options" => {
                options.vampire_options = Some(value(index)?);
                index += 1;
            }
            "--no-vampire-qa" => options.no_vampire_qa = true,
            other => options.files.push(PathBuf::from(other)),
        }
        index += 1;
    }
    if options.files.is_empty() {
        let mut standard = Path::new("tests").join("nl2kif-tests.txt");
        if !standard.exists() {
            if let Some(parent) = crate::kb_files::absolute(&options.grammar_file).parent() {
                standard = parent.join("tests/nl2kif-tests.txt");
            }
        }
        if standard.exists() {
            options.files.push(standard);
        }
    }
    Ok(options)
}

//=======================================
/// Write the page (and the baseline), and print the counts by status.
fn report(outcomes: &[Outcome], options: &Options, sheet: &str, load_ms: f64, run_ms: f64) -> Result<(), String> {
    std::fs::write(&options.out, crate::status_page::html(outcomes, &options.grammar_file, sheet, &options.files, load_ms, run_ms)).map_err(|e| format!("{}: {}", options.out.display(), e))?;
    println!("status page written to {}", options.out.display());
    for status in STATUSES {
        let count = outcomes.iter().filter(|o| o.status == status).count();
        if count > 0 {
            println!("  {:<28} {}", status.label(), count);
        }
    }
    if let Some(baseline) = &options.baseline {
        write_baseline(baseline, outcomes)?;
        println!("baseline written to {}", baseline.display());
    }
    Ok(())
}

//=======================================
/// Write the current translations as a test file.
///
/// * `file` - the file
/// * `outcomes` - the outcomes
///
/// Returns nothing, or an error message.
fn write_baseline(file: &Path, outcomes: &[Outcome]) -> Result<(), String> {
    let mut text = format!("# NL2KIF tests: baseline of current translations, {}\n", LocalDateTime::now());
    let mut category: Option<&str> = None;
    let mut options: Option<&str> = None;
    for result in outcomes {
        let test = &result.test;
        if category != Some(test.category.as_str()) || options != Some(test.options.as_str()) {
            text.push_str(&format!("\n## category: {}\n", test.category));
            if !jstr::is_blank(&test.options) {
                text.push_str(&format!("## options: {}\n", test.options));
            }
            category = Some(&test.category);
            options = Some(&test.options);
        }
        if let Some(note) = &test.note {
            text.push_str(&format!("# note: {}\n", note));
        }
        for form in &test.facts {
            text.push_str(&format!("+ {}\n", form));
        }
        text.push_str(&format!("{}\n", test.sentence));
        text.push_str(&format!("=> {}\n", result.readings.first().map_or("(none)".to_string(), |r| r.kif.clone())));
        match &result.answer {
            Some(answer) => text.push_str(&format!("?> {}\n", answer)),
            None => {
                for answer in &test.answers {
                    text.push_str(&format!("?> {}\n", answer));
                }
            }
        }
    }
    std::fs::write(file, text).map_err(|e| format!("{}: {}", file.display(), e))
}

//=======================================
/// Two made-up outcomes, for the demonstration page.
///
/// Returns them.
pub fn demo_outcomes() -> Vec<Outcome> {
    let pass = Test::simple("demo", 1, "Demonstration", "", "A man walks.", vec!["(exists (?M ?W) (and (instance ?M Man) (instance ?W Walking) (agent ?W ?M)))".to_string()], None, false);
    let fail = Test::simple("demo", 3, "Demonstration", "", "The glorp flies.", vec!["(exists (?G) (instance ?G Glorp))".to_string()], Some("an unknown word".to_string()), false);
    let reading = ParseResult::new(pass.expected[0].clone(), 3.0, Vec::new());
    vec![outcome(&pass, Status::Pass, 12.5, vec![reading], "", Vec::new(), 1), outcome(&fail, Status::NoReading, 4.0, Vec::new(), "Not in the lexicon: glorp.", Vec::new(), 0)]
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("TestStatus class: run test problems and report how each translation compares with the expected one");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  r <testfile> - read a test file and print its tests, one per line");
    println!("  t <grammar> \"<sentence>\" \"<expected formula>\" - run one test and print the outcome");
    println!("  s <grammar> [testfile...] [status options] - the status command: run the tests and write");
    println!("      status.html (options: -o FILE, --selftest, --timeout S, --process-types FILE|none,");
    println!("      --baseline OUT, --sigma PATH, --sigma-db DIR, --prover NAME, --prover-timeout S)");
}

//=======================================
/// The command line: read a test file, run one test, or the status command.
///
/// * `args` - the arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    match args[0].as_str() {
        "-r" => {
            for test in read_tests(Path::new(&args[1]))? {
                println!("{}\t{}\t{}{}", test.line, test.category, test.sentence, test.expected.first().map_or(String::new(), |e| format!("\t=> {}", e)));
            }
        }
        "-t" => {
            if args.len() < 4 {
                show_help();
                return Ok(0);
            }
            let grammar = Rc::new(crate::main_cmd::load_grammar(Path::new(&args[1]))?);
            let mut runner = TestStatus::new(grammar, None, 60);
            let result = runner.run(&Test::simple("command line", 0, "command line", "", &args[2], vec![args[3].clone()], None, false));
            println!("{}{}", result.status.label(), if jstr::is_blank(&result.reason) { String::new() } else { format!(": {}", result.reason) });
            if let Some(top) = result.readings.first() {
                println!("  {}", top.kif);
            }
        }
        "-s" => {
            let mut command = args.to_vec();
            command[0] = "status".to_string();
            return status_command(&command);
        }
        _ => show_help(),
    }
    Ok(0)
}

//! The translate command (the port of Main.translate and its helpers): translate English
//! sentences (arguments or standard input) to SUO-KIF, optionally simplifying with a
//! language model, validating readings with sigma-rs, checking them for contradictions,
//! answering questions from the session's statements, writing a .kif file, a log of
//! rejected interpretations, and the transcript of the user's verdicts.
//!
//! Major items: [`translate`], [`Translator`], [`sigma_problems`]. Used by the command line.

use crate::answerer;
use crate::discourse::{self, Discourse};
use crate::frontier;
use crate::grammar::Grammar;
use crate::jre::jstr;
use crate::jre::regex;
use crate::jre::time::LocalDateTime;
use crate::kif_out::KifOut;
use crate::kif_reader::KifReader;
use crate::llm_client;
use crate::main_cmd::{self, abbreviate, load_process_types, report_readings};
use crate::parser::{ParseResult, Parser, TenseMode};
use crate::process_types::ProcessTypes;
use crate::progress;
use crate::questions::{self, Kind as QKind, Reading, Rewrite};
use crate::sigma_rs::{SigmaRs, Validation, Verdict};
use crate::sigma_sync;
use crate::simplifier::{self, Mode, Simplifier};
use crate::transcript::{self, Asker, Judgement, Transcript};
use crate::vampire_qa::VampireQa;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

/// The translate command's options.
struct Options {
    count: usize,
    strict: bool,
    named: bool,
    no_type_check: bool,
    drop_modifiers: bool,
    discourse: bool,
    first_patient: usize,
    no_vampire_qa: bool,
    ask: bool,
    kif_out_file: Option<PathBuf>,
    log_file: PathBuf,
    llm_prompt: Option<PathBuf>,
    transcript_file: Option<PathBuf>,
    kif_source: Option<String>,
    vampire_path: Option<String>,
    vampire_options: Option<String>,
    process_types_arg: Option<String>,
    tense: TenseMode,
    clock: Option<LocalDateTime>,
    llm_spec: Option<String>,
    llm_url: Option<String>,
    sigma_exe: String,
    prover: Option<String>,
    simplify: Mode,
    llm_attempts: usize,
    llm_timeout: u64,
    frontier: frontier::Settings,
    sigma_args: Vec<String>,
    sentences: Vec<String>,
    validate: bool,
    check_consistency: bool,
    candidates: usize,
    prover_timeout: u64,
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
/// Read the translate command's options. Side effect: -t adds terms to the grammar.
///
/// * `args` - the arguments
/// * `grammar` - the grammar
///
/// Returns the options, or an error message.
fn parse_options(args: &[String], grammar: &mut Grammar) -> Result<Options, String> {
    let mut options = Options {
        count: 1,
        strict: false,
        named: false,
        no_type_check: false,
        drop_modifiers: false,
        discourse: false,
        first_patient: 1,
        no_vampire_qa: false,
        ask: true,
        kif_out_file: None,
        log_file: PathBuf::from("translation.log"),
        llm_prompt: None,
        transcript_file: Some(transcript::default_file()),
        kif_source: None,
        vampire_path: None,
        vampire_options: None,
        process_types_arg: None,
        tense: TenseMode::Ignore,
        clock: None,
        llm_spec: None,
        llm_url: None,
        sigma_exe: "sumo".to_string(),
        prover: None,
        simplify: Mode::Auto,
        llm_attempts: 3,
        llm_timeout: 120,
        frontier: frontier::Settings::default(),
        sigma_args: Vec::new(),
        sentences: Vec::new(),
        validate: false,
        check_consistency: false,
        candidates: 5,
        prover_timeout: 30,
    };
    let number = |text: &str| -> Result<u64, String> { text.parse::<u64>().map_err(|_| format!("For input string: \"{}\"", text)) };
    let mut index = 2;
    while index < args.len() {
        let words = llm_option(&mut options, args, index)?;
        if words > 0 {
            index += words;
            continue;
        }
        let value = || -> Result<String, String> { args.get(index + 1).cloned().ok_or_else(|| format!("Index {} out of bounds for length {}", index + 1, args.len())) };
        let mut takes = true;
        match args[index].as_str() {
            "-t" => {
                let mut reader = KifReader::new(main_cmd::english);
                for path in main_cmd::kif_files(&[value()?])? {
                    reader.read(&path)?;
                }
                for warning in &reader.warnings {
                    eprintln!("warning: {}", warning);
                }
                grammar.add_all(&reader);
                grammar.add_default_phrases();
                grammar.prefer_term_formats();
            }
            "-n" => options.count = number(&value()?)? as usize,
            "--vampire" => options.vampire_path = Some(value()?),
            "--vampire-options" => options.vampire_options = Some(value()?),
            "--tense" => {
                let text = value()?;
                options.tense = TenseMode::of(&text).ok_or_else(|| format!("--tense {}: use ignore, now or clock", &text))?;
            }
            "--now" => options.clock = Some(LocalDateTime::parse(&value()?)?),
            "--process-types" => options.process_types_arg = Some(value()?),
            "--log" => options.log_file = PathBuf::from(value()?),
            "--kif-out" => options.kif_out_file = Some(PathBuf::from(value()?)),
            "--source" => options.kif_source = Some(value()?),
            "--validate-candidates" => options.candidates = number(&value()?)? as usize,
            "--prover" => options.prover = Some(value()?),
            "--prover-timeout" => options.prover_timeout = number(&value()?)?,
            "--sigma" => options.sigma_exe = value()?,
            "--sigma-db" => {
                options.sigma_args.push("--db".to_string());
                options.sigma_args.push(value()?);
            }
            "--sigma-arg" => options.sigma_args.push(value()?),
            "--transcript" => options.transcript_file = Some(PathBuf::from(value()?)),
            "--first-patient" => options.first_patient = number(&value()?)? as usize,
            _ => {
                takes = false;
                match args[index].as_str() {
                    "--strict" => options.strict = true,
                    "--no-type-check" => options.no_type_check = true,
                    "--drop-modifiers" => options.drop_modifiers = true,
                    "--discourse" => options.discourse = true,
                    "--named-individuals" => options.named = true,
                    "--no-vampire-qa" => options.no_vampire_qa = true,
                    "--validate" => options.validate = true,
                    "--check-consistency" => options.check_consistency = true,
                    "--no-transcript" => options.transcript_file = None,
                    "--no-ask" => options.ask = false,
                    other => {
                        if other.starts_with("--") && other.len() > 2 {
                            fail(&format!("translate: unknown option {} (see the usage: nl2kif)", other));
                        }
                        options.sentences.push(other.to_string());
                    }
                }
            }
        }
        index += if takes { 2 } else { 1 };
    }
    Ok(options)
}

//=======================================
/// Read an LLM or frontier option at a position.
///
/// * `options` - the options
/// * `args` - the arguments
/// * `index` - the position
///
/// Returns how many arguments it took (0 if it is not one).
fn llm_option(options: &mut Options, args: &[String], index: usize) -> Result<usize, String> {
    let words = options.frontier.parse(args, index);
    if words > 0 {
        return Ok(words);
    }
    let value = args.get(index + 1).cloned();
    let need = || value.clone().ok_or_else(|| "a value is missing".to_string());
    match args[index].as_str() {
        "--llm" => options.llm_spec = Some(need()?),
        "--llm-url" => options.llm_url = Some(need()?),
        "--llm-prompt" => options.llm_prompt = Some(PathBuf::from(need()?)),
        "--llm-attempts" => options.llm_attempts = need()?.parse().map_err(|_| format!("For input string: \"{}\"", need().unwrap_or_default()))?,
        "--llm-timeout" => options.llm_timeout = need()?.parse().map_err(|_| format!("For input string: \"{}\"", need().unwrap_or_default()))?,
        "--simplify" => {
            options.simplify = match jstr::upper(&need()?).as_str() {
                "AUTO" => Mode::Auto,
                "ALWAYS" => Mode::Always,
                other => return Err(format!("--simplify {}: use auto or always", jstr::lower(other))),
            }
        }
        _ => return Ok(0),
    }
    Ok(2)
}

/// The state of a translate run.
pub struct Translator {
    parser: Parser,
    simplifier: Option<Simplifier>,
    sigma: Option<Rc<SigmaRs>>,
    validate: bool,
    /// Whether a sentence with no reading is read again without a modifier around a word the
    /// lexicon does not know (--drop-modifiers).
    fallback: bool,
    /// The referents of the case so far, with --discourse: pronouns, "the patient",
    /// possessives and findings with no bearer are resolved against them.
    discourse: Option<Discourse>,
    /// The number of sentences added to the discourse.
    discourse_sentences: usize,
    /// The case's person, with --discourse: the discourse referent and its identifier.
    case_patient: Option<(usize, String)>,
    /// The identifier a case break named ("--- Patient27"), for the next case's person.
    named_patient: Option<String>,
    /// The identifiers given out or named, and the next number to try (--first-patient).
    patient_ids: std::collections::HashSet<String>,
    next_patient: usize,
    /// The identifier just given to a case's person, to be printed with the sentence.
    new_patient: Option<String>,
    check_consistency: bool,
    prover_timeout: u64,
    shown: usize,
    candidates: usize,
    kif_out: Option<KifOut>,
    transcript: Option<Transcript>,
    typed_at_prompt: bool,
    current_input: Option<String>,
    session: Vec<(String, String)>,
    session_file: Option<PathBuf>,
    log: std::io::BufWriter<std::fs::File>,
}

impl Drop for Translator {
    //=======================================
    /// Remove the session's statements file.
    fn drop(&mut self) {
        if let Some(file) = &self.session_file {
            let _ = std::fs::remove_file(file);
        }
    }
}

//=======================================
/// The translate command.
///
/// * `args` - the arguments (the first is the command's name)
///
/// Returns the exit status, or an error message.
pub fn translate(args: &[String]) -> Result<i32, String> {
    let grammar_file = PathBuf::from(&args[1]);
    let mut grammar = main_cmd::load_grammar(&grammar_file)?;
    let mut options = parse_options(args, &mut grammar)?;
    let grammar = Rc::new(grammar);
    let sheet = load_process_types(options.process_types_arg.as_deref(), &grammar_file)?.map(Rc::new);
    let mut sigma = None;
    let mut backend = None;
    if options.validate || options.check_consistency {
        let (found, name) = set_up_sigma(&mut options, &grammar, &grammar_file)?;
        sigma = Some(found);
        backend = name;
    }
    let mut parser = Parser::new(grammar.clone());
    parser
        .allow_unknown_terms(!options.strict)
        .max_results(if options.validate { options.count.max(options.candidates) } else { options.count })
        .tense_mode(options.tense)
        .clock(options.clock)
        .process_types(sheet.clone())
        .named_individuals(options.named)
        .type_check(!options.no_type_check);
    if let Some(sigma) = sigma.as_mut() {
        VampireQa::configure(sigma, options.vampire_path.as_deref(), options.vampire_options.as_deref(), options.no_vampire_qa, backend.as_deref(), parser.types());
    }
    let sigma = sigma.map(Rc::new);
    let simplifier = make_simplifier(&options, &grammar_file, sigma.clone())?;
    let transcript = options.transcript_file.as_ref().map(|file| make_transcript(&options, file));
    let log_handle = std::fs::File::create(&options.log_file).map_err(|e| format!("{}: {}", options.log_file.display(), e))?;
    let mut translator = Translator {
        parser,
        simplifier,
        sigma,
        validate: options.validate,
        fallback: options.drop_modifiers,
        discourse: options.discourse.then(|| Discourse::new(grammar.clone())),
        discourse_sentences: 0,
        case_patient: None,
        named_patient: None,
        patient_ids: std::collections::HashSet::new(),
        next_patient: options.first_patient,
        new_patient: None,
        check_consistency: options.check_consistency,
        prover_timeout: options.prover_timeout,
        shown: options.count,
        candidates: options.candidates,
        kif_out: None,
        transcript,
        typed_at_prompt: false,
        current_input: None,
        session: Vec::new(),
        session_file: None,
        log: std::io::BufWriter::new(log_handle),
    };
    translator.write_log_header(sheet.as_deref(), &options);
    if let Some(file) = &options.kif_out_file {
        translator.kif_out = Some(open_kif_out(&options, file, &grammar, translator.simplifier.as_ref())?);
    }
    translator.translate_all(&options.sentences);
    if let Some(mut kif) = translator.kif_out.take() {
        let summary = kif.summary();
        kif.close();
        eprintln!("SUO-KIF written to {} ({})", options.kif_out_file.as_ref().unwrap().display(), summary);
    }
    let _ = translator.log.flush();
    eprintln!("log written to {}", options.log_file.display());
    if let Some(summary) = translator.transcript.as_ref().and_then(Transcript::summary) {
        eprintln!("{}", summary);
    }
    Ok(0)
}

//=======================================
/// Set up sigma-rs for validation and contradiction checks. Side effect: may exit.
///
/// * `options` - the options
/// * `grammar` - the grammar
/// * `grammar_file` - its file
///
/// Returns sigma-rs and its backend name, or an error message.
fn set_up_sigma(options: &mut Options, grammar: &Grammar, grammar_file: &Path) -> Result<(SigmaRs, Option<String>), String> {
    let backend = match &options.prover {
        None => None,
        Some(prover) => match SigmaRs::backend_name(prover) {
            Ok(name) => Some(name),
            Err(error) => fail(&format!("error: {}", error)),
        },
    };
    sigma_sync::ensure_or_exit(&options.sigma_exe, &options.sigma_args, grammar);
    options.sigma_args.extend(SigmaRs::project_files(grammar, grammar_file));
    let sigma = SigmaRs::new(&options.sigma_exe, &options.sigma_args, backend.as_deref(), options.prover_timeout)?;
    eprintln!(
        "checking with sigma-rs: {}{}{}",
        sigma.describe(),
        if options.validate { format!("; validate up to {} readings", options.candidates) } else { String::new() },
        if options.check_consistency { format!("; contradiction check with {}, {} s", options.prover.as_deref().unwrap_or("its default prover"), options.prover_timeout) } else { String::new() }
    );
    Ok((sigma, backend))
}

//=======================================
/// The simplifier: FrontierLlm or the local model, if any.
///
/// * `options` - the options
/// * `grammar_file` - the grammar's file
/// * `sigma` - sigma-rs, for validating rewrites
///
/// Returns the simplifier, or None.
fn make_simplifier(options: &Options, grammar_file: &Path, sigma: Option<Rc<SigmaRs>>) -> Result<Option<Simplifier>, String> {
    let local = match &options.llm_spec {
        None => None,
        Some(spec) => match llm_client::of(spec, options.llm_url.as_deref(), Duration::from_secs(options.llm_timeout)) {
            Ok(client) => Some(client),
            Err(error) => fail(&format!("error: {}", error)),
        },
    };
    let Some(llm) = frontier::client(&options.frontier, local) else { return Ok(None) };
    let description = llm.describe();
    let mut simplifier = Simplifier::new(llm, &simplifier::load_prompt(options.llm_prompt.as_deref(), grammar_file)?).mode(options.simplify).max_attempts(options.llm_attempts);
    eprintln!("simplifying with {} ({})", description, if options.simplify == Mode::Auto { "auto" } else { "always" });
    if options.validate {
        if let Some(sigma) = sigma {
            // a rewrite that sigma-rs rejects is not good enough: ask again
            simplifier = simplifier.validator(Box::new(move |result: &ParseResult| sigma_problems(&sigma.validate(&result.kif), &result.kif)));
        }
    }
    Ok(Some(simplifier))
}

//=======================================
/// The transcript, with the options needed to replay its entries as tests.
///
/// * `options` - the options
/// * `file` - the transcript's file
///
/// Returns the transcript.
fn make_transcript(options: &Options, file: &Path) -> Transcript {
    let mut test_options = vec!["--tense".to_string(), jstr::lower(&format!("{:?}", options.tense))];
    if options.tense == TenseMode::Clock {
        let clock = options.clock.unwrap_or_else(LocalDateTime::now);
        test_options.push("--now".to_string());
        test_options.push(LocalDateTime { second: 0, ..clock }.to_string());
    }
    if options.strict {
        test_options.push("--strict".to_string());
    }
    if options.named {
        test_options.push("--named-individuals".to_string());
    }
    if options.no_type_check {
        test_options.push("--no-type-check".to_string());
    }
    if let Some(arg) = &options.process_types_arg {
        test_options.push("--process-types".to_string());
        test_options.push(if jstr::eq_ignore_case(arg, "none") { "none".to_string() } else { crate::kb_files::absolute(Path::new(arg)).to_string_lossy().to_string() });
    }
    let asker = if options.ask && options.kif_out_file.is_none() { Asker::for_terminal() } else { None };
    Transcript::new(file, &test_options.join(" "), asker)
}

//=======================================
/// The .kif output, with the settings in its header.
///
/// * `options` - the options
/// * `file` - the file
/// * `grammar` - the grammar
/// * `simplifier` - the simplifier, if any
///
/// Returns the writer, or an error message.
fn open_kif_out(options: &Options, file: &Path, grammar: &Grammar, simplifier: Option<&Simplifier>) -> Result<KifOut, String> {
    let mut settings = vec![format!("--tense {}", jstr::lower(&format!("{:?}", options.tense)))];
    settings.push(format!("knowledge base: {} .kif files{}", grammar.kb_files().len(), if grammar.development() { ", with SUMO's development/" } else { ", SUMO without development/" }));
    if options.named {
        settings.push("--named-individuals".to_string());
    }
    if options.validate {
        settings.push("--validate".to_string());
    }
    if let Some(simplifier) = simplifier {
        settings.push(format!("--llm {}", simplifier.llm().describe()));
    }
    KifOut::new(file, options.kif_source.as_deref(), Some(&settings.join("; ")))
}

//=======================================
/// The problems sigma-rs found with a reading: errors, and terms it does not know.
///
/// * `validation` - sigma-rs's validation
/// * `kif` - the reading
///
/// Returns the problems.
pub fn sigma_problems(validation: &Validation, kif: &str) -> Vec<String> {
    let mut out = Vec::new();
    if !validation.ran() {
        return out;
    }
    if validation.errors > 0 {
        let errors: Vec<String> = validation.messages.iter().filter(|m| jstr::lower(m).contains("error")).map(|m| regex::split(jstr::strip(m), "\\R").into_iter().next().unwrap_or_default()).collect();
        out.push(format!(
            "sigma-rs found {}{}{}",
            validation.errors,
            if validation.errors == 1 { " error" } else { " errors" },
            if errors.is_empty() { String::new() } else { format!(": {}", errors[..errors.len().min(2)].join("; ")) }
        ));
    }
    let unknown: Vec<String> = validation.unknown_symbols().into_iter().filter(|sym| !kif.contains(&format!("\" {})", sym))).collect();
    if !unknown.is_empty() {
        out.push(format!("sigma-rs's knowledge base has no term {}. Say that part with other, more common words, or leave it out.", unknown.join(", ")));
    }
    out
}

//=======================================
/// How bad a validation is for ranking: errors first, then warnings.
///
/// * `validation` - the validation, if any
/// * `field` - 0 for errors, 1 for warnings
///
/// Returns the count.
fn badness(validation: Option<&Validation>, field: usize) -> usize {
    match validation {
        Some(v) if v.ran() => {
            if field == 0 {
                v.errors
            } else {
                v.warnings
            }
        }
        _ => {
            if field == 0 {
                1_000_000
            } else {
                0
            }
        }
    }
}

impl Translator {
    //=======================================
    /// Write a line to the log.
    ///
    /// * `text` - the line
    fn log(&mut self, text: &str) {
        let _ = writeln!(self.log, "{}", text);
    }

    //=======================================
    /// Write the log's header.
    ///
    /// * `sheet` - the sheet, if any
    /// * `options` - the options
    fn write_log_header(&mut self, sheet: Option<&ProcessTypes>, options: &Options) {
        self.log(&format!("# English -> SUO-KIF translation log, {}", LocalDateTime::now()));
        let sheet_text = match sheet {
            None => "none (case roles unrestricted)".to_string(),
            Some(sheet) => format!("{} ({} rows, {} processes)", sheet.file.display(), sheet.row_count(), sheet.process_count()),
        };
        self.log(&format!("# ProcessTypes: {}", sheet_text));
        let sigma_text = match &self.sigma {
            None => "none".to_string(),
            Some(sigma) => format!("{}{}{}", sigma.describe(), if self.validate { ", validate" } else { "" }, if self.check_consistency { ", contradiction check" } else { "" }),
        };
        self.log(&format!("# sigma-rs: {}", sigma_text));
        let simplifier_text = match &self.simplifier {
            None => "none".to_string(),
            Some(simplifier) => format!("{}, {}, up to {} attempts", simplifier.llm().describe(), if options.simplify == Mode::Auto { "auto" } else { "always" }, options.llm_attempts),
        };
        self.log(&format!("# Simplifier: {}", simplifier_text));
    }

    //=======================================
    /// Translate the sentences given, or standard input's lines.
    ///
    /// * `sentences` - the sentences
    fn translate_all(&mut self, sentences: &[String]) {
        if sentences.is_empty() {
            let prompt = self.transcript.is_some() && transcript::stdin_is_terminal();
            self.typed_at_prompt = prompt;
            loop {
                if prompt {
                    print!("> ");
                    let _ = std::io::stdout().flush();
                }
                let mut line = String::new();
                match std::io::stdin().lock().read_line(&mut line) {
                    Ok(0) | Err(_) => {
                        if prompt {
                            println!();
                        }
                        break;
                    }
                    Ok(_) => {}
                }
                let line = line.trim_end_matches(['\n', '\r']).to_string();
                if self.case_break(&line) {
                    continue;
                }
                if !jstr::is_blank(&line) {
                    self.translate_line(&line);
                }
            }
        } else {
            for text in sentences {
                if !self.case_break(text) {
                    self.translate_line(text);
                }
            }
        }
    }

    //=======================================
    /// With --discourse, start a new case at a blank line or a line "---": the earlier
    /// sentences' referents are forgotten, and the new case's person gets a new identifier.
    /// "--- Patient27" names the identifier instead, for a patient seen before, so that the
    /// cases' formulas are about one individual.
    ///
    /// * `line` - the line
    ///
    /// Returns true if the line is a case break (and so is not translated).
    fn case_break(&mut self, line: &str) -> bool {
        let Some(discourse) = self.discourse.as_mut() else { return false };
        let text = jstr::strip(line);
        let named = match text.strip_prefix("---") {
            Some(rest) if jstr::strip(rest).is_empty() => None,
            Some(rest) if regex::matches(jstr::strip(rest), "[A-Za-z][A-Za-z0-9_-]*") => Some(jstr::strip(rest).to_string()),
            None if text.is_empty() => None,
            _ => return false,
        };
        discourse.clear();
        self.case_patient = None;
        self.named_patient = named;
        true
    }

    //=======================================
    /// An identifier for a new case's person: the one the case break named, or else
    /// PatientN for the lowest N, from --first-patient on, not yet given out or named.
    ///
    /// Returns the identifier.
    fn patient_id(&mut self) -> String {
        let id = match self.named_patient.take() {
            Some(named) => named,
            None => loop {
                let id = format!("Patient{}", self.next_patient);
                self.next_patient += 1;
                if !self.patient_ids.contains(&id) {
                    break id;
                }
            },
        };
        self.patient_ids.insert(id.clone());
        id
    }

    //=======================================
    /// Translate a line (for --kif-out, "ORIGINAL<TAB>TEXT" translates TEXT).
    ///
    /// * `line` - the line
    fn translate_line(&mut self, line: &str) {
        let mut text = line.to_string();
        if let Some(kif) = self.kif_out.as_mut() {
            let (original, rest) = match line.find('\t') {
                Some(tab) => (line[..tab].to_string(), line[tab + 1..].to_string()),
                None => (line.to_string(), line.to_string()),
            };
            text = rest;
            kif.begin(&original, Some(&text));
            if jstr::is_blank(&text) {
                kif.untranslated(&original, "nothing left to translate after clean-up", &[]);
                kif.end();
                return;
            }
        }
        self.translate_one(&text);
        if let Some(kif) = self.kif_out.as_mut() {
            kif.end();
        }
    }

    //=======================================
    /// Translate one sentence (or answer a question), simplifying it if needed.
    ///
    /// * `sentence` - the sentence
    fn translate_one(&mut self, sentence: &str) {
        if questions::looks_like_question(sentence) && questions::rewrite(sentence).kind != QKind::NotAQuestion {
            self.question(sentence);
            return;
        }
        if self.simplifier.is_none() {
            self.show(sentence);
            return;
        }
        let outcome = self.simplifier.as_mut().unwrap().process(&mut self.parser, sentence);
        self.current_input = Some(sentence.to_string());
        println!("{}", sentence);
        self.log("");
        self.log(&format!("== {}", sentence));
        let mut count = 0;
        for (index, attempt) in outcome.attempts.iter().enumerate() {
            let as_given = index == 0 && attempt.text == sentence;
            let label = if as_given {
                "as given".to_string()
            } else {
                count += 1;
                format!("LLM rewrite {}", count)
            };
            self.log(&format!("   {}: {}{}", label, attempt.text.replace('\n', " / "), if outcome.chosen_index == Some(index) { "   <- used" } else { "" }));
            for problem in &attempt.problems {
                self.log(&format!("      problem: {}", problem));
            }
        }
        if let Some(error) = &outcome.error {
            self.log(&format!("   LLM error: {}", error));
            eprintln!("LLM error: {}", error);
        }
        if let Some(kif) = self.kif_out.as_mut() {
            if outcome.simplified {
                kif.simplified(sentence, &outcome.chosen.text.replace('\n', " "));
            }
            if let Some(error) = &outcome.error {
                kif.note(sentence, &format!("LLM error: {}", error));
            }
        }
        if outcome.simplified {
            println!("  simplified: {}", outcome.chosen.text.replace('\n', " "));
        } else if (0..outcome.attempts.len()).any(|index| outcome.chosen_index != Some(index)) || outcome.error.is_some() {
            println!("  (kept as given: no rewrite read better)");
            self.log("   kept as given: no rewrite read better");
        }
        let parts = outcome.chosen.sentences.len();
        for parsed in &outcome.chosen.sentences {
            if parts > 1 {
                if let Some(kif) = self.kif_out.as_mut() {
                    kif.part(&parsed.sentence);
                }
                println!("  {}", parsed.sentence);
                self.log(&format!("   -- {}", parsed.sentence));
            }
            self.emit(&parsed.sentence, &parsed.results, &parsed.rejections);
        }
        self.current_input = None;
        let _ = self.log.flush();
    }

    //=======================================
    /// Translate a sentence without the simplifier.
    ///
    /// * `sentence` - the sentence
    fn show(&mut self, sentence: &str) {
        let tense = discourse::tense_of(sentence, &self.parser);
        let (mut rewrite, mut results) = {
            let _task = progress::start(&format!("translating \"{}\"", abbreviate(sentence, 40)));
            read_resolved(&mut self.discourse, &mut self.parser, sentence, &tense)
        };
        let rejections = self.parser.rejections();
        // no reading: read it again without the modifier it cannot read, with its references
        // resolved as for any other sentence
        let mut read = sentence.to_string();
        let mut dropped = Vec::new();
        if results.is_empty() && self.fallback {
            let discourse = &mut self.discourse;
            let mut reader = |parser: &mut Parser, text: &str| {
                let (resolved, readings) = read_resolved(discourse, parser, text, &tense);
                (!readings.is_empty()).then_some((resolved, readings))
            };
            if let Some(((resolved, readings), words, rest)) =
                self.parser.parse_dropping_with(sentence, &mut reader)
            {
                (rewrite, results) = (resolved, readings);
                read = rest;
                dropped = words;
            }
        }
        let patient = self.add_to_case(&read, &results, rewrite.as_ref(), &tense);
        if let Some((cls, own, id)) = &patient {
            for result in results.iter_mut() {
                if let Some(kif) = discourse::with_constant(&result.kif, cls, own, id) {
                    result.kif = kif;
                }
            }
        }
        report_readings(&results, &rejections);
        if !self.typed_at_prompt {
            println!("{}", sentence);
        }
        self.log("");
        self.log(&format!("== {}", sentence));
        if let (Some(discourse), Some(rewrite)) = (self.discourse.as_ref(), rewrite.as_ref()) {
            let parts: Vec<String> = rewrite.resolutions.iter().map(|r| format!("{} = {}", r.pronoun, discourse.referent(r.referent).phrase())).collect();
            let text = format!("read as: {}{}", rewrite.sentence, if parts.is_empty() { String::new() } else { format!(" ({})", parts.join(", ")) });
            println!("  {}", text);
            self.log(&format!("   {}", text));
            if let Some(kif) = self.kif_out.as_mut() {
                kif.note(sentence, &text);
            }
        }
        if let Some(id) = self.new_patient.take() {
            let text = format!("the case's patient: {}", id);
            println!("  {}", text);
            self.log(&format!("   {}", text));
            if let Some(kif) = self.kif_out.as_mut() {
                kif.note(sentence, &text);
            }
        }
        if !dropped.is_empty() {
            let text = format!("not translated (words the lexicon does not know): {}", dropped.iter().map(|d| format!("\"{}\"", d)).collect::<Vec<_>>().join(", "));
            println!("  {}", text);
            self.log(&format!("   {}", text));
            if let Some(kif) = self.kif_out.as_mut() {
                kif.note(sentence, &text);
            }
        }
        self.emit(sentence, &results, &rejections);
        let _ = self.log.flush();
    }

    //=======================================
    /// With --discourse, add a sentence's best reading to the case, and give the case's
    /// person its identifier when the person is first met.
    ///
    /// * `sentence` - the sentence
    /// * `results` - its readings
    /// * `rewrite` - its references resolved, if any
    /// * `tense` - its tense
    ///
    /// Returns the person's class, variable and identifier if the sentence is about the person.
    fn add_to_case(&mut self, sentence: &str, results: &[ParseResult], rewrite: Option<&discourse::Rewrite>, tense: &str) -> Option<(String, String, String)> {
        let best = results.first()?;
        self.discourse.as_ref()?;
        self.discourse_sentences += 1;
        let resolutions = rewrite.map_or(Vec::new(), |rewrite| rewrite.resolutions.clone());
        let discourse = self.discourse.as_mut().unwrap();
        // the head nouns are looked for in the sentence as its references resolve ("The
        // patient has pain ...", not "She has pain ...", where "pain" could name the person)
        let text = rewrite.map_or(sentence, |rewrite| rewrite.sentence.as_str());
        let added = discourse.add(self.discourse_sentences, text, &best.kif, &best.heads, tense, &self.parser, &resolutions)?;
        if self.case_patient.is_none() {
            let found = self.discourse.as_ref().unwrap().patient()?;
            let id = self.patient_id();
            self.new_patient = Some(id.clone());
            self.case_patient = Some((found, id));
        }
        let discourse = self.discourse.as_ref().unwrap();
        let (referent, id) = self.case_patient.clone()?;
        let mentioned = discourse.boxes()[added].referents.contains(&referent) || resolutions.iter().any(|r| r.referent == referent);
        let person = discourse.referent(referent);
        mentioned.then(|| (person.cls.clone(), person.var.clone(), id))
    }

    //=======================================
    /// Show a sentence's translation: the readings (validated by sigma-rs, the best first),
    /// the .kif output, the contradiction check, the transcript, and what is remembered for
    /// questions.
    ///
    /// * `sentence` - the sentence
    /// * `results` - its readings
    /// * `rejections` - the sheet's rejections
    fn emit(&mut self, sentence: &str, results: &[ParseResult], rejections: &[String]) {
        if rejections.is_empty() {
            self.log("   no interpretation rejected by ProcessTypes");
        }
        for message in rejections {
            self.log(&format!("   {}", message));
        }
        if results.is_empty() {
            self.emit_none(sentence, rejections);
            return;
        }
        let mut checked: Vec<Option<Validation>> = vec![None; results.len()];
        let mut order = self.validate_readings(results, &mut checked);
        if self.validate && self.sigma.is_some() && checked.iter().any(Option::is_some) {
            match self.accepted_readings(&order, results, &checked, sentence, rejections) {
                Some(passing) => order = passing,
                None => return,
            }
        }
        let displayed: Vec<usize> = order[..order.len().min(self.shown)].to_vec();
        for (index, &which) in displayed.iter().enumerate() {
            let result = &results[which];
            println!(
                "  {}=> {}{}",
                if displayed.len() > 1 { format!("{} ", index + 1) } else { String::new() },
                result,
                checked[which].as_ref().map_or(String::new(), |v| format!("   {{sigma-rs: {}}}", v.summary()))
            );
        }
        let best = order[0];
        self.log(&format!("   result: {}", results[best].kif));
        if let Some(kif) = self.kif_out.as_mut() {
            kif.translated(sentence, &results[best], checked[best].as_ref(), rejections, results.len());
        }
        if self.check_consistency && self.sigma.is_some() {
            self.report_consistency(&results[best], sentence);
        }
        let shown: Vec<ParseResult> = displayed.iter().map(|&i| results[i].clone()).collect();
        let input = self.current_input.clone();
        let judgement = match self.transcript.as_mut() {
            None => Judgement::not_asked(),
            Some(transcript) => transcript.record(sentence, input.as_deref(), &shown),
        };
        if !judgement.asked {
            self.remember(sentence, &results[best].kif);
        } else if let Some(correction) = &judgement.correction {
            self.remember(sentence, correction);
        } else if let Some(&first) = judgement.correct.first() {
            self.remember(sentence, &shown[first - 1].kif);
        } else {
            self.log("   not remembered for questions: the user said the translation is wrong");
        }
    }

    //=======================================
    /// Show that a sentence has no translation.
    ///
    /// * `sentence` - the sentence
    /// * `rejections` - the sheet's rejections
    fn emit_none(&mut self, sentence: &str, rejections: &[String]) {
        println!("  => no matching template");
        self.log("   result: no reading");
        if self.kif_out.is_some() {
            let unknown = self.parser.unknown_words();
            let lacking = self.parser.dropped_terms();
            let why = format!(
                "{}{}",
                if unknown.is_empty() { "every word is in the lexicon, but no template, copula, event clause or connective pattern covers the sentence".to_string() } else { format!("not in the lexicon: {}", unknown.join(", ")) },
                if lacking.is_empty() { String::new() } else { format!("; readings that made terms SUMO lacks ({}) were rejected", lacking.join(", ")) }
            );
            self.kif_out.as_mut().unwrap().untranslated(sentence, &why, rejections);
        }
        let input = self.current_input.clone();
        if let Some(transcript) = self.transcript.as_mut() {
            let judgement = transcript.record(sentence, input.as_deref(), &[]);
            if let Some(correction) = judgement.correction {
                self.remember(sentence, &correction);
            }
        }
    }

    //=======================================
    /// Validate the first readings with sigma-rs and rank them by errors, then warnings.
    ///
    /// * `results` - the readings
    /// * `checked` - each reading's validation, filled in
    ///
    /// Returns the readings' order (indexes).
    fn validate_readings(&mut self, results: &[ParseResult], checked: &mut [Option<Validation>]) -> Vec<usize> {
        let mut order: Vec<usize> = (0..results.len()).collect();
        let Some(sigma) = self.sigma.clone().filter(|_| self.validate) else { return order };
        let limit = self.candidates.max(1).min(results.len());
        for index in 0..limit {
            let validation = sigma.validate(&results[index].kif);
            self.log(&format!(
                "   sigma-rs validate, reading {}: {}   {}",
                index + 1,
                if validation.ran() { validation.summary() } else { format!("not validated: {}", validation.failure.clone().unwrap_or_default()) },
                results[index].kif
            ));
            for message in &validation.messages {
                self.log(&format!("      {}", message));
            }
            let ran = validation.ran();
            if !ran {
                eprintln!("sigma-rs: {}", validation.failure.clone().unwrap_or_default());
            }
            checked[index] = Some(validation);
            if !ran {
                break; // the tool is not working: don't try the rest
            }
        }
        let mut ranked: Vec<usize> = order[..limit.min(order.len())].to_vec();
        ranked.sort_by_key(|&i| (badness(checked[i].as_ref(), 0), badness(checked[i].as_ref(), 1)));
        order[..ranked.len()].copy_from_slice(&ranked);
        if order[0] != 0 {
            self.log(&format!("   sigma-rs chose reading {} over the parser's first choice", order[0] + 1));
        }
        order
    }

    //=======================================
    /// The readings sigma-rs accepts (no errors, no unknown terms).
    ///
    /// Returns them, or None if none is accepted (and the sentence is reported).
    fn accepted_readings(&mut self, order: &[usize], results: &[ParseResult], checked: &[Option<Validation>], sentence: &str, rejections: &[String]) -> Option<Vec<usize>> {
        let mut passing = Vec::new();
        let mut why: Vec<String> = Vec::new();
        for &which in order {
            let validation = checked[which].as_ref();
            let problems = validation.map_or(Vec::new(), |v| sigma_problems(v, &results[which].kif));
            if validation.is_some_and(|v| !v.ran()) {
                passing = order.to_vec();
                why.clear();
                break;
            }
            if problems.is_empty() && validation.is_some() {
                passing.push(which);
            } else if validation.is_some() && why.is_empty() {
                why.extend(problems);
            }
        }
        if !passing.is_empty() {
            return Some(passing);
        }
        println!("  => rejected by sigma-rs: {}", why.join("; "));
        self.log(&format!("   result: no reading sigma-rs accepts: {}", why.join("; ")));
        if let Some(kif) = self.kif_out.as_mut() {
            kif.untranslated(sentence, &format!("every reading was rejected by sigma-rs: {}", why.join("; ")), rejections);
        }
        let input = self.current_input.clone();
        if let Some(transcript) = self.transcript.as_mut() {
            transcript.record(sentence, input.as_deref(), &[]);
        }
        None
    }

    //=======================================
    /// Check the best reading for a contradiction with SUMO, and report it.
    ///
    /// * `best` - the reading
    /// * `sentence` - the sentence
    fn report_consistency(&mut self, best: &ParseResult, sentence: &str) {
        let consistency = self.sigma.as_ref().unwrap().check_consistency(&best.kif, sentence);
        match consistency.verdict {
            Verdict::Contradiction => {
                println!("  !! contradicts SUMO: {}", consistency.detail);
                self.log("   consistency: CONTRADICTION with SUMO");
                for (count, axioms) in consistency.contradictions.iter().enumerate() {
                    self.log(&format!("      contradiction {}, from:", count + 1));
                    for axiom in axioms {
                        self.log(&format!("         {}", axiom));
                        println!("       {}", axiom);
                    }
                }
            }
            Verdict::NoContradictionFound => {
                println!("  consistency: {}", consistency.detail);
                self.log(&format!("   consistency: {}", consistency.detail));
            }
            Verdict::Error => {
                eprintln!("sigma-rs: {}", consistency.detail);
                self.log(&format!("   consistency: not checked: {}", consistency.detail));
            }
        }
    }

    // ------------------------------------------------------------------ questions

    //=======================================
    /// Remember a statement for the session's questions (not a question's form).
    ///
    /// * `english` - the sentence
    /// * `kif` - its translation
    fn remember(&mut self, english: &str, kif: &str) {
        if regex::matches(kif, "(?s).*\\?(WHO|WHAT|WHERE|WHEN)\\b.*") {
            return;
        }
        self.session.push((english.to_string(), kif.to_string()));
    }

    //=======================================
    /// The session's statements as a .kif file.
    ///
    /// Returns the file, or None if there are none.
    fn session_kif(&mut self) -> Result<Option<PathBuf>, String> {
        if self.session.is_empty() {
            return Ok(None);
        }
        if self.session_file.is_none() {
            self.session_file = Some(std::env::temp_dir().join(format!("nl2kif-session-{}.kif", std::process::id())));
        }
        let file = self.session_file.clone().unwrap();
        answerer::write_facts(&file, &self.session)?;
        Ok(Some(file))
    }

    //=======================================
    /// Read a question and answer it from SUMO and the session's statements.
    ///
    /// * `sentence` - the question
    fn question(&mut self, sentence: &str) {
        if !self.typed_at_prompt {
            println!("{}", sentence);
        }
        self.log("");
        self.log(&format!("== {}   (question)", sentence));
        let rewrite = questions::rewrite(sentence);
        if rewrite.kind == QKind::Unsupported {
            let message = rewrite.message.clone().unwrap_or_default();
            if let Some(kif) = self.kif_out.as_mut() {
                kif.untranslated(sentence, &format!("a question that is not supported: {}", message), &[]);
            }
            println!("  {}", message);
            self.log(&format!("   not supported: {}", message));
            let _ = self.log.flush();
            return;
        }
        let (rewrite, readings, asked) = self.read_question(sentence, rewrite);
        if readings.is_empty() {
            let unknown = self.parser.unknown_words();
            println!("  => no reading of the question{}", if unknown.is_empty() { String::new() } else { format!(" (not in the lexicon: {})", unknown.join(", ")) });
            if let Some(kif) = self.kif_out.as_mut() {
                kif.untranslated(sentence, &format!("a question with no reading{}", if unknown.is_empty() { String::new() } else { format!("; not in the lexicon: {}", unknown.join(", ")) }), &[]);
            }
            self.log("   result: no reading");
            if let Some(transcript) = self.transcript.as_mut() {
                transcript.record(&asked, if asked == sentence { None } else { Some(sentence) }, &[]);
            }
            let _ = self.log.flush();
            return;
        }
        // the conjectures, validated, best first
        let mut conj: Vec<ParseResult> = Vec::new();
        let mut bodies = Vec::new();
        let mut forms = Vec::new();
        for reading in &readings {
            self.add_conjecture(&rewrite, reading, &mut conj, &mut bodies, &mut forms);
        }
        if conj.is_empty() {
            println!("  => every reading of the question fails sigma-rs's checks (see the log)");
            let _ = self.log.flush();
            return;
        }
        if let Some(kif) = self.kif_out.as_mut() {
            kif.question(sentence, &conj[0].kif, &forms[0]);
            let _ = self.log.flush();
            return;
        }
        if self.sigma.is_some() {
            self.answer(&rewrite, &conj, &bodies, &forms);
        } else {
            println!("  (not answered: questions are answered from SUMO and this session's statements by sigma-rs; give --validate --sigma PATH, as ./start.sh does)");
        }
        let shown = self.shown.max(1).min(conj.len());
        if let Some(transcript) = self.transcript.as_mut() {
            transcript.record(&asked, if asked == sentence { None } else { Some(sentence) }, &conj[..shown]);
        }
        let _ = self.log.flush();
    }

    //=======================================
    /// Read a question, simplifying it if it has no reading.
    ///
    /// * `sentence` - the question
    /// * `rewrite` - its rewrite
    ///
    /// Returns (the rewrite used, its readings, the question asked).
    fn read_question(&mut self, sentence: &str, rewrite: Rewrite) -> (Rewrite, Vec<Reading>, String) {
        let readings = questions::readings(&mut self.parser, &rewrite, 3);
        if !readings.is_empty() || self.simplifier.is_none() {
            return (rewrite, readings, sentence.to_string());
        }
        let outcome = self.simplifier.as_mut().unwrap().process(&mut self.parser, sentence);
        for (index, attempt) in outcome.attempts.iter().enumerate() {
            self.log(&format!(
                "   {}: {}{}{}",
                if attempt.text == sentence { "as given" } else { "LLM rewrite" },
                attempt.text.replace('\n', " / "),
                if outcome.chosen_index == Some(index) { "   <- used" } else { "" },
                if attempt.problems.is_empty() { String::new() } else { format!("   ({})", attempt.problems.join("; ")) }
            ));
        }
        if let Some(error) = &outcome.error {
            self.log(&format!("   LLM error: {}", error));
            eprintln!("LLM error: {}", error);
        }
        if outcome.simplified {
            let simpler = questions::rewrite(&outcome.chosen.text);
            let simpler_readings = if simpler.kind == rewrite.kind { questions::readings(&mut self.parser, &simpler, 3) } else { Vec::new() };
            if !simpler_readings.is_empty() {
                println!("  simplified: {}", outcome.chosen.text);
                return (simpler, simpler_readings, outcome.chosen.text.clone());
            }
        }
        (rewrite, readings, sentence.to_string())
    }

    //=======================================
    /// Add a reading's conjecture (if sigma-rs accepts it), and show it.
    fn add_conjecture(&mut self, rewrite: &Rewrite, reading: &Reading, conj: &mut Vec<ParseResult>, bodies: &mut Vec<String>, forms: &mut Vec<String>) {
        let conjecture = questions::conjecture(&self.parser, rewrite, &reading.result.kif);
        let mut note = String::new();
        if self.validate {
            if let Some(sigma) = self.sigma.clone() {
                let validation = sigma.validate(&conjecture);
                self.log(&format!("   sigma-rs validate: {}   {}", if validation.ran() { validation.summary() } else { format!("not validated: {}", validation.failure.clone().unwrap_or_default()) }, conjecture));
                if validation.ran() && validation.errors > 0 {
                    return; // a reading sigma-rs rejects is not asked
                }
                if validation.ran() {
                    note = format!("   {{sigma-rs: {}}}", validation.summary());
                }
            }
        }
        conj.push(ParseResult::new(conjecture.clone(), reading.result.score, reading.result.unknown_terms.clone()));
        bodies.push(reading.result.kif.clone());
        forms.push(reading.sentence.clone());
        self.log(&format!("   reading: \"{}\" => {}", reading.sentence, conjecture));
        if conj.len() <= self.shown.max(1) {
            println!("  {}=> {}   [read as \"{}\"]{}", if self.shown > 1 { format!("{} ", conj.len()) } else { String::new() }, conjecture, reading.sentence, note);
        }
    }

    //=======================================
    /// Answer a question with the prover, and show the answer.
    fn answer(&mut self, rewrite: &Rewrite, conj: &[ParseResult], bodies: &[String], forms: &[String]) {
        let kb = match self.session_kif() {
            Ok(kb) => kb,
            Err(error) => {
                println!("  (not answered: {})", error);
                return;
            }
        };
        let asks: Vec<answerer::Ask> = (0..conj.len())
            .map(|index| answerer::Ask {
                form: forms[index].clone(),
                body: bodies[index].clone(),
                conjecture: conj[index].kif.clone(),
                during: if rewrite.kind == QKind::When { questions::when_during_conjecture(&self.parser, &bodies[index]) } else { None },
            })
            .collect();
        let from = format!("SUMO{}", if self.session.is_empty() { String::new() } else { format!(" and the {} statement{} translated in this session", self.session.len(), if self.session.len() == 1 { "" } else { "s" }) });
        let sigma = self.sigma.clone().unwrap();
        let session = self.session.clone();
        let reply = answerer::answer(&sigma, rewrite, &asks, &session, kb.as_deref(), self.prover_timeout, Some(&mut self.log));
        match reply.kind {
            answerer::Kind::Yes | answerer::Kind::No | answerer::Kind::Value => println!("  answer: {}   (proved from {}; proof in the log)", reply.text, from),
            answerer::Kind::Timeout => println!("  answer: unknown -- {} (--prover-timeout S gives it longer)", reply.detail),
            answerer::Kind::Unknown => println!("  answer: unknown -- the prover found no proof from {}", from),
            answerer::Kind::Error => println!("  (not answered: {})", reply.detail),
        }
    }
}

//=======================================
/// Read a sentence with its references resolved (with --discourse: "The woman has a
/// cough." for "She has a cough.").
///
/// * `discourse` - the case so far, with --discourse
/// * `parser` - the parser
/// * `sentence` - the sentence
/// * `tense` - its tense
///
/// Returns the rewrite, if any, and the readings that keep its resolutions.
fn read_resolved(
    discourse: &mut Option<Discourse>,
    parser: &mut Parser,
    sentence: &str,
    tense: &str,
) -> (Option<discourse::Rewrite>, Vec<ParseResult>) {
    let rewrite = match discourse.as_mut() {
        Some(discourse) => discourse.resolve(sentence, parser, tense),
        None => None,
    };
    let text = rewrite
        .as_ref()
        .map_or(sentence.to_string(), |rewrite| rewrite.sentence.clone());
    let mut results = parser.parse(&text);
    if let (Some(discourse), Some(rewrite)) = (discourse.as_ref(), rewrite.as_ref()) {
        results = discourse::keeping(results, &rewrite.resolutions, discourse);
        results = results
            .into_iter()
            .filter_map(|result| {
                discourse
                    .apply_possessives(&result.kif, &rewrite.resolutions)
                    .map(|kif| ParseResult { kif, ..result })
            })
            .collect();
    }
    (rewrite, results)
}

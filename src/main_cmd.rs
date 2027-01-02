//! The command line of NL2KIF (the port of Main.java): build, translate, selftest, chat,
//! status, alt-formats, sync-sigma, kb-check and dump; and the helpers other modules use to
//! load a grammar ([`load_grammar`]).

use crate::grammar::Grammar;
use crate::kb_files::{self, Entry};
use crate::kif_reader::KifReader;
use crate::progress;
use crate::jre::{jfmt, jstr};
use crate::parser::{ParseResult, Parser};
use crate::process_types::ProcessTypes;
use crate::template::Template;
use crate::word_net;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The version, printed by --version and written into the .kif output.
pub const VERSION: &str = "2026-12-08.1 (purpose roles for places and processes, bare this/these subjects)";

//=======================================
/// Load a grammar under the progress display, and apply the word preferences. Side effect:
/// may write progress messages.
///
/// * `file` - the grammar file
///
/// Returns the grammar, or an error if it cannot be read.
pub fn load_grammar(file: &Path) -> Result<Grammar, String> {
    let _task = progress::start(&format!("loading grammar {}", file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
    let mut grammar = Grammar::load(file)?;
    progress::log(2, &format!("grammar: {} typed terms", grammar.taxonomy.size()));
    load_preferences(&mut grammar, file)?;
    Ok(grammar)
}

//=======================================
/// Apply data/word-preferences.csv (in the working folder or beside the grammar):
/// PHRASE,SYMBOL,PRIOR lines that make a symbol a phrase's first reading, read every time
/// the grammar is loaded. Side effect: changes the grammar's lexicon.
///
/// * `grammar` - the grammar
/// * `grammar_file` - the grammar's file
///
/// Returns nothing, or an error if the file cannot be read.
pub fn load_preferences(grammar: &mut Grammar, grammar_file: &Path) -> Result<(), String> {
    let parent = kb_files::absolute(grammar_file).parent().map(Path::to_path_buf);
    let mut candidates = vec![PathBuf::from("data").join("word-preferences.csv")];
    if let Some(parent) = parent {
        candidates.push(parent.join("data/word-preferences.csv"));
    }
    for path in candidates {
        if !path.is_file() {
            continue;
        }
        let text = std::fs::read_to_string(&path).map_err(|error| format!("{}: {}", path.display(), error))?;
        let mut count = 0;
        for line in text.lines() {
            let text = crate::jre::jstr::strip(line);
            if text.is_empty() || text.starts_with('#') {
                continue;
            }
            let fields = crate::jre::regex::split(text, r"\s*,\s*");
            if fields.len() < 2 {
                continue;
            }
            let prior = if fields.len() > 2 { fields[2].parse::<f64>().map_err(|e| e.to_string())? } else { 1.5 };
            grammar.prefer_term(&fields[1], &fields[0], prior);
            count += 1;
        }
        progress::log(1, &format!("{} word preferences from {}", count, path.display()));
        return Ok(());
    }
    Ok(())
}

//=======================================
/// The languages whose format and termFormat statements are read: English.
///
/// * `lang` - a language
///
/// Returns true for a language whose name starts with English.
pub fn english(lang: &str) -> bool {
    lang.starts_with("English")
}

//=======================================
/// The build command: compile .kif files (a folder: its top-level .kif files) and the
/// WordNet mappings into a grammar file. Side effects: writes the grammar; prints a summary.
///
/// * `args` - "build", the output file, then files, folders and options
///
/// Returns the exit status, or an error.
pub fn build(args: &[String]) -> Result<i32, String> {
    let mut reader = KifReader::new(english);
    let mut rest = Vec::new();
    let mut wordnet: Option<PathBuf> = None;
    let (mut no_wordnet, mut development) = (false, false);
    let mut index = 2;
    while index < args.len() {
        match args[index].as_str() {
            "--wordnet" => {
                index += 1;
                wordnet = args.get(index).map(PathBuf::from);
            }
            "--no-wordnet" => no_wordnet = true,
            "--development" => development = true,
            arg => {
                rest.push(arg.to_string());
                let mappings = Path::new(arg).join("WordNetMappings");
                if wordnet.is_none() && mappings.is_dir() {
                    wordnet = Some(mappings);
                }
            }
        }
        index += 1;
    }
    let entries = kb_entries(&rest, development)?;
    let files: Vec<PathBuf> = entries.iter().map(|entry| entry.path.clone()).collect();
    read_kif_files(&mut reader, &files)?;
    for warning in &reader.warnings {
        eprintln!("warning: {}", warning);
    }
    let mut grammar = {
        let _task = progress::start("compiling the template graph");
        Grammar::from_reader(&reader)
    };
    note_left_out(&reader);
    let generated = grammar.add_default_phrases();
    let mut stats = None;
    if let (Some(dir), false) = (&wordnet, no_wordnet) {
        let _task = progress::start(&format!("loading WordNet mappings from {}", dir.display()));
        stats = Some(word_net::load(dir, &mut grammar)?);
    }
    let preferred = grammar.prefer_term_formats();
    grammar.set_kb_files(entries, development);
    {
        let _task = progress::start(&format!("writing {}", args[1]));
        grammar.save(Path::new(&args[1]))?;
    }
    println!("Read {} files: {} format, {} termFormat, {} instance, {} subclass, {} subAttribute, {} subrelation, {} domain/domainSubclass, {} range/rangeSubclass statements",
             files.len(), reader.templates.len(), reader.terms.len(), reader.instances.len(), reader.subclasses.len(),
             reader.sub_attributes.len(), reader.subrelations.len(), reader.domains.len(), reader.ranges.len());
    println!("Wrote {}: {} templates, {} states, {} term phrases ({} generated from symbol names, {} termFormats raised above other readings), {} typed terms",
             args[1], grammar.templates().len(), grammar.states().len(), grammar.lexicon().len(), generated, preferred, grammar.taxonomy.size());
    if let (Some(stats), Some(dir)) = (stats, wordnet) {
        println!("WordNet ({}): {} noun sense phrases, {} new named individuals, {} verbs, {} adjectives, {} adverbs, {} first names; {} noun complement mappings and {} senses without a mapping unused; {} stopwords get no noun/adjective/adverb senses",
                 dir.display(), stats.noun_phrases, stats.individuals, stats.verbs, stats.adjectives, stats.adverbs, stats.first_names,
                 stats.skipped_complement_nouns, stats.unmapped_senses, stats.stopwords);
    }
    Ok(0)
}

//=======================================
/// Make the record of the knowledge base's files: a SUMO folder's files (with
/// --development, also its development/ folder), and any .kif files named.
///
/// * `paths` - the file and folder arguments
/// * `development` - whether to include SUMO's development/ files
///
/// Returns the entries, with checksums.
fn kb_entries(paths: &[String], development: bool) -> Result<Vec<Entry>, String> {
    let mut entries = Vec::new();
    for arg in paths {
        let path = Path::new(arg);
        if path.is_dir() {
            entries.extend(kb_files::sumo(path, development)?);
        } else {
            entries.push(kb_files::entry("project", path)?);
        }
    }
    Ok(entries)
}

//=======================================
/// Read .kif files under the progress display. Side effect: fills the reader.
///
/// * `reader` - the reader
/// * `files` - the files
///
/// Returns nothing, or an error if a file cannot be read.
fn read_kif_files(reader: &mut KifReader, files: &[PathBuf]) -> Result<(), String> {
    let task = progress::start(&format!("reading {} .kif files", files.len()));
    for (pos, path) in files.iter().enumerate() {
        task.update(&format!("{} ({}/{})", path.file_name().unwrap_or_default().to_string_lossy(), pos + 1, files.len()));
        progress::log(2, &format!("reading {}", path.display()));
        reader.read(path)?;
    }
    Ok(())
}

//=======================================
/// Say how many template forms were left out because they print no words besides their
/// arguments. Side effect: writes to standard error.
///
/// * `reader` - the reader, with the templates
fn note_left_out(reader: &KifReader) {
    let mut left_out = Vec::new();
    for template in &reader.templates {
        for negated in [false, true] {
            if !crate::grammar::usable(template, negated) && (!negated || template.has_negated_form()) && !(negated && template.is_function()) {
                left_out.push(format!("{}{} \"{}\"", template.relation, if negated { " (negated)" } else { "" }, template.source));
            }
        }
    }
    if !left_out.is_empty() {
        eprintln!("note: {} template forms print no words besides their arguments and were left out, e.g. {}", left_out.len(), left_out[0]);
    }
}

pub const GENERAL_USAGE: &str = r#"usage: [-v | -vv | -vvv | --verbosity N] COMMAND ...
  --verbosity 0..3 (any command; -v, -vv, -vvv): 0 the usual messages, with a spinner
                   during long operations; 1 timings and choices; 2 commands run,
                   readings and rejections; 3 everything sent to and from sigma-rs and the LLM
  chat GRAMMAR [--name NAME] [--sigma PATH] [--sigma-db DIR] [--prover NAME]
       [--prover-timeout S] [--tense ...] [--llm SPEC] [--no-frontier] [--frontier-model M]
                                   converse with a sigma-rs knowledge base: statements are
                                   asserted (and checked for contradictions in the
                                   background), questions are answered by a theorem prover
  status GRAMMAR [TESTFILE...] [-o status.html] [--selftest] [--timeout S]
         [--process-types FILE|none] [--baseline OUT]
                                   translate every test problem (default tests/nl2kif-tests.txt;
                                   --selftest adds the template round trips) and write an HTML
                                   page: pass/fail, the reason for each failure, and timings
  build OUT.grammar FILE|DIR... [--wordnet DIR | --no-wordnet]
                                   compile format, termFormat and type statements from .kif
                                   files (a directory: all its top-level .kif files), and
                                   the WordNet-SUMO mappings (default: DIR/WordNetMappings)
"#;

pub const TRANSLATE_USAGE: &str = r#"  translate GRAMMAR [-t TERMFILE]... [-n N] [--strict] [SENTENCE...]
                                   translate English to SUO-KIF; reads stdin if no sentence
                                   -t  extra termFormat file(s) to add to the lexicon
                                   -n  show up to N readings (default 1)
                                   --strict  reject words that are not known terms
                                   --no-type-check  keep readings whose arguments break a
                                       relation's declared domain (they are thrown out by default)
                                   --drop-modifiers  read a sentence with no reading again without
                                       the modifier around a word the lexicon does not know (a
                                       prepositional phrase, a sentence adverb, a leading phrase,
                                       a parenthesis, or else a member of a list or a clause after
                                       a comma or "and"); the dropped words are noted, and written
                                       as a comment in --kif-out
                                   --discourse  keep the referents of earlier sentences: pronouns,
                                       "the patient", possessives ("her father") and a finding
                                       with no bearer ("There was no rash.") refer to them; a
                                       blank line or a line "---" starts a new case. The case's
                                       person is a constant, Patient1, Patient2, ...; a line
                                       "--- ID" starts a case about the patient ID seen before
                                   --first-patient N  number the patients from N (default 1)
                                   --named-individuals  a first name is one constant (Kim), not ?KIM
                                   --kif-out FILE  also write the translations to a .kif file, each
                                       sentence as a comment, with notes on failures; an input
                                       line "ORIGINAL<TAB>TEXT" translates TEXT, citing ORIGINAL
                                   --source TEXT  where the sentences come from, for the file's header
                                   --vampire PATH  Vampire for questions (default: vampire on the PATH)
                                   --vampire-options "OPTS"  its options for questions
                                       (default: --question_answering answer_literal)
                                   --no-vampire-qa  ask questions through sigma-rs's ask instead
                                   --tense ignore  no tense (the default); dates are still kept
                                   --tense now     tense relative to the constant Now
                                   --tense clock   tense relative to the current minute
                                   --now 2026-11-25T16:23  the time for --tense clock
                                                    (default: this computer's clock)
                                   --process-types FILE  ProcessTypes spreadsheet (CSV) that
                                                    restricts event clauses' case roles
                                                    (default: data/ProcessTypes.csv; "none": off)
                                   --log FILE       where to explain rejected interpretations
                                                    (default: translation.log)
                                   --frontier       simplify sentences with the Frontier model LLM
                                                    (the default, once authorized: start.sh asks, or
                                                    nl2kif Frontier -a), falling back to the
                                                    local LLM of --llm at 95% of its token budget
                                   --no-frontier    use only the local LLM of --llm
                                   --frontier-model M  the Frontier model LLM's model name (default: frontier::DEFAULT_MODEL)
                                   --frontier-url URL  the provider's API (default: ANTHROPIC_BASE_URL,
                                                    else https://api.anthropic.com)
                                   --llm SPEC       simplify sentences with a local LLM:
                                                    ollama:MODEL, openai:MODEL (llama.cpp,
                                                    LM Studio, vLLM...) or command:CMD
                                   --llm-url URL    the LLM server (default: Ollama
                                                    localhost:11434, openai localhost:8080)
                                   --simplify auto|always  auto (default): only sentences
                                                    that don't parse well go to the LLM
                                   --llm-attempts N  rewrites to try per sentence (3)
                                   --llm-timeout S  seconds per LLM request (120)
                                   --llm-prompt FILE  instructions for the LLM (default:
                                                    data/simplify-prompt.txt)
                                   --validate       check readings with sigma-rs (syntax and
                                                    types) and choose the best of them
                                   --validate-candidates K  readings to check (5)
                                   --check-consistency  ask a sigma-rs prover whether the
                                                    chosen reading contradicts SUMO
                                   --prover native|vampire|eprover|embedded
                                   --prover-timeout S  prover time limit (30)
                                   --sigma PATH     the sigma-rs binary (default: sumo)
                                   --sigma-db DIR   sigma-rs's SUMO database (LMDB)
                                   --sigma-arg ARG  another argument for sigma-rs
                                                    (repeatable), e.g. -c or --config
                                   --transcript FILE  permanent transcript of translations and
                                                    the user's verdicts (default:
                                                    ~/.nl2kif/transcript.txt)
                                   --no-transcript  don't keep the transcript
                                   --no-ask         log without asking whether translations
                                                    are correct
  selftest GRAMMAR                 round-trip every template through English and back
  dump GRAMMAR                     print the state transition graph
"#;

//=======================================
/// Print this command line's options and commands.
pub fn show_help() {
    println!("Main class: the command line of NL2KIF, a translator from English to SUO-KIF");
    println!("  options and commands (verbosity options -v, -vv, -vvv may come first):");
    println!("  -h - show this help screen");
    println!("  --version - print the version");
    println!("  build <out.grammar> <file|dir>... - compile .kif files (and WordNet) into a grammar");
    println!("  translate <grammar> [options] [sentence...] - translate English to SUO-KIF");
    println!("  selftest <grammar> - write English from every template and parse it back");
    println!("  chat <grammar> [options] - converse with a sigma-rs knowledge base");
    println!("  status <grammar> [testfile...] [options] - run the tests and write status.html");
    println!("  alt-formats <grammar> <candidates.kif> <report.tsv> - check alternate format wordings");
    println!("  sync-sigma <grammar> --sigma BIN --sigma-db DB - load sigma-rs with the grammar's files");
    println!("  kb-check <grammar> [--development] - say whether the grammar is current with SUMO");
    println!("  dump <grammar> - print the state transition graph");
    println!("  (with no arguments, the full list of each command's options is printed)");
}

//=======================================
/// Print every command's options to standard error.
pub fn usage() {
    eprint!("{}", GENERAL_USAGE);
    eprint!("{}", TRANSLATE_USAGE);
}

//=======================================
/// Run NL2KIF's command line.
///
/// * `args` - the command and its arguments
///
/// Returns the exit status.
pub fn main(args: &[String]) -> Result<i32, String> {
    let args = progress::parse_args(args);
    if args.first().map_or(false, |a| a == "--version" || a == "version") {
        println!("nl2kif {}", VERSION);
        return Ok(0);
    }
    if args.first().map_or(false, |a| a == "-h" || a == "--help") {
        show_help();
        return Ok(0);
    }
    if args.len() < 2 {
        usage();
        return Ok(1);
    }
    match args[0].as_str() {
        "build" => build(&args),
        "alt-formats" => crate::alt_formats::run(&args),
        "sync-sigma" => crate::sigma_sync::sync_command(&args),
        "kb-check" => crate::sigma_sync::check_command(&args),
        "translate" => crate::translate::translate(&args),
        "selftest" => {
            selftest(std::rc::Rc::new(load_grammar(Path::new(&args[1]))?));
            Ok(0)
        }
        "status" => crate::test_status::status_command(&args),
        "chat" => crate::chat::chat_command(&args),
        "dump" => {
            print!("{}", load_grammar(Path::new(&args[1]))?.describe());
            Ok(0)
        }
        _ => {
            usage();
            Ok(1)
        }
    }
}

//=======================================
/// Shorten a text for a progress message.
///
/// * `text` - the text
/// * `count` - the most characters
///
/// Returns the text, or its start and "...".
pub fn abbreviate(text: &str, count: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= count {
        text.to_string()
    } else {
        format!("{}...", chars[..count - 3].iter().collect::<String>())
    }
}

//=======================================
/// Show a sentence's readings and rejections at verbosity 2 and above. Side effect: writes
/// to standard error.
///
/// * `results` - the readings
/// * `rejections` - the rejections
pub fn report_readings(results: &[ParseResult], rejections: &[String]) {
    if progress::verbosity() < 2 {
        return;
    }
    progress::log(2, &format!("{}{}", results.len(), if results.len() == 1 { " reading" } else { " readings" }));
    let readings = if progress::verbosity() >= 3 { results.len() } else { results.len().min(5) };
    for (index, result) in results[..readings].iter().enumerate() {
        progress::log(2, &format!("  {}. [{}] {}", index + 1, jfmt::fixed(result.score, 1), result.kif));
    }
    let shown = if progress::verbosity() >= 3 { rejections.len() } else { rejections.len().min(3) };
    for rejection in &rejections[..shown] {
        progress::log(2, &format!("  rejected: {}", rejection));
    }
    if shown < rejections.len() {
        progress::log(2, &format!("  ({} more rejections in the log)", rejections.len() - shown));
    }
}

//=======================================
/// Load the ProcessTypes sheet: the one named, "none" for none, else data/ProcessTypes.csv
/// in the working folder or beside the grammar. Side effects: writes a message; exits if a
/// named sheet is missing.
///
/// * `arg` - the --process-types argument, if any
/// * `grammar` - the grammar's file
///
/// Returns the sheet, or None.
pub fn load_process_types(arg: Option<&str>, grammar: &Path) -> Result<Option<ProcessTypes>, String> {
    if arg.is_some_and(|a| jstr::eq_ignore_case(a, "none")) {
        return Ok(None);
    }
    let mut file = None;
    if let Some(arg) = arg {
        let path = PathBuf::from(arg);
        if !path.is_file() {
            eprintln!("error: ProcessTypes spreadsheet not found: {}", path.display());
            let _ = std::io::Write::flush(&mut std::io::stdout());
            std::process::exit(2);
        }
        file = Some(path);
    } else {
        let mut candidates = vec![PathBuf::from("data").join("ProcessTypes.csv")];
        if let Some(parent) = kb_files::absolute(grammar).parent() {
            candidates.push(parent.join("data/ProcessTypes.csv"));
        }
        file = candidates.into_iter().find(|path| path.exists()).or(file);
    }
    let Some(file) = file else { return Ok(None) };
    let sheet = {
        let _task = progress::start(&format!("loading ProcessTypes {}", file.file_name().unwrap_or_default().to_string_lossy()));
        ProcessTypes::load(&file)?
    };
    eprintln!("ProcessTypes: {} rows for {} processes from {}", sheet.row_count(), sheet.process_count(), file.display());
    Ok(Some(sheet))
}

//=======================================
/// The .kif files of the arguments: a folder's .kif files (see
/// [`crate::kb_files::loaded_from_folder`]), sorted; a file named on its own is always kept.
///
/// * `args` - the files and folders
///
/// Returns the files.
pub fn kif_files(args: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for arg in args {
        let path = PathBuf::from(arg);
        if path.is_dir() {
            let mut listing: Vec<PathBuf> = std::fs::read_dir(&path)
                .map_err(|e| format!("{}: {}", path.display(), e))?
                .filter_map(|entry| entry.ok().map(|e| e.path()))
                .filter(|file| {
                    let name = file.file_name().unwrap_or_default().to_string_lossy().to_string();
                    kb_files::loaded_from_folder(&name)
                })
                .collect();
            listing.sort();
            out.extend(listing);
        } else {
            out.push(path);
        }
    }
    Ok(out)
}

//=======================================
/// Write a template's English with the given argument phrases.
///
/// * `template` - the template
/// * `negated` - whether its negated form
/// * `arg_phrases` - each argument's phrase
///
/// Returns the English.
pub fn render(template: &Template, negated: bool, arg_phrases: &[String]) -> String {
    let mut sb = String::new();
    for element in template.expand(negated) {
        if !sb.is_empty() {
            sb.push(' ');
        }
        if element.is_list() {
            let delim = element.delim.clone().unwrap_or_default();
            sb.push_str(&arg_phrases[element.arg - 1]);
            sb.push(' ');
            if delim != " " {
                sb.push_str(&delim);
                sb.push(' ');
            }
            sb.push_str(&arg_phrases[element.arg]);
        } else if element.is_arg() {
            sb.push_str(&arg_phrases[element.arg - 1]);
            if !element.optional_suffix {
                sb.push_str(&element.suffix);
            }
        } else {
            sb.push_str(element.word.as_deref().unwrap_or(""));
        }
    }
    sb
}

//=======================================
/// The arguments a template prints.
///
/// * `template` - the template
///
/// Returns their numbers, in order.
pub fn printed_args(template: &Template) -> BTreeSet<usize> {
    let mut printed = BTreeSet::new();
    for element in template.expand(false) {
        if element.is_list() {
            printed.insert(element.arg);
            printed.insert(element.arg + 1);
        } else if element.is_arg() {
            printed.insert(element.arg);
        }
    }
    printed
}

/// A template round trip: the relation, the English written, and the atom expected.
pub struct SelftestCase {
    pub relation: String,
    pub negated: bool,
    pub english: String,
    pub expected: String,
}

//=======================================
/// The template round trips: English written from every template with known terms.
///
/// * `grammar` - the grammar
///
/// Returns the cases, in the templates' order.
pub fn selftest_cases(grammar: &Grammar) -> Vec<SelftestCase> {
    const POOL: [(&str, &str); 5] = [("Crater", "crater"), ("Leech", "leech"), ("ConnectiveTissue", "connective tissue"), ("Decibel", "decibel"), ("StraightLine", "straight line")];
    let mut cases = Vec::new();
    for template in grammar.templates() {
        if template.is_function() {
            continue;
        }
        let printed = printed_args(template);
        let Some(&last) = printed.iter().next_back() else { continue };
        let mut phrases = Vec::new();
        let mut syms = Vec::new();
        for index in 0..last {
            let (sym, phrase) = POOL[index % POOL.len()];
            phrases.push(phrase.to_string());
            syms.push(if printed.contains(&(index + 1)) { sym.to_string() } else { format!("?ARG{}", index + 1) });
        }
        let atom = format!("({} {})", template.relation, syms.join(" "));
        for negated in [false, true] {
            if !crate::grammar::usable(template, negated) {
                continue;
            }
            let english = render(template, negated, &phrases);
            cases.push(SelftestCase { relation: template.relation.clone(), negated, english, expected: if negated { format!("(not {})", atom) } else { atom.clone() } });
        }
    }
    cases
}

//=======================================
/// The selftest command: write English from every template and parse it back. Side
/// effect: prints each case and a summary.
///
/// * `grammar` - the grammar
pub fn selftest(grammar: std::rc::Rc<Grammar>) {
    let mut parser = Parser::new(grammar.clone());
    parser.allow_unknown_terms(false).type_check(false).max_results(50);
    let cases = selftest_cases(&grammar);
    let mut same_english: HashMap<&str, HashSet<&str>> = HashMap::new();
    for case in &cases {
        same_english.entry(&case.english).or_default().insert(&case.relation);
    }
    let (mut pass, mut shared, mut lower, mut fail) = (0, 0, 0, 0);
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for test in &cases {
        let results = parser.parse(&test.english);
        let top = !results.is_empty() && results.iter().filter(|r| r.score == results[0].score).any(|r| r.kif == test.expected);
        let among = results.iter().any(|r| r.kif == test.expected);
        let status = if top {
            pass += 1;
            "PASS"
        } else if among && same_english[test.english.as_str()].len() > 1 {
            shared += 1;
            "SAME"
        } else if among {
            lower += 1;
            "ALT "
        } else {
            fail += 1;
            "FAIL"
        };
        let _ = writeln!(
            out,
            "{} {} => {}{}",
            status,
            format!("{:<60}", test.english),
            results.first().map_or("(none)".to_string(), |r| r.kif.clone()),
            if status.starts_with("ALT") { format!("   ({} ranked lower)", test.expected) } else { String::new() }
        );
    }
    let _ = writeln!(out, "{} passed, {} share their wording with another relation, {} read better as another template (the expected reading is among the alternatives in both cases), {} failed", pass, shared, lower, fail);
}

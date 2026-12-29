//! English questions as statements with a variable for what is asked (the port of
//! Questions.java): yes/no questions put their auxiliary back after the subject, wh-questions
//! place ?WHO, ?WHAT, ?WHERE (or ?NOUN for "which N") in each position, and "when"
//! questions ask for the time of the statement. The readings are the parser's best for each
//! statement form, and the conjecture the prover is asked is built from the best.
//!
//! Major items: [`Kind`], [`Rewrite`], [`looks_like_question`], [`rewrite`], [`readings`],
//! [`conjecture`], [`when_during_conjecture`]. Used by the translate and chat commands, the
//! simplifier and the answerer.

use crate::jre::jstr;
use crate::jre::regex;
use crate::kif_compare::{self, Term};
use crate::parser::{invented, ParseResult, Parser, TenseMode};
use crate::progress;

/// The kind of a question.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    YesNo,
    Wh,
    When,
    NotAQuestion,
    Unsupported,
}

impl std::fmt::Display for Kind {
    //=======================================
    /// Write the kind as the Java enum's name.
    ///
    /// * `f` - the formatter
    ///
    /// Returns the result of writing.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            match self {
                Kind::YesNo => "YES_NO",
                Kind::Wh => "WH",
                Kind::When => "WHEN",
                Kind::NotAQuestion => "NOT_A_QUESTION",
                Kind::Unsupported => "UNSUPPORTED",
            }
        )
    }
}

/// A question rewritten as statements: its kind, the statement forms, the variable for what
/// is asked, and for an unsupported question why.
#[derive(Clone, Debug)]
pub struct Rewrite {
    pub kind: Kind,
    pub candidates: Vec<String>,
    pub variable: Option<String>,
    pub message: Option<String>,
}

const MAX_CANDIDATES: usize = 160;

//=======================================
/// Whether a word is a form of be.
///
/// * `word` - the word, lower case
///
/// Returns true if it is.
fn is_be(word: &str) -> bool {
    matches!(word, "is" | "are" | "am" | "was" | "were")
}

//=======================================
/// Whether a word is a form of do.
///
/// * `word` - the word, lower case
///
/// Returns true if it is.
fn is_do(word: &str) -> bool {
    matches!(word, "do" | "does" | "did")
}

//=======================================
/// Whether a word is a question word with a variable.
///
/// * `word` - the word, lower case
///
/// Returns true if it is.
fn is_wh(word: &str) -> bool {
    matches!(word, "who" | "whom" | "what" | "which" | "where")
}

//=======================================
/// Whether a word is a question word not supported.
///
/// * `word` - the word, lower case
///
/// Returns true if it is.
fn is_unsupported_wh(word: &str) -> bool {
    matches!(word, "why" | "how" | "whose")
}

//=======================================
/// Whether a word is an auxiliary (be, do, or a modal).
///
/// * `word` - the word
///
/// Returns true if it is.
fn is_auxiliary(word: &str) -> bool {
    let lower = jstr::lower(word);
    is_be(&lower) || is_do(&lower) || matches!(lower.as_str(), "will" | "can" | "could" | "may" | "might" | "must" | "should")
}

//=======================================
/// Whether a text looks like a question: a "?", a question word first, or an auxiliary
/// first in a sentence that does not end with a period.
///
/// * `text` - the text
///
/// Returns true if it does.
pub fn looks_like_question(text: &str) -> bool {
    let stripped = jstr::strip(text);
    if stripped.ends_with('?') {
        return true;
    }
    let words = regex::split(stripped, "\\s+");
    let first = jstr::lower(words.first().map(String::as_str).unwrap_or(""));
    // "When she arrived, she had a fever." is a statement: a clause and its main clause
    let when_question = first == "when" && !(stripped.ends_with('.') && (stripped.contains(',') || words.iter().any(|w| jstr::eq_ignore_case(w, "then"))));
    is_wh(&first) || is_unsupported_wh(&first) || when_question || (is_auxiliary(&first) && words.len() > 2 && !stripped.ends_with('.'))
}

//=======================================
/// Rewrite a question as statement forms with a variable for what is asked.
///
/// * `question` - the question
///
/// Returns the rewrite.
pub fn rewrite(question: &str) -> Rewrite {
    let query = jstr::strip(&regex::replace_all(jstr::strip(question), "[?.!]+$", "")).to_string();
    let mut words: Vec<String> = regex::split(&query, "\\s+");
    if words.is_empty() || words[0].is_empty() {
        return Rewrite { kind: Kind::NotAQuestion, candidates: Vec::new(), variable: None, message: None };
    }
    let first = jstr::lower(&words[0]);
    if let Some(refused) = refusal(&words, &first) {
        return refused;
    }
    let mut var: Option<String> = None;
    let mut noun: Option<String> = None;
    let when = first == "when";
    if when {
        words.remove(0); // "When did John walk?": the statement, asked for its time
        if words.is_empty() || !is_auxiliary(&words[0]) {
            return Rewrite { kind: Kind::Unsupported, candidates: Vec::new(), variable: None, message: Some("Ask \"When did/does/is ...?\"".to_string()) };
        }
    } else if is_wh(&first) {
        words.remove(0);
        var = Some(match first.as_str() {
            "who" | "whom" => "?WHO",
            "where" => "?WHERE",
            _ => "?WHAT",
        }.to_string());
        // "which man ...", "what car ...": a noun right after which/what restricts the answer
        if (first == "which" || first == "what") && !words.is_empty() {
            let name = jstr::lower(&words[0]);
            if !is_auxiliary(&name) && jstr::is_letter(jstr::first_char(&name)) {
                let found = words.remove(0);
                var = Some(format!("?{}", regex::replace_all(&jstr::upper(&found), "[^A-Z0-9]", "")));
                noun = Some(found);
            }
        }
    } else if !is_auxiliary(&first) {
        return Rewrite { kind: Kind::NotAQuestion, candidates: Vec::new(), variable: None, message: None };
    }
    let aux = if !words.is_empty() && is_auxiliary(&words[0]) { Some(jstr::lower(&words.remove(0))) } else { None };
    let keep_aux = aux.as_ref().is_some_and(|a| !is_do(a)); // do-support disappears in the statement
    if aux.as_ref().is_some_and(|a| is_be(a)) && !words.is_empty() && jstr::eq_ignore_case(&words[0], "there") {
        words.remove(0); // "is there a book ..."
    }
    let mut candidates = Vec::new();
    for form in placements(&words, var.as_deref(), aux.as_deref(), keep_aux, first == "where") {
        let mut text = jstr::strip(&form).to_string();
        if text.is_empty() {
            continue;
        }
        if let Some(noun) = &noun {
            text = format!("{} is a {} and {}", var.as_deref().unwrap(), noun, text);
        }
        candidates.push(text);
    }
    if when {
        return Rewrite { kind: Kind::When, candidates, variable: Some("?WHEN".to_string()), message: None };
    }
    Rewrite { kind: if var.is_none() { Kind::YesNo } else { Kind::Wh }, candidates, variable: var, message: None }
}

//=======================================
/// The refusal of an unsupported question (why, how, whose; would, shall).
///
/// * `words` - the question's words
/// * `first` - the first word, lower case
///
/// Returns the rewrite, or None.
fn refusal(words: &[String], first: &str) -> Option<Rewrite> {
    if is_unsupported_wh(first) || (first == "how" && words.len() > 1) {
        return Some(Rewrite {
            kind: Kind::Unsupported,
            candidates: Vec::new(),
            variable: None,
            message: Some(format!("\"{}\" questions are not supported yet. Ask a yes/no question, or one with who, what, which, where or when.", words[0])),
        });
    }
    if first == "would" || first == "shall" {
        return Some(Rewrite { kind: Kind::Unsupported, candidates: Vec::new(), variable: None, message: Some(format!("Questions with \"{}\" (possibility, obligation) are not supported yet.", words[0])) });
    }
    None
}

//=======================================
/// Whether a word is a preposition that can be stranded at a question's end.
///
/// * `word` - the word, lower case
///
/// Returns true if it is.
fn is_stranded(word: &str) -> bool {
    matches!(word, "to" | "from" | "in" | "into" | "at" | "on" | "onto" | "with" | "for" | "about" | "by" | "of" | "through" | "toward" | "towards" | "over" | "under" | "near" | "against" | "out")
}

//=======================================
/// The statement forms: the variable in each position (after a stranded preposition only,
/// or with a locative preposition for "where"), the auxiliary after the subject.
///
/// * `rest` - the words after the question word and auxiliary
/// * `var` - the variable, if any
/// * `aux` - the auxiliary, if any
/// * `keep_aux` - whether the statement keeps the auxiliary
/// * `where_question` - whether the question asks where
///
/// Returns the forms, without repeats.
fn placements(rest: &[String], var: Option<&str>, aux: Option<&str>, keep_aux: bool, where_question: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let aux_kept = if keep_aux { aux } else { None };
    match var {
        None => {
            if !keep_aux {
                add_unique(&mut out, rest.join(" "));
            } else {
                for pos in 1..=rest.len() {
                    add_unique(&mut out, insert(rest, pos, aux.unwrap()).join(" "));
                }
            }
        }
        Some(var) if !rest.is_empty() && is_stranded(&jstr::lower(&rest[rest.len() - 1])) => {
            add_aux(&mut out, &insert(rest, rest.len(), var), aux_kept, 1);
        }
        Some(var) => {
            for mark in 0..=rest.len() {
                if where_question && mark > 0 {
                    for prep in ["to", "located at", "located in", "in", "at"] {
                        let mut items: Vec<String> = rest[..mark].to_vec();
                        items.extend(prep.split(' ').map(str::to_string));
                        items.push(var.to_string());
                        items.extend(rest[mark..].iter().cloned());
                        add_aux(&mut out, &items, aux_kept, 0);
                    }
                } else {
                    add_aux(&mut out, &insert(rest, mark, var), aux_kept, if mark == 0 { 1 } else { 0 });
                }
                if out.len() > MAX_CANDIDATES {
                    break;
                }
            }
        }
    }
    out
}

//=======================================
/// Add a text to a list unless it is there.
///
/// * `out` - the list
/// * `text` - the text
fn add_unique(out: &mut Vec<String>, text: String) {
    if !out.contains(&text) {
        out.push(text);
    }
}

//=======================================
/// Add a form with the auxiliary in each position from a minimum.
///
/// * `out` - the forms
/// * `words` - the form's words
/// * `aux` - the auxiliary, if kept
/// * `min` - the first position
fn add_aux(out: &mut Vec<String>, words: &[String], aux: Option<&str>, min: usize) {
    match aux {
        None => add_unique(out, words.join(" ")),
        Some(aux) => {
            for pos in min.max(1)..=words.len() {
                add_unique(out, insert(words, pos, aux).join(" "));
            }
        }
    }
}

//=======================================
/// A list with a word inserted.
///
/// * `words` - the list
/// * `at` - the position
/// * `word` - the word
///
/// Returns the new list.
fn insert(words: &[String], at: usize, word: &str) -> Vec<String> {
    let mut items = words.to_vec();
    items.insert(at, word.to_string());
    items
}

/// A reading of a question: the parser's reading of one statement form, and the form.
#[derive(Clone, Debug)]
pub struct Reading {
    pub result: ParseResult,
    pub sentence: String,
}

//=======================================
/// The best readings of a question: for each statement form, the parser's best that
/// invents nothing (and has the variable), best first, without repeats.
///
/// * `parser` - the parser
/// * `rewrite` - the question's rewrite
/// * `max` - the most readings
///
/// Returns the readings.
pub fn readings(parser: &mut Parser, rewrite: &Rewrite, max: usize) -> Vec<Reading> {
    let mut all: Vec<Reading> = Vec::new();
    let when = rewrite.kind == Kind::When;
    let saved = parser.current_tense_mode();
    if when {
        parser.tense_mode(TenseMode::Ignore); // the time is what is asked
    }
    progress::log(2, &format!("{} statement forms of the question", rewrite.candidates.len()));
    for form in &rewrite.candidates {
        let results = {
            let _task = progress::start("reading the question");
            parser.parse(form)
        };
        if let Some(first) = results.first() {
            progress::log(3, &format!("  [{}] {}  =>  {}", crate::jre::jfmt::fixed(first.score, 1), form, first.kif));
        }
        for result in results {
            if !invented(&result).is_empty() {
                continue;
            }
            if rewrite.kind == Kind::Wh && !result.kif.contains(rewrite.variable.as_deref().unwrap_or("")) {
                continue;
            }
            all.push(Reading { result, sentence: form.clone() });
            break; // the parser's own best for this rewrite
        }
    }
    parser.tense_mode(saved);
    all.sort_by(|a, b| (-a.result.score).total_cmp(&(-b.result.score)));
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for reading in all {
        if seen.insert(reading.result.kif.clone()) && out.len() < max {
            out.push(reading);
        }
    }
    out
}

//=======================================
/// The conjecture of a "when" question asked as "during what time": the event's time
/// during ?WHEN, or the statement holding during it.
///
/// * `parser` - the parser
/// * `kif` - the statement's reading
///
/// Returns the conjecture, or None if the reading is not KIF.
pub fn when_during_conjecture(parser: &Parser, kif: &str) -> Option<String> {
    let term = kif_compare::parse(kif).ok()?;
    let Some(event) = event_variable(parser, &term) else {
        return Some(format!("(exists (?WHEN ?CLASS) (and (holdsDuring ?WHEN {}) (instance ?WHEN ?CLASS)))", kif));
    };
    let with_time = add_time(&term, &event, &format!("(during (WhenFn {}) ?WHEN)", event));
    Some(format!("(exists (?WHEN ?CLASS) (and {} (instance ?WHEN ?CLASS)))", kif_compare::str(&with_time)))
}

//=======================================
/// The conjecture of a question: the reading, its variable quantified, or for "when" the
/// time of its event.
///
/// * `parser` - the parser
/// * `rewrite` - the question's rewrite
/// * `kif` - the reading
///
/// Returns the conjecture.
pub fn conjecture(parser: &Parser, rewrite: &Rewrite, kif: &str) -> String {
    if rewrite.kind == Kind::When {
        return when_conjecture(parser, kif);
    }
    match &rewrite.variable {
        None => kif.to_string(),
        Some(var) => format!("(exists ({}) {})", var, kif),
    }
}

//=======================================
/// The conjecture of a "when" question: ?WHEN equal to the event's time, or the statement
/// holding during it.
///
/// * `parser` - the parser
/// * `kif` - the reading
///
/// Returns the conjecture.
pub fn when_conjecture(parser: &Parser, kif: &str) -> String {
    let Ok(term) = kif_compare::parse(kif) else {
        return format!("(exists (?WHEN) (holdsDuring ?WHEN {}))", kif);
    };
    let Some(event) = event_variable(parser, &term) else {
        return format!("(exists (?WHEN) (holdsDuring ?WHEN {}))", kif);
    };
    let with_time = add_time(&term, &event, &format!("(equal ?WHEN (WhenFn {}))", event));
    format!("(exists (?WHEN) {})", kif_compare::str(&with_time))
}

//=======================================
/// The variable of a reading's event: a process instance with another atom about it.
///
/// * `parser` - the parser
/// * `term` - the reading
///
/// Returns the variable, or None.
fn event_variable(parser: &Parser, term: &Term) -> Option<String> {
    let mut atoms: Vec<&Vec<Term>> = Vec::new();
    collect_atoms(term, &mut atoms);
    for (index, atom) in atoms.iter().enumerate() {
        if atom.len() == 3 && atom[0].is("instance") {
            if let (Some(var), Some(cls)) = (atom[1].atom(), atom[2].atom()) {
                if var.starts_with('?') && parser.is_process_class(cls) {
                    for (other_index, other) in atoms.iter().enumerate() {
                        if other_index != index && other.len() >= 3 && other[1].is(var) && !other[0].is("instance") {
                            return Some(var.to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

//=======================================
/// Collect the atoms of a formula (inside connectives and quantifiers).
///
/// * `term` - the formula
/// * `out` - the atoms
fn collect_atoms<'a>(term: &'a Term, out: &mut Vec<&'a Vec<Term>>) {
    let Term::List(list) = term else { return };
    if list.is_empty() {
        return;
    }
    if let Some(op) = list[0].atom() {
        if matches!(op, "and" | "or" | "not" | "=>" | "exists" | "forall") {
            let start = if op == "exists" || op == "forall" { 2 } else { 1 };
            for item in list.iter().skip(start) {
                collect_atoms(item, out);
            }
            return;
        }
    }
    out.push(list);
}

//=======================================
/// Add a time atom to the scope of a variable (or conjoin it).
///
/// * `term` - the formula
/// * `var` - the variable
/// * `atom` - the atom
///
/// Returns the formula.
fn add_time(term: &Term, var: &str, atom: &str) -> Term {
    let first = kif_compare::parse(atom).unwrap_or(Term::Atom(atom.to_string()));
    match add_time_in_scope(term, var, &first) {
        Some(result) => result,
        None => Term::List(vec![Term::Atom("and".to_string()), term.clone(), first]),
    }
}

//=======================================
/// Add an atom to the body of the existential that quantifies a variable.
///
/// * `term` - the formula
/// * `var` - the variable
/// * `atom` - the atom
///
/// Returns the formula, or None if no existential quantifies it.
fn add_time_in_scope(term: &Term, var: &str, atom: &Term) -> Option<Term> {
    let Term::List(list) = term else { return None };
    if list.is_empty() {
        return None;
    }
    if list[0].is("exists") && list.len() == 3 {
        if let Term::List(vars) = &list[1] {
            if vars.iter().any(|v| v.is(var)) {
                let body = &list[2];
                let mut conjunction: Vec<Term> = Vec::new();
                match body {
                    Term::List(items) if !items.is_empty() && items[0].is("and") => conjunction.extend(items.iter().cloned()),
                    _ => {
                        conjunction.push(Term::Atom("and".to_string()));
                        conjunction.push(body.clone());
                    }
                }
                conjunction.push(atom.clone());
                return Some(Term::List(vec![Term::Atom("exists".to_string()), list[1].clone(), Term::List(conjunction)]));
            }
        }
    }
    let mut out = Vec::new();
    let mut changed = false;
    for item in list {
        let result = if changed { None } else { add_time_in_scope(item, var, atom) };
        match result {
            Some(result) => {
                out.push(result);
                changed = true;
            }
            None => out.push(item.clone()),
        }
    }
    if changed {
        Some(Term::List(out))
    } else {
        None
    }
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("Questions class: turn English questions into statements with a variable for what is asked");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  l \"<text>\" - say whether the text looks like a question");
    println!("  r \"<question>\" - print the kind of question and its statement forms");
    println!("  q <grammar> \"<question>\" - print the best readings of the question and their conjectures");
}

//=======================================
/// The command line: classify, rewrite, or read a question.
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
        "-l" => println!("{}", if looks_like_question(&args[1]) { "a question" } else { "not a question" }),
        "-r" => {
            let found = rewrite(&args[1]);
            println!("{}{}{}", found.kind, found.variable.as_ref().map_or(String::new(), |v| format!(" {}", v)), found.message.as_ref().map_or(String::new(), |m| format!(": {}", m)));
            for form in &found.candidates {
                println!("  {}", form);
            }
        }
        "-q" => {
            if args.len() < 3 {
                show_help();
                return Ok(0);
            }
            let mut parser = Parser::new(std::rc::Rc::new(crate::main_cmd::load_grammar(std::path::Path::new(&args[1]))?));
            let found = rewrite(&args[2]);
            for reading in readings(&mut parser, &found, 5) {
                println!("{}\n  {}", reading.sentence, conjecture(&parser, &found, &reading.result.kif));
            }
        }
        _ => show_help(),
    }
    Ok(0)
}

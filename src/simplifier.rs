//! Rewrite English with a language model until the parser can read it (the port of
//! Simplifier.java): the model is asked for a restricted-English rewrite, each rewrite's
//! sentences are parsed, and the problems found (no reading, invented terms, a validator's
//! complaints) are sent back for another attempt; the best attempt is chosen. Questions
//! stay questions.
//!
//! Major items: [`Simplifier`], [`Mode`], [`Attempt`], [`Outcome`], [`sentences`], [`clean`],
//! [`load_prompt`]. Used by the translate and chat commands.

use crate::jre::jstr;
use crate::jre::regex::{self, Regex};
use crate::llm_client::{LlmClient, Message};
use crate::parser::{invented, ParseResult, Parser};
use crate::progress;
use crate::questions;
use std::path::Path;

/// When to ask the model: only for sentences the parser cannot read well, or always.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Auto,
    Always,
}

/// One sentence of a rewrite: its readings and the sheet's rejections met parsing it.
#[derive(Clone, Debug)]
pub struct Parsed {
    pub sentence: String,
    pub results: Vec<ParseResult>,
    pub rejections: Vec<String>,
}

/// One rewrite: its text, its sentences, and the problems found (none: it reads well).
#[derive(Clone, Debug)]
pub struct Attempt {
    pub text: String,
    pub sentences: Vec<Parsed>,
    pub problems: Vec<String>,
}

/// What simplifying gave: the input, the chosen attempt, whether it is a rewrite, every
/// attempt, and the model's error if it failed.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub input: String,
    pub chosen: Attempt,
    pub simplified: bool,
    pub attempts: Vec<Attempt>,
    pub error: Option<String>,
    /// The index of the chosen attempt among the attempts (None: the input, not among them).
    pub chosen_index: Option<usize>,
}

/// A check of a reading that may find problems (sigma-rs's).
pub type Validator = Box<dyn FnMut(&ParseResult) -> Vec<String>>;

/// The simplifier: a model, its instructions, when to ask, and how often.
pub struct Simplifier {
    llm: Box<dyn LlmClient>,
    system_prompt: String,
    mode: Mode,
    max_attempts: usize,
    validator: Option<Validator>,
    question: bool,
}

impl Simplifier {
    //=======================================
    /// A simplifier.
    ///
    /// * `llm` - the model
    /// * `system_prompt` - its instructions
    ///
    /// Returns the simplifier.
    pub fn new(llm: Box<dyn LlmClient>, system_prompt: &str) -> Simplifier {
        Simplifier { llm, system_prompt: system_prompt.to_string(), mode: Mode::Auto, max_attempts: 3, validator: None, question: false }
    }

    //=======================================
    /// Set when to ask the model.
    ///
    /// * `mode` - the mode
    ///
    /// Returns the simplifier.
    pub fn mode(mut self, mode: Mode) -> Simplifier {
        self.mode = mode;
        self
    }

    //=======================================
    /// Set a check of each sentence's best reading.
    ///
    /// * `check` - the check
    ///
    /// Returns the simplifier.
    pub fn validator(mut self, check: Validator) -> Simplifier {
        self.validator = Some(check);
        self
    }

    //=======================================
    /// Set the most rewrites to ask for.
    ///
    /// * `count` - the number (at least 1)
    ///
    /// Returns the simplifier.
    pub fn max_attempts(mut self, count: usize) -> Simplifier {
        self.max_attempts = count.max(1);
        self
    }

    //=======================================
    /// The model.
    ///
    /// Returns it.
    pub fn llm(&self) -> &dyn LlmClient {
        self.llm.as_ref()
    }

    //=======================================
    /// Simplify an input if the parser cannot read it well (or always): ask the model, check
    /// each rewrite, and send back its problems.
    ///
    /// * `parser` - the parser
    /// * `input` - the input
    ///
    /// Returns the outcome.
    pub fn process(&mut self, parser: &mut Parser, input: &str) -> Outcome {
        let mut attempts: Vec<Attempt> = Vec::new();
        self.question = questions::looks_like_question(input);
        let original = self.check(parser, input);
        if self.mode == Mode::Auto && original.problems.is_empty() {
            return Outcome { input: input.to_string(), chosen: original.clone(), simplified: false, attempts: vec![original], error: None, chosen_index: Some(0) };
        }
        let auto = self.mode == Mode::Auto;
        if auto {
            attempts.push(original.clone());
        }
        let mut chat = vec![Message::new("system", &self.system_prompt)];
        let preface = if self.question {
            "This input is a QUESTION: rewrite it as a simpler QUESTION with the same question word, ending with \"?\". Never answer it and never turn it into a statement.\n"
        } else {
            ""
        };
        chat.push(Message::new("user", &format!("{}Input: {}", preface, input)));
        let mut error = None;
        // the best so far: None, the original, or an attempt's index
        let mut best: Option<Option<usize>> = if auto { Some(None) } else { None };
        for round in 0..self.max_attempts {
            if progress::verbosity() >= 3 {
                let start = chat.len().saturating_sub(1).max(1);
                for message in &chat[start.min(chat.len())..] {
                    let indented: Vec<String> = message.content.lines().map(|line| format!("    {}", line)).collect();
                    progress::log(3, &format!("to the LLM ({}):\n{}", message.role, indented.join("\n").trim_end()));
                }
            }
            let reply = {
                let _task = progress::start(&format!("asking the LLM to simplify (attempt {})", round + 1));
                self.llm.chat(&chat)
            };
            let reply = match reply {
                Ok(text) => clean(&text),
                Err(failure) => {
                    error = Some(failure.message);
                    break;
                }
            };
            if reply.is_empty() {
                error = Some("the model gave an empty answer".to_string());
                break;
            }
            let repeated = attempts.iter().enumerate().any(|(index, earlier)| earlier.text == reply && !(auto && index == 0));
            if repeated {
                break; // the model is stuck: stop asking
            }
            let attempt = self.check(parser, &reply);
            progress::log(1, &format!("LLM rewrite {}: {}{}", round + 1, reply.replace('\n', " / "), if attempt.problems.is_empty() { "  (reads well)".to_string() } else { format!("  ({} problem(s))", attempt.problems.len()) }));
            for problem in &attempt.problems {
                progress::log(2, &format!("  {}", problem));
            }
            let problems = attempt.problems.clone();
            attempts.push(attempt);
            let index = attempts.len() - 1;
            let take = match best {
                None => true,
                Some(current) => {
                    let current_attempt = match current {
                        None => &original,
                        Some(i) => &attempts[i],
                    };
                    problems.len() < current_attempt.problems.len() || (problems.len() == current_attempt.problems.len() && current.is_none() && score(&attempts[index]) > score(&original))
                }
            };
            if take {
                best = Some(Some(index));
            }
            if problems.is_empty() {
                break;
            }
            chat.push(Message::new("assistant", &reply));
            chat.push(Message::new("user", &format!("The translator could not handle that rewrite:\n- {}\nRewrite the original input again, following the rules, on one line.\nInput: {}", problems.join("\n- "), input)));
        }
        // the model failed, or did worse than the input: keep the input
        let chosen_index = match best {
            Some(Some(index)) if attempts[index].problems.len() <= original.problems.len() => Some(index),
            _ => None,
        };
        let chosen = match chosen_index {
            Some(index) => attempts[index].clone(),
            None => original.clone(),
        };
        let simplified = match chosen_index {
            Some(index) => !(auto && index == 0),
            None => false,
        };
        let chosen_index = match chosen_index {
            Some(index) => Some(index),
            None if auto => Some(0),
            None => None,
        };
        Outcome { input: input.to_string(), chosen, simplified, attempts, error, chosen_index }
    }

    //=======================================
    /// Check a text: parse each sentence (or the question) and list the problems.
    ///
    /// * `parser` - the parser
    /// * `text` - the text
    ///
    /// Returns the attempt.
    fn check(&mut self, parser: &mut Parser, text: &str) -> Attempt {
        let mut parsed = Vec::new();
        let mut problems = Vec::new();
        if self.question {
            let parts = sentences(text);
            let sentence = if parts.len() == 1 { parts[0].clone() } else { text.replace('\n', " ") };
            let rewrite = questions::rewrite(&sentence);
            if parts.len() != 1 || !questions::looks_like_question(&sentence) || rewrite.kind == questions::Kind::NotAQuestion {
                problems.push(format!("\"{}\" is not a question. The input is a question: keep it ONE question with the same question word (who, what, which, where, when, or is/does/can ... for yes/no), ending with \"?\".", sentence));
            } else if rewrite.kind == questions::Kind::Unsupported {
                problems.push(format!("\"{}\": {}", sentence, rewrite.message.clone().unwrap_or_default()));
            } else {
                let readings = questions::readings(parser, &rewrite, 1);
                let results: Vec<ParseResult> = readings.iter().map(|r| r.result.clone()).collect();
                parsed.push(Parsed { sentence: sentence.clone(), results, rejections: Vec::new() });
                if readings.is_empty() {
                    problems.push(format!("\"{}\": no reading. Use simpler words and only the consentenceuctions listed.", sentence));
                }
            }
            return Attempt { text: text.to_string(), sentences: parsed, problems };
        }
        for sentence in sentences(text) {
            let results = parser.parse(&sentence);
            parsed.push(Parsed { sentence: sentence.clone(), results: results.clone(), rejections: parser.rejections() });
            if results.is_empty() {
                let lacking = parser.dropped_terms();
                problems.push(format!(
                    "\"{}\": no reading. Use only the consentenceuctions listed.{}",
                    sentence,
                    if lacking.is_empty() { String::new() } else { format!(" The phrases read as {} are not terms SUMO has: use simpler, more common words for them, or leave them out.", lacking.join(", ")) }
                ));
                continue;
            }
            let made_up = invented(&results[0]);
            if !made_up.is_empty() {
                problems.push(format!(
                    "\"{}\": {} not in the vocabulary (read as new terms {}). Use more common words, move adverbs to the end, or drop them.",
                    sentence,
                    if made_up.len() == 1 { "a word is" } else { "words are" },
                    made_up.join(", ")
                ));
            } else if let Some(validator) = &mut self.validator {
                for problem in validator(&results[0]) {
                    problems.push(format!("\"{}\": {}", sentence, problem));
                }
            }
        }
        Attempt { text: text.to_string(), sentences: parsed, problems }
    }
}

//=======================================
/// The sum of the best scores of an attempt's sentences.
///
/// * `attempt` - the attempt
///
/// Returns the score.
fn score(attempt: &Attempt) -> f64 {
    attempt.sentences.iter().filter_map(|parsed| parsed.results.first()).map(|result| result.score).sum()
}

//=======================================
/// The instructions for the model: a file given, data/simplify-prompt.txt (here or beside
/// the grammar), or the built-in ones.
///
/// * `file` - a file given, if any
/// * `grammar` - the grammar's file
///
/// Returns the instructions, or an error message.
pub fn load_prompt(file: Option<&Path>, grammar: &Path) -> Result<String, String> {
    if let Some(file) = file {
        return std::fs::read_to_string(file).map_err(|e| format!("{}: {}", file.display(), e));
    }
    let parent = crate::kb_files::absolute(grammar).parent().map(Path::to_path_buf);
    let mut paths = vec![Path::new("data").join("simplify-prompt.txt")];
    if let Some(parent) = parent {
        paths.push(parent.join("data/simplify-prompt.txt"));
    }
    for path in paths {
        if path.is_file() {
            return std::fs::read_to_string(&path).map_err(|e| format!("{}: {}", path.display(), e));
        }
    }
    Ok(DEFAULT_PROMPT.to_string())
}

//=======================================
/// The sentences of a text: its lines, split at sentence-ending punctuation before a
/// capital (not after abbreviations); a final semicolon becomes a period.
///
/// * `text` - the text
///
/// Returns the sentences.
pub fn sentences(text: &str) -> Vec<String> {
    let end = Regex::cached("(?<!\\b(?:Dr|Mr|Mrs|Ms|Mx|Prof|St|Jr|Sr|Mt|Inc|Ltd|Co|Corp|vs|etc))(?<=[.!?;])\\s+(?=[A-Z\"])");
    let mut out = Vec::new();
    for line in regex::split(text, "\\R") {
        for sentence in end.split(jstr::trim(&line)) {
            if !jstr::is_blank(sentence) {
                out.push(regex::replace_all(jstr::trim(sentence), ";$", "."));
            }
        }
    }
    out
}

//=======================================
/// A model's reply without labels ("Output:"), list marks, quotes and commentary.
///
/// * `reply` - the reply
///
/// Returns the text, its lines joined with newlines.
pub fn clean(reply: &str) -> String {
    let mut lines = Vec::new();
    for line in regex::split(reply, "\\R") {
        let mut text = jstr::trim(&line).to_string();
        if text.is_empty() {
            continue;
        }
        text = regex::replace_first(&text, "^(?i)(output|rewritten|rewrite|simplified|answer)\\s*:\\s*", "");
        text = regex::replace_first(&text, "^([-*•]|\\d+[.)])\\s+", "");
        if text.chars().count() > 1 && ((text.starts_with('"') && text.ends_with('"')) || (text.starts_with('“') && text.ends_with('”'))) {
            let mut chars = text.chars();
            chars.next();
            chars.next_back();
            text = jstr::trim(chars.as_str()).to_string();
        }
        if regex::matches(&text, "(?i)^(input|note|explanation)\\s*:.*") {
            break; // the model went on talking
        }
        if !text.is_empty() {
            lines.push(text);
        }
    }
    lines.join("\n")
}

pub const DEFAULT_PROMPT: &str = "You rewrite English sentences into a restricted English that a rule-based translator turns into formal logic. Keep the meaning; never add facts. Write ONE line: the rewritten text only.
Allowed: simple clauses (subject, verb, optional object, at most one prepositional phrase, adverb at the end); \"X is a Y\", \"X is ADJECTIVE\", \"X is on Y\"; has, owns, wants; a/an/the/some/every/all/no/a few/my/your; \"not\"/\"doesn't\"; \"and\", \"or\", \"If S then S\"; present, past, future (will), progressive; questions stay questions with the same question word, ending with \"?\"; never answer them; times at the end (\"in 2024\", \"yesterday\"); pronouns only I, me, my, you, your, here, there; proper names as given.
Rewrite: he/she/it/they/who/which by repeating the noun phrase with \"the\"; relative clauses as separate clauses joined by \"and\"; passive as active; adverbs to the end; because/although as \"and\"; idioms literally.
Input: The tall man who lives next door gave his daughter a new bicycle yesterday.
Output: A man gave a girl a new bicycle yesterday and the man is tall and the man is a parent of the girl.
";

//=======================================
/// Print the options.
pub fn show_help() {
    println!("Simplifier class: rewrite English with a language model until the parser can read it");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  s <grammar> <llmSpec> \"<sentence>\" - simplify the sentence if the parser cannot read");
    println!("      it well, and print the attempts and the readings (llmSpec: ollama:MODEL,");
    println!("      openai:MODEL or command:CMD)");
    println!("  a <grammar> <llmSpec> \"<sentence>\" - the same, always asking the model");
    println!("  x \"<text>\" - print the sentences of a text, one per line");
    println!("  c \"<reply>\" - print a model's reply without labels, quotes and commentary");
}

//=======================================
/// The command line: simplify a sentence, split a text, or clean a reply.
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
        "-x" => {
            for sentence in sentences(&args[1]) {
                println!("{}", sentence);
            }
        }
        "-c" => println!("{}", clean(&args[1])),
        "-s" | "-a" => {
            if args.len() < 4 {
                show_help();
                return Ok(0);
            }
            let grammar_file = Path::new(&args[1]);
            let mut parser = Parser::new(std::rc::Rc::new(crate::main_cmd::load_grammar(grammar_file)?));
            let llm = crate::llm_client::of(&args[2], None, std::time::Duration::from_secs(120))?;
            let mut simplifier = Simplifier::new(llm, &load_prompt(None, grammar_file)?).mode(if args[0] == "-a" { Mode::Always } else { Mode::Auto });
            let outcome = simplifier.process(&mut parser, &args[3]);
            for attempt in &outcome.attempts {
                println!("attempt: {}\n  problems: [{}]", attempt.text, attempt.problems.join(", "));
            }
            if let Some(error) = &outcome.error {
                println!("error: {}", error);
            }
            println!("chosen: {}{}", outcome.chosen.text, if outcome.simplified { " (simplified)" } else { "" });
            for sentence in &outcome.chosen.sentences {
                println!("  {}\n    {}", sentence.sentence, sentence.results.first().map_or("(no reading)".to_string(), |r| r.kif.clone()));
            }
        }
        _ => show_help(),
    }
    Ok(0)
}

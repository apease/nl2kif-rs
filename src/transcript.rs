//! The permanent record of translations and the user's verdicts (the port of
//! Transcript.java): each translated sentence is appended to ~/.nl2kif/transcript.txt in
//! the test-file format, with the readings the user confirmed ("=>"), marked wrong ("!>"),
//! or a correction typed in.
//!
//! Major items: [`Transcript`], [`Judgement`], [`Asker`], [`stdin_is_terminal`]. Used by the
//! translate command.

use crate::jre::jstr;
use crate::jre::regex;
use crate::kif_compare;
use crate::parser::ParseResult;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

const HEADER: &str = "# NL2KIF transcript: every sentence translated with the \"translate\" command, and
# whether the user said the translation was correct. It is in the test-file format
# of tests/nl2kif-tests.txt, so it can be replayed as a test suite:
#   nl2kif status sumo.grammar ~/.nl2kif/transcript.txt
# \"=>\" lines are translations the user confirmed (or typed in); \"!>\" lines are
# translations the user said were wrong; an entry with neither was not judged.
";

extern "C" {
    fn isatty(fd: i32) -> i32;
}

//=======================================
/// Whether standard input and output are a terminal (as Java's System.console()).
///
/// Returns true if they are.
pub fn stdin_is_terminal() -> bool {
    // SAFETY: isatty only inspects the descriptors
    unsafe { isatty(0) == 1 && isatty(1) == 1 }
}

/// The user's verdict on an entry: whether they were asked, the readings they confirmed
/// (from 1), a correction, and whether they agreed there should be no translation.
#[derive(Clone, Debug, PartialEq)]
pub struct Judgement {
    pub asked: bool,
    pub correct: Vec<usize>,
    pub correction: Option<String>,
    pub none_expected: bool,
}

impl Judgement {
    //=======================================
    /// The verdict of an entry not asked about.
    ///
    /// Returns it.
    pub fn not_asked() -> Judgement {
        Judgement { asked: false, correct: Vec::new(), correction: None, none_expected: false }
    }
}

/// Where answers come from and prompts go: standard input and output, or the terminal.
pub struct Asker {
    tty: Option<(BufReader<std::fs::File>, std::fs::File)>,
}

impl Asker {
    //=======================================
    /// An asker on standard input and output.
    ///
    /// Returns the asker.
    pub fn stdio() -> Asker {
        Asker { tty: None }
    }

    //=======================================
    /// An asker for the user at the terminal: standard input if it is one, else /dev/tty.
    ///
    /// Returns the asker, or None without a terminal.
    pub fn for_terminal() -> Option<Asker> {
        if stdin_is_terminal() {
            return Some(Asker::stdio());
        }
        let input = std::fs::File::open("/dev/tty").ok()?;
        let output = std::fs::OpenOptions::new().write(true).open("/dev/tty").ok()?;
        Some(Asker { tty: Some((BufReader::new(input), output)) })
    }

    //=======================================
    /// Ask a question.
    ///
    /// * `prompt` - the prompt
    ///
    /// Returns the answer, or None at the end of input.
    pub fn ask(&mut self, prompt: &str) -> Option<String> {
        let mut line = String::new();
        let read = match &mut self.tty {
            None => {
                print!("{}", prompt);
                let _ = std::io::stdout().flush();
                std::io::stdin().lock().read_line(&mut line)
            }
            Some((input, output)) => {
                let _ = write!(output, "{}", prompt);
                let _ = output.flush();
                input.read_line(&mut line)
            }
        };
        match read {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(line.trim_end_matches(['\n', '\r']).to_string()),
        }
    }

    //=======================================
    /// Say a line.
    ///
    /// * `line` - the line
    pub fn say(&mut self, line: &str) {
        match &mut self.tty {
            None => {
                println!("{}", line);
                let _ = std::io::stdout().flush();
            }
            Some((_, output)) => {
                let _ = writeln!(output, "{}", line);
            }
        }
    }
}

/// The transcript file, its settings line, and who is asked.
pub struct Transcript {
    file: PathBuf,
    options: String,
    asker: Option<Asker>,
    asking: bool,
    entries: usize,
    judged: usize,
}

//=======================================
/// The default transcript file: ~/.nl2kif/transcript.txt.
///
/// Returns the path.
pub fn default_file() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".to_string())).join(".nl2kif").join("transcript.txt")
}

//=======================================
/// A text on one line.
///
/// * `text` - the text
///
/// Returns it.
fn one_line(text: &str) -> String {
    jstr::strip(&regex::replace_all(text, "\\s*\\R\\s*", " ")).to_string()
}

impl Transcript {
    //=======================================
    /// A transcript.
    ///
    /// * `file` - its file
    /// * `options` - the settings line
    /// * `asker` - who is asked, or None to ask nobody
    ///
    /// Returns the transcript.
    pub fn new(file: &Path, options: &str, asker: Option<Asker>) -> Transcript {
        let asking = asker.is_some();
        Transcript { file: file.to_path_buf(), options: options.to_string(), asker, asking, entries: 0, judged: 0 }
    }

    //=======================================
    /// The file.
    ///
    /// Returns it.
    pub fn file(&self) -> &Path {
        &self.file
    }

    //=======================================
    /// Record a translation, asking the user's verdict. Side effect: appends to the file.
    ///
    /// * `sentence` - the sentence translated
    /// * `input` - the input it came from (an LLM rewrite differs), if any
    /// * `shown` - the readings shown
    ///
    /// Returns the verdict.
    pub fn record(&mut self, sentence: &str, input: Option<&str>, shown: &[ParseResult]) -> Judgement {
        let judgement = if self.asking { self.ask(shown) } else { Judgement::not_asked() };
        self.entries += 1;
        if judgement.asked {
            self.judged += 1;
        }
        let rewritten = input.is_some_and(|i| i != sentence);
        let mut text = String::from("\n");
        text.push_str(&format!("# ---- {}\n", crate::jre::time::LocalDateTime::now()));
        if !jstr::is_blank(&self.options) {
            text.push_str(&format!("## options: {}\n", self.options));
        }
        if rewritten {
            text.push_str(&format!("# input: {}\n", one_line(input.unwrap())));
        }
        text.push_str(&format!("# note: {}\n", note(&judgement, shown, rewritten)));
        if !judgement.asked {
            for (index, result) in shown.iter().enumerate() {
                text.push_str(&format!("# reading {}: {}\n", index + 1, result.kif));
            }
        }
        text.push_str(&format!("{}\n", one_line(sentence)));
        if judgement.asked {
            for (index, result) in shown.iter().enumerate() {
                if !judgement.correct.contains(&(index + 1)) {
                    text.push_str(&format!("!> {}\n", result.kif));
                }
            }
        }
        if judgement.asked && shown.is_empty() && judgement.correction.is_none() && judgement.none_expected {
            text.push_str("=> (none)\n");
        }
        for &index in &judgement.correct {
            text.push_str(&format!("=> {}\n", shown[index - 1].kif));
        }
        if let Some(correction) = &judgement.correction {
            text.push_str(&format!("=> {}\n", correction));
        }
        let written = (|| -> std::io::Result<()> {
            if let Some(parent) = crate::kb_files::absolute(&self.file).parent() {
                std::fs::create_dir_all(parent)?;
            }
            let fresh = !self.file.exists();
            let mut out = std::fs::OpenOptions::new().create(true).append(true).open(&self.file)?;
            if fresh {
                out.write_all(HEADER.as_bytes())?;
            }
            out.write_all(text.as_bytes())
        })();
        if let Err(error) = written {
            eprintln!("could not write the transcript {}: {}", self.file.display(), error);
        }
        judgement
    }

    //=======================================
    /// How many translations were added, and how many judged.
    ///
    /// Returns the summary, or None if none were added.
    pub fn summary(&self) -> Option<String> {
        if self.entries == 0 {
            return None;
        }
        Some(format!(
            "{}{} added to {}{}",
            self.entries,
            if self.entries == 1 { " translation" } else { " translations" },
            self.file.display(),
            if self.judged < self.entries { format!(" ({} judged)", self.judged) } else { String::new() }
        ))
    }

    //=======================================
    /// Ask the user which readings are correct (and for a correction).
    ///
    /// * `shown` - the readings
    ///
    /// Returns the verdict.
    fn ask(&mut self, shown: &[ParseResult]) -> Judgement {
        if shown.is_empty() {
            let Some(reply) = self.prompt("  No translation. Should there be one? [y]es / [n]o / Enter to skip: ") else { return self.stop() };
            let reply = jstr::lower(jstr::strip(&reply));
            if reply.starts_with('n') {
                return Judgement { asked: true, correct: Vec::new(), correction: None, none_expected: true };
            }
            if reply.starts_with('y') {
                let correction = self.correction();
                return Judgement { asked: true, correct: Vec::new(), correction, none_expected: false };
            }
            return Judgement::not_asked();
        }
        if shown.len() == 1 {
            loop {
                let Some(reply) = self.prompt("  Is this translation correct? [y]es / [n]o / Enter to skip: ") else { return self.stop() };
                let reply = jstr::lower(jstr::strip(&reply));
                if reply.is_empty() || reply == "s" || reply == "skip" {
                    return Judgement::not_asked();
                }
                if reply.starts_with('y') {
                    return Judgement { asked: true, correct: vec![1], correction: None, none_expected: false };
                }
                if reply.starts_with('n') {
                    let correction = self.correction();
                    return Judgement { asked: true, correct: Vec::new(), correction, none_expected: false };
                }
                if reply == "q" || reply == "quit" {
                    return self.stop();
                }
                self.say("  Please answer y or n (or press Enter to skip).");
            }
        }
        loop {
            let prompt = format!("  Which translations are correct? Numbers 1-{} (e.g. \"1\" or \"1 3\"), \"none\", or Enter to skip: ", shown.len());
            let Some(reply) = self.prompt(&prompt) else { return self.stop() };
            let reply = jstr::lower(jstr::strip(&reply));
            if reply.is_empty() || reply == "s" || reply == "skip" {
                return Judgement::not_asked();
            }
            if reply == "q" || reply == "quit" {
                return self.stop();
            }
            if matches!(reply.as_str(), "none" | "0" | "n" | "no") {
                let correction = self.correction();
                return Judgement { asked: true, correct: Vec::new(), correction, none_expected: false };
            }
            if reply == "all" || reply == "a" {
                return Judgement { asked: true, correct: (1..=shown.len()).collect(), correction: None, none_expected: false };
            }
            let mut picked = std::collections::BTreeSet::new();
            let mut valid = true;
            for word in regex::split(&reply, "[\\s,;]+") {
                match word.parse::<i64>() {
                    Ok(number) if number >= 1 && number as usize <= shown.len() => {
                        picked.insert(number as usize);
                    }
                    _ => {
                        valid = false;
                        break;
                    }
                }
            }
            if valid && !picked.is_empty() {
                return Judgement { asked: true, correct: picked.into_iter().collect(), correction: None, none_expected: false };
            }
            self.say(&format!("  Please give reading numbers between 1 and {}, \"none\", or press Enter.", shown.len()));
        }
    }

    //=======================================
    /// Ask through the asker.
    ///
    /// * `prompt` - the prompt
    ///
    /// Returns the answer, or None.
    fn prompt(&mut self, prompt: &str) -> Option<String> {
        self.asker.as_mut()?.ask(prompt)
    }

    //=======================================
    /// Say through the asker.
    ///
    /// * `line` - the line
    fn say(&mut self, line: &str) {
        if let Some(asker) = self.asker.as_mut() {
            asker.say(line);
        }
    }

    //=======================================
    /// Ask for the correct KIF (kept only if it parses).
    ///
    /// Returns it, or None.
    fn correction(&mut self) -> Option<String> {
        let reply = self.prompt("  If you know the correct SUO-KIF, type it on one line (or press Enter): ")?;
        if jstr::is_blank(&reply) {
            return None;
        }
        let kif = jstr::strip(&reply).to_string();
        if let Err(error) = kif_compare::parse(&kif) {
            self.say(&format!("  (not valid KIF: {}; kept as a comment)", error));
            return None;
        }
        Some(kif)
    }

    //=======================================
    /// Stop asking for the rest of the run.
    ///
    /// Returns the verdict of not being asked.
    fn stop(&mut self) -> Judgement {
        self.asking = false;
        self.say("  (no more questions this run; translations are still logged)");
        Judgement::not_asked()
    }
}

//=======================================
/// The note line of an entry.
///
/// * `judgement` - the verdict
/// * `shown` - the readings
/// * `simplified` - whether the sentence is a rewrite of the input
///
/// Returns the note.
fn note(judgement: &Judgement, shown: &[ParseResult], simplified: bool) -> String {
    let what = if !judgement.asked {
        "not judged".to_string()
    } else if shown.is_empty() {
        if judgement.correction.is_some() {
            "no translation; the user gave the correct one".to_string()
        } else if judgement.none_expected {
            "no translation, which the user agreed with".to_string()
        } else {
            "no translation; the user expected one".to_string()
        }
    } else if !judgement.correct.is_empty() {
        if shown.len() == 1 {
            "the user confirmed the translation".to_string()
        } else {
            format!("the user confirmed reading {} of {}", judgement.correct.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", "), shown.len())
        }
    } else {
        format!(
            "{}{}",
            if shown.len() == 1 { "the user marked the translation wrong".to_string() } else { format!("the user marked all {} readings wrong", shown.len()) },
            if judgement.correction.is_some() { " and gave the correct one" } else { "" }
        )
    };
    format!("{}{}", what, if simplified { "; the sentence is an LLM rewrite of the input" } else { "" })
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("Transcript class: the permanent record of translations and the user's verdicts");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  f - print the default transcript file");
    println!("  r <file> \"<sentence>\" \"<formula>\"... - add an entry with the given readings, not judged");
    println!("  a <file> \"<sentence>\" \"<formula>\"... - the same, asking which are correct");
    println!("      (the answers are read from standard input)");
}

//=======================================
/// The command line: print the default file, or add an entry.
///
/// * `args` - the arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.is_empty() || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    if args[0] == "-f" {
        println!("{}", default_file().display());
        return Ok(0);
    }
    if args.len() < 3 || !(args[0] == "-r" || args[0] == "-a") {
        show_help();
        return Ok(0);
    }
    let shown: Vec<ParseResult> = args[3..].iter().map(|kif| ParseResult::new(kif.clone(), 0.0, Vec::new())).collect();
    let asker = if args[0] == "-a" { Some(Asker::stdio()) } else { None };
    let mut transcript = Transcript::new(Path::new(&args[1]), "", asker);
    transcript.record(&args[2], None, &shown);
    println!("{}", transcript.summary().unwrap_or_else(|| "null".to_string()));
    Ok(0)
}

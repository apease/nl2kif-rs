//! Write a .kif file of translations with comments (the port of KifOut.java): each sentence
//! as a comment, then its translation, or comments saying why it has none (no reading,
//! sigma-rs's errors, a question), and a summary at the end.
//!
//! Major items: [`KifOut`]. Used by the translate command's --kif option.

use crate::jre::time::LocalDateTime;
use crate::parser::{invented, ParseResult};
use crate::sigma_rs::Validation;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The .kif file being written, and its counts.
pub struct KifOut {
    file: PathBuf,
    out: std::io::BufWriter<std::fs::File>,
    original: Option<String>,
    sentences: usize,
    translated: usize,
    failed: usize,
    questions: usize,
    with_new_terms: usize,
    formulas: usize,
    simplified: usize,
    part_ok: bool,
    part_failed: bool,
    closed: bool,
}

//=======================================
/// A text on one line.
///
/// * `text` - the text
///
/// Returns it.
fn one_line(text: &str) -> String {
    crate::jre::jstr::strip(&text.replace('\r', " ").replace('\n', " ")).to_string()
}

impl KifOut {
    //=======================================
    /// Start a file. Side effect: writes its header.
    ///
    /// * `file` - the file
    /// * `source` - where the sentences come from, if known
    /// * `settings` - the settings, if any
    ///
    /// Returns the writer, or an error message.
    pub fn new(file: &Path, source: Option<&str>, settings: Option<&str>) -> Result<KifOut, String> {
        if let Some(parent) = crate::kb_files::absolute(file).parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {}", parent.display(), e))?;
        }
        let handle = std::fs::File::create(file).map_err(|e| format!("{}: {}", file.display(), e))?;
        let mut kif = KifOut {
            file: file.to_path_buf(),
            out: std::io::BufWriter::new(handle),
            original: None,
            sentences: 0,
            translated: 0,
            failed: 0,
            questions: 0,
            with_new_terms: 0,
            formulas: 0,
            simplified: 0,
            part_ok: false,
            part_failed: false,
            closed: false,
        };
        kif.line(&format!("; SUO-KIF translations made by nl2kif {}, {}", crate::main_cmd::VERSION, LocalDateTime::now()));
        if let Some(source) = source.filter(|s| !crate::jre::jstr::is_blank(s)) {
            kif.line(&format!("; source: {}", one_line(source)));
        }
        if let Some(settings) = settings.filter(|s| !crate::jre::jstr::is_blank(s)) {
            kif.line(&format!("; settings: {}", one_line(settings)));
        }
        kif.line("; Each sentence is given as a comment, followed by its translation, or by comments");
        kif.line("; saying why it has none. Lines beginning with ';' are comments.");
        kif.line("");
        Ok(kif)
    }

    //=======================================
    /// Write a line.
    ///
    /// * `text` - the line
    fn line(&mut self, text: &str) {
        let _ = writeln!(self.out, "{}", text);
    }

    //=======================================
    /// Flush the file.
    fn flush(&mut self) {
        let _ = self.out.flush();
    }

    //=======================================
    /// The file.
    ///
    /// Returns it.
    pub fn file(&self) -> &Path {
        &self.file
    }

    //=======================================
    /// Begin a sentence.
    ///
    /// * `original_sentence` - the sentence as in the source
    /// * `text` - the text translated, if different
    pub fn begin(&mut self, original_sentence: &str, text: Option<&str>) {
        self.tally();
        self.original = Some(original_sentence.to_string());
        self.sentences += 1;
        self.line("");
        self.line(&format!("; {}", "-".repeat(70)));
        self.line(&format!("; sentence {}: {}", self.sentences, one_line(original_sentence)));
        if let Some(text) = text {
            if crate::jre::jstr::strip(text) != crate::jre::jstr::strip(original_sentence) {
                self.line(&format!("; read as: {}", one_line(text)));
            }
        }
        self.flush();
    }

    //=======================================
    /// Begin a sentence if none is begun.
    ///
    /// * `sentence` - the sentence
    fn ensure_begun(&mut self, sentence: &str) {
        if self.original.is_none() {
            self.begin(sentence, Some(sentence));
        }
    }

    //=======================================
    /// Note that the model simplified the input.
    ///
    /// * `input` - the input
    /// * `rewrite` - the rewrite
    pub fn simplified(&mut self, input: &str, rewrite: &str) {
        self.ensure_begun(input);
        self.line(&format!("; simplified by the LLM to: {}", one_line(rewrite)));
        self.simplified += 1;
    }

    //=======================================
    /// Note a part of a rewrite.
    ///
    /// * `sentence` - the part
    pub fn part(&mut self, sentence: &str) {
        self.line(&format!(";   part: {}", one_line(sentence)));
    }

    //=======================================
    /// Write a translation (as a comment if sigma-rs found errors).
    ///
    /// * `sentence` - the sentence
    /// * `best` - the best reading
    /// * `validation` - sigma-rs's validation, if any
    /// * `rejections` - the sheet's rejections
    /// * `readings` - the number of readings
    pub fn translated(&mut self, sentence: &str, best: &ParseResult, validation: Option<&Validation>, rejections: &[String], readings: usize) {
        self.ensure_begun(sentence);
        let made_up = invented(best);
        if !rejections.is_empty() {
            self.line(&format!("; the ProcessTypes sheet rejected {} other interpretation{} (details in the log)", rejections.len(), if rejections.len() == 1 { "" } else { "s" }));
        }
        if readings > 1 {
            self.line(&format!("; {} readings; the best is given", readings));
        }
        if !made_up.is_empty() {
            self.with_new_terms += 1;
            self.line(&format!("; note: new terms not in SUMO or WordNet: {} -- probably a word the grammar does not know; check the translation", made_up.join(", ")));
        }
        match validation {
            Some(validation) if validation.ran() && validation.errors > 0 => {
                self.part_failed = true;
                self.line(&format!("; failed sigma-rs's checks ({}), so it is left as a comment:", validation.summary()));
                for message in &validation.messages {
                    self.line(&format!(";   {}", one_line(message)));
                }
                self.line(&format!("; {}", best.kif));
            }
            _ => {
                self.part_ok = true;
                self.formulas += 1;
                if let Some(validation) = validation.filter(|v| v.ran() && v.warnings > 0) {
                    self.line(&format!("; sigma-rs: {}", validation.summary()));
                    for message in &validation.messages {
                        self.line(&format!(";   {}", one_line(message)));
                    }
                }
                self.line(&best.kif);
            }
        }
        self.flush();
    }

    //=======================================
    /// Note a sentence with no translation.
    ///
    /// * `sentence` - the sentence
    /// * `why` - why
    /// * `rejections` - the sheet's rejections
    pub fn untranslated(&mut self, sentence: &str, why: &str, rejections: &[String]) {
        self.ensure_begun(sentence);
        self.part_failed = true;
        self.line(&format!("; no translation: {}", one_line(why)));
        for rejection in rejections {
            self.line(&format!("; ProcessTypes: {}", one_line(rejection)));
        }
        self.flush();
    }

    //=======================================
    /// Note a question (its conjecture as a comment).
    ///
    /// * `sentence` - the sentence
    /// * `conjecture` - the conjecture
    /// * `read_as` - the statement form it was read as
    pub fn question(&mut self, sentence: &str, conjecture: &str, read_as: &str) {
        self.ensure_begun(sentence);
        self.questions += 1;
        self.line(&format!("; a question, not a statement, so nothing is asserted; read as \"{}\":", one_line(read_as)));
        self.line(&format!("; {}", conjecture));
        self.flush();
    }

    //=======================================
    /// Write a note.
    ///
    /// * `sentence` - the sentence
    /// * `text` - the note
    pub fn note(&mut self, sentence: &str, text: &str) {
        self.ensure_begun(sentence);
        self.line(&format!("; {}", one_line(text)));
        self.flush();
    }

    //=======================================
    /// End the current sentence.
    pub fn end(&mut self) {
        self.tally();
        self.original = None;
    }

    //=======================================
    /// Count the current sentence as translated or not.
    fn tally(&mut self) {
        if self.part_ok && !self.part_failed {
            self.translated += 1;
        } else if self.part_failed {
            self.failed += 1;
        }
        self.part_ok = false;
        self.part_failed = false;
    }

    //=======================================
    /// The counts in words.
    ///
    /// Returns the summary.
    pub fn summary(&mut self) -> String {
        self.tally();
        let s = |n: usize| if n == 1 { "" } else { "s" };
        format!(
            "{} sentence{}: {} translated, {} not{}; {} formula{}{}{}",
            self.sentences,
            s(self.sentences),
            self.translated,
            self.failed,
            if self.questions > 0 { format!(", {} question{}", self.questions, s(self.questions)) } else { String::new() },
            self.formulas,
            s(self.formulas),
            if self.simplified > 0 { format!("; {} simplified by the LLM", self.simplified) } else { String::new() },
            if self.with_new_terms > 0 { format!("; {} with new terms", self.with_new_terms) } else { String::new() }
        )
    }

    //=======================================
    /// Finish the file with the summary.
    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.line("");
        self.line(&format!("; {}", "-".repeat(70)));
        let summary = self.summary();
        self.line(&format!("; {}", summary));
        self.flush();
    }
}

impl Drop for KifOut {
    //=======================================
    /// Finish the file if it was not closed.
    fn drop(&mut self) {
        self.close();
    }
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("KifOut class: write a .kif file of translations with comments");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  d <file.kif> - write a short demonstration file (a sentence with no translation,");
    println!("      a question and a note) and print its summary");
}

//=======================================
/// The command line: write a demonstration file.
///
/// * `args` - the arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] != "-d" {
        show_help();
        return Ok(0);
    }
    {
        let mut kif = KifOut::new(Path::new(&args[1]), Some("the KifOut demonstration"), Some("none"))?;
        kif.begin("The glorp flies.", Some("The glorp flies."));
        kif.untranslated("The glorp flies.", "the word \"glorp\" is unknown", &[]);
        kif.begin("Who owns a car?", Some("Who owns a car?"));
        kif.question("Who owns a car?", "(exists (?CAR) (and (instance ?CAR Automobile) (possesses ?WHO ?CAR)))", "?WHO owns a car");
        kif.note("Who owns a car?", "a demonstration note");
        println!("{}", kif.summary());
        kif.close();
    }
    println!("written to {}", args[1]);
    Ok(0)
}

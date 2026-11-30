//! Reads the statements the translator needs from SUO-KIF files: format and termFormat
//! (in the languages a filter accepts), instance, subclass, subAttribute, subrelation,
//! domain, domainSubclass, range and rangeSubclass (the port of KifReader.java). An
//! S-expression reader handles comments, nested forms and multi-line strings; a string left
//! open (a missing quote) is detected where the next statement starts, and that statement is
//! skipped with a warning.
//!
//! Major items: [`KifReader::new`], [`KifReader::read`], [`KifReader::read_string`]. Used
//! by `grammar` and `main`.

use crate::template::Template;
use std::path::Path;

/// A termFormat statement: language, symbol, English phrase.
#[derive(Clone, Debug)]
pub struct TermFormat {
    pub language: String,
    pub symbol: String,
    pub phrase: String,
}

/// A pair of constants: (instance A B), (subclass A B) and the like.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Pair {
    pub first: String,
    pub second: String,
}

/// A domain or range: the relation, the argument (0 for a range), the class, and whether it
/// is a subclass declaration (domainSubclass, rangeSubclass).
#[derive(Clone, Debug)]
pub struct Domain {
    pub relation: String,
    pub arg: usize,
    pub cls: String,
    pub subclass: bool,
}

/// A read S-expression: an atom, a string literal, or a list.
enum Form {
    Atom(String),
    Str(String),
    List(Vec<Form>),
}

/// Why reading a statement stopped early.
enum Stop {
    Truncated(usize),
    Eof,
}

/// The statements read from SUO-KIF files.
pub struct KifReader {
    pub templates: Vec<Template>,
    pub terms: Vec<TermFormat>,
    pub instances: Vec<Pair>,
    pub subclasses: Vec<Pair>,
    pub domains: Vec<Domain>,
    pub sub_attributes: Vec<Pair>,
    pub subrelations: Vec<Pair>,
    pub ranges: Vec<Domain>,
    pub warnings: Vec<String>,
    language_filter: Box<dyn Fn(&str) -> bool>,
}

/// The heads of statements whose start, at the beginning of a line, shows that a string
/// before it was left open.
const STATEMENT_HEADS: [&str; 10] =
    ["format", "termFormat", "instance", "subclass", "documentation", "domain", "domainSubclass", "subrelation", "=>", "<=>"];

//=======================================
/// Decide whether a byte is whitespace for the reader (Java's Character.isWhitespace on ASCII).
///
/// * `byte` - the byte
///
/// Returns true if it is.
fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r' | 0x1C..=0x1F)
}

impl KifReader {
    //=======================================
    /// Make a reader that keeps the format and termFormat statements of the languages a
    /// filter accepts.
    ///
    /// * `language_filter` - accepts a language name
    ///
    /// Returns the reader.
    pub fn new(language_filter: impl Fn(&str) -> bool + 'static) -> KifReader {
        KifReader {
            templates: Vec::new(),
            terms: Vec::new(),
            instances: Vec::new(),
            subclasses: Vec::new(),
            domains: Vec::new(),
            sub_attributes: Vec::new(),
            subrelations: Vec::new(),
            ranges: Vec::new(),
            warnings: Vec::new(),
            language_filter: Box::new(language_filter),
        }
    }

    //=======================================
    /// A reader for English (EnglishLanguage and EnglishWrittenLanguage).
    ///
    /// Returns the reader.
    pub fn english() -> KifReader {
        KifReader::new(|lang| lang == "EnglishLanguage" || lang == "EnglishWrittenLanguage")
    }

    //=======================================
    /// Read a file. Side effect: adds its statements and warnings to this reader.
    ///
    /// * `file` - the file
    ///
    /// Returns nothing, or an error if the file cannot be read.
    pub fn read(&mut self, file: &Path) -> Result<(), String> {
        let bytes = std::fs::read(file).map_err(|error| format!("{}: {}", file.display(), error))?;
        let text = String::from_utf8_lossy(&bytes);
        let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.read_string(&text, &name);
        Ok(())
    }

    //=======================================
    /// Read SUO-KIF text. Side effect: adds its statements and warnings to this reader.
    ///
    /// * `text` - the text
    /// * `source_name` - the file's name, for warnings
    pub fn read_string(&mut self, text: &str, source_name: &str) {
        let bytes = text.as_bytes();
        let mut pos = 0;
        loop {
            pos = skip_space(bytes, pos);
            if pos >= bytes.len() {
                break;
            }
            if bytes[pos] != b'(' {
                pos += 1;
                continue;
            }
            let start = pos;
            pos += 1;
            match read_list(text, &mut pos) {
                Ok(form) => self.handle(form, source_name, text, start),
                Err(Stop::Truncated(resume)) => {
                    self.warnings.push(format!("{}:{}: unterminated string, statement skipped", source_name, line_of(bytes, start)));
                    pos = resume;
                }
                Err(Stop::Eof) => {
                    self.warnings.push(format!("{}:{}: unexpected end of file", source_name, line_of(bytes, start)));
                    break;
                }
            }
        }
    }

    //=======================================
    /// Keep a statement if it is of a kind the translator needs. Side effect: adds it.
    ///
    /// * `form` - the statement
    /// * `src` - the file's name, for warnings
    /// * `text` - the whole text, for line numbers
    /// * `offset` - where the statement starts
    fn handle(&mut self, form: Form, src: &str, text: &str, offset: usize) {
        let Form::List(fields) = form else { return };
        let Some(Form::Atom(head)) = fields.first() else { return };
        let constant = |form: &Form| match form {
            Form::Atom(name) => !name.is_empty() && !name.starts_with('?') && !name.starts_with('@'),
            _ => false,
        };
        let atom = |form: &Form| match form {
            Form::Atom(name) => name.clone(),
            _ => String::new(),
        };
        match head.as_str() {
            "format" | "termFormat" => {
                if fields.len() != 4 || !constant(&fields[1]) || !constant(&fields[2]) {
                    return;
                }
                let Form::Str(value) = &fields[3] else { return };
                let (lang, name) = (atom(&fields[1]), atom(&fields[2]));
                if !(self.language_filter)(&lang) {
                    return;
                }
                if head == "termFormat" {
                    self.terms.push(TermFormat { language: lang, symbol: name, phrase: value.clone() });
                } else {
                    let template = Template::new(&lang, &name, value);
                    if template.is_supported() {
                        self.templates.push(template);
                    } else {
                        self.warnings.push(format!("{}:{}: {}: {}, skipped", src, line_of(text.as_bytes(), offset), name,
                                                   template.problem().unwrap_or("")));
                    }
                }
            }
            "instance" | "subclass" | "subAttribute" | "subrelation" => {
                if fields.len() != 3 || !constant(&fields[1]) || !constant(&fields[2]) {
                    return;
                }
                let pair = Pair { first: atom(&fields[1]), second: atom(&fields[2]) };
                match head.as_str() {
                    "instance" => self.instances.push(pair),
                    "subclass" => self.subclasses.push(pair),
                    "subAttribute" => self.sub_attributes.push(pair),
                    _ => self.subrelations.push(pair),
                }
            }
            "range" | "rangeSubclass" => {
                if fields.len() != 3 || !constant(&fields[1]) || !constant(&fields[2]) {
                    return;
                }
                self.ranges.push(Domain { relation: atom(&fields[1]), arg: 0, cls: atom(&fields[2]), subclass: head == "rangeSubclass" });
            }
            "domain" | "domainSubclass" => {
                if fields.len() != 4 || !constant(&fields[1]) || !constant(&fields[3]) {
                    return;
                }
                let Form::Atom(arg) = &fields[2] else { return };
                if arg.is_empty() || !arg.bytes().all(|b| b.is_ascii_digit()) {
                    return;
                }
                let Ok(number) = arg.parse::<usize>() else { return };
                self.domains.push(Domain { relation: atom(&fields[1]), arg: number, cls: atom(&fields[3]), subclass: head == "domainSubclass" });
            }
            _ => {}
        }
    }
}

//=======================================
/// Skip whitespace and comments.
///
/// * `bytes` - the text
/// * `pos` - where to start
///
/// Returns where the next form starts.
fn skip_space(bytes: &[u8], mut pos: usize) -> usize {
    while pos < bytes.len() {
        if bytes[pos] == b';' {
            while pos < bytes.len() && bytes[pos] != b'\n' {
                pos += 1;
            }
        } else if is_space(bytes[pos]) {
            pos += 1;
        } else {
            break;
        }
    }
    pos
}

//=======================================
/// Read a list after its opening parenthesis.
///
/// * `text` - the text
/// * `pos` - the position (side effect: moved past the list)
///
/// Returns the list, or why reading stopped.
fn read_list(text: &str, pos: &mut usize) -> Result<Form, Stop> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    loop {
        *pos = skip_space(bytes, *pos);
        let Some(&byte) = bytes.get(*pos) else { return Err(Stop::Eof) };
        match byte {
            b')' => {
                *pos += 1;
                return Ok(Form::List(out));
            }
            b'(' => {
                *pos += 1;
                out.push(read_list(text, pos)?);
            }
            b'"' => {
                *pos += 1;
                out.push(read_str(text, pos)?);
            }
            _ => out.push(read_atom(text, pos)),
        }
    }
}

//=======================================
/// Read a string literal after its opening quote. Newlines and the spaces around them
/// become one space. A newline followed by the start of a statement means the string was
/// left open.
///
/// * `text` - the text
/// * `pos` - the position (side effect: moved past the string)
///
/// Returns the string, or why reading stopped.
fn read_str(text: &str, pos: &mut usize) -> Result<Form, Stop> {
    let bytes = text.as_bytes();
    let start = *pos;
    let mut out = String::new();
    let mut piece_start = start;
    loop {
        let Some(&byte) = bytes.get(*pos) else { return Err(Stop::Eof) };
        *pos += 1;
        if byte == b'\\' && *pos < bytes.len() {
            out.push_str(&text[piece_start..*pos - 1]);
            let next_len = text[*pos..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&text[*pos..*pos + next_len]);
            *pos += next_len;
            piece_start = *pos;
            continue;
        }
        if byte == b'"' {
            out.push_str(&text[piece_start..*pos - 1]);
            return Ok(Form::Str(collapse_newlines(&out)));
        }
        if byte == b'\n' && statement_starts(bytes, *pos) {
            return Err(Stop::Truncated(*pos));
        }
    }
}

//=======================================
/// Decide whether a statement such as "(format " starts at a position.
///
/// * `bytes` - the text
/// * `pos` - the position
///
/// Returns true if it does.
fn statement_starts(bytes: &[u8], pos: usize) -> bool {
    if bytes.get(pos) != Some(&b'(') {
        return false;
    }
    STATEMENT_HEADS.iter().any(|head| {
        let end = pos + 1 + head.len();
        bytes.get(pos + 1..end) == Some(head.as_bytes()) && bytes.get(end).map_or(false, |&b| is_space(b) || b == b')')
    })
}

//=======================================
/// Replace each run of whitespace that holds a newline by one space, as
/// `replaceAll("\\s*\\n\\s*", " ")`.
///
/// * `text` - the text
///
/// Returns the new text.
fn collapse_newlines(text: &str) -> String {
    if !text.contains('\n') {
        return text.to_string();
    }
    let java_space = |c: char| matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r');
    let mut out = String::with_capacity(text.len());
    let mut run = String::new();
    for c in text.chars() {
        if java_space(c) {
            run.push(c);
            continue;
        }
        flush_run(&mut run, &mut out);
        out.push(c);
    }
    flush_run(&mut run, &mut out);
    out
}

//=======================================
/// Write a run of whitespace: one space if it holds a newline, else as it is (the spaces
/// before and after its first and last newlines go with it). Side effect: clears the run.
///
/// * `run` - the whitespace
/// * `out` - where it goes
fn flush_run(run: &mut String, out: &mut String) {
    if run.contains('\n') {
        out.push(' ');
    } else {
        out.push_str(run);
    }
    run.clear();
}

//=======================================
/// Read an atom: up to whitespace, a parenthesis, a quote or a comment.
///
/// * `text` - the text
/// * `pos` - the position (side effect: moved past the atom)
///
/// Returns the atom.
fn read_atom(text: &str, pos: &mut usize) -> Form {
    let bytes = text.as_bytes();
    let start = *pos;
    while *pos < bytes.len() {
        let byte = bytes[*pos];
        if is_space(byte) || byte == b'(' || byte == b')' || byte == b'"' || byte == b';' {
            break;
        }
        *pos += 1;
    }
    Form::Atom(text[start..*pos].to_string())
}

//=======================================
/// The line number of an offset.
///
/// * `bytes` - the text
/// * `offset` - the offset
///
/// Returns the line, counting from 1.
fn line_of(bytes: &[u8], offset: usize) -> usize {
    1 + bytes[..offset.min(bytes.len())].iter().filter(|&&b| b == b'\n').count()
}

//=======================================
/// Print the command line interface.
pub fn show_help() {
    println!("KifReader class: read the statements the translator needs from SUO-KIF files");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  c <file.kif>... - count the statements of each kind read from the files");
    println!("  f <file.kif> <relation> - print the English format templates of a relation");
    println!("  t <file.kif> <term> - print the English names (termFormat) of a term");
    println!("  w <file.kif>... - print the warnings, such as unterminated strings");
}

//=======================================
/// Run the command line interface: see [`show_help`].
///
/// * `args` - the option and its arguments
///
/// Returns the exit status, or an error if a file cannot be read.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    let mut reader = KifReader::english();
    match args[0].as_str() {
        "-c" | "-w" => {
            for file in &args[1..] {
                reader.read(Path::new(file))?;
            }
            if args[0] == "-w" {
                reader.warnings.iter().for_each(|warning| println!("{}", warning));
                return Ok(0);
            }
            println!("{} format, {} termFormat, {} instance, {} subclass, {} subAttribute, {} subrelation, {} domain/domainSubclass, {} range/rangeSubclass, {} warnings",
                     reader.templates.len(), reader.terms.len(), reader.instances.len(), reader.subclasses.len(),
                     reader.sub_attributes.len(), reader.subrelations.len(), reader.domains.len(), reader.ranges.len(),
                     reader.warnings.len());
        }
        "-f" | "-t" => {
            if args.len() < 3 {
                show_help();
                return Ok(0);
            }
            reader.read(Path::new(&args[1]))?;
            if args[0] == "-f" {
                for template in reader.templates.iter().filter(|t| t.relation == args[2]) {
                    println!("{}", template.source);
                }
            } else {
                for term in reader.terms.iter().filter(|t| t.symbol == args[2]) {
                    println!("{}", term.phrase);
                }
            }
        }
        _ => show_help(),
    }
    Ok(0)
}

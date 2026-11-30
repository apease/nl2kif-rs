//! A SUMO English format template, such as "%1 is %n a &%part of %2", compiled into the
//! sequences of words and argument slots that the grammar's state graph is built from: one
//! for the positive form and one for the negated form (the port of Template.java).
//!
//! The markup understood: `%1` ... arguments; `%n` (or `%n{not}`) words that appear only in
//! the negated form; `%p{...}` words only in the positive form; `%*`, `%*[,]`, `%*{2-}[,]`
//! a list of arguments with a delimiter; `&%` hyperlink marks, dropped; `%qp{...}` question
//! markup, accepted when the template still states every argument. A suffix glued to an
//! argument ("%1s", "%2(s)") is kept with its slot.
//!
//! Major items: [`Template::new`], [`Template::expand`], [`Element`]. Used by `kif_reader`
//! and `grammar`.

use crate::jre::regex::Regex;
use crate::tokenizer;

/// When a segment of the template appears.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cond {
    Always,
    NegOnly,
    PosOnly,
}

/// A piece of the template: literal text, an argument, or the list.
#[derive(Clone, Debug)]
struct Segment {
    text: Option<String>,
    arg: usize,
    cond: Cond,
}

/// An element of an expanded template: a word, an argument slot (possibly with a suffix
/// glued to it), or a list slot.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Element {
    /// The word, in lower case, or None for a slot.
    pub word: Option<String>,
    /// The argument number; for a list, the first argument.
    pub arg: usize,
    /// For an argument: text glued to its end ("" if none).
    pub suffix: String,
    /// Whether the suffix is optional ("%2(s)").
    pub optional_suffix: bool,
    /// For a list slot, the delimiter.
    pub delim: Option<String>,
}

impl Element {
    //=======================================
    /// A word element.
    ///
    /// * `text` - the word
    ///
    /// Returns the element, with the word in lower case.
    pub fn word(text: &str) -> Element {
        Element { word: Some(text.to_lowercase()), arg: 0, suffix: String::new(), optional_suffix: false, delim: None }
    }

    //=======================================
    /// An argument slot.
    ///
    /// * `number` - the argument number
    ///
    /// Returns the element.
    pub fn arg(number: usize) -> Element {
        Element { word: None, arg: number, suffix: String::new(), optional_suffix: false, delim: None }
    }

    //=======================================
    /// A list slot.
    ///
    /// * `from` - the first argument of the list
    /// * `delim` - the delimiter
    ///
    /// Returns the element.
    pub fn list(from: usize, delim: &str) -> Element {
        Element { word: None, arg: from, suffix: String::new(), optional_suffix: false, delim: Some(delim.to_string()) }
    }

    //=======================================
    /// This argument slot with a suffix.
    ///
    /// * `text` - the suffix
    /// * `optional` - whether it is optional
    ///
    /// Returns the new element.
    fn with_suffix(&self, text: &str, optional: bool) -> Element {
        Element { word: None, arg: self.arg, suffix: text.to_lowercase(), optional_suffix: optional, delim: None }
    }

    //=======================================
    /// Decide whether the element is an argument slot.
    ///
    /// Returns true if it is.
    pub fn is_arg(&self) -> bool {
        self.word.is_none() && self.delim.is_none()
    }

    //=======================================
    /// Decide whether the element is a list slot.
    ///
    /// Returns true if it is.
    pub fn is_list(&self) -> bool {
        self.delim.is_some()
    }

    //=======================================
    /// The element as an edge label of the state graph: the word, "%1", "%1|s", "%2|s?",
    /// or "%*1|," for a list.
    ///
    /// Returns the label.
    pub fn label(&self) -> String {
        if let Some(delim) = &self.delim {
            return format!("%*{}|{}", self.arg, delim);
        }
        if self.word.is_none() {
            return if self.suffix.is_empty() {
                format!("%{}", self.arg)
            } else {
                format!("%{}|{}{}", self.arg, self.suffix, if self.optional_suffix { "?" } else { "" })
            };
        }
        self.word.clone().unwrap()
    }

    //=======================================
    /// Read an element from its label (see [`Element::label`]).
    ///
    /// * `label` - the label
    ///
    /// Returns the element.
    pub fn from_label(label: &str) -> Element {
        if let Some(rest) = label.strip_prefix("%*") {
            let bar = rest.find('|').unwrap_or(rest.len());
            return Element::list(rest[..bar].parse().unwrap_or(1), rest.get(bar + 1..).unwrap_or(""));
        }
        let bytes = label.as_bytes();
        if bytes.len() > 1 && bytes[0] == b'%' && bytes[1].is_ascii_digit() {
            return match label.find('|') {
                None => Element::arg(label[1..].parse().unwrap_or(0)),
                Some(bar) => {
                    let suffix = &label[bar + 1..];
                    let optional = suffix.ends_with('?');
                    Element::arg(label[1..bar].parse().unwrap_or(0))
                        .with_suffix(if optional { &suffix[..suffix.len() - 1] } else { suffix }, optional)
                }
            };
        }
        Element::word(label)
    }
}

impl std::fmt::Display for Element {
    //=======================================
    /// Write the element's label.
    ///
    /// * `out` - the formatter
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{}", self.label())
    }
}

/// A compiled format template.
#[derive(Clone, Debug)]
pub struct Template {
    /// The language, such as EnglishLanguage.
    pub language: String,
    /// The relation the template is for.
    pub relation: String,
    /// The template as written.
    pub source: String,
    segments: Vec<Segment>,
    arity: usize,
    list_from: usize,
    list_delim: String,
    supported: bool,
    has_question_markup: bool,
    problem: Option<String>,
}

impl Template {
    //=======================================
    /// Compile a template.
    ///
    /// * `language` - its language
    /// * `relation` - its relation
    /// * `source` - the template text
    ///
    /// Returns the template (see [`Template::is_supported`] for whether it can be used).
    pub fn new(language: &str, relation: &str, source: &str) -> Template {
        let mut template = Template {
            language: language.to_string(),
            relation: relation.to_string(),
            source: source.to_string(),
            segments: Vec::new(),
            arity: 0,
            list_from: 0,
            list_delim: " ".to_string(),
            supported: true,
            has_question_markup: false,
            problem: None,
        };
        template.compile();
        template
    }

    //=======================================
    /// The number of arguments (the highest argument number).
    ///
    /// Returns the arity.
    pub fn arity(&self) -> usize {
        self.arity
    }

    //=======================================
    /// Decide whether the template has a `%*` list.
    ///
    /// Returns true if it does.
    pub fn has_list(&self) -> bool {
        self.list_from > 0
    }

    //=======================================
    /// The first argument of the list.
    ///
    /// Returns it (0 if there is no list).
    pub fn list_from(&self) -> usize {
        self.list_from
    }

    //=======================================
    /// The list's delimiter.
    ///
    /// Returns it.
    pub fn list_delim(&self) -> &str {
        &self.list_delim
    }

    //=======================================
    /// Decide whether the template can be used.
    ///
    /// Returns true if it can.
    pub fn is_supported(&self) -> bool {
        self.supported
    }

    //=======================================
    /// Why the template cannot be used.
    ///
    /// Returns the reason, or None.
    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    //=======================================
    /// Decide whether the relation is a function (its name ends in Fn).
    ///
    /// Returns true if it is.
    pub fn is_function(&self) -> bool {
        self.relation.ends_with("Fn")
    }

    //=======================================
    /// Compile the source into segments. Side effect: sets the segments, the arity, the
    /// list and, for an unusable template, the problem.
    fn compile(&mut self) {
        let source = self.source.clone();
        let bytes = source.as_bytes();
        let mut text = String::new();
        let mut index: isize = 0;
        while index >= 0 && (index as usize) < source.len() {
            let at = index as usize;
            let c = source[at..].chars().next().unwrap();
            if c == '&' && at + 1 < source.len() && bytes[at + 1] == b'%' {
                index += 2;
                continue;
            }
            if c != '%' || at + 1 >= source.len() {
                text.push(c);
                index += c.len_utf8() as isize;
                continue;
            }
            let code = source[at + 1..].chars().next().unwrap();
            if code.is_ascii_digit() {
                self.flush(&mut text);
                index = self.compile_argument(at) as isize;
            } else if code == 'n' || code == 'p' {
                self.flush(&mut text);
                index = self.compile_polarity(at, code);
            } else if code == '*' {
                index = self.compile_list(at, &mut text);
            } else if self.is_question_markup(at) {
                index = self.compile_question_markup(at);
            } else if code == '%' {
                text.push('%');
                index += 2;
            } else {
                text.push(c);
                index += 1;
            }
        }
        if index < 0 {
            return;
        }
        self.flush(&mut text);
        if self.arity == 0 && self.list_from == 0 {
            self.fail("template has no arguments");
            return;
        }
        if self.has_question_markup {
            self.check_states_every_argument();
        }
    }

    //=======================================
    /// Compile an argument such as %2. Side effect: adds a segment.
    ///
    /// * `index` - where it starts
    ///
    /// Returns where it ends.
    fn compile_argument(&mut self, index: usize) -> usize {
        let caps = Regex::cached(r"%(\d+)").find_at(&self.source, index).unwrap();
        let number: usize = caps.group(1).parse().unwrap();
        self.segments.push(Segment { text: None, arg: number, cond: Cond::Always });
        self.arity = self.arity.max(number);
        caps.end()
    }

    //=======================================
    /// Compile %n, %n{...} or %p{...}. Side effect: adds a segment.
    ///
    /// * `index` - where it starts
    /// * `code` - n or p
    ///
    /// Returns where it ends, or -1 for an unclosed brace.
    fn compile_polarity(&mut self, index: usize, code: char) -> isize {
        let cond = if code == 'n' { Cond::NegOnly } else { Cond::PosOnly };
        let after = index + 2;
        if after < self.source.len() && self.source.as_bytes()[after] == b'{' {
            let Some(close) = self.source[after..].find('}').map(|k| k + after) else {
                self.fail("unclosed {");
                return -1;
            };
            let inner = self.source[after + 1..close].replace("&%", "");
            self.segments.push(Segment { text: Some(inner), arg: 0, cond });
            return close as isize + 1;
        }
        if code == 'n' {
            self.segments.push(Segment { text: Some("not".to_string()), arg: 0, cond });
        }
        after as isize
    }

    //=======================================
    /// Compile a list %*, %*[,], %*{2-}[,]. Side effect: adds a segment and sets the list.
    ///
    /// * `index` - where it starts
    /// * `text` - the pending literal text (side effect: flushed)
    ///
    /// Returns where it ends, or -1 for a second list.
    fn compile_list(&mut self, index: usize, text: &mut String) -> isize {
        if self.list_from > 0 {
            self.fail("more than one %* list");
            return -1;
        }
        let caps = Regex::cached(r"%\*(?:\{([^}]*)})?(?:\[([^\]]*)])?").find_at(&self.source, index).unwrap();
        let (range, delim) = (caps.get(1).map(str::to_string), caps.get(2).map(str::to_string));
        let end = caps.end();
        self.flush(text);
        self.list_from = 1;
        if let Some(range) = range.filter(|r| !crate::jre::jstr::is_blank(r)) {
            if let Some(number) = Regex::cached(r"\d+").find(&range) {
                self.list_from = number.group(0).parse().unwrap();
            }
        }
        self.list_delim = match delim {
            None => " ".to_string(),
            Some(d) if d.is_empty() || crate::jre::jstr::trim(&d).is_empty() => " ".to_string(),
            Some(d) => crate::jre::jstr::trim(&d).to_string(),
        };
        self.segments.push(Segment { text: None, arg: 0, cond: Cond::Always });
        self.arity = self.arity.max(self.list_from.saturating_sub(1));
        end as isize
    }

    //=======================================
    /// Decide whether question markup %qp{ or %qn{ starts here.
    ///
    /// * `index` - the position of the %
    ///
    /// Returns true if it does.
    fn is_question_markup(&self, index: usize) -> bool {
        let bytes = self.source.as_bytes();
        bytes.get(index + 1) == Some(&b'q') && index + 3 < bytes.len()
            && (bytes[index + 2] == b'p' || bytes[index + 2] == b'n') && bytes[index + 3] == b'{'
    }

    //=======================================
    /// Skip question markup; a question form (what, where ...) makes the template unusable.
    /// Side effect: notes that there is question markup.
    ///
    /// * `index` - the position of the %
    ///
    /// Returns where it ends, or -1.
    fn compile_question_markup(&mut self, index: usize) -> isize {
        let Some(close) = self.source[index + 3..].find('}').map(|k| k + index + 3) else {
            self.fail("unclosed {");
            return -1;
        };
        self.has_question_markup = true;
        let raw = self.source[index + 4..close].to_string();
        let query = crate::jre::jstr::trim(&raw).to_lowercase();
        if crate::jre::regex::matches(&query, r"(what|where|who|whom|which|when|how)\b.*") {
            self.fail(&format!("question form (\"{} ...\")", raw));
            return -1;
        }
        close as isize + 1
    }

    //=======================================
    /// With question markup, every argument must still be stated. Side effect: may make the
    /// template unusable.
    fn check_states_every_argument(&mut self) {
        let printed: std::collections::HashSet<usize> =
            self.segments.iter().filter(|s| s.text.is_none() && s.arg > 0).map(|s| s.arg).collect();
        for number in 1..=self.arity {
            if !printed.contains(&number) && !(self.list_from > 0 && number >= self.list_from) {
                self.fail(&format!("question form (argument {} is asked for, not stated)", number));
                return;
            }
        }
    }

    //=======================================
    /// Add pending literal text as a segment. Side effect: clears the text.
    ///
    /// * `text` - the text
    fn flush(&mut self, text: &mut String) {
        if !text.is_empty() {
            self.segments.push(Segment { text: Some(text.clone()), arg: 0, cond: Cond::Always });
            text.clear();
        }
    }

    //=======================================
    /// Make the template unusable. Side effect: sets the problem.
    ///
    /// * `why` - the reason
    fn fail(&mut self, why: &str) {
        self.supported = false;
        self.problem = Some(why.to_string());
    }

    //=======================================
    /// The words and slots of one polarity of the template.
    ///
    /// * `negated` - true for the negated form
    ///
    /// Returns the elements.
    pub fn expand(&self, negated: bool) -> Vec<Element> {
        // the string for this polarity with slot markers, so that a suffix such as
        // "&%want%p{s}" joins its word ("wants" / "want")
        let mut marked = String::new();
        for segment in &self.segments {
            if segment.cond == Cond::NegOnly && !negated || segment.cond == Cond::PosOnly && negated {
                continue;
            }
            match &segment.text {
                Some(text) => marked.push_str(text),
                None if segment.arg > 0 => marked.push_str(&format!(" «{}»", segment.arg)),
                None => marked.push_str(" «*» "),
            }
        }
        let marker = Regex::cached(r"«(\d+|\*)»");
        let mut out: Vec<Element> = Vec::new();
        let mut pending: Vec<String> = Vec::new();
        for word in tokenizer::tokenize(&marked) {
            let mut last = 0;
            let mut any = false;
            for caps in marker.find_all(&word) {
                any = true;
                if caps.start() > last {
                    pending.push(word[last..caps.start()].to_string());
                }
                flush_words(&mut pending, &mut out);
                out.push(if caps.group(1) == "*" {
                    Element::list(self.list_from, &self.list_delim)
                } else {
                    Element::arg(caps.group(1).parse().unwrap())
                });
                last = caps.end();
            }
            let rest = &word[last..];
            if !any {
                pending.push(word.clone());
                continue;
            }
            if rest.is_empty() {
                continue;
            }
            let prev = out.last().unwrap().clone();
            if prev.is_arg() && rest.eq_ignore_ascii_case("(s)") {
                *out.last_mut().unwrap() = prev.with_suffix("s", true);
            } else if prev.is_arg() && crate::jre::jstr::is_letter(rest.chars().next().unwrap()) {
                *out.last_mut().unwrap() = prev.with_suffix(rest, false);
            } else {
                pending.extend(tokenizer::tokenize(&rest.replace('(', " ( ").replace(')', " ) ")));
            }
        }
        flush_words(&mut pending, &mut out);
        out
    }

    //=======================================
    /// Decide whether the template has a negated form (any %n or %p markup).
    ///
    /// Returns true if it does.
    pub fn has_negated_form(&self) -> bool {
        self.segments.iter().any(|segment| segment.cond != Cond::Always)
    }
}

impl std::fmt::Display for Template {
    //=======================================
    /// Write the template as its SUO-KIF statement.
    ///
    /// * `out` - the formatter
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "(format {} {} \"{}\")", self.language, self.relation, self.source)
    }
}

//=======================================
/// Add pending words, normalized, as word elements. Side effect: clears the words.
///
/// * `words` - the words
/// * `out` - the elements
fn flush_words(words: &mut Vec<String>, out: &mut Vec<Element>) {
    if words.is_empty() {
        return;
    }
    for (_, lower) in tokenizer::normalize(words) {
        out.push(Element::word(&lower));
    }
    words.clear();
}

//=======================================
/// Write a list of elements as Java prints a List: [a, b].
///
/// * `elements` - the elements
///
/// Returns the text.
pub fn list_text(elements: &[Element]) -> String {
    format!("[{}]", elements.iter().map(Element::label).collect::<Vec<_>>().join(", "))
}

//=======================================
/// Print the command line interface.
pub fn show_help() {
    println!("Template class: compile a SUMO format template into word and argument sequences");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  e <relation> \"<format>\" - print the positive and the negated sequences of the template,");
    println!("      or why it cannot be used");
}

//=======================================
/// Run the command line interface: see [`show_help`].
///
/// * `args` - the option and its arguments
///
/// Returns the exit status.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 3 || args[0] != "-e" {
        show_help();
        return Ok(0);
    }
    let template = Template::new("EnglishLanguage", &args[1], &args[2]);
    if !template.is_supported() {
        println!("not usable: {}", template.problem().unwrap_or(""));
        return Ok(0);
    }
    println!("arity {}{}", template.arity(),
             if template.has_list() { format!(", list from argument {}", template.list_from()) } else { String::new() });
    println!("positive: {}", list_text(&template.expand(false)));
    if template.has_negated_form() {
        println!("negated:  {}", list_text(&template.expand(true)));
    }
    Ok(0)
}

//! A regular expression engine with the syntax and the matching rules of java.util.regex,
//! for the patterns NL2KIF uses: groups (capturing and not), alternation, greedy and lazy
//! quantifiers (`*`, `+`, `?`, `{n}`, `{n,}`, `{n,m}`), character classes with ranges,
//! negation and the escapes `\w \d \s \W \D \S \b \B \R`, anchors `^` and `$` (which, as in
//! Java, also matches before a final line terminator), lookahead `(?=...)` `(?!...)`,
//! bounded-length lookbehind `(?<=...)` `(?<!...)`, back references `\1`, and the inline flags
//! `(?i)` (ASCII case folding, as Java without UNICODE_CASE), `(?s)` (dot matches line
//! terminators) and `(?m)` (`^` and `$` match at line terminators too); `\A`, `\Z` and `\z`.
//!
//! Matching is by backtracking, on the characters of the text, so that the leftmost match
//! and the group contents are those Java finds. Positions in the results are byte offsets of
//! the Rust string. Compiled patterns are cached per thread ([`Regex::cached`]).
//!
//! Major items: [`Regex::new`], [`Regex::is_match_full`] (Java's `matches`),
//! [`Regex::find_at`] (Java's `Matcher.find`), [`Regex::replace_all`] (Java's `replaceAll`,
//! with `$n` group references), [`Regex::split`] (Java's `String.split`), and the helper
//! functions [`matches`], [`replace_all`], [`replace_first`] and [`split`] that take the
//! pattern as text, as Java's String methods do.

use std::cell::RefCell;
use crate::jre::fxhash::HashMap;
use std::rc::Rc;

/// A set of characters: ranges, the class escapes, and whether it is negated.
#[derive(Clone, Debug)]
struct CharSet {
    ranges: Vec<(char, char)>,
    classes: Vec<ClassKind>,
    subsets: Vec<CharSet>,
    negated: bool,
    icase: bool,
}

/// The class escapes: `\w`, `\d`, `\s` and their negations.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ClassKind {
    Word,
    Digit,
    Space,
    NotWord,
    NotDigit,
    NotSpace,
}

//=======================================
/// Decide whether a character is in one of the class escapes, with Java's ASCII meanings.
///
/// * `kind` - the class
/// * `c` - the character
///
/// Returns true if the character is in the class.
fn in_class(kind: ClassKind, c: char) -> bool {
    match kind {
        ClassKind::Word => c.is_ascii_alphanumeric() || c == '_',
        ClassKind::Digit => c.is_ascii_digit(),
        ClassKind::Space => matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r'),
        ClassKind::NotWord => !(c.is_ascii_alphanumeric() || c == '_'),
        ClassKind::NotDigit => !c.is_ascii_digit(),
        ClassKind::NotSpace => !matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r'),
    }
}

impl CharSet {
    //=======================================
    /// Decide whether a character is in the set.
    ///
    /// * `c` - the character
    ///
    /// Returns true if it is.
    fn contains(&self, c: char) -> bool {
        let found = self.contains_plain(c)
            || (self.icase
                && ((c.is_ascii_uppercase() && self.contains_plain(c.to_ascii_lowercase()))
                    || (c.is_ascii_lowercase() && self.contains_plain(c.to_ascii_uppercase()))));
        found != self.negated
    }

    //=======================================
    /// Decide whether a character is in the set's ranges, classes or nested sets, with no
    /// case folding and no negation.
    ///
    /// * `c` - the character
    ///
    /// Returns true if it is.
    fn contains_plain(&self, c: char) -> bool {
        self.ranges.iter().any(|&(lo, hi)| lo <= c && c <= hi)
            || self.classes.iter().any(|&kind| in_class(kind, c))
            || self.subsets.iter().any(|set| set.contains(c))
    }
}

/// One instruction of a compiled pattern.
#[derive(Clone, Debug)]
enum Inst {
    Char(char, bool),
    Any(bool),
    Set(Rc<CharSet>),
    Start(bool),
    End(u8),
    WordBoundary(bool),
    LineBreak,
    Split(usize, usize),
    Jmp(usize),
    Save(usize),
    Backref(usize, bool),
    Look { ahead: bool, negated: bool, start: usize, end: usize, min: usize, max: usize },
    Mark(usize),
    Progress(usize),
    Match,
}

/// A node of the parsed pattern.
#[derive(Clone, Debug)]
enum Node {
    Char(char, bool),
    Any(bool),
    Set(Rc<CharSet>),
    Start(bool),
    End(u8),
    WordBoundary(bool),
    LineBreak,
    Group(Box<Node>, Option<usize>),
    Concat(Vec<Node>),
    Alt(Vec<Node>),
    Repeat { node: Box<Node>, min: u32, max: Option<u32>, greedy: bool },
    Backref(usize, bool),
    Look { ahead: bool, negated: bool, node: Box<Node> },
    Empty,
}

/// A compiled regular expression.
#[derive(Debug)]
pub struct Regex {
    prog: Vec<Inst>,
    groups: usize,
    marks: usize,
    source: String,
}

/// A match: the byte offsets of the whole match and of each group (None for a group that
/// took no part).
#[derive(Clone, Debug)]
pub struct Captures<'t> {
    text: &'t str,
    spans: Vec<Option<(usize, usize)>>,
}

impl<'t> Captures<'t> {
    //=======================================
    /// The text of a group, as Java's `Matcher.group(n)`.
    ///
    /// * `n` - the group (0 for the whole match)
    ///
    /// Returns the text, or None if the group took no part in the match.
    pub fn get(&self, n: usize) -> Option<&'t str> {
        self.spans.get(n).copied().flatten().map(|(start, end)| &self.text[start..end])
    }

    //=======================================
    /// The text of a group, or "" if it took no part (for groups that always take part).
    ///
    /// * `n` - the group
    ///
    /// Returns the text.
    pub fn group(&self, n: usize) -> &'t str {
        self.get(n).unwrap_or("")
    }

    //=======================================
    /// The byte offsets of a group.
    ///
    /// * `n` - the group (0 for the whole match)
    ///
    /// Returns (start, end), or None if the group took no part.
    pub fn span(&self, n: usize) -> Option<(usize, usize)> {
        self.spans.get(n).copied().flatten()
    }

    //=======================================
    /// Where the whole match starts.
    ///
    /// Returns its byte offset.
    pub fn start(&self) -> usize {
        self.spans[0].unwrap().0
    }

    //=======================================
    /// Where the whole match ends.
    ///
    /// Returns its byte offset.
    pub fn end(&self) -> usize {
        self.spans[0].unwrap().1
    }

    //=======================================
    /// The number of capturing groups in the pattern.
    ///
    /// Returns the number (not counting group 0).
    pub fn len(&self) -> usize {
        self.spans.len() - 1
    }
}

/// The parser of a pattern's text.
struct Parser<'p> {
    chars: Vec<char>,
    pos: usize,
    groups: usize,
    icase: bool,
    dotall: bool,
    multiline: bool,
    source: &'p str,
}

impl<'p> Parser<'p> {
    //=======================================
    /// Report a syntax error in the pattern.
    ///
    /// * `what` - what is wrong
    ///
    /// Returns the error message.
    fn error(&self, what: &str) -> String {
        format!("{} near index {} in the regular expression {}", what, self.pos, self.source)
    }

    //=======================================
    /// Look at the next character.
    ///
    /// Returns it, or None at the end.
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    //=======================================
    /// Parse an alternation: branches separated by `|`.
    ///
    /// Returns the node.
    fn parse_alt(&mut self) -> Result<Node, String> {
        let mut branches = vec![self.parse_concat()?];
        while self.peek() == Some('|') {
            self.pos += 1;
            branches.push(self.parse_concat()?);
        }
        Ok(if branches.len() == 1 { branches.pop().unwrap() } else { Node::Alt(branches) })
    }

    //=======================================
    /// Parse a sequence of quantified atoms, up to `|`, `)` or the end. Side effect: inline
    /// flags change the parser's flags for the rest of the enclosing group.
    ///
    /// Returns the node.
    fn parse_concat(&mut self) -> Result<Node, String> {
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' {
                break;
            }
            if let Some(atom) = self.parse_atom()? {
                let quantified = self.parse_quantifier(atom)?;
                items.push(quantified);
            }
        }
        Ok(match items.len() {
            0 => Node::Empty,
            1 => items.pop().unwrap(),
            _ => Node::Concat(items),
        })
    }

    //=======================================
    /// Parse a quantifier after an atom, if there is one.
    ///
    /// * `atom` - the atom
    ///
    /// Returns the atom, repeated if a quantifier follows.
    fn parse_quantifier(&mut self, atom: Node) -> Result<Node, String> {
        let (min, max) = match self.peek() {
            Some('*') => { self.pos += 1; (0, None) }
            Some('+') => { self.pos += 1; (1, None) }
            Some('?') => { self.pos += 1; (0, Some(1)) }
            Some('{') => {
                let save = self.pos;
                self.pos += 1;
                let low = self.parse_number();
                let Some(low) = low else { self.pos = save; return Ok(atom) };
                let high = if self.peek() == Some(',') {
                    self.pos += 1;
                    self.parse_number()
                } else {
                    Some(low)
                };
                if self.peek() != Some('}') {
                    return Err(self.error("unclosed counted repetition"));
                }
                self.pos += 1;
                (low, high)
            }
            _ => return Ok(atom),
        };
        let mut greedy = true;
        if self.peek() == Some('?') {
            self.pos += 1;
            greedy = false;
        } else if self.peek() == Some('+') {
            self.pos += 1;           // possessive: treated as greedy (not used by NL2KIF)
        }
        Ok(Node::Repeat { node: Box::new(atom), min, max, greedy })
    }

    //=======================================
    /// Parse a decimal number.
    ///
    /// Returns the number, or None if there are no digits.
    fn parse_number(&mut self) -> Option<u32> {
        let start = self.pos;
        while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            self.pos += 1;
        }
        if start == self.pos {
            return None;
        }
        self.chars[start..self.pos].iter().collect::<String>().parse().ok()
    }

    //=======================================
    /// Parse one atom: a character, `.`, a class, a group, an anchor or an escape.
    ///
    /// Returns the atom, or None for an inline flag group, which matches nothing.
    fn parse_atom(&mut self) -> Result<Option<Node>, String> {
        let c = self.peek().unwrap();
        self.pos += 1;
        Ok(Some(match c {
            '.' => Node::Any(self.dotall),
            '^' => Node::Start(self.multiline),
            '$' => Node::End(if self.multiline { 1 } else { 0 }),
            '[' => Node::Set(Rc::new(self.parse_class()?)),
            '(' => return self.parse_group(),
            '\\' => self.parse_escape()?,
            _ => Node::Char(c, self.icase),
        }))
    }

    //=======================================
    /// Parse a group after its `(`: capturing, non-capturing, lookaround, or inline flags.
    ///
    /// Returns the group, or None for an inline flag group.
    fn parse_group(&mut self) -> Result<Option<Node>, String> {
        if self.peek() == Some('?') {
            self.pos += 1;
            let kind = self.peek();
            match kind {
                Some(':') => {
                    self.pos += 1;
                    let inner = self.parse_inner()?;
                    return Ok(Some(Node::Group(Box::new(inner), None)));
                }
                Some('=') | Some('!') => {
                    self.pos += 1;
                    let inner = self.parse_inner()?;
                    return Ok(Some(Node::Look { ahead: true, negated: kind == Some('!'), node: Box::new(inner) }));
                }
                Some('<') if matches!(self.chars.get(self.pos + 1), Some('=') | Some('!')) => {
                    let negated = self.chars[self.pos + 1] == '!';
                    self.pos += 2;
                    let inner = self.parse_inner()?;
                    return Ok(Some(Node::Look { ahead: false, negated, node: Box::new(inner) }));
                }
                _ => {
                    // inline flags: (?i) (?s) (?is) (?-i), or (?i:...)
                    let (old_icase, old_dotall, old_multiline) = (self.icase, self.dotall, self.multiline);
                    let mut on = true;
                    loop {
                        match self.peek() {
                            Some('i') => self.icase = on,
                            Some('s') => self.dotall = on,
                            Some('m') => self.multiline = on,
                            Some('u') | Some('x') | Some('U') | Some('d') => {}
                            Some('-') => on = false,
                            Some(')') => {
                                self.pos += 1;
                                return Ok(None);
                            }
                            Some(':') => {
                                self.pos += 1;
                                let inner = self.parse_inner()?;
                                self.icase = old_icase;
                                self.dotall = old_dotall;
                                self.multiline = old_multiline;
                                return Ok(Some(Node::Group(Box::new(inner), None)));
                            }
                            _ => return Err(self.error("unknown inline flag")),
                        }
                        self.pos += 1;
                    }
                }
            }
        }
        self.groups += 1;
        let number = self.groups;
        let inner = self.parse_inner()?;
        Ok(Some(Node::Group(Box::new(inner), Some(number))))
    }

    //=======================================
    /// Parse the inside of a group up to its `)`; inline flags inside it end with it.
    ///
    /// Returns the node.
    fn parse_inner(&mut self) -> Result<Node, String> {
        let (old_icase, old_dotall, old_multiline) = (self.icase, self.dotall, self.multiline);
        let inner = self.parse_alt()?;
        if self.peek() != Some(')') {
            return Err(self.error("unclosed group"));
        }
        self.pos += 1;
        self.icase = old_icase;
        self.dotall = old_dotall;
        self.multiline = old_multiline;
        Ok(inner)
    }

    //=======================================
    /// Parse an escape after its backslash, outside a class.
    ///
    /// Returns the node.
    fn parse_escape(&mut self) -> Result<Node, String> {
        let Some(c) = self.peek() else { return Err(self.error("trailing backslash")) };
        self.pos += 1;
        Ok(match c {
            'w' | 'd' | 's' | 'W' | 'D' | 'S' => {
                let set = CharSet { ranges: vec![], classes: vec![class_kind(c)], subsets: vec![], negated: false, icase: false };
                Node::Set(Rc::new(set))
            }
            'b' => Node::WordBoundary(true),
            'B' => Node::WordBoundary(false),
            'R' => Node::LineBreak,
            'A' => Node::Start(false),
            'Z' => Node::End(0),
            'z' => Node::End(2),
            '1'..='9' => {
                let mut number = c.to_digit(10).unwrap() as usize;
                while let Some(next) = self.peek().and_then(|d| d.to_digit(10)) {
                    if number * 10 + next as usize > self.groups {
                        break;
                    }
                    number = number * 10 + next as usize;
                    self.pos += 1;
                }
                Node::Backref(number, self.icase)
            }
            _ => Node::Char(self.escaped_char(c)?, self.icase),
        })
    }

    //=======================================
    /// The character an escape such as `\n`, `\t`, `\u001B`, `\.` stands for.
    ///
    /// * `c` - the character after the backslash
    ///
    /// Returns the character.
    fn escaped_char(&mut self, c: char) -> Result<char, String> {
        Ok(match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'f' => '\u{0C}',
            'e' => '\u{1B}',
            'a' => '\u{07}',
            '0' => '\0',
            'u' | 'x' => {
                let count = if c == 'u' { 4 } else { 2 };
                let digits: String = self.chars[self.pos..(self.pos + count).min(self.chars.len())].iter().collect();
                self.pos += count;
                let code = u32::from_str_radix(&digits, 16).map_err(|_| self.error("bad hexadecimal escape"))?;
                char::from_u32(code).ok_or_else(|| self.error("bad character escape"))?
            }
            _ if c.is_ascii_alphabetic() => return Err(self.error(&format!("unknown escape \\{}", c))),
            _ => c,
        })
    }

    //=======================================
    /// Parse a character class after its `[`.
    ///
    /// Returns the set.
    fn parse_class(&mut self) -> Result<CharSet, String> {
        let mut set = CharSet { ranges: vec![], classes: vec![], subsets: vec![], negated: false, icase: self.icase };
        if self.peek() == Some('^') {
            self.pos += 1;
            set.negated = true;
        }
        let mut first = true;
        loop {
            let Some(c) = self.peek() else { return Err(self.error("unclosed character class")) };
            if c == ']' && !first {
                self.pos += 1;
                break;
            }
            first = false;
            self.pos += 1;
            let low = match c {
                '[' => {
                    set.subsets.push(self.parse_class()?);
                    continue;
                }
                '\\' => {
                    let escaped = self.peek().ok_or_else(|| self.error("trailing backslash"))?;
                    self.pos += 1;
                    if matches!(escaped, 'w' | 'd' | 's' | 'W' | 'D' | 'S') {
                        set.classes.push(class_kind(escaped));
                        continue;
                    }
                    self.escaped_char(escaped)?
                }
                _ => c,
            };
            if self.peek() == Some('-') && self.chars.get(self.pos + 1).map_or(false, |&next| next != ']') {
                self.pos += 1;
                let mut high = self.peek().unwrap();
                self.pos += 1;
                if high == '\\' {
                    let escaped = self.peek().ok_or_else(|| self.error("trailing backslash"))?;
                    self.pos += 1;
                    high = self.escaped_char(escaped)?;
                }
                set.ranges.push((low, high));
            } else {
                set.ranges.push((low, low));
            }
        }
        Ok(set)
    }
}

//=======================================
/// The class an escape letter names.
///
/// * `c` - w, d, s, W, D or S
///
/// Returns the class.
fn class_kind(c: char) -> ClassKind {
    match c {
        'w' => ClassKind::Word,
        'd' => ClassKind::Digit,
        's' => ClassKind::Space,
        'W' => ClassKind::NotWord,
        'D' => ClassKind::NotDigit,
        _ => ClassKind::NotSpace,
    }
}

/// The compiler of parsed nodes into instructions.
struct Compiler {
    prog: Vec<Inst>,
    marks: usize,
}

impl Compiler {
    //=======================================
    /// Compile a node, appending its instructions. Side effect: adds to the program.
    ///
    /// * `node` - the node
    fn compile(&mut self, node: &Node) -> Result<(), String> {
        match node {
            Node::Char(c, icase) => self.prog.push(Inst::Char(*c, *icase)),
            Node::Any(dotall) => self.prog.push(Inst::Any(*dotall)),
            Node::Set(set) => self.prog.push(Inst::Set(set.clone())),
            Node::Start(ml) => self.prog.push(Inst::Start(*ml)),
            Node::End(mode) => self.prog.push(Inst::End(*mode)),
            Node::WordBoundary(yes) => self.prog.push(Inst::WordBoundary(*yes)),
            Node::LineBreak => self.prog.push(Inst::LineBreak),
            Node::Empty => {}
            Node::Backref(n, icase) => self.prog.push(Inst::Backref(*n, *icase)),
            Node::Group(inner, number) => {
                if let Some(n) = number {
                    self.prog.push(Inst::Save(2 * n));
                    self.compile(inner)?;
                    self.prog.push(Inst::Save(2 * n + 1));
                } else {
                    self.compile(inner)?;
                }
            }
            Node::Concat(items) => {
                for item in items {
                    self.compile(item)?;
                }
            }
            Node::Alt(branches) => {
                let mut jumps = Vec::new();
                for (index, branch) in branches.iter().enumerate() {
                    if index + 1 < branches.len() {
                        let split = self.prog.len();
                        self.prog.push(Inst::Split(0, 0));
                        self.compile(branch)?;
                        jumps.push(self.prog.len());
                        self.prog.push(Inst::Jmp(0));
                        let next = self.prog.len();
                        self.prog[split] = Inst::Split(split + 1, next);
                    } else {
                        self.compile(branch)?;
                    }
                }
                let end = self.prog.len();
                for jump in jumps {
                    self.prog[jump] = Inst::Jmp(end);
                }
            }
            Node::Repeat { node, min, max, greedy } => self.compile_repeat(node, *min, *max, *greedy)?,
            Node::Look { ahead, negated, node } => {
                let (min, max) = if *ahead { (0, 0) } else { length_bounds(node).ok_or("lookbehind must have a bounded length")? };
                let look = self.prog.len();
                self.prog.push(Inst::Match);
                let start = self.prog.len();
                self.compile(node)?;
                self.prog.push(Inst::Match);
                let end = self.prog.len();
                self.prog[look] = Inst::Look { ahead: *ahead, negated: *negated, start, end, min, max };
            }
        }
        Ok(())
    }

    //=======================================
    /// Compile a repetition: the required copies, then optional ones (bounded) or a loop
    /// (unbounded) that must make progress on each turn. Side effect: adds to the program.
    ///
    /// * `node` - the repeated node
    /// * `min` - the fewest repetitions
    /// * `max` - the most (None: no limit)
    /// * `greedy` - whether to prefer more repetitions
    fn compile_repeat(&mut self, node: &Node, min: u32, max: Option<u32>, greedy: bool) -> Result<(), String> {
        for _ in 0..min {
            self.compile(node)?;
        }
        match max {
            Some(max) => {
                let mut splits = Vec::new();
                for _ in min..max {
                    splits.push(self.prog.len());
                    self.prog.push(Inst::Split(0, 0));
                    self.compile(node)?;
                }
                let end = self.prog.len();
                for split in splits {
                    self.prog[split] = if greedy { Inst::Split(split + 1, end) } else { Inst::Split(end, split + 1) };
                }
            }
            None => {
                let mark = self.marks;
                self.marks += 1;
                let top = self.prog.len();
                self.prog.push(Inst::Split(0, 0));
                self.prog.push(Inst::Mark(mark));
                self.compile(node)?;
                self.prog.push(Inst::Progress(mark));
                self.prog.push(Inst::Jmp(top));
                let end = self.prog.len();
                self.prog[top] = if greedy { Inst::Split(top + 1, end) } else { Inst::Split(end, top + 1) };
            }
        }
        Ok(())
    }
}

//=======================================
/// The fewest and most characters a node matches, for lookbehind (Java allows a bounded
/// length: alternatives of different lengths, bounded repetitions).
///
/// * `node` - the node
///
/// Returns (min, max), or None if it is unbounded.
fn length_bounds(node: &Node) -> Option<(usize, usize)> {
    match node {
        Node::Char(..) | Node::Any(_) | Node::Set(_) => Some((1, 1)),
        Node::Start(_) | Node::End(_) | Node::WordBoundary(_) | Node::Empty | Node::Look { .. } => Some((0, 0)),
        Node::Group(inner, _) => length_bounds(inner),
        Node::Concat(items) => {
            let mut total = (0, 0);
            for item in items {
                let (min, max) = length_bounds(item)?;
                total = (total.0 + min, total.1 + max);
            }
            Some(total)
        }
        Node::Alt(branches) => {
            let mut bounds: Option<(usize, usize)> = None;
            for branch in branches {
                let (min, max) = length_bounds(branch)?;
                bounds = Some(match bounds {
                    None => (min, max),
                    Some((low, high)) => (low.min(min), high.max(max)),
                });
            }
            Some(bounds.unwrap_or((0, 0)))
        }
        Node::Repeat { node, min, max: Some(max), .. } => length_bounds(node).map(|(low, high)| (low * *min as usize, high * *max as usize)),
        _ => None,
    }
}

/// An entry of the backtracking stack: a branch to try, or a register to restore.
enum Backtrack {
    Branch(usize, usize),
    Restore(usize, usize),
    RestoreMark(usize, usize),
}

/// The text being matched: its characters, and the byte offset of each.
struct Text<'t> {
    chars: Vec<char>,
    offsets: Vec<usize>,
    source: &'t str,
}

impl<'t> Text<'t> {
    //=======================================
    /// Split a text into characters.
    ///
    /// * `source` - the text
    ///
    /// Returns the characters and their offsets (with the end of the text last).
    fn new(source: &'t str) -> Text<'t> {
        let mut chars = Vec::with_capacity(source.len());
        let mut offsets = Vec::with_capacity(source.len() + 1);
        for (offset, c) in source.char_indices() {
            chars.push(c);
            offsets.push(offset);
        }
        offsets.push(source.len());
        Text { chars, offsets, source }
    }

    //=======================================
    /// The character index of a byte offset.
    ///
    /// * `offset` - the byte offset (at a character boundary)
    ///
    /// Returns the index.
    fn index_of(&self, offset: usize) -> usize {
        self.offsets.partition_point(|&o| o < offset)
    }
}

//=======================================
/// Decide whether a character counts as part of a word for `\b`, as in Java: a letter, a
/// digit or an underscore.
///
/// * `c` - the character
///
/// Returns true if it does.
fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

//=======================================
/// Decide whether a character ends a line, for `.` and `$`.
///
/// * `c` - the character
///
/// Returns true for \n, \r, \u0085, \u2028 and \u2029.
fn line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

//=======================================
/// Compare two characters, folding ASCII case if asked.
///
/// * `a` - one character
/// * `b` - the other
/// * `icase` - whether case is ignored
///
/// Returns true if they match.
fn same_char(a: char, b: char, icase: bool) -> bool {
    a == b || (icase && a.is_ascii() && b.is_ascii() && a.to_ascii_lowercase() == b.to_ascii_lowercase())
}

thread_local! {
    static CACHE: RefCell<HashMap<String, Rc<Regex>>> = RefCell::new(HashMap::default());
}

impl Regex {
    //=======================================
    /// Compile a pattern written in Java's syntax.
    ///
    /// * `pattern` - the pattern
    ///
    /// Returns the compiled pattern, or a description of the syntax error.
    pub fn new(pattern: &str) -> Result<Regex, String> {
        let mut parser = Parser { chars: pattern.chars().collect(), pos: 0, groups: 0, icase: false, dotall: false, multiline: false, source: pattern };
        let node = parser.parse_alt()?;
        if parser.pos < parser.chars.len() {
            return Err(parser.error("unmatched closing ')'"));
        }
        let mut compiler = Compiler { prog: Vec::new(), marks: 0 };
        compiler.prog.push(Inst::Save(0));
        compiler.compile(&node)?;
        compiler.prog.push(Inst::Save(1));
        compiler.prog.push(Inst::Match);
        Ok(Regex { prog: compiler.prog, groups: parser.groups, marks: compiler.marks, source: pattern.to_string() })
    }

    //=======================================
    /// A compiled pattern from this thread's cache, compiling it the first time. Side effect:
    /// adds to the cache.
    ///
    /// * `pattern` - the pattern
    ///
    /// Returns the compiled pattern; panics on a syntax error (the patterns are the program's own).
    pub fn cached(pattern: &str) -> Rc<Regex> {
        CACHE.with(|cache| {
            if let Some(regex) = cache.borrow().get(pattern) {
                return regex.clone();
            }
            let regex = Rc::new(Regex::new(pattern).unwrap_or_else(|error| panic!("{}", error)));
            cache.borrow_mut().insert(pattern.to_string(), regex.clone());
            regex
        })
    }

    //=======================================
    /// The pattern's text.
    ///
    /// Returns it.
    pub fn as_str(&self) -> &str {
        &self.source
    }

    //=======================================
    /// Run the program from one position of the text.
    ///
    /// * `text` - the text
    /// * `start_pc` - the first instruction
    /// * `pos` - the character index to start at
    /// * `slots` - the group registers (side effect: set to the match's groups)
    /// * `must_end` - for lookbehind: the index the match must end at
    ///
    /// Returns the index where the match ends, or None if there is none.
    fn run(&self, text: &Text, start_pc: usize, pos: usize, slots: &mut Vec<usize>, must_end: Option<usize>) -> Option<usize> {
        let mut marks = vec![usize::MAX; self.marks];
        let mut stack: Vec<Backtrack> = Vec::new();
        let (mut pc, mut pos) = (start_pc, pos);
        let chars = &text.chars;
        loop {
            let ok = match &self.prog[pc] {
                Inst::Char(c, icase) => {
                    if pos < chars.len() && same_char(chars[pos], *c, *icase) { pos += 1; pc += 1; true } else { false }
                }
                Inst::Any(dotall) => {
                    if pos < chars.len() && (*dotall || !line_terminator(chars[pos])) { pos += 1; pc += 1; true } else { false }
                }
                Inst::Set(set) => {
                    if pos < chars.len() && set.contains(chars[pos]) { pos += 1; pc += 1; true } else { false }
                }
                Inst::Start(ml) => {
                    // multiline: also after a line terminator (not between \r and \n, nor at the end)
                    let at_start = pos == 0
                        || (*ml && pos < chars.len() && line_terminator(chars[pos - 1]) && !(chars[pos - 1] == '\r' && chars[pos] == '\n'));
                    if at_start { pc += 1; true } else { false }
                }
                Inst::End(mode) => {
                    let len = chars.len();
                    let at_end = pos == len
                        || (*mode == 0 && pos + 1 == len && line_terminator(chars[pos]))
                        || (*mode == 0 && pos + 2 == len && chars[pos] == '\r' && chars[pos + 1] == '\n')
                        || (*mode == 1 && line_terminator(chars[pos]) && !(pos > 0 && chars[pos - 1] == '\r' && chars[pos] == '\n'));
                    if at_end { pc += 1; true } else { false }
                }
                Inst::WordBoundary(want) => {
                    let before = pos > 0 && word_char(chars[pos - 1]);
                    let after = pos < chars.len() && word_char(chars[pos]);
                    if (before != after) == *want { pc += 1; true } else { false }
                }
                Inst::LineBreak => {
                    if pos + 1 < chars.len() && chars[pos] == '\r' && chars[pos + 1] == '\n' {
                        pos += 2;
                        pc += 1;
                        true
                    } else if pos < chars.len() && (line_terminator(chars[pos]) || chars[pos] == '\u{0B}' || chars[pos] == '\u{0C}') {
                        pos += 1;
                        pc += 1;
                        true
                    } else {
                        false
                    }
                }
                Inst::Split(first, second) => {
                    stack.push(Backtrack::Branch(*second, pos));
                    pc = *first;
                    true
                }
                Inst::Jmp(target) => { pc = *target; true }
                Inst::Save(slot) => {
                    stack.push(Backtrack::Restore(*slot, slots[*slot]));
                    slots[*slot] = pos;
                    pc += 1;
                    true
                }
                Inst::Mark(mark) => {
                    stack.push(Backtrack::RestoreMark(*mark, marks[*mark]));
                    marks[*mark] = pos;
                    pc += 1;
                    true
                }
                Inst::Progress(mark) => { if marks[*mark] != pos { pc += 1; true } else { false } }
                Inst::Backref(n, icase) => {
                    let (start, end) = (slots[2 * n], slots[2 * n + 1]);
                    if start == usize::MAX || end == usize::MAX {
                        false
                    } else {
                        let len = end - start;
                        if pos + len <= chars.len() && (0..len).all(|k| same_char(chars[pos + k], chars[start + k], *icase)) {
                            pos += len;
                            pc += 1;
                            true
                        } else {
                            false
                        }
                    }
                }
                Inst::Look { ahead, negated, start, end, min, max } => {
                    let mut inner = slots.clone();
                    let found = if *ahead {
                        self.run(text, *start, pos, &mut inner, None).is_some()
                    } else {
                        // as Java: from the shortest length back to the longest
                        let mut found = false;
                        let mut length = *min;
                        while !found && length <= *max && length <= pos {
                            inner = slots.clone();
                            found = self.run(text, *start, pos - length, &mut inner, Some(pos)).is_some();
                            length += 1;
                        }
                        found
                    };
                    if found != *negated {
                        pc = *end;
                        if found && !*negated {
                            for (slot, value) in inner.into_iter().enumerate() {
                                if slots[slot] != value {
                                    stack.push(Backtrack::Restore(slot, slots[slot]));
                                    slots[slot] = value;
                                }
                            }
                        }
                        true
                    } else {
                        false
                    }
                }
                Inst::Match => {
                    if must_end.map_or(true, |end| end == pos) {
                        return Some(pos);
                    }
                    false
                }
            };
            if !ok {
                loop {
                    match stack.pop() {
                        None => return None,
                        Some(Backtrack::Restore(slot, value)) => slots[slot] = value,
                        Some(Backtrack::RestoreMark(mark, value)) => marks[mark] = value,
                        Some(Backtrack::Branch(next_pc, next_pos)) => {
                            pc = next_pc;
                            pos = next_pos;
                            break;
                        }
                    }
                }
            }
        }
    }

    //=======================================
    /// Match at one position.
    ///
    /// * `text` - the text
    /// * `pos` - the character index
    /// * `anchored_end` - whether the match must reach the end (Java's `matches`)
    ///
    /// Returns the group registers (character indexes), or None.
    fn match_at(&self, text: &Text, pos: usize, anchored_end: bool) -> Option<Vec<usize>> {
        let mut slots = vec![usize::MAX; 2 * (self.groups + 1)];
        let end = if anchored_end { Some(text.chars.len()) } else { None };
        self.run(text, 0, pos, &mut slots, end).map(|_| slots)
    }

    //=======================================
    /// Turn group registers into captures with byte offsets.
    ///
    /// * `text` - the text
    /// * `slots` - the registers
    ///
    /// Returns the captures.
    fn captures_of<'t>(&self, text: &Text<'t>, slots: &[usize]) -> Captures<'t> {
        let spans = (0..=self.groups)
            .map(|n| {
                let (start, end) = (slots[2 * n], slots[2 * n + 1]);
                (start != usize::MAX && end != usize::MAX).then(|| (text.offsets[start], text.offsets[end]))
            })
            .collect();
        Captures { text: text.source, spans }
    }

    //=======================================
    /// Decide whether the whole text matches, as Java's `String.matches` and `Matcher.matches`.
    ///
    /// * `text` - the text
    ///
    /// Returns true if it does.
    pub fn is_match_full(&self, text: &str) -> bool {
        let text = Text::new(text);
        self.match_at(&text, 0, true).is_some()
    }

    //=======================================
    /// Match the whole text and return the groups, as Java's `Matcher.matches` then `group(n)`.
    ///
    /// * `text` - the text
    ///
    /// Returns the captures, or None if the whole text does not match.
    pub fn full_captures<'t>(&self, text: &'t str) -> Option<Captures<'t>> {
        let chars = Text::new(text);
        self.match_at(&chars, 0, true).map(|slots| self.captures_of(&chars, &slots))
    }

    //=======================================
    /// Find the first match at or after a byte offset, as Java's `Matcher.find`.
    ///
    /// * `text` - the text
    /// * `from` - the byte offset to search from
    ///
    /// Returns the captures, or None.
    pub fn find_at<'t>(&self, text: &'t str, from: usize) -> Option<Captures<'t>> {
        let chars = Text::new(text);
        let start = chars.index_of(from);
        (start..=chars.chars.len()).find_map(|pos| self.match_at(&chars, pos, false)).map(|slots| self.captures_of(&chars, &slots))
    }

    //=======================================
    /// Find the first match.
    ///
    /// * `text` - the text
    ///
    /// Returns the captures, or None.
    pub fn find<'t>(&self, text: &'t str) -> Option<Captures<'t>> {
        self.find_at(text, 0)
    }

    //=======================================
    /// Decide whether the pattern occurs anywhere in the text, as Java's `Matcher.find`.
    ///
    /// * `text` - the text
    ///
    /// Returns true if it does.
    pub fn is_match(&self, text: &str) -> bool {
        self.find(text).is_some()
    }

    //=======================================
    /// Every match, left to right, as successive calls of Java's `Matcher.find` (an empty
    /// match moves the search on by one character).
    ///
    /// * `text` - the text
    ///
    /// Returns the matches.
    pub fn find_all<'t>(&self, text: &'t str) -> Vec<Captures<'t>> {
        let chars = Text::new(text);
        let mut out = Vec::new();
        let mut pos = 0;
        while pos <= chars.chars.len() {
            let Some((at, slots)) = (pos..=chars.chars.len()).find_map(|at| self.match_at(&chars, at, false).map(|slots| (at, slots)))
            else {
                break;
            };
            let end = slots[1];
            out.push(self.captures_of(&chars, &slots));
            pos = if end == at { end + 1 } else { end };
        }
        out
    }

    //=======================================
    /// Replace every match, as Java's `replaceAll`: in the replacement, `$n` is group n and a
    /// backslash quotes the next character.
    ///
    /// * `text` - the text
    /// * `replacement` - the replacement
    ///
    /// Returns the new text.
    pub fn replace_all(&self, text: &str, replacement: &str) -> String {
        self.replace(text, replacement, usize::MAX)
    }

    //=======================================
    /// Replace the first match, as Java's `replaceFirst`.
    ///
    /// * `text` - the text
    /// * `replacement` - the replacement (with `$n` group references)
    ///
    /// Returns the new text.
    pub fn replace_first(&self, text: &str, replacement: &str) -> String {
        self.replace(text, replacement, 1)
    }

    //=======================================
    /// Replace up to some number of matches.
    ///
    /// * `text` - the text
    /// * `replacement` - the replacement (with `$n` group references)
    /// * `limit` - the most matches to replace
    ///
    /// Returns the new text.
    fn replace(&self, text: &str, replacement: &str, limit: usize) -> String {
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for caps in self.find_all(text).into_iter().take(limit) {
            out.push_str(&text[last..caps.start()]);
            expand(replacement, &caps, &mut out);
            last = caps.end();
        }
        out.push_str(&text[last..]);
        out
    }

    //=======================================
    /// Replace every match with what a function makes of it, as Java's
    /// `Matcher.appendReplacement` with `Matcher.quoteReplacement`.
    ///
    /// * `text` - the text
    /// * `with` - makes the replacement text from a match
    ///
    /// Returns the new text.
    pub fn replace_with(&self, text: &str, mut with: impl FnMut(&Captures) -> String) -> String {
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for caps in self.find_all(text) {
            out.push_str(&text[last..caps.start()]);
            out.push_str(&with(&caps));
            last = caps.end();
        }
        out.push_str(&text[last..]);
        out
    }

    //=======================================
    /// Split a text around the matches, as Java's `String.split(regex)`: trailing empty
    /// pieces are dropped, and an empty match at the start makes no empty first piece.
    ///
    /// * `text` - the text
    ///
    /// Returns the pieces.
    pub fn split<'t>(&self, text: &'t str) -> Vec<&'t str> {
        let spans: Vec<(usize, usize)> = if self.as_str() == r"\s+" {
            whitespace_runs(text) // the commonest pattern, found without the matcher
        } else {
            self.find_all(text).iter().map(|caps| (caps.start(), caps.end())).collect()
        };
        let mut out = Vec::new();
        let mut last = 0;
        for (start, end) in spans {
            if end == 0 {
                continue;                 // an empty match at the start: no empty first piece
            }
            if start == end && start == text.len() {
                continue;
            }
            out.push(&text[last..start]);
            last = end;
        }
        if out.is_empty() {
            return vec![text];
        }
        out.push(&text[last..]);
        while out.len() > 1 && out.last() == Some(&"") {
            out.pop();
        }
        if out.len() == 1 && out[0].is_empty() && !text.is_empty() {
            out.clear();
        }
        out
    }
}

//=======================================
/// The runs of Java's whitespace (`\s`: space, tab, newline, vertical tab, form feed and
/// carriage return) in a text: what the pattern `\s+` finds.
///
/// * `text` - the text
///
/// Returns the (start, end) byte offsets of each run.
fn whitespace_runs(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let space = |b: u8| matches!(b, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r');
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if space(bytes[index]) {
            let start = index;
            while index < bytes.len() && space(bytes[index]) {
                index += 1;
            }
            out.push((start, index));
        } else {
            index += 1;
        }
    }
    out
}

//=======================================
/// Expand a Java replacement string for one match: `$n` is group n (a group that took no
/// part gives nothing), and a backslash quotes the next character. Side effect: appends to
/// out.
///
/// * `replacement` - the replacement
/// * `caps` - the match
/// * `out` - where the text goes
fn expand(replacement: &str, caps: &Captures, out: &mut String) {
    let chars: Vec<char> = replacement.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        if c == '\\' && index + 1 < chars.len() {
            out.push(chars[index + 1]);
            index += 2;
        } else if c == '$' && index + 1 < chars.len() && chars[index + 1].is_ascii_digit() {
            let mut number = chars[index + 1].to_digit(10).unwrap() as usize;
            index += 2;
            while index < chars.len() {
                let Some(digit) = chars[index].to_digit(10) else { break };
                if number * 10 + digit as usize > caps.len() {
                    break;
                }
                number = number * 10 + digit as usize;
                index += 1;
            }
            if let Some(text) = caps.get(number) {
                out.push_str(text);
            }
        } else {
            out.push(c);
            index += 1;
        }
    }
}

//=======================================
/// Quote a text for use as a replacement, as Java's `Matcher.quoteReplacement`.
///
/// * `text` - the text
///
/// Returns it with backslashes and dollar signs quoted.
pub fn quote_replacement(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '\\' || c == '$' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

//=======================================
/// Quote a text for use in a pattern, as Java's `Pattern.quote`.
///
/// * `text` - the text
///
/// Returns a pattern that matches exactly the text.
pub fn quote(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for c in text.chars() {
        if !c.is_alphanumeric() && c.is_ascii() {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

//=======================================
/// Java's `String.matches(regex)`: whether the whole text matches.
///
/// * `text` - the text
/// * `pattern` - the pattern
///
/// Returns true if it does.
pub fn matches(text: &str, pattern: &str) -> bool {
    Regex::cached(pattern).is_match_full(text)
}

//=======================================
/// Java's `String.replaceAll(regex, replacement)`.
///
/// * `text` - the text
/// * `pattern` - the pattern
/// * `replacement` - the replacement (with `$n` group references)
///
/// Returns the new text.
pub fn replace_all(text: &str, pattern: &str, replacement: &str) -> String {
    Regex::cached(pattern).replace_all(text, replacement)
}

//=======================================
/// Java's `String.replaceFirst(regex, replacement)`.
///
/// * `text` - the text
/// * `pattern` - the pattern
/// * `replacement` - the replacement (with `$n` group references)
///
/// Returns the new text.
pub fn replace_first(text: &str, pattern: &str, replacement: &str) -> String {
    Regex::cached(pattern).replace_first(text, replacement)
}

//=======================================
/// Java's `String.split(regex)`.
///
/// * `text` - the text
/// * `pattern` - the pattern
///
/// Returns the pieces, as owned strings.
pub fn split(text: &str, pattern: &str) -> Vec<String> {
    Regex::cached(pattern).split(text).into_iter().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_split() {
        for text in ["", " ", "a", " a b  c ", "a\tb\n\x0bc\x0cd\re", "  héllo wörld  ", "a\u{a0}b"] {
            let fast = Regex::new(r"\s+").unwrap().split(text);
            let general = Regex::new(r"(?:\s)+").unwrap().split(text);
            assert_eq!(fast, general, "{:?}", text);
        }
    }

    #[test]
    fn multiline() {
        let re = Regex::new("(?m)^Result:\\s*(.+?)\\s*$").unwrap();
        assert_eq!(re.find("x\nResult: Proved\n  ?X = A\n").map(|c| c.group(1).to_string()), Some("Proved".to_string()));
        assert!(Regex::new("^b").unwrap().find("a\nb").is_none());
        assert!(Regex::new("(?m)^b").unwrap().find("a\nb").is_some());
        assert!(Regex::new("a$").unwrap().find("a\nb").is_none());
        assert!(Regex::new("(?m)a$").unwrap().find("a\nb").is_some());
        assert!(Regex::new("a\\z").unwrap().find("a\n").is_none());
        assert!(Regex::new("a\\Z").unwrap().find("a\n").is_some());
    }

    #[test]
    fn java_semantics() {
        assert!(matches("John's", r"(?i)^(.*?)(?:'s|s')$"));
        assert_eq!(replace_all("a b  c .", r" ([.,;!?])", "$1"), "a b  c.");
        assert_eq!(split("a,b,,", ","), vec!["a", "b"]);
        assert_eq!(split("", ","), vec![""]);
        assert_eq!(split(" a b", r"\s+"), vec!["", "a", "b"]);
        assert_eq!(split("abc", ""), vec!["a", "b", "c"]);
        let re = Regex::new(r"^\(exists \((\?\w+)\) \(and \(instance \1 (\w+)\) \((\w+) \1 \?A\)\)\)$").unwrap();
        let caps = re.full_captures("(exists (?E) (and (instance ?E Driving) (agent ?E ?A)))").unwrap();
        assert_eq!(caps.group(2), "Driving");
        assert!(matches("x.", ".*[.!]$"));
        assert!(Regex::new("abc$").unwrap().is_match("xabc\n"));
        assert_eq!(replace_all("?ab ?cd", r"(?<![\w$])\?", "!"), "!ab !cd");
        assert!(matches("The Big Dog", r"^(?:[Tt]he\s+)?((?!The\s)(?:[A-Z][\w-]*\s+)+)([a-z]+)$") == false);
        assert!(matches("Mars Pathfinder mission", r"^(?:[Tt]he\s+)?((?!The\s)(?:[A-Z][\w-]*\s+)+)([a-z]+)$"));
        assert_eq!(replace_all("<think>a\nb</think> x", r"(?s)<think>.*?</think>", ""), " x");
        assert_eq!(split("a\r\nb\nc", r"\R"), vec!["a", "b", "c"]);
    }
}

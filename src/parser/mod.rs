//! The parser: translates restricted English sentences into SUO-KIF (the port of
//! Parser.java). A sentence is tokenized and normalized, then read bottom-up over spans:
//! noun phrases ([`terms`]), template paths through the grammar's automaton, event clauses
//! from WordNet verbs and copulas ([`sentence`]), and the sentence connectives (if/then,
//! and, or) with tense and time phrases. Constructions the span reader cannot express
//! (appositions, kinship nouns, frequency adverbs, modality, causation, comparison,
//! purposes) are read first by rewriting or by composing plain readings ([`clauses`],
//! [`modal`]). The meaning of each reading is a box of discourse referents and conditions,
//! rendered to KIF with quantifiers ([`render`]).
//!
//! Major items: [`Parser`], [`ParseResult`], [`TenseMode`], [`invented`]. Used by the
//! translate, chat, selftest and status commands, the simplifier and question answering.

mod clauses;
mod findings;
pub(crate) use findings::{EXAMS, REVEALS};
mod modal;
mod render;
mod sentence;
mod terms;

use crate::grammar::{Accept, Grammar};
use crate::jre::jfmt;
use crate::jre::jmap::{JMap, JSet};
use crate::jre::jstr;
use crate::jre::regex::Regex;
use crate::jre::time::LocalDateTime;
use crate::process_types::ProcessTypes;
use crate::tokenizer;
use std::collections::{BTreeMap, BTreeSet};
use crate::jre::fxhash::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

/// One reading of a sentence: its KIF, its score, the terms it invents, and the English
/// head noun of each variable (for appositions and pronouns).
#[derive(Clone, Debug)]
pub struct ParseResult {
    pub kif: String,
    pub score: f64,
    pub unknown_terms: Vec<String>,
    pub heads: Rc<JMap<String, String>>,
}

impl ParseResult {
    //=======================================
    /// A reading with no head nouns.
    ///
    /// * `kif` - the formula
    /// * `score` - the score
    /// * `unknown_terms` - the invented terms
    ///
    /// Returns the reading.
    pub fn new(kif: String, score: f64, unknown_terms: Vec<String>) -> ParseResult {
        ParseResult { kif, score, unknown_terms, heads: Rc::new(JMap::hashed()) }
    }

    //=======================================
    /// The reading with given head nouns.
    ///
    /// * `heads` - variable -> head noun
    ///
    /// Returns the reading.
    pub fn with_heads(mut self, heads: Rc<JMap<String, String>>) -> ParseResult {
        self.heads = heads;
        self
    }
}

impl std::fmt::Display for ParseResult {
    //=======================================
    /// Format as "KIF   [score S, new terms: [...]]".
    ///
    /// * `f` - the formatter
    ///
    /// Returns the result of writing.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}   [score {}", self.kif, jfmt::fixed(self.score, 1))?;
        if !self.unknown_terms.is_empty() {
            write!(f, ", new terms: [{}]", self.unknown_terms.join(", "))?;
        }
        write!(f, "]")
    }
}

//=======================================
/// Adjectives whose prepositional phrase is their complement, which [`Parser::parse_dropping`]
/// does not drop: "negative for HSV" does not mean "negative".
const COMPLEMENT_TAKERS: [&str; 12] =
    ["negative", "positive", "unremarkable", "remarkable", "significant", "suggestive", "consistent", "compatible", "notable", "free", "allergic", "resistant"];

/// Words joined into a sentence again: a space between words, none before a comma, full
/// stop, semicolon, colon or closing parenthesis, nor after an opening one.
///
/// * `words` - the words
///
/// Returns the sentence.
fn joined(words: &[String]) -> String {
    let mut out = String::new();
    for word in words {
        if !out.is_empty()
            && !matches!(word.as_str(), "," | "." | ";" | ":" | "!" | "?" | ")")
            && !out.ends_with('(')
        {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Whether a word starts a modifier that may be dropped when its sentence has no reading
/// ([`Parser::parse_dropping`]): a preposition, a subordinating conjunction or relative
/// pronoun, or a sentence adverb (a word ending in -ly, or "also", "still", "again").
///
/// * `word` - the word, in lower case
///
/// Returns true if it does.
pub fn is_adjunct_opener(word: &str) -> bool {
    is_phrase_opener(word) || matches!(word, "also" | "still" | "again") || (word.len() > 4 && word.ends_with("ly") && word.chars().all(|c| c.is_ascii_lowercase()))
}

/// Whether a word starts a prepositional phrase or subordinate clause: a preposition, a
/// subordinating conjunction or a relative pronoun.
///
/// * `word` - the word, in lower case
///
/// Returns true if it does.
fn is_phrase_opener(word: &str) -> bool {
    const OPENERS: [&str; 35] = [
        "with", "to", "in", "for", "at", "by", "from", "after", "during", "since", "into", "over", "under", "within", "before", "following", "on", "about",
        "through", "throughout", "via", "per", "among", "between", "upon", "despite", "because", "until", "while", "when", "which", "who", "whom", "whose",
        "where",
    ];
    OPENERS.contains(&word)
}

/// Relations whose names stand as plain arguments where no relation belongs: "weight" in
/// `(loss ?SHE weight)`, "wavelength" in `(CellPartFn ?X wavelength)`. A relation's name is an
/// argument only where the argument's declared domain is a kind of relation that it is an
/// instance of (`agent`, a CaseRole, in `(capability ?P agent ?X)`), or of the statements
/// about relations themselves (instance, subrelation, domain and the like).
///
/// * `tax` - the taxonomy
/// * `kif` - the formula
///
/// Returns the misplaced names, in order.
pub fn misplaced_relations(tax: &crate::taxonomy::Taxonomy, kif: &str) -> Vec<String> {
    const ABOUT_RELATIONS: [&str; 10] = ["instance", "subrelation", "inverse", "disjointRelation", "domain", "domainSubclass", "range", "rangeSubclass", "equal", "termFormat"];
    let mut out = Vec::new();
    // each open list: its head (once read) and the number of the next argument
    let mut stack: Vec<(Option<String>, usize)> = Vec::new();
    let chars: Vec<char> = kif.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '(' {
            if let Some(top) = stack.last_mut() {
                if top.0.is_some() {
                    top.1 += 1;
                } else {
                    top.0 = Some(String::new());
                }
            }
            stack.push((None, 1));
            i += 1;
        } else if c == ')' {
            stack.pop();
            i += 1;
        } else if c == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += 1;
            }
            i += 1;
            if let Some(top) = stack.last_mut() {
                top.1 += 1;
            }
        } else if c.is_whitespace() {
            i += 1;
        } else {
            let start = i;
            while i < chars.len() && !chars[i].is_whitespace() && chars[i] != '(' && chars[i] != ')' {
                i += 1;
            }
            let atom: String = chars[start..i].iter().collect();
            let Some(top) = stack.last_mut() else { continue };
            let Some(head) = top.0.clone() else {
                top.0 = Some(atom);
                continue;
            };
            let arg = top.1;
            top.1 += 1;
            if !atom.starts_with(|c: char| c.is_ascii_alphabetic()) || !tax.is_relation(&atom) || ABOUT_RELATIONS.contains(&head.as_str()) {
                continue;
            }
            let fits = tax.domain(&head, arg).is_some_and(|dom| dom != "Entity" && tax.is_instance(&atom, &dom));
            if !fits && !out.contains(&atom) {
                out.push(atom);
            }
        }
    }
    out
}

//=======================================
/// The terms a reading invents that are not names it explains (a (names "..." T) atom).
///
/// * `result` - the reading
///
/// Returns the invented terms.
pub fn invented(result: &ParseResult) -> Vec<String> {
    result.unknown_terms.iter().filter(|text| !result.kif.contains(&format!("\" {})", text))).cloned().collect()
}

/// How tense is expressed: not at all, relative to Now, or relative to the clock's minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TenseMode {
    Ignore,
    Now,
    Clock,
}

impl TenseMode {
    //=======================================
    /// The mode of a name (as Java's `valueOf` of the upper-cased name).
    ///
    /// * `name` - ignore, now or clock
    ///
    /// Returns the mode, or None.
    pub fn of(name: &str) -> Option<TenseMode> {
        match jstr::upper(name).as_str() {
            "IGNORE" => Some(TenseMode::Ignore),
            "NOW" => Some(TenseMode::Now),
            "CLOCK" => Some(TenseMode::Clock),
            _ => None,
        }
    }
}

// ------------------------------------------------------------------ meaning representation

/// How a discourse referent is quantified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Quant {
    Def,
    Exists,
    Some,
    Every,
    No,
    Few,
}

impl Quant {
    //=======================================
    /// The quantifier of a name in the vocabulary tables.
    ///
    /// * `name` - EVERY, SOME or NO
    ///
    /// Returns the quantifier.
    fn of(name: &str) -> Quant {
        match name {
            "EVERY" => Quant::Every,
            "SOME" => Quant::Some,
            "NO" => Quant::No,
            "FEW" => Quant::Few,
            "DEF" => Quant::Def,
            _ => Quant::Exists,
        }
    }
}

/// A discourse referent: its variable (or constant), class, quantifier, whether it came
/// with "the", its position (for scope order), and its conditions.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ref {
    pub var: String,
    pub cls: Option<String>,
    pub quant: Quant,
    pub definite: bool,
    pub pos: i64,
    pub conds: Vec<String>,
}

impl Ref {
    //=======================================
    /// A new referent.
    ///
    /// * `var` - the variable
    /// * `cls` - the class, if any
    /// * `quant` - the quantifier
    /// * `definite` - whether it came with "the"
    /// * `pos` - the position, for scope order
    /// * `conds` - its conditions
    ///
    /// Returns the referent, shared.
    pub fn new(var: &str, cls: Option<&str>, quant: Quant, definite: bool, pos: i64, conds: Vec<String>) -> RefP {
        Rc::new(Ref { var: var.to_string(), cls: cls.map(str::to_string), quant, definite, pos, conds })
    }

    //=======================================
    /// Whether the referent is presupposed (quantified outside everything).
    ///
    /// Returns true for a definite.
    pub fn presupposed(&self) -> bool {
        self.quant == Quant::Def
    }
}

pub(crate) type RefP = Rc<Ref>;

/// A reading of a noun phrase: its KIF, score, invented terms, referents, and its type (a
/// constant, the class of its variable, or the class it is a subclass of).
#[derive(Clone, Debug)]
pub(crate) struct Term {
    pub kif: String,
    pub score: f64,
    pub unknown: Vec<String>,
    pub refs: Vec<RefP>,
    pub constant: Option<String>,
    pub var_class: Option<String>,
    pub class_under: Option<String>,
}

pub(crate) type TermP = Rc<Term>;

//=======================================
/// A new noun phrase reading.
///
/// * `kif` - its KIF
/// * `score` - its score
/// * `unknown` - its invented terms
/// * `refs` - its referents
/// * `constant` - the constant it is, if any
/// * `var_class` - the class of its variable, if any
///
/// Returns the reading, shared.
pub(crate) fn term(kif: &str, score: f64, unknown: Vec<String>, refs: Vec<RefP>, constant: Option<&str>, var_class: Option<&str>) -> TermP {
    term7(kif, score, unknown, refs, constant, var_class, None)
}

//=======================================
/// A new noun phrase reading with the class it is a subclass of.
///
/// * `kif` - its KIF
/// * `score` - its score
/// * `unknown` - its invented terms
/// * `refs` - its referents
/// * `constant` - the constant it is, if any
/// * `var_class` - the class of its variable, if any
/// * `class_under` - the class it is a subclass of, if any
///
/// Returns the reading, shared.
pub(crate) fn term7(kif: &str, score: f64, unknown: Vec<String>, refs: Vec<RefP>, constant: Option<&str>, var_class: Option<&str>, class_under: Option<&str>) -> TermP {
    Rc::new(Term {
        kif: kif.to_string(),
        score,
        unknown,
        refs,
        constant: constant.map(str::to_string),
        var_class: var_class.map(str::to_string),
        class_under: class_under.map(str::to_string),
    })
}

/// A condition of a box.
#[derive(Clone, Debug)]
pub(crate) enum Cond {
    Atom(String),
    Not(Bx),
    Imp(Bx, Bx),
    Or(Bx, Bx),
    Few(RefP, Bx),
    HoldsDuring(String, Bx),
}

/// A box: referents and conditions.
#[derive(Debug)]
pub(crate) struct BoxData {
    pub refs: Vec<RefP>,
    pub conds: Vec<Cond>,
}

pub(crate) type Bx = Rc<BoxData>;

//=======================================
/// A new box.
///
/// * `refs` - its referents
/// * `conds` - its conditions
///
/// Returns the box, shared.
pub(crate) fn bx(refs: Vec<RefP>, conds: Vec<Cond>) -> Bx {
    Rc::new(BoxData { refs, conds })
}

/// A reading of a sentence span: its box, score and invented terms.
#[derive(Clone, Debug)]
pub(crate) struct Sem {
    pub bx: Bx,
    pub score: f64,
    pub unknown: Vec<String>,
}

/// A class a noun names, with its score and conditions (adjectives), and whether the noun
/// names an attribute (a role such as "doctor").
#[derive(Clone, Debug)]
pub(crate) struct Nominal {
    pub cls: String,
    pub score: f64,
    pub conds: Vec<String>,
    pub attribute_noun: bool,
}

//=======================================
/// A new nominal that is not an attribute noun.
///
/// * `cls` - the class
/// * `score` - the score
/// * `conds` - the conditions
///
/// Returns the nominal.
pub(crate) fn nominal(cls: &str, score: f64, conds: Vec<String>) -> Nominal {
    Nominal { cls: cls.to_string(), score, conds, attribute_noun: false }
}

/// A set of token positions.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BitSet {
    words: Vec<u64>,
}

impl BitSet {
    //=======================================
    /// Set the positions from begin to end (exclusive).
    ///
    /// * `begin` - the first
    /// * `end` - one past the last
    pub fn set_range(&mut self, begin: usize, end: usize) {
        for pos in begin..end {
            let word = pos / 64;
            if word >= self.words.len() {
                self.words.resize(word + 1, 0);
            }
            self.words[word] |= 1 << (pos % 64);
        }
    }

    //=======================================
    /// Clear the positions from begin to end (exclusive).
    ///
    /// * `begin` - the first
    /// * `end` - one past the last
    pub fn clear_range(&mut self, begin: usize, end: usize) {
        for pos in begin..end {
            if let Some(word) = self.words.get_mut(pos / 64) {
                *word &= !(1 << (pos % 64));
            }
        }
    }

    //=======================================
    /// Whether a position is set.
    ///
    /// * `pos` - the position
    ///
    /// Returns true if it is.
    pub fn get(&self, pos: usize) -> bool {
        self.words.get(pos / 64).is_some_and(|word| word & (1 << (pos % 64)) != 0)
    }

    //=======================================
    /// Add the positions of another set.
    ///
    /// * `other` - the other set
    pub fn or(&mut self, other: &BitSet) {
        if other.words.len() > self.words.len() {
            self.words.resize(other.words.len(), 0);
        }
        for (index, word) in other.words.iter().enumerate() {
            self.words[index] |= word;
        }
    }

    //=======================================
    /// The number of positions set.
    ///
    /// Returns the count.
    pub fn cardinality(&self) -> usize {
        self.words.iter().map(|word| word.count_ones() as usize).sum()
    }

    //=======================================
    /// The positions set, in order.
    ///
    /// Returns them.
    pub fn positions(&self) -> Vec<usize> {
        let mut out = Vec::new();
        for (index, word) in self.words.iter().enumerate() {
            for bit in 0..64 {
                if word & (1 << bit) != 0 {
                    out.push(index * 64 + bit);
                }
            }
        }
        out
    }
}

/// A template reading of a span: the template's accepting state, its arguments, score,
/// invented terms, tense, and the tokens the template matched as its own words.
#[derive(Clone, Debug)]
pub(crate) struct Reading {
    pub accept: Rc<Accept>,
    pub args: BTreeMap<usize, TermP>,
    pub score: f64,
    pub unknown: Vec<String>,
    pub tense: i32,
    pub words: BitSet,
}

/// A clause reading before tense: referents, body, negation, tense, the event variable
/// (for a process), whether a state is timeless, score, invented terms, and an identity.
#[derive(Clone, Debug)]
pub(crate) struct CSem {
    pub refs: Vec<RefP>,
    pub body: Vec<Cond>,
    pub negated: bool,
    pub tense: i32,
    pub event: Option<String>,
    pub tenseless: bool,
    pub score: f64,
    pub unknown: Vec<String>,
    pub id: u64,
}

/// A time phrase: its class, extra conditions (on %T), score, and a function it wraps the
/// time in ("(EveningFn %T)").
#[derive(Clone, Debug)]
pub(crate) struct DateSpec {
    pub cls: String,
    pub extra: Option<String>,
    pub score: f64,
    pub wrap: Option<String>,
}

impl DateSpec {
    //=======================================
    /// The time term for a variable.
    ///
    /// * `var` - the variable
    ///
    /// Returns the term.
    pub fn term(&self, var: &str) -> String {
        match &self.wrap {
            None => var.to_string(),
            Some(wrap) => wrap.replace("%T", var),
        }
    }
}

// ------------------------------------------------------------------ vocabulary

//=======================================
/// The variable name and class of a deictic word ("i", "he", "here").
///
/// * `word` - the word, lower case
///
/// Returns (name, class), or None.
pub(crate) fn deictic_of(word: &str) -> Option<(&'static str, &'static str)> {
    Some(match word {
        "i" | "me" | "myself" => ("I", "Human"),
        "you" | "yourself" => ("YOU", "Human"),
        "here" => ("HERE", "Object"),
        "there" => ("THERE", "Object"),
        "he" | "him" | "himself" => ("HE", "Human"),
        "she" | "her" | "herself" => ("SHE", "Human"),
        "they" | "them" | "themselves" => ("THEY", "Human"),
        "it" | "itself" => ("IT", "Object"),
        _ => return None,
    })
}

//=======================================
/// The pronoun of a possessive determiner ("my" -> "i").
///
/// * `word` - the word, lower case
///
/// Returns the pronoun, or None.
pub(crate) fn possessive_of(word: &str) -> Option<&'static str> {
    Some(match word {
        "my" => "i",
        "your" => "you",
        "his" => "he",
        "her" => "she",
        "their" => "they",
        "its" => "it",
        _ => return None,
    })
}

//=======================================
/// The class and condition of a relational noun after a possessive ("her friend").
///
/// * `word` - the noun, lower case
///
/// Returns (class, condition with %X and %O), or None.
pub(crate) fn relational_of(word: &str) -> Option<(&'static str, &'static str)> {
    Some(match word {
        "friend" | "friends" => ("Human", "(friend %X %O)"),
        "girlfriend" | "girlfriends" => ("Woman", "(friend %O %X)"),
        "boyfriend" | "boyfriends" => ("Man", "(friend %O %X)"),
        // kin: SUMO's kinship relations, with the owner's relative as %X
        "father" | "fathers" => ("Human", "(father %O %X)"),
        "mother" | "mothers" => ("Human", "(mother %O %X)"),
        "parent" | "parents" => ("Human", "(parent %O %X)"),
        "grandfather" | "grandfathers" => ("Human", "(grandfather %O %X)"),
        "grandmother" | "grandmothers" => ("Human", "(grandmother %O %X)"),
        "son" | "sons" => ("Human", "(son %X %O)"),
        "daughter" | "daughters" => ("Human", "(daughter %X %O)"),
        "brother" | "brothers" => ("Human", "(brother %X %O)"),
        "sister" | "sisters" => ("Human", "(sister %X %O)"),
        "sibling" | "siblings" => ("Human", "(sibling %X %O)"),
        "aunt" | "aunts" => ("Human", "(aunt %X %O)"),
        "uncle" | "uncles" => ("Human", "(uncle %X %O)"),
        "cousin" | "cousins" => ("Human", "(cousin %X %O)"),
        "husband" => ("Human", "(husband %X %O)"),
        "wife" => ("Human", "(wife %X %O)"),
        _ => return None,
    })
}

//=======================================
/// Whether a word is a determiner.
///
/// * `word` - the word, lower case
///
/// Returns true if it is.
pub(crate) fn is_determiner(word: &str) -> bool {
    matches!(word, "a" | "an" | "the" | "some" | "every" | "each" | "all" | "no" | "several") || is_demonstrative(word)
}

//=======================================
/// Whether a word is a demonstrative determiner ("this dog"), read like "the".
///
/// * `word` - the word, lower case
///
/// Returns true if it is.
pub(crate) fn is_demonstrative(word: &str) -> bool {
    matches!(word, "this" | "that" | "these" | "those")
}

//=======================================
/// The quantifier of a determiner.
///
/// * `word` - the word, lower case
///
/// Returns the quantifier, or None.
pub(crate) fn quantifier_of(word: &str) -> Option<Quant> {
    Some(match word {
        "a" | "an" => Quant::Exists,
        "some" => Quant::Some,
        "every" | "each" | "all" => Quant::Every,
        "no" => Quant::No,
        "several" => Quant::Few,
        _ => return None,
    })
}

//=======================================
/// The quantifier, class and variable name of a quantified pronoun ("everyone").
///
/// * `phrase` - the phrase, lower case
///
/// Returns (quantifier, class, name), or None.
pub(crate) fn quantified_pronoun(phrase: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match phrase {
        "everyone" | "everybody" => ("EVERY", "Human", "H"),
        "someone" | "somebody" => ("SOME", "Human", "H"),
        "no one" | "nobody" => ("NO", "Human", "H"),
        "everything" => ("EVERY", "Object", "X"),
        "something" => ("SOME", "Object", "X"),
        "nothing" => ("NO", "Object", "X"),
        _ => return None,
    })
}

//=======================================
/// Whether a word is a function word (never a name or content word).
///
/// * `word` - the word, lower case
///
/// Returns true if it is.
pub(crate) fn is_function_word(word: &str) -> bool {
    matches!(
        word,
        "a" | "an" | "the" | "and" | "or" | "if" | "then" | "not" | "is" | "are" | "am" | "my" | "your" | "doesn't" | "i" | "me" | "you" | "some" | "every" | "each" | "all" | "no" | "few" | "several" | "who" | "whom" | "whose" | "which" | "that" | "this" | "these" | "those" | "," | "(" | ")" | "+" | "-" | "*" | "/"
    )
}

pub(crate) const NUMBER: &str = "-?\\d+(\\.\\d+)?";
pub(crate) const PLACEHOLDER: &str = "\\?@[A-Za-z0-9]+";
pub(crate) const PRESENT: i32 = 1;
pub(crate) const PAST: i32 = 2;
pub(crate) const FUTURE: i32 = 3;
pub(crate) const PROGRESSIVE: i32 = 4;
pub(crate) const PENDING_ING: i32 = 8;

//=======================================
/// Whether a word is a present form of "be".
///
/// * `word` - the word
///
/// Returns true if it is.
pub(crate) fn be_present(word: &str) -> bool {
    matches!(word, "is" | "am" | "are")
}

//=======================================
/// Whether a word is a past form of "be".
///
/// * `word` - the word
///
/// Returns true if it is.
pub(crate) fn be_past(word: &str) -> bool {
    matches!(word, "was" | "were")
}

pub(crate) const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
pub(crate) const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

//=======================================
/// Whether a word is a preposition that can start a time phrase.
///
/// * `word` - the word
///
/// Returns true if it is.
pub(crate) fn is_time_preposition(word: &str) -> bool {
    matches!(word, "in" | "on" | "at" | "during")
}

//=======================================
/// The function of a part of the day ("morning" -> MorningFn).
///
/// * `word` - the word
///
/// Returns the function, or None.
pub(crate) fn part_of_day(word: &str) -> Option<&'static str> {
    Some(match word {
        "morning" => "MorningFn",
        "afternoon" => "AfternoonFn",
        "evening" | "night" => "EveningFn",
        _ => return None,
    })
}

pub(crate) const BEAM: usize = 8;
pub(crate) const CONNECTIVE: f64 = 1.0;
pub(crate) const KNOWN: f64 = 1.0;
pub(crate) const PRIOR_WEIGHT: f64 = 0.5;
pub(crate) const EVENT_PENALTY: f64 = 0.0;

//=======================================
/// Whether a word is a form of "be" (with "being").
///
/// * `word` - the word
///
/// Returns true if it is.
pub(crate) fn is_be(word: &str) -> bool {
    matches!(word, "is" | "are" | "am" | "was" | "were" | "be" | "been" | "being")
}

//=======================================
/// Whether a word is a form of "be" (without "being").
///
/// * `word` - the word
///
/// Returns true if it is.
pub(crate) fn is_be_form(word: &str) -> bool {
    matches!(word, "is" | "are" | "was" | "were" | "am" | "be" | "been")
}

//=======================================
/// The case role of a preposition when there is no ProcessTypes sheet.
///
/// * `prep` - the preposition
///
/// Returns the role, or None.
pub(crate) fn preposition_role(prep: &str) -> Option<&'static str> {
    Some(match prep {
        "to" | "into" => "destination",
        "from" => "origin",
        "with" => "instrument",
        "in" | "at" => "eventLocated",
        _ => return None,
    })
}

pub(crate) const SUBJECT_ROLES: [(&str, f64); 3] = [("agent", 0.2), ("experiencer", 0.1), ("patient", 0.0)];

//=======================================
/// Java's Math.min for doubles (NaN and signed zeros as Java treats them).
///
/// * `a` - the first
/// * `b` - the second
///
/// Returns the smaller.
pub(crate) fn jmin(a: f64, b: f64) -> f64 {
    if a.is_nan() {
        return a;
    }
    if a == 0.0 && b == 0.0 && b.is_sign_negative() {
        return b;
    }
    if a <= b {
        a
    } else {
        b
    }
}

//=======================================
/// Sort readings best first, then by KIF (as the Java comparator).
///
/// * `out` - the readings
pub(crate) fn sort_results(out: &mut [ParseResult]) {
    out.sort_by(|a, b| (-a.score).total_cmp(&(-b.score)).then_with(|| a.kif.cmp(&b.kif)));
}

//=======================================
/// Merge readings into a map by KIF, keeping the better score of each (the first on ties).
///
/// * `all` - KIF -> reading
/// * `results` - the readings to add
pub(crate) fn merge_best(all: &mut JMap<String, ParseResult>, results: Vec<ParseResult>) {
    for result in results {
        all.merge(result.kif.clone(), result, |left, right| if left.score >= right.score { left.clone() } else { right });
    }
}

//=======================================
/// Remove repeats from a list, keeping the first of each.
///
/// * `items` - the list
///
/// Returns the list without repeats.
pub(crate) fn dedupe(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::default();
    items.into_iter().filter(|item| seen.insert(item.clone())).collect()
}

/// The memo tables of one parse: the readings of each span by kind.
#[derive(Default)]
pub(crate) struct Memo {
    pub sem: HashMap<(u8, usize, usize), Rc<Vec<Sem>>>,
    pub csem: HashMap<(usize, usize), Rc<Vec<CSem>>>,
    pub reading: HashMap<(usize, usize, usize, bool), Rc<Vec<Reading>>>,
    pub term: HashMap<(usize, usize, usize), Rc<Vec<TermP>>>,
    pub nominal: HashMap<(usize, usize), Rc<Vec<Nominal>>>,
    pub date: HashMap<(usize, usize), Rc<Vec<DateSpec>>>,
}

/// The parser, with its options and the state of the current parse.
pub struct Parser {
    pub(crate) g: Rc<Grammar>,
    pub(crate) allow_unknown_terms: bool,
    pub(crate) type_check: bool,
    pub(crate) max_function_depth: usize,
    pub(crate) max_results: usize,
    pub(crate) tense_mode: TenseMode,
    pub(crate) process_types: Option<Rc<ProcessTypes>>,
    pub(crate) log: JSet<String>,
    pub(crate) pending_rejections: JMap<String, (f64, String)>,
    pub(crate) accepted_processes: HashMap<String, f64>,
    pub(crate) sheet_verbs: Option<Rc<HashMap<String, Vec<(String, String)>>>>,
    pub(crate) clock: Option<LocalDateTime>,
    pub(crate) named_individuals: bool,
    pub(crate) toks: Vec<String>,
    pub(crate) low: Rc<Vec<String>>,
    pub(crate) memo: Memo,
    pub(crate) var_class: HashMap<String, String>,
    pub(crate) aliases: HashMap<String, String>,
    pub(crate) now: LocalDateTime,
    pub(crate) dropped: BTreeSet<String>,
    pub(crate) template_relations: Option<HashSet<String>>,
    /// The pairs of consecutive words in templates' English ("short for"), for
    /// [`Parser::adjunct_around`].
    template_bigrams: Option<Rc<HashSet<String>>>,
    pub(crate) in_kinship: bool,
    pub(crate) in_apposition: bool,
    pub(crate) inner_depth: i32,
    pub(crate) attribute_relations: Option<Vec<String>>,
    pub(crate) label_lemma_cache: HashMap<String, Rc<Vec<String>>>,
    pub(crate) name_bonus_cache: HashMap<String, f64>,
    pub(crate) ref_by_var: HashMap<String, RefP>,
    pub(crate) last_heads: Rc<JMap<String, String>>,
    pub(crate) next_id: u64,
}

impl Parser {
    //=======================================
    /// A parser for a grammar.
    ///
    /// * `grammar` - the grammar
    ///
    /// Returns the parser.
    pub fn new(grammar: Rc<Grammar>) -> Parser {
        Parser {
            g: grammar,
            allow_unknown_terms: true,
            type_check: true,
            max_function_depth: 3,
            max_results: 10,
            tense_mode: TenseMode::Ignore,
            process_types: None,
            log: JSet::linked(),
            pending_rejections: JMap::linked(),
            accepted_processes: HashMap::default(),
            sheet_verbs: None,
            clock: None,
            named_individuals: false,
            toks: Vec::new(),
            low: Rc::new(Vec::new()),
            memo: Memo::default(),
            var_class: HashMap::default(),
            aliases: HashMap::default(),
            now: LocalDateTime::now(),
            dropped: BTreeSet::new(),
            template_relations: None,
            template_bigrams: None,
            in_kinship: false,
            in_apposition: false,
            inner_depth: 0,
            attribute_relations: None,
            label_lemma_cache: HashMap::default(),
            name_bonus_cache: HashMap::default(),
            ref_by_var: HashMap::default(),
            last_heads: Rc::new(JMap::linked()),
            next_id: 0,
        }
    }

    //=======================================
    /// Whether readings may invent terms. Side effect: sets the option.
    ///
    /// * `flag` - true to allow
    ///
    /// Returns the parser.
    pub fn allow_unknown_terms(&mut self, flag: bool) -> &mut Parser {
        self.allow_unknown_terms = flag;
        self
    }

    //=======================================
    /// Whether to throw out a reading whose argument breaks its relation's declared `domain`
    /// ([`crate::taxonomy::Taxonomy::breaks_domain`]); on by default. The template round trips
    /// turn it off: they fill templates with sample symbols whatever their types. Side
    /// effect: sets the option.
    ///
    /// * `flag` - true to check
    ///
    /// Returns the parser.
    pub fn type_check(&mut self, flag: bool) -> &mut Parser {
        self.type_check = flag;
        self
    }

    //=======================================
    /// How to express tense. Side effect: sets the option.
    ///
    /// * `mode` - the mode
    ///
    /// Returns the parser.
    pub fn tense_mode(&mut self, mode: TenseMode) -> &mut Parser {
        self.tense_mode = mode;
        self
    }

    //=======================================
    /// The current tense mode.
    ///
    /// Returns it.
    pub fn current_tense_mode(&self) -> TenseMode {
        self.tense_mode
    }

    //=======================================
    /// Whether names become one constant each across statements (chat). Side effect: sets
    /// the option.
    ///
    /// * `on` - true for constants
    ///
    /// Returns the parser.
    pub fn named_individuals(&mut self, on: bool) -> &mut Parser {
        self.named_individuals = on;
        self
    }

    //=======================================
    /// Use a ProcessTypes sheet for case roles. Side effect: sets the sheet.
    ///
    /// * `sheet` - the sheet, or None
    ///
    /// Returns the parser.
    pub fn process_types(&mut self, sheet: Option<Rc<ProcessTypes>>) -> &mut Parser {
        self.process_types = sheet;
        self.sheet_verbs = None;
        self
    }

    //=======================================
    /// The interpretations the sheet rejected in the last parse, where no accepted reading
    /// of the same words scored higher.
    ///
    /// Returns the explanations.
    pub fn rejections(&self) -> Vec<String> {
        let mut all = JSet::linked();
        for item in self.log.iter() {
            all.insert(item.clone());
        }
        for (key, (score, text)) in self.pending_rejections.iter() {
            if *score > self.accepted_processes.get(key).copied().unwrap_or(f64::NEG_INFINITY) {
                all.insert(text.clone());
            }
        }
        all.to_vec()
    }

    //=======================================
    /// Set the time for clock tense. Side effect: sets the option.
    ///
    /// * `time` - the time, or None for the computer's clock
    ///
    /// Returns the parser.
    pub fn clock(&mut self, time: Option<LocalDateTime>) -> &mut Parser {
        self.clock = time;
        self
    }

    //=======================================
    /// Set the depth of nested function terms. Side effect: sets the option.
    ///
    /// * `depth` - the depth
    ///
    /// Returns the parser.
    pub fn max_function_depth(&mut self, depth: usize) -> &mut Parser {
        self.max_function_depth = depth;
        self
    }

    //=======================================
    /// Set the number of readings returned. Side effect: sets the option.
    ///
    /// * `count` - the number
    ///
    /// Returns the parser.
    pub fn max_results(&mut self, count: usize) -> &mut Parser {
        self.max_results = count;
        self
    }

    //=======================================
    /// The grammar.
    ///
    /// Returns it.
    pub fn grammar(&self) -> &Rc<Grammar> {
        &self.g
    }

    //=======================================
    /// A fresh identity for a clause reading.
    ///
    /// Returns it.
    pub(crate) fn fresh_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    // ------------------------------------------------------------------ entry points

    //=======================================
    /// Parse a sentence: its readings, best first. Side effect: sets the state of the last
    /// parse (unknown words, dropped terms, rejections).
    ///
    /// * `sentence` - the sentence
    ///
    /// Returns the readings.
    pub fn parse(&mut self, sentence: &str) -> Vec<ParseResult> {
        if self.inner_depth == 0 && !self.in_apposition {
            let appositions = self.apposition_readings(sentence);
            if !appositions.is_empty() {
                return appositions;
            }
        }
        if self.inner_depth == 0 && !self.in_kinship {
            if let Some(rewritten) = self.kinship_rewrite(sentence) {
                self.in_kinship = true;
                let results: Vec<ParseResult> = self.parse(&rewritten).into_iter().filter(|result| invented(result).is_empty()).collect();
                self.in_kinship = false;
                if !results.is_empty() {
                    return results;
                }
            }
        }
        let mut out = self.parse0(sentence);
        if self.inner_depth == 0 {
            // "John quickly throws the ball": the adverb also read after its clause
            if let Some(moved) = self.adverb_after_clause(sentence) {
                // a reading of the words as written that invents nothing stays first
                let written_ok = !out.is_empty() && invented(&out[0]).is_empty();
                let mut moved_results = Vec::new();
                for result in self.parse0(&moved) {
                    if written_ok {
                        let score = jmin(result.score, out[0].score - 0.5);
                        moved_results.push(ParseResult { score, ..result });
                    } else {
                        moved_results.push(result);
                    }
                }
                if !moved_results.is_empty() {
                    let mut all = JMap::linked();
                    merge_best(&mut all, moved_results);
                    merge_best(&mut all, out);
                    out = all.values().cloned().collect();
                    sort_results(&mut out);
                    out.truncate(self.max_results);
                }
            }
        }
        if self.inner_depth > 0 {
            return out;
        }
        // the most specific subrelation of attribute; and no reading with a term that is
        // not SUMO's, the lexicon's, or a name it explains
        let mut narrowed: JMap<String, ParseResult> = JMap::linked();
        self.dropped = BTreeSet::new();
        for result in out {
            let bad = self.unknown_symbols(&result.kif);
            if !bad.is_empty() {
                self.dropped.extend(bad);
                continue;
            }
            if !misplaced_relations(&self.g.taxonomy, &result.kif).is_empty() {
                continue;
            }
            let specific = ParseResult { kif: self.specific_attributes(&result.kif), ..result };
            merge_best(&mut narrowed, vec![specific]);
        }
        narrowed.values().cloned().collect()
    }

    //=======================================
    /// The terms of readings dropped in the last parse because they were unknown.
    ///
    /// Returns them, sorted.
    pub fn dropped_terms(&self) -> Vec<String> {
        self.dropped.iter().cloned().collect()
    }

    //=======================================
    /// The tense a word marks: "future" (will), "past" (was, a past verb form), or None.
    ///
    /// * `word` - the word
    ///
    /// Returns the tense, or None.
    pub fn tense_of_word(&self, word: &str) -> Option<&'static str> {
        let item = jstr::lower(word);
        if item == "will" || item == "shall" {
            return Some("future");
        }
        if matches!(item.as_str(), "was" | "were" | "did" | "had") {
            return Some("past");
        }
        if item.ends_with("ing") || item.ends_with('s') && !item.ends_with("ss") {
            return None;
        }
        let list = self.verb_lemmas(&item);
        if !list.is_empty() && !list.contains(&item) {
            Some("past")
        } else {
            None
        }
    }

    //=======================================
    /// The singular forms of a noun.
    ///
    /// * `word` - the noun
    ///
    /// Returns the forms.
    pub fn singulars_of(&self, word: &str) -> Vec<String> {
        self.singulars(&jstr::lower(word))
    }

    //=======================================
    /// Whether a word is a verb form (or a form of be).
    ///
    /// * `word` - the word
    ///
    /// Returns true if it is.
    pub fn is_verb_form(&self, word: &str) -> bool {
        let item = jstr::lower(word);
        if is_be_form(&item) {
            return true;
        }
        self.verb_lemmas(&item).iter().any(|lemma| !self.g.word_net_senses('v', lemma).is_empty())
    }

    //=======================================
    /// Whether a symbol is one of the project's lexicon terms (they are declared in
    /// data/*.kif, which sigma-rs is given too).
    ///
    /// * `_sym` - the symbol
    ///
    /// Returns false.
    pub fn is_lexicon_term(&self, _sym: &str) -> bool {
        false
    }

    //=======================================
    /// The symbols of a formula that are neither logical words, SUMO terms, relations with
    /// templates, nor names it explains.
    ///
    /// * `kif` - the formula
    ///
    /// Returns the symbols, in order of first use.
    pub(crate) fn unknown_symbols(&mut self, kif: &str) -> Vec<String> {
        if self.template_relations.is_none() {
            self.template_relations = Some(self.g.templates().iter().map(|template| template.relation.clone()).collect());
        }
        let relations = self.template_relations.as_ref().unwrap();
        let tax = &self.g.taxonomy;
        let mut out: Vec<String> = Vec::new();
        let plain = Regex::cached("\"[^\"]*\"").replace_all(kif, "\"\"");
        for found in Regex::cached("(?<![?\\w$-])([A-Za-z][\\w-]*)").find_all(&plain) {
            let text = found.group(1);
            if matches!(text, "and" | "or" | "not" | "exists" | "forall" | "=>" | "<=>" | "equal") || tax.is_known(text) || relations.contains(text) || out.iter().any(|item| item == text) {
                continue;
            }
            if kif.contains(&format!("\" {})", text)) {
                continue;
            }
            out.push(text.to_string());
        }
        out
    }

    //=======================================
    /// Parse without the apposition, kinship and adverb rewrites: frequency adverbs, then
    /// modal and other constructions, merged with the plain readings.
    ///
    /// * `sentence` - the sentence
    ///
    /// Returns the readings.
    fn parse0(&mut self, sentence: &str) -> Vec<ParseResult> {
        if self.inner_depth == 0 {
            let freq = self.frequency_readings(sentence);
            if !freq.is_empty() {
                return freq;
            }
        }
        let modal = if self.inner_depth == 0 { self.modal_readings(sentence) } else { Vec::new() };
        let plain = self.parse_plain(sentence);
        if modal.is_empty() {
            return plain;
        }
        let mut all = JMap::linked();
        merge_best(&mut all, modal);
        merge_best(&mut all, plain);
        let mut out: Vec<ParseResult> = all.values().cloned().collect();
        sort_results(&mut out);
        out.truncate(self.max_results);
        out
    }

    //=======================================
    /// Parse a sentence by its spans only. Side effect: resets the state of the parse.
    ///
    /// * `sentence` - the sentence
    ///
    /// Returns the readings.
    pub(crate) fn parse_plain(&mut self, sentence: &str) -> Vec<ParseResult> {
        self.normalize(&tokenizer::tokenize(sentence));
        self.memo = Memo::default();
        self.var_class = HashMap::default();
        self.now = self.clock.unwrap_or_else(LocalDateTime::now);
        self.log = JSet::linked();
        self.pending_rejections = JMap::linked();
        self.accepted_processes = HashMap::default();
        if self.toks.is_empty() {
            return Vec::new();
        }
        let mut best: JMap<String, ParseResult> = JMap::linked();
        let count = self.toks.len();
        for sem in self.sentence(0, count).iter() {
            self.aliases = HashMap::default();
            let rendered = self.render(&sem.bx, &mut JMap::linked(), false, true);
            let resolved = self.resolve_aliases(&rendered);
            let kif = self.name_variables(&resolved, &HashSet::default());
            let result = ParseResult::new(kif.clone(), sem.score, dedupe(sem.unknown.clone())).with_heads(self.last_heads.clone());
            best.merge(kif, result, |left, right| if left.score >= right.score { left.clone() } else { right });
        }
        let mut out: Vec<ParseResult> = best.values().cloned().collect();
        sort_results(&mut out);
        out.truncate(self.max_results);
        out
    }

    //=======================================
    /// The words of the last parsed sentence that the lexicon does not know.
    ///
    /// Returns the words.
    pub fn unknown_words(&self) -> Vec<String> {
        self.unknown_positions().into_iter().map(|mark| self.toks[mark].clone()).collect()
    }

    //=======================================
    /// The positions of the words of the last sentence parsed that the lexicon does not know.
    ///
    /// Returns them, in order.
    fn unknown_positions(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let g = &self.g;
        for mark in 0..self.toks.len() {
            let word = &self.low[mark];
            if !jstr::is_letter(jstr::first_char(word)) {
                continue;
            }
            if is_function_word(word) || is_determiner(word) || quantifier_of(word).is_some() || is_be(word) || deictic_of(word).is_some() || possessive_of(word).is_some() || is_clause_opener(word) {
                continue;
            }
            if g.first_name(word).is_some() || self.known_word_at(mark) {
                continue;
            }
            if !g.lookup_term(&self.singular_guess(word)).is_empty() {
                continue;
            }
            if !g.word_net_senses('n', word).is_empty() {
                continue;
            }
            out.push(mark);
        }
        out
    }

    //=======================================
    /// Read a sentence that has no reading by dropping, one at a time and at most six
    /// times, the smallest modifier around its first word that the lexicon does not know
    /// ([`Parser::adjunct_around`]), or else the member of a list that holds the word
    /// ([`Parser::member_around`]), or a parenthesis if every word is known, until the rest
    /// has a reading. A word not in the lexicon outside a modifier or list member is not
    /// dropped.
    ///
    /// * `sentence` - the sentence, just parsed with no reading
    /// * `read` - reads each rest: its readings, or None
    ///
    /// Returns the readings of the rest, the words dropped and the rest, or None.
    fn parse_dropping_once<T>(
        &mut self,
        sentence: &str,
        read: &mut dyn FnMut(&mut Parser, &str) -> Option<T>,
    ) -> Option<(T, Vec<String>, String)> {
        let mut dropped: Vec<String> = Vec::new();
        let bigrams = self.template_bigrams();
        let mut text = sentence.to_string();
        for _ in 0..6 {
            if self.toks.is_empty()
                || self.toks.join(" ") != crate::tokenizer::tokenize(&text).join(" ")
            {
                self.parse(&text);
            }
            // the first word not in the lexicon, or else the first parenthesis
            let first = match self.unknown_positions().first() {
                Some(&first) => first,
                None => (0..self.toks.len())
                    .find(|&i| self.low[i] == "(")
                    .map(|open| open + 1)
                    .filter(|&inside| inside < self.toks.len())?,
            };
            let (begin, end, connective) = match self.adjunct_around(first, &bigrams) {
                Some((begin, end)) => (begin, end, None),
                None => self.member_around(first)?,
            };
            let mut toks = self.toks.clone();
            dropped.push(toks[begin..end].join(" "));
            if let Some(comma) = connective {
                toks[comma] = "and".to_string();
            }
            let rest: Vec<String> = toks[..begin]
                .iter()
                .chain(toks[end..].iter())
                .cloned()
                .collect();
            if rest
                .iter()
                .filter(|tok| tok.chars().any(char::is_alphanumeric))
                .count()
                < 2
            {
                return None;
            }
            text = joined(&rest);
            if let Some(found) = read(self, &text) {
                return Some((found, dropped, text));
            }
        }
        None
    }

    //=======================================
    /// [`Parser::parse_dropping_with`] with the parser's own readings.
    ///
    /// * `sentence` - the sentence, just parsed with no reading
    ///
    /// Returns the readings of the rest, the words dropped and the rest, or None.
    pub fn parse_dropping(
        &mut self,
        sentence: &str,
    ) -> Option<(Vec<ParseResult>, Vec<String>, String)> {
        self.parse_dropping_with(sentence, &mut |parser: &mut Parser, text: &str| {
            let results = parser.parse(text);
            (!results.is_empty()).then_some(results)
        })
    }

    //=======================================
    /// [`Parser::parse_dropping_once`], leaving the parser as the parse of the whole sentence
    /// left it (its words, the words it does not know, the terms it dropped) when that fails.
    ///
    /// * `sentence` - the sentence, just parsed with no reading
    /// * `read` - reads each rest: its readings, or None (with --discourse, as its references
    ///   resolve)
    ///
    /// Returns the readings of the rest, the words dropped and the rest, or None.
    pub fn parse_dropping_with<T>(
        &mut self,
        sentence: &str,
        read: &mut dyn FnMut(&mut Parser, &str) -> Option<T>,
    ) -> Option<(T, Vec<String>, String)> {
        if self.toks.is_empty()
            || self.toks.join(" ") != crate::tokenizer::tokenize(sentence).join(" ")
        {
            self.parse(sentence);
        }
        let saved = (self.toks.clone(), self.low.clone(), self.dropped.clone());
        let found = self.parse_dropping_once(sentence, read);
        if found.is_none() {
            (self.toks, self.low, self.dropped) = saved;
        }
        found
    }

    //=======================================
    /// The member of a list, or the clause after a comma, semicolon or "and", that contains a
    /// position of the last sentence parsed: "glucose 67 mg/dL" in "revealed leukopenia,
    /// glucose 67 mg/dL and anemia". The member runs from the comma, semicolon or "and"
    /// before it (or from the verb or preposition that opens the list: has, had, with,
    /// without, including, or a verb of [`REVEALS`]) to the next one. Dropping it leaves a
    /// list of the other members: the "and" before a last member moves to the comma before
    /// it. Not a member of a list with "or", nor one with a negation word, whose dropping
    /// would change what the rest says, nor the whole object.
    ///
    /// * `at` - the position
    ///
    /// Returns the span to drop, and the position of a comma that becomes "and", or None.
    fn member_around(&self, at: usize) -> Option<(usize, usize, Option<usize>)> {
        let n = self.toks.len();
        let is_separator = |i: usize| matches!(self.low[i].as_str(), "," | ";" | "and");
        let is_end = |i: usize| {
            matches!(
                self.low[i].as_str(),
                "." | "!" | "?" | ":" | "(" | ")" | "or" | "but"
            )
        };
        let opens = |i: usize| {
            let word = self.low[i].as_str();
            matches!(
                word,
                "has" | "have" | "had" | "with" | "without" | "including" | "included" | "includes"
            ) || (i > 0
                && self
                    .verb_lemmas(word)
                    .iter()
                    .any(|lemma| REVEALS.contains(&lemma.as_str())))
        };
        let left = (0..at)
            .rev()
            .find(|&i| is_separator(i) || is_end(i) || opens(i))?;
        if is_end(left) {
            return None;
        }
        let right = (at + 1..n)
            .find(|&i| is_separator(i) || is_end(i))
            .unwrap_or(n);
        if right < n && self.low[right] == "or" {
            return None;
        }
        let (begin, end, connective) = if is_separator(left) {
            let begin = if self.low[left] == "and" && left > 0 && self.low[left - 1] == "," {
                left - 1
            } else {
                left
            };
            // the list's "and" goes with the member: the comma before the new last member takes it
            let connective = if self.low[left] == "and" {
                (0..begin)
                    .rev()
                    .take_while(|&i| {
                        !is_end(i) && !opens(i) && !matches!(self.low[i].as_str(), "and" | ";")
                    })
                    .find(|&i| self.low[i] == ",")
            } else {
                None
            };
            (begin, right, connective)
        } else {
            if right >= n || !is_separator(right) {
                return None;
            }
            (left + 1, right + 1, None)
        };
        if (begin..end).any(|i| {
            matches!(
                self.low[i].as_str(),
                "no" | "not" | "without" | "never" | "nor"
            ) || self.low[i].ends_with("n't")
        }) {
            return None;
        }
        Some((begin, end, connective))
    }

    //=======================================
    /// The pairs of consecutive words in the templates' English, positive and negated
    /// ("short for", "married to"), computed once.
    ///
    /// Returns them, as "first second".
    pub(crate) fn template_bigrams(&mut self) -> Rc<HashSet<String>> {
        if let Some(found) = &self.template_bigrams {
            return found.clone();
        }
        let mut out = HashSet::default();
        for template in self.g.templates() {
            for negated in [false, true] {
                let words: Vec<Option<String>> = template.expand(negated).into_iter().map(|element| element.word).collect();
                for pair in words.windows(2) {
                    if let (Some(first), Some(second)) = (&pair[0], &pair[1]) {
                        out.insert(format!("{} {}", first, second));
                    }
                }
            }
        }
        let out = Rc::new(out);
        self.template_bigrams = Some(out.clone());
        out
    }

    //=======================================
    /// The smallest modifier of the last sentence parsed that contains a position: a
    /// parenthesis; a leading phrase before the first comma that starts with a preposition
    /// ("In April 2021, ..."); a prepositional phrase or subordinate clause, from its first
    /// word to the next punctuation mark, connective or preposition ("with chills", "in the
    /// emergency department"); or a sentence adverb ("also", "urgently"). A phrase whose
    /// first word follows the word before it in some template's English ("short for",
    /// "married to"), or follows an adjective of [`COMPLEMENT_TAKERS`] ("negative for HSV"),
    /// is a complement, not a modifier: dropping it would change the meaning.
    ///
    /// * `at` - the position
    /// * `bigrams` - the pairs of consecutive words in templates
    ///
    /// Returns its span, or None if the position is in no modifier.
    fn adjunct_around(&self, at: usize, bigrams: &HashSet<String>) -> Option<(usize, usize)> {
        let n = self.toks.len();
        let is_stop = |i: usize| matches!(self.low[i].as_str(), "," | ";" | ":" | "." | "!" | "?" | "and" | "but" | "or" | ")");
        // a parenthesis
        if let Some(open) = (0..at).rev().find(|&i| self.low[i] == "(") {
            if let Some(close) = (at..n).find(|&i| self.low[i] == ")") {
                if !(open..at).any(|i| self.low[i] == ")") {
                    return Some((open, close + 1));
                }
            }
        }
        // a leading phrase before the first comma
        if let Some(comma) = (0..n).find(|&i| self.low[i] == ",") {
            if at < comma && is_adjunct_opener(&self.low[0]) {
                return Some((0, comma + 1));
            }
        }
        // a prepositional phrase or subordinate clause containing the position
        let opener = (0..=at).rev().take_while(|&i| i == at || !is_stop(i)).find(|&i| is_adjunct_opener(&self.low[i]))?;
        if opener > 0 && (bigrams.contains(&format!("{} {}", self.low[opener - 1], self.low[opener])) || COMPLEMENT_TAKERS.contains(&self.low[opener - 1].as_str())) {
            return None;
        }
        if opener == 0 && !(at < n && self.low[..at].iter().any(|w| w == ",")) {
            // the sentence's own first word: only with the clause after a comma
            return None;
        }
        // a sentence adverb is one word; a phrase runs to the next stop or phrase
        if !is_phrase_opener(&self.low[opener]) {
            return Some((opener, opener + 1));
        }
        let end = (at.max(opener) + 1..n).find(|&i| is_stop(i) || is_phrase_opener(&self.low[i])).unwrap_or(n);
        let end = if end < n && self.low[end] == "," && opener > 0 && self.low[opener - 1] == "," { end + 1 } else { end };
        Some((opener, end))
    }

    //=======================================
    /// Translate a sentence: its best reading.
    ///
    /// * `sentence` - the sentence
    ///
    /// Returns the KIF, or None.
    pub fn translate(&mut self, sentence: &str) -> Option<String> {
        self.parse(sentence).into_iter().next().map(|result| result.kif)
    }

    //=======================================
    /// Whether a symbol is a class of processes.
    ///
    /// * `sym` - the symbol
    ///
    /// Returns true if it is.
    pub fn is_process_class(&self, sym: &str) -> bool {
        let tax = &self.g.taxonomy;
        tax.is_class(sym) && tax.is_subclass(sym, "Process")
    }

    //=======================================
    /// The sort of a relation's argument and whether one class is a strict subclass of
    /// another, for question answering.
    ///
    /// Returns the types.
    pub fn types(&self) -> ParserTypes {
        ParserTypes { g: self.g.clone() }
    }
}

/// The types of the parser's taxonomy, as question answering asks for them.
#[derive(Clone)]
pub struct ParserTypes {
    g: Rc<Grammar>,
}

impl ParserTypes {
    //=======================================
    /// The domain of a relation's argument.
    ///
    /// * `relation` - the relation
    /// * `arg` - the argument number
    ///
    /// Returns the class, or None.
    pub fn domain(&self, relation: &str, arg: usize) -> Option<String> {
        let tax = &self.g.taxonomy;
        if tax.is_known(relation) {
            tax.domain(relation, arg)
        } else {
            None
        }
    }

    //=======================================
    /// Whether one known class is a strict subclass of another.
    ///
    /// * `sub` - the class
    /// * `sup` - the other class
    ///
    /// Returns true if it is.
    pub fn is_subclass(&self, sub: &str, sup: &str) -> bool {
        let tax = &self.g.taxonomy;
        tax.is_known(sub) && tax.is_known(sup) && sub != sup && tax.is_subclass(sub, sup)
    }
}

//=======================================
/// Whether a word opens a clause (a capital after it proves nothing).
///
/// * `word` - the word
///
/// Returns true if it does.
pub(crate) fn is_clause_opener(word: &str) -> bool {
    matches!(word, "if" | "then" | "and" | "or" | "," | ";" | ":")
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("Parser class: translate restricted English sentences into SUO-KIF");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  p <grammar> \"<sentence>\" - print every reading of the sentence, best first, with its score");
    println!("      and any new terms it invents");
    println!("  t <grammar> <ProcessTypes.csv> \"<sentence>\" - the same, with the case roles of the sheet,");
    println!("      and print the interpretations the sheet rejected");
    println!("  n <grammar> \"<sentence>\" - print the readings with tense relative to Now");
    println!("  u <grammar> \"<sentence>\" - print the words of the sentence that the lexicon does not know");
    println!("  a <grammar> \"<sentence>\" - print the sentence with an adverb before its verb moved after its clause");
    println!("  b <grammar> <ProcessTypes.csv> <sentences.txt> <out.txt> - batch: for each sentence, write the readings");
    println!("      (score, KIF, new terms, head nouns), rejections, unknown words and dropped terms, plain and");
    println!("      with the sheet and tense, for comparing versions of the parser");
}

//=======================================
/// The command line: print readings, unknown words, or the adverb rewrite.
///
/// * `args` - the arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 3 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    let grammar = Rc::new(crate::main_cmd::load_grammar(Path::new(&args[1]))?);
    let mut parser = Parser::new(grammar);
    match args[0].as_str() {
        "-p" => print_readings(&mut parser, &args[2]),
        "-n" => {
            parser.tense_mode(TenseMode::Now);
            print_readings(&mut parser, &args[2]);
        }
        "-t" => {
            if args.len() < 4 {
                show_help();
                return Ok(0);
            }
            parser.process_types(Some(Rc::new(ProcessTypes::load(Path::new(&args[2]))?)));
            print_readings(&mut parser, &args[3]);
            for rejection in parser.rejections() {
                println!("rejected: {}", rejection);
            }
        }
        "-u" => {
            parser.parse(&args[2]);
            println!("[{}]", parser.unknown_words().join(", "));
        }
        "-b" => {
            if args.len() < 5 {
                show_help();
                return Ok(0);
            }
            let sheet = Rc::new(ProcessTypes::load(Path::new(&args[2]))?);
            let mut typed = Parser::new(parser.g.clone());
            typed.process_types(Some(sheet)).tense_mode(TenseMode::Now);
            let text = std::fs::read_to_string(&args[3]).map_err(|e| format!("{}: {}", args[3], e))?;
            let mut out = String::new();
            for line in text.lines() {
                if jstr::is_blank(line) {
                    continue;
                }
                for each in [&mut parser, &mut typed] {
                    batch_line(each, line, &mut out);
                }
            }
            std::fs::write(&args[4], out).map_err(|e| format!("{}: {}", args[4], e))?;
        }
        "-a" => match parser.adverb_after_clause(&args[2]) {
            Some(moved) => println!("{}", moved),
            None => println!("(no adverb before a verb)"),
        },
        _ => show_help(),
    }
    Ok(0)
}

//=======================================
/// Write one sentence's readings for the batch option.
///
/// * `parser` - the parser
/// * `line` - the sentence
/// * `out` - the text, added to
fn batch_line(parser: &mut Parser, line: &str, out: &mut String) {
    out.push_str(&format!("== {}\n", line));
    for result in parser.parse(line) {
        let heads: BTreeMap<&String, &String> = result.heads.iter().collect();
        let heads: Vec<String> = heads.iter().map(|(key, value)| format!("{}={}", key, value)).collect();
        out.push_str(&format!("{} {} [{}] {{{}}}\n", jfmt::fixed(result.score, 3), result.kif, result.unknown_terms.join(", "), heads.join(", ")));
    }
    for rejection in parser.rejections() {
        out.push_str(&format!("  rej {}\n", rejection));
    }
    out.push_str(&format!("  unk [{}] drop [{}]\n", parser.unknown_words().join(", "), parser.dropped_terms().join(", ")));
}

//=======================================
/// Print the readings of a sentence, and the terms of dropped readings.
///
/// * `parser` - the parser
/// * `sentence` - the sentence
fn print_readings(parser: &mut Parser, sentence: &str) {
    let results = parser.parse(sentence);
    if results.is_empty() {
        println!("(no reading)");
    }
    for result in &results {
        println!("{}", result);
    }
    if !parser.dropped_terms().is_empty() {
        println!("dropped readings with unknown terms: [{}]", parser.dropped_terms().join(", "));
    }
}

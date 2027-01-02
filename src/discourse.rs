//! The referents of earlier sentences, and the pronouns that refer to them (the port of
//! Discourse.java): each statement's translation becomes a box (a DRS) of referents with
//! their class, name, head noun, gender, number and whether they are the subject; a later
//! sentence's pronouns (he, she, it, they, his, her, its, their) and definite descriptions
//! ("the professor") are resolved by agreement, SUMO's types (the parser's readings with
//! the candidate in place) and salience (recency, tense, subjecthood).
//!
//! Major items: [`Discourse`], [`Referent`], [`DrsBox`], [`Resolution`], [`Rewrite`],
//! [`tense_of`], [`keeps`], [`keeping`]. Used by the chat command.

use crate::grammar::Grammar;
use crate::jre::jmap::JMap;
use crate::jre::jstr;
use crate::jre::regex::{self, Regex};
use crate::kif_compare::{self, Term as Kif};
use crate::parser::{invented, ParseResult, Parser};
use crate::tokenizer;
use std::collections::HashSet;
use std::rc::Rc;

/// A discourse referent: its label (x1, ...), its variable or constant, class, name, head
/// noun, the noun as written for a plural, a constant's English, gender (M, F, ? for a
/// person or animal of unknown sex, N for a thing), number, whether it is the subject, the
/// atoms about it, and the sentences that introduced and last mentioned it.
#[derive(Clone, Debug)]
pub struct Referent {
    pub label: String,
    pub var: String,
    pub cls: String,
    pub name: Option<String>,
    pub head: Option<String>,
    pub plural_head: Option<String>,
    pub constant_name: Option<String>,
    pub gender: char,
    pub plural: bool,
    pub subject: bool,
    pub conditions: Vec<String>,
    pub sentence: usize,
    pub last_mention: usize,
}

impl Referent {
    //=======================================
    /// How to say the referent: its name, its English, or "the" (or the speaker's or
    /// hearer's possessive, "my dogs") and its noun.
    ///
    /// Returns the phrase.
    pub fn phrase(&self) -> String {
        if let Some(name) = &self.name {
            return name.clone();
        }
        if let Some(name) = &self.constant_name {
            return name.clone();
        }
        let determiner = if self.conditions.contains(&format!("(possesses ?I {})", self.var)) {
            "my"
        } else if self.conditions.contains(&format!("(possesses ?YOU {})", self.var)) {
            "your"
        } else {
            "the"
        };
        if self.plural {
            if let Some(head) = &self.plural_head {
                return format!("{} {}", determiner, head);
            }
        }
        format!("{} {}", determiner, self.head.clone().unwrap_or_else(|| words(&self.cls)))
    }

    //=======================================
    /// The referent in words, for /drs.
    ///
    /// Returns the description.
    pub fn describe(&self) -> String {
        let gloss = match self.gender {
            'M' => "male",
            'F' => "female",
            'N' => "a thing",
            _ => "sex unknown",
        };
        format!("{} = {}  ({}, {}, {}{})", self.label, self.phrase(), self.cls, gloss, if self.plural { "plural" } else { "singular" }, if self.subject { ", subject" } else { "" })
    }
}

/// A statement's box: its number, English, tense, referents (by index) and conditions.
#[derive(Clone, Debug)]
pub struct DrsBox {
    pub sentence: usize,
    pub english: String,
    pub tense: String,
    pub referents: Vec<usize>,
    pub conditions: Vec<String>,
}

/// A resolved pronoun or description: its words, the referent, the box it came from, the
/// other candidates, and whether it is a possessive (resolved in the translation).
#[derive(Clone, Debug)]
pub struct Resolution {
    pub pronoun: String,
    pub referent: usize,
    pub drs: Option<usize>,
    pub rivals: Vec<usize>,
    pub possessive: bool,
}

impl Resolution {
    //=======================================
    /// The variable the parser gives the pronoun (?HE, ?SHE, ?IT, ?THEY).
    ///
    /// Returns the variable.
    pub fn variable(&self) -> String {
        format!(
            "?{}",
            match pronoun_kind(&jstr::lower(&self.pronoun)) {
                Some("he") => "HE",
                Some("she") => "SHE",
                Some("it") => "IT",
                _ => "THEY",
            }
        )
    }
}

/// A sentence with its references resolved.
#[derive(Clone, Debug)]
pub struct Rewrite {
    pub sentence: String,
    pub resolutions: Vec<Resolution>,
}

/// A scorer of a trial resolution: the parser, the sentence with the candidate in place,
/// and the candidate; NaN if SUMO's types rule it out.
pub type Scorer<'a> = dyn FnMut(&mut Parser, &str, &Referent) -> f64 + 'a;

//=======================================
/// The kind of a pronoun (he, she, it, they).
///
/// * `word` - the word, lower case
///
/// Returns the kind, or None.
fn pronoun_kind(word: &str) -> Option<&'static str> {
    Some(match word {
        "he" | "him" | "himself" | "his" => "he",
        "she" | "her" | "herself" | "hers" => "she",
        "it" | "itself" | "its" => "it",
        "they" | "them" | "themselves" | "their" => "they",
        _ => return None,
    })
}

//=======================================
/// The positions of the pronouns of a sentence's words.
///
/// * `words` - the words
///
/// Returns the positions.
pub fn pronouns(words: &[String]) -> Vec<usize> {
    (0..words.len()).filter(|&index| pronoun_kind(&jstr::lower(&words[index])).is_some()).collect()
}

//=======================================
/// The tense of a sentence: that of its first word with one, else present.
///
/// * `sentence` - the sentence
/// * `parser` - the parser
///
/// Returns future, past or present.
pub fn tense_of(sentence: &str, parser: &Parser) -> String {
    for word in regex::split(sentence, "[\\s.,;:!?]+") {
        if word.is_empty() {
            continue;
        }
        if let Some(text) = parser.tense_of_word(&word) {
            return text.to_string();
        }
    }
    "present".to_string()
}

//=======================================
/// Whether a reading keeps a referent what it is (its name, constant or class).
///
/// * `kif` - the reading
/// * `referent` - the referent
///
/// Returns true if it does.
pub fn keeps(kif: &str, referent: &Referent) -> bool {
    if let Some(name) = &referent.name {
        return kif.contains(&format!("(names \"{}\" ", name));
    }
    if !referent.var.starts_with('?') {
        return kif.contains(&referent.var);
    }
    Regex::cached(&format!("\\(instance \\?[\\w-]+ {}\\)", regex::quote(&referent.cls))).is_match(kif)
}

//=======================================
/// Put a constant in place of the variable of a formula that is an instance of a class:
/// with Patient1 for Woman, "(exists (?W ?C) (and (instance ?W Woman) ...))" becomes
/// "(exists (?C) (and (instance Patient1 Woman) ...))". If more than one variable is an
/// instance of the class ("Her father ..." about a Human, whose father is a Human), the one
/// named as the referent's own variable.
///
/// * `kif` - the formula
/// * `cls` - the class
/// * `own` - the referent's own variable
/// * `constant` - the constant
///
/// Returns the formula, or None if no variable is an instance of the class, or several are
/// and none is the referent's own.
pub fn with_constant(kif: &str, cls: &str, own: &str, constant: &str) -> Option<String> {
    let instance = Regex::cached(&format!("\\(instance (\\?[\\w-]+) {}\\)", regex::quote(cls)));
    let mut vars: Vec<String> = instance.find_all(kif).iter().map(|caps| caps.group(1).to_string()).collect();
    vars.sort();
    vars.dedup();
    let var = match vars.as_slice() {
        [one] => one.clone(),
        several if several.iter().any(|v| v == own) => own.to_string(),
        _ => return None,
    };
    let var = var.as_str();
    fn replace(term: &Kif, var: &str, constant: &str) -> Kif {
        match term {
            Kif::Atom(atom) if atom == var => Kif::Atom(constant.to_string()),
            Kif::Atom(_) => term.clone(),
            Kif::List(list) => {
                // a quantifier's variable list loses the variable, and the quantifier goes when none is left
                if list.len() == 3 && matches!(list[0].atom(), Some("exists" | "forall")) {
                    if let Kif::List(bound) = &list[1] {
                        let kept: Vec<Kif> = bound.iter().filter(|v| !v.is(var)).cloned().collect();
                        let body = replace(&list[2], var, constant);
                        return if kept.is_empty() { body } else { Kif::List(vec![list[0].clone(), Kif::List(kept), body]) };
                    }
                }
                Kif::List(list.iter().map(|item| replace(item, var, constant)).collect())
            }
        }
    }
    let term = kif_compare::parse(kif).ok()?;
    Some(kif_compare::str(&replace(&term, var, constant)))
}

//=======================================
/// A class name in words ("ColorAttribute" -> "color attribute").
///
/// * `cls` - the class
///
/// Returns the words.
pub fn words(cls: &str) -> String {
    jstr::lower(&regex::replace_all(cls, "([a-z])([A-Z])", "$1 $2"))
}

//=======================================
/// Whether a variable (or constant) occurs in a text, not as part of a longer symbol.
///
/// * `text` - the text
/// * `value` - the variable
///
/// Returns true if it does.
fn occurs(text: &str, value: &str) -> bool {
    Regex::cached(&format!("{}(?![\\w-])", regex::quote(value))).is_match(text)
}

/// The discourse: its boxes and referents.
pub struct Discourse {
    g: Rc<Grammar>,
    referents: Vec<Referent>,
    boxes: Vec<DrsBox>,
    next_label: usize,
    mentioned: Vec<usize>,
}

/// The state of resolving one sentence.
struct Resolving {
    words: Vec<String>,
    done: Vec<Resolution>,
    changed: bool,
}

impl Discourse {
    //=======================================
    /// An empty discourse.
    ///
    /// * `grammar` - the grammar
    ///
    /// Returns the discourse.
    pub fn new(grammar: Rc<Grammar>) -> Discourse {
        Discourse { g: grammar, referents: Vec::new(), boxes: Vec::new(), next_label: 1, mentioned: Vec::new() }
    }

    //=======================================
    /// The boxes.
    ///
    /// Returns them.
    pub fn boxes(&self) -> &[DrsBox] {
        &self.boxes
    }

    //=======================================
    /// A referent.
    ///
    /// * `index` - its index
    ///
    /// Returns it.
    pub fn referent(&self, index: usize) -> &Referent {
        &self.referents[index]
    }

    //=======================================
    /// The referents of the last box that were mentioned before.
    ///
    /// Returns their indexes.
    pub fn mentioned(&self) -> &[usize] {
        &self.mentioned
    }

    //=======================================
    /// Forget everything.
    pub fn clear(&mut self) {
        self.boxes.clear();
        self.referents.clear();
        self.next_label = 1;
    }

    //=======================================
    /// A box as text: its referents' labels and its conditions.
    ///
    /// * `index` - the box
    ///
    /// Returns the text.
    pub fn show(&self, index: usize) -> String {
        let drs = &self.boxes[index];
        let labels: Vec<&str> = drs.referents.iter().map(|&r| self.referents[r].label.as_str()).collect();
        let mut out = format!("DRS of sentence {} \"{}\":\n      [ {} |\n", drs.sentence, drs.english, labels.join(", "));
        for condition in &drs.conditions {
            out.push_str(&format!("        {}\n", condition));
        }
        out.push_str("      ]");
        out
    }

    //=======================================
    /// Whether a referent agrees with a pronoun's kind.
    ///
    /// * `referent` - the referent
    /// * `kind` - he, she, it or they
    ///
    /// Returns true if it does.
    fn agrees(&self, referent: &Referent, kind: &str) -> bool {
        let tax = &self.g.taxonomy;
        let person = tax.is_subclass(&referent.cls, "Human") || referent.cls == "Human";
        let animal = tax.is_subclass(&referent.cls, "Animal");
        match kind {
            "he" => !referent.plural && (referent.gender == 'M' || (referent.gender == '?' && (person || animal))),
            "she" => !referent.plural && (referent.gender == 'F' || (referent.gender == '?' && (person || animal))),
            "it" => !referent.plural && !person,
            "they" => referent.plural,
            _ => false,
        }
    }

    //=======================================
    /// Resolve a sentence's references, scoring each candidate by the parser's best
    /// reading that keeps it.
    ///
    /// * `sentence` - the sentence
    /// * `parser` - the parser
    /// * `tense` - the sentence's tense
    ///
    /// Returns the rewrite, or None if nothing was resolved.
    pub fn resolve(&mut self, sentence: &str, parser: &mut Parser, tense: &str) -> Option<Rewrite> {
        let mut scorer = |parser: &mut Parser, trial: &str, referent: &Referent| -> f64 {
            for result in parser.parse(trial) {
                if invented(&result).is_empty() && keeps(&result.kif, referent) {
                    return result.score;
                }
            }
            f64::NAN
        };
        self.resolve_with(sentence, parser, tense, &mut scorer)
    }

    //=======================================
    /// Resolve a sentence's references with a scorer.
    ///
    /// * `sentence` - the sentence
    /// * `parser` - the parser
    /// * `tense` - the sentence's tense
    /// * `scorer` - scores each trial
    ///
    /// Returns the rewrite, or None if nothing was resolved.
    pub fn resolve_with(&mut self, sentence: &str, parser: &mut Parser, tense: &str, scorer: &mut Scorer) -> Option<Rewrite> {
        let mut state = Resolving { words: regex::split(jstr::strip(sentence), "\\s+"), done: Vec::new(), changed: false };
        if let Some(rewrite) = self
            .bearer_of_finding(&state.words, parser, scorer)
            .or_else(|| self.bearer_of_exam(&state.words, parser, scorer))
        {
            return Some(rewrite);
        }
        if self.boxes.is_empty() {
            return None;
        }
        let mut index = 0;
        while index < state.words.len() {
            let word = regex::replace_all(&state.words[index], "[.,;:!?]+$", "");
            let punct = state.words[index][word.len()..].to_string();
            if jstr::eq_ignore_case(&word, "the") && punct.is_empty() && index + 1 < state.words.len() && self.resolve_definite(&mut state, index, parser) {
                index += 2;
                continue;
            }
            if punct.is_empty() && index + 1 < state.words.len() && self.resolve_demonstrative(&mut state, index, &jstr::lower(&word), parser) {
                index += 2;
                continue;
            }
            self.resolve_pronoun(&mut state, index, &word, &punct, sentence, parser, tense, scorer);
            index += 1;
        }
        if !state.changed {
            return None;
        }
        let text = state.words.iter().filter(|w| !w.is_empty()).cloned().collect::<Vec<_>>().join(" ");
        Some(Rewrite { sentence: text, resolutions: state.done })
    }

    //=======================================
    /// Resolve "the N": a named referent described so before, or the same noun again.
    ///
    /// * `state` - the state
    /// * `index` - the position of "the"
    /// * `parser` - the parser
    ///
    /// Returns true if it was resolved.
    fn resolve_definite(&mut self, state: &mut Resolving, index: usize, parser: &Parser) -> bool {
        let next = state.words[index + 1].clone();
        let mut noun = regex::replace_all(&next, "[.,;:!?]+$", "");
        let tail = next[noun.len()..].to_string();
        let mut poss = "";
        if noun.ends_with("'s") {
            poss = "'s";
            noun = noun[..noun.len() - 2].to_string();
        }
        let after = if index + 2 < state.words.len() { regex::replace_all(&state.words[index + 2], "[.,;:!?]+$", "") } else { String::new() };
        let noun_ends = index + 2 >= state.words.len() || !tail.is_empty() || !poss.is_empty() || parser.is_verb_form(&after) || !self.is_noun_ahead(&after);
        let described = if noun_ends { self.described_by(&jstr::lower(&noun), parser) } else { None };
        if described.is_none() && noun_ends {
            if let Some(same) = self.same_head(&jstr::lower(&noun)) {
                state.changed = true;
                state.done.push(Resolution { pronoun: format!("the {}", noun), referent: same, drs: self.box_of(same), rivals: Vec::new(), possessive: false });
                return true;
            }
        }
        // "the patient" of a case report is the person the case is about
        let described = match described {
            None if noun_ends && jstr::lower(&noun) == "patient" => self.patient(),
            other => other,
        };
        let Some(described) = described else { return false };
        let phrase = self.referents[described].phrase();
        state.words[index] = format!("{}{}{}", if index == 0 { jstr::capitalize(&phrase) } else { phrase }, poss, tail);
        state.words[index + 1] = String::new();
        state.changed = true;
        state.done.push(Resolution { pronoun: format!("the {}", noun), referent: described, drs: self.box_of(described), rivals: Vec::new(), possessive: false });
        true
    }

    //=======================================
    /// Resolve "this N", "that N", "these Ns", "those Ns": the most recent referent of the
    /// same number whose noun or class the noun names ("these dogs" after "my dogs", "this
    /// dog" after "Fido is a dog"), else a named one of a broader or unknown kind ("this dog"
    /// after "Fido is brown"). The phrase is replaced by the referent's ("my dogs", "Fido"),
    /// so the translation carries its conditions; for a broader kind, with the noun as an
    /// apposition ("Fido, a dog,"), so it says what the referent is.
    ///
    /// * `state` - the state
    /// * `index` - the position of the demonstrative
    /// * `word` - the demonstrative, lower case
    /// * `parser` - the parser
    ///
    /// Returns true if it was resolved.
    fn resolve_demonstrative(&mut self, state: &mut Resolving, index: usize, word: &str, parser: &Parser) -> bool {
        let plural = match word {
            "this" | "that" => false,
            "these" | "those" => true,
            _ => return false,
        };
        let next = state.words[index + 1].clone();
        let noun = jstr::lower(&regex::replace_all(&next, "[.,;:!?]+$", ""));
        let tail = next[noun.len()..].to_string();
        let singulars = parser.singulars_of(&noun);
        if plural == singulars.is_empty() {
            return false;
        }
        let singular = if plural { singulars[0].clone() } else { noun.clone() };
        let tax = &self.g.taxonomy;
        let classes: Vec<String> = self.g.lookup_term(&singular).iter().filter(|sym| tax.is_class(sym)).cloned().collect();
        let same_noun = |referent: &Referent| referent.plural == plural && referent.name.is_none() && referent.constant_name.is_none() && referent.head.as_ref().is_some_and(|head| jstr::lower(head) == singular);
        let same_kind = |referent: &Referent| {
            referent.plural == plural
                && classes.iter().any(|cls| {
                    (tax.is_known(&referent.cls) && (referent.cls == *cls || tax.is_subclass(&referent.cls, cls))) || referent.conditions.iter().any(|cond| *cond == format!("(instance {} {})", referent.var, cls) || *cond == format!("(memberType {} {})", referent.var, cls))
                })
        };
        // a named referent of a broader or unknown kind ("Fido is brown."): the noun tells what it is
        let named_broader = |referent: &Referent| {
            referent.plural == plural && referent.name.is_some() && (referent.cls == "Entity" || (tax.is_known(&referent.cls) && classes.iter().any(|cls| tax.is_subclass(cls, &referent.cls))))
        };
        let recent = || self.boxes.iter().rev().flat_map(|drs| drs.referents.iter().copied());
        let found = recent().find(|&r| same_noun(&self.referents[r])).or_else(|| recent().find(|&r| same_kind(&self.referents[r])));
        let (found, bridged) = match found {
            Some(found) => (found, false),
            None if tail.is_empty() => match recent().find(|&r| named_broader(&self.referents[r])) {
                Some(found) => (found, true),
                None => return false,
            },
            None => return false,
        };
        let mut phrase = self.referents[found].phrase();
        if bridged {
            phrase = format!("{}, {} {},", phrase, if regex::matches(&noun, "[aeiou].*") { "an" } else { "a" }, noun);
        }
        state.words[index] = format!("{}{}", if index == 0 { jstr::capitalize(&phrase) } else { phrase }, tail);
        state.words[index + 1] = String::new();
        state.changed = true;
        state.done.push(Resolution { pronoun: format!("{} {}", word, noun), referent: found, drs: self.box_of(found), rivals: Vec::new(), possessive: false });
        true
    }

    //=======================================
    /// Resolve a pronoun: the best candidate by the scorer and salience.
    #[allow(clippy::too_many_arguments)]
    fn resolve_pronoun(&mut self, state: &mut Resolving, index: usize, word: &str, punct: &str, sentence: &str, parser: &mut Parser, tense: &str, scorer: &mut Scorer) {
        let Some(kind) = pronoun_kind(&jstr::lower(word)) else { return };
        if jstr::eq_ignore_case(word, "it") && index + 1 < state.words.len() && regex::matches(&state.words[index + 1], "(?i)is|was|'s") && index == 0 && regex::matches(&jstr::lower(sentence), "^it(?:'s| is| was) (?:cold|hot|warm|raining|snowing|sunny|windy|cloudy|dark|late|early)\\b.*") {
            return; // "It is cold": the weather, not a referent
        }
        let mut candidates: Vec<usize> = Vec::new();
        for drs in self.boxes.iter().rev() {
            for &r in &drs.referents {
                if self.agrees(&self.referents[r], kind) && !candidates.contains(&r) {
                    candidates.push(r);
                }
            }
        }
        if candidates.is_empty() {
            return;
        }
        let lower = jstr::lower(word);
        // "her" before a noun is possessive; at the start of a sentence, where it cannot be
        // an object, also before a noun that is a verb too ("Her father had ...")
        // a plural noun counts by its singular ("Her symptoms ...")
        let forms = |next: &str| {
            let bare = regex::replace_all(&jstr::lower(next), "[.,;:!?]+$", "");
            let mut all = parser.singulars_of(&bare);
            all.insert(0, bare);
            all
        };
        let her_possessive = |next: &str| !regex::matches(next, "(?i)[.,;:!?]?") && forms(next).iter().any(|form| self.is_noun_ahead(form) || (index == 0 && !self.g.lookup_term(form).is_empty()));
        let possessive = matches!(lower.as_str(), "his" | "its" | "their") || (jstr::eq_ignore_case(word, "her") && index + 1 < state.words.len() && her_possessive(&state.words[index + 1]));
        let reflexive = lower.ends_with("self") || lower.ends_with("selves");
        let mut rivals = Vec::new();
        let Some(best) = self.choose(state, index, punct, &candidates, kind, possessive, reflexive, tense, parser, scorer, &mut rivals) else { return };
        if !possessive {
            let referent = &self.referents[best];
            let replacement = if index == 0 { jstr::capitalize(&referent.phrase()) } else { referent.phrase() };
            state.words[index] = format!("{}{}", replacement, punct);
        }
        state.changed = true;
        state.done.push(Resolution { pronoun: word.to_string(), referent: best, drs: self.box_of(best), rivals, possessive });
    }

    //=======================================
    /// Choose the best candidate for a pronoun.
    #[allow(clippy::too_many_arguments)]
    fn choose(&self, state: &Resolving, index: usize, punct: &str, candidates: &[usize], kind: &str, possessive: bool, reflexive: bool, tense: &str, parser: &mut Parser, scorer: &mut Scorer, rivals: &mut Vec<usize>) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut best_score = f64::NEG_INFINITY;
        for &r in candidates {
            // two pronouns of one sentence are different things, unless one is reflexive
            let taken = state.done.iter().any(|resolution| resolution.referent == r);
            if taken && !reflexive {
                continue;
            }
            let referent = &self.referents[r];
            let bonus = self.salience(r, tense) + self.agreement_bonus(referent, kind);
            let score = if possessive {
                bonus
            } else {
                let mut trial = state.words.clone();
                trial[index] = format!("{}{}", if index == 0 { jstr::capitalize(&referent.phrase()) } else { referent.phrase() }, punct);
                let fit = scorer(parser, &trial.join(" "), referent);
                if fit.is_nan() {
                    continue; // SUMO's types rule it out
                }
                fit + bonus
            };
            if best.is_none() || score > best_score + 1e-9 {
                if let Some(previous) = best {
                    rivals.push(previous);
                }
                best = Some(r);
                best_score = score;
            } else {
                rivals.push(r);
            }
        }
        best
    }

    //=======================================
    /// The person (or other organism) a case is about: the first singular organism that was
    /// the subject of its sentence, or else the first singular organism.
    ///
    /// Returns its index, or None.
    pub fn patient(&self) -> Option<usize> {
        let tax = &self.g.taxonomy;
        let organism = |r: usize| {
            let referent = &self.referents[r];
            !referent.plural && (referent.cls == "Organism" || tax.is_subclass(&referent.cls, "Organism"))
        };
        let all = || self.boxes.iter().flat_map(|drs| drs.referents.iter().copied());
        all().find(|&r| organism(r) && self.referents[r].subject).or_else(|| all().find(|&r| organism(r)))
    }

    //=======================================
    /// Give a finding stated with no bearer to the case's person: "There was no
    /// lymphadenopathy." becomes "The woman had no lymphadenopathy.", if the noun after
    /// "there is" (and "no", "a", "an" or "any") names a finding and the rewrite has a
    /// reading about the person.
    ///
    /// * `words` - the sentence's words
    /// * `parser` - the parser
    /// * `scorer` - scores the rewrite
    ///
    /// Returns the rewrite, or None.
    fn bearer_of_finding(&self, words: &[String], parser: &mut Parser, scorer: &mut Scorer) -> Option<Rewrite> {
        if words.len() < 3 || !jstr::eq_ignore_case(&words[0], "there") {
            return None;
        }
        let have = match jstr::lower(&words[1]).as_str() {
            "is" | "are" => "has",
            "was" | "were" => "had",
            _ => return None,
        };
        let mut first = 2;
        if matches!(jstr::lower(&words[first]).as_str(), "no" | "a" | "an" | "any") {
            first += 1;
        }
        // the first noun phrase: up to a comma, a connective or a preposition
        let mut phrase: Vec<String> = Vec::new();
        for word in &words[first..] {
            let item = jstr::lower(&regex::replace_all(word, "[.,;:!?]+$", ""));
            if matches!(item.as_str(), "and" | "or" | "with" | "in" | "on" | "of" | "for") {
                break;
            }
            phrase.push(item);
            if word.ends_with(',') || word.ends_with('.') {
                break;
            }
        }
        let key = phrase.join(" ");
        let tax = &self.g.taxonomy;
        let mut forms = vec![key.clone()];
        forms.extend(parser.singulars_of(&key));
        if !forms.iter().any(|form| self.g.lookup_term(form).iter().any(|sym| tax.is_finding(sym)) || !self.g.findings('n', form).is_empty()) {
            return None;
        }
        self.given_to_patient(
            |person| {
                format!(
                    "{} {} {}",
                    jstr::capitalize(person),
                    have,
                    words[2..].join(" ")
                )
            },
            "(the bearer of the finding)",
            parser,
            scorer,
        )
    }

    //=======================================
    /// A rewrite that gives a finding or an examination to the case's person: the
    /// person's phrase ("the woman") in the sentence, or "the patient" when the case has no
    /// person yet, who then becomes its person; the rewrite must have a reading about the
    /// person.
    ///
    /// * `text` - the rewritten sentence, given the person's phrase
    /// * `pronoun` - what the resolution is called
    /// * `parser` - the parser
    /// * `scorer` - scores the rewrite
    ///
    /// Returns the rewrite, or None.
    fn given_to_patient(
        &self,
        text: impl Fn(&str) -> String,
        pronoun: &str,
        parser: &mut Parser,
        scorer: &mut Scorer,
    ) -> Option<Rewrite> {
        let Some(patient) = self.patient() else {
            let sentence = text("the patient");
            return parser
                .parse(&sentence)
                .iter()
                .any(|result| invented(result).is_empty())
                .then(|| Rewrite {
                    sentence,
                    resolutions: Vec::new(),
                });
        };
        let referent = &self.referents[patient];
        let sentence = text(&referent.phrase());
        if scorer(parser, &sentence, referent).is_nan() {
            return None;
        }
        Some(Rewrite {
            sentence,
            resolutions: vec![Resolution {
                pronoun: pronoun.to_string(),
                referent: patient,
                drs: self.box_of(patient),
                rivals: Vec::new(),
                possessive: false,
            }],
        })
    }

    //=======================================
    /// Give an examination stated with no owner to the case's person: "Neurological
    /// examination revealed flaccid paralysis." becomes "The woman's neurological
    /// examination revealed flaccid paralysis.", if the subject before the verb of the result
    /// (reveal, show, demonstrate, ...) names an examination ([`crate::parser::EXAMS`]: its
    /// last word, or its word before "of", as in "CT of the chest"), has no owner and no
    /// comma, and the rewrite's best reading is a finding of the person, not an examination
    /// the person has ([`Discourse::given_to_patient`]).
    ///
    /// * `words` - the sentence's words
    /// * `parser` - the parser
    /// * `scorer` - scores the rewrite
    ///
    /// Returns the rewrite, or None.
    fn bearer_of_exam(
        &self,
        words: &[String],
        parser: &mut Parser,
        scorer: &mut Scorer,
    ) -> Option<Rewrite> {
        let bare =
            |word: &str| jstr::lower(&regex::replace_all(word, "^[(\\[]+|[.,;:!?)\\]]+$", ""));
        let verb = (1..words.len().min(12)).find(|&i| {
            let word = bare(&words[i]);
            !matches!(
                bare(&words[i - 1]).as_str(),
                "is" | "are" | "was" | "were" | "be" | "been" | "has" | "have" | "had"
            ) && parser
                .verb_lemmas(&word)
                .iter()
                .any(|lemma| crate::parser::REVEALS.contains(&lemma.as_str()))
                && (word.ends_with("ed")
                    || word.ends_with('s')
                    || matches!(word.as_str(), "showed" | "found"))
        })?;
        let subject = &words[..verb];
        if subject.iter().any(|word| {
            word.ends_with(',')
                || word.ends_with(';')
                || word.contains("'s")
                || word.contains("\u{2019}s")
        }) {
            return None;
        }
        let first = bare(&subject[0]);
        if crate::parser::possessive_of(&first).is_some()
            || matches!(first.as_str(), "our" | "this" | "that" | "these" | "those")
            || crate::parser::is_adjunct_opener(&first)
        {
            return None;
        }
        // the subject's words outside parentheses ("computed tomography (CT) of the head")
        let mut depth = 0;
        let mut outside: Vec<String> = Vec::new();
        for word in subject {
            depth += word.matches('(').count();
            if depth == 0 {
                outside.push(bare(word));
            }
            depth -= word.matches(')').count().min(depth);
        }
        let noun = match outside.iter().position(|word| word == "of") {
            Some(of) if of > 0 => &outside[of - 1],
            Some(_) => return None,
            None => outside.last()?,
        };
        if !crate::parser::EXAMS.contains(&noun.as_str()) {
            return None;
        }
        let mut rest: Vec<String> = subject.to_vec();
        if matches!(first.as_str(), "the" | "a" | "an") {
            rest.remove(0);
        }
        // "Neurological" at the start of the sentence, not "CT"
        if let Some(word) = rest.first_mut() {
            let mut chars = word.chars();
            if chars.next().is_some_and(char::is_uppercase) && chars.all(|c| !c.is_uppercase()) {
                *word = jstr::lower(word);
            }
        }
        if rest.is_empty() {
            return None;
        }
        let text = |person: &str| {
            format!(
                "{}'s {} {}",
                jstr::capitalize(person),
                rest.join(" "),
                words[verb..].join(" ")
            )
        };
        // the result must be a finding of the person, not the examination the person has
        // ("Computed tomography confirmed the diagnosis.")
        let best = parser.parse(&text("the patient")).into_iter().next()?;
        if best.kif.contains("(possesses ") {
            return None;
        }
        self.given_to_patient(text, "(the person examined)", parser, scorer)
    }

    //=======================================
    /// The last unnamed singular referent introduced by the same noun.
    ///
    /// * `noun` - the noun
    ///
    /// Returns its index, or None.
    fn same_head(&self, noun: &str) -> Option<usize> {
        for drs in self.boxes.iter().rev() {
            for &r in &drs.referents {
                let referent = &self.referents[r];
                if referent.name.is_none() && referent.constant_name.is_none() && !referent.plural && referent.head.as_ref().is_some_and(|h| jstr::lower(h) == noun) {
                    return Some(r);
                }
            }
        }
        None
    }

    //=======================================
    /// The named referent a noun described before ("the professor": "John is a
    /// professor.").
    ///
    /// * `noun` - the noun
    /// * `parser` - the parser
    ///
    /// Returns its index, or None.
    fn described_by(&self, noun: &str, parser: &Parser) -> Option<usize> {
        let mut terms: HashSet<String> = HashSet::new();
        let mut forms = vec![noun.to_string()];
        forms.extend(parser.singulars_of(noun));
        for form in &forms {
            for sense in self.g.word_net_senses('n', form) {
                terms.insert(sense.term.clone());
            }
            terms.extend(self.g.lookup_term(form).iter().cloned());
        }
        for general in ["Human", "Object", "Entity", "Physical", "Agent", "CognitiveAgent", "Animal", "Organism"] {
            terms.remove(general);
        }
        if terms.is_empty() {
            return None;
        }
        for drs in self.boxes.iter().rev() {
            for &r in &drs.referents {
                let referent = &self.referents[r];
                if referent.name.is_none() && referent.constant_name.is_none() {
                    continue;
                }
                for cond in &referent.conditions {
                    for term in &terms {
                        if *cond == format!("(attribute {} {})", referent.var, term) || (*cond == format!("(instance {} {})", referent.var, term) && *term != referent.cls) {
                            return Some(r);
                        }
                    }
                }
            }
        }
        None
    }

    //=======================================
    /// Put possessives' referents into a translation: "his car" -> the referent's car.
    ///
    /// * `kif` - the translation
    /// * `resolutions` - the resolutions
    ///
    /// Returns the translation, or None if a referent does not fit its relations.
    pub fn apply_possessives(&self, kif: &str, resolutions: &[Resolution]) -> Option<String> {
        let mut out = kif.to_string();
        for resolution in resolutions {
            if !resolution.possessive {
                continue;
            }
            let value = resolution.variable();
            if !occurs(&out, &value) {
                continue;
            }
            let referent = &self.referents[resolution.referent];
            if !self.fits_arguments(&out, &value, &referent.cls) {
                return None;
            }
            let target = if referent.var.starts_with('?') { fresh(&out, &referent.var) } else { referent.var.clone() };
            let pattern = Regex::cached(&format!("{}(?![\\w-])", regex::quote(&value)));
            out = pattern.replace_all(&out, &regex::quote_replacement(&target));
            // the referent's description, without its findings ("Her father ..." after "A
            // woman has a fever." is not about the fever)
            let tax = &self.g.taxonomy;
            let finding = Regex::cached("^\\(attribute \\S+ (\\S+)\\)$");
            let description: Vec<String> = referent.conditions.iter().filter(|cond| finding.full_captures(cond).is_none_or(|caps| !tax.is_finding(caps.group(1)))).cloned().collect();
            let own = Regex::cached(&format!("{}(?![\\w-])", regex::quote(&referent.var))).replace_all(&description.join(" "), &regex::quote_replacement(&target));
            let instance_atom = format!("\\(instance {} [A-Za-z]+\\)", regex::quote(&target));
            if referent.var.starts_with('?') {
                out = Regex::cached(&instance_atom).replace_first(&out, &regex::quote_replacement(&own));
            } else {
                out = Regex::cached(&format!("\\s*{}", instance_atom)).replace_first(&out, "");
                out = Regex::cached(&format!("\\(exists \\(([^()]*?)\\b{}\\b\\s*", regex::quote(&target))).replace_all(&out, "(exists ($1");
            }
        }
        Some(out)
    }

    //=======================================
    /// Whether a class fits the relations a variable is an argument of.
    ///
    /// * `kif` - the formula
    /// * `var` - the variable
    /// * `cls` - the class
    ///
    /// Returns true if it does.
    fn fits_arguments(&self, kif: &str, var: &str, cls: &str) -> bool {
        let Ok(term) = kif_compare::parse(kif) else { return true };
        let tax = &self.g.taxonomy;
        let mut atoms: Vec<&Vec<Kif>> = Vec::new();
        collect(&term, &mut atoms);
        for args in atoms {
            let Some(rel) = args.first().and_then(Kif::atom) else { continue };
            if rel == "instance" {
                continue;
            }
            for pos in 1..args.len() {
                if !args[pos].is(var) {
                    continue;
                }
                if let Some(domain) = tax.domain(rel, pos) {
                    if tax.is_known(&domain) && domain != cls && !tax.is_subclass(cls, &domain) && !(tax.is_class(&domain) && tax.is_subclass(&domain, cls)) {
                        return false;
                    }
                }
            }
        }
        true
    }

    //=======================================
    /// Whether a word is a noun (and not a verb).
    ///
    /// * `word` - the word
    ///
    /// Returns true if it is.
    fn is_noun_ahead(&self, word: &str) -> bool {
        let item = regex::replace_all(&jstr::lower(word), "[.,;:!?]+$", "");
        !self.g.lookup_term(&item).is_empty() && self.g.word_net_senses('v', &item).is_empty()
    }

    //=======================================
    /// The bonus of a referent's gender for he or she.
    ///
    /// * `referent` - the referent
    /// * `kind` - the pronoun's kind
    ///
    /// Returns the bonus.
    fn agreement_bonus(&self, referent: &Referent, kind: &str) -> f64 {
        let tax = &self.g.taxonomy;
        let person = tax.is_subclass(&referent.cls, "Human") || referent.cls == "Human";
        if kind == "he" || kind == "she" {
            if referent.gender == 'M' || referent.gender == 'F' {
                return 2.0;
            }
            return if person { 0.5 } else { -4.0 };
        }
        0.0
    }

    //=======================================
    /// A referent's salience: recent, of the same tense, the subject.
    ///
    /// * `r` - the referent
    /// * `tense` - the sentence's tense
    ///
    /// Returns the salience.
    fn salience(&self, r: usize, tense: &str) -> f64 {
        let last = self.boxes[self.boxes.len() - 1].sentence as f64;
        let referent = &self.referents[r];
        let mut value = -1.0 * (last - referent.last_mention as f64);
        if let Some(drs) = self.box_of(r) {
            if tense == self.boxes[drs].tense {
                value += 0.3;
            }
        }
        if referent.subject {
            value += 0.5;
        }
        value
    }

    //=======================================
    /// The last box with a referent.
    ///
    /// * `r` - the referent
    ///
    /// Returns the box's index, or None.
    fn box_of(&self, r: usize) -> Option<usize> {
        (0..self.boxes.len()).rev().find(|&index| self.boxes[index].referents.contains(&r))
    }

    // ------------------------------------------------------------------ building the DRS

    //=======================================
    /// Add a statement's box: its accessible atoms, and its referents (new, or earlier
    /// ones mentioned again).
    ///
    /// * `sentence` - its number
    /// * `english` - its English
    /// * `kif` - its translation
    /// * `heads` - the head noun of each variable
    /// * `tense` - its tense
    /// * `parser` - the parser
    /// * `resolved` - the references resolved in it
    ///
    /// Returns the box's index, or None if the translation is not KIF.
    #[allow(clippy::too_many_arguments)]
    pub fn add(&mut self, sentence: usize, english: &str, kif: &str, heads: &JMap<String, String>, tense: &str, parser: &Parser, resolved: &[Resolution]) -> Option<usize> {
        let term = kif_compare::parse(kif).ok()?;
        let mut top: Vec<Kif> = Vec::new();
        let mut vars: Vec<String> = Vec::new();
        accessible(&term, &mut top, &mut vars);
        let conditions: Vec<String> = top.iter().map(kif_compare::str).collect();
        let mut about: Vec<(String, Vec<Vec<Kif>>)> = Vec::new();
        for atom in &top {
            let Kif::List(list) = atom else { continue };
            if list.len() < 2 {
                continue;
            }
            for pos in 1..list.len() {
                if let Some(arg) = list[pos].atom() {
                    if vars.iter().any(|v| v == arg) || self.is_entity_constant(arg, list) {
                        match about.iter_mut().find(|(key, _)| key == arg) {
                            Some(entry) => entry.1.push(list.clone()),
                            None => about.push((arg.to_string(), vec![list.clone()])),
                        }
                    }
                }
            }
        }
        let mut refs = Vec::new();
        self.mentioned = Vec::new();
        for (item, atoms) in &about {
            if let Some(r) = self.referent_for(item, atoms, sentence, english, heads, parser, resolved) {
                refs.push(r);
            }
        }
        self.boxes.push(DrsBox { sentence, english: english.to_string(), tense: tense.to_string(), referents: refs, conditions });
        Some(self.boxes.len() - 1)
    }

    //=======================================
    /// The referent of a term of a statement: an earlier one it names again, or a new one.
    #[allow(clippy::too_many_arguments)]
    fn referent_for(&mut self, item: &str, atoms: &[Vec<Kif>], sentence: usize, english: &str, heads: &JMap<String, String>, parser: &Parser, resolved: &[Resolution]) -> Option<usize> {
        let facts = self.facts(item, atoms);
        let cls = match (&facts.cls, &facts.name) {
            (Some(cls), _) => cls.clone(),
            (None, Some(_)) => "Entity".to_string(), // a name of unknown kind ("Fido is brown.")
            (None, None) => return None,
        };
        if self.is_event(&cls) {
            return None; // events are not referred to by pronouns
        }
        let gender = if facts.gender == '?' { self.gender_of(&cls, facts.name.as_deref()) } else { facts.gender };
        let tax = &self.g.taxonomy;
        let head_given = heads.get(item).cloned();
        let plural = tax.is_subclass(&cls, "Group") || tax.is_subclass(&cls, "Collection") || head_given.as_ref().is_some_and(|h| self.singular(h, parser) != *h);
        let mut head = head_given.or_else(|| self.head_in(english, facts.member_cls.as_deref().unwrap_or(&cls), parser));
        let as_written = head.clone();
        if plural {
            head = head.map(|h| self.singular(&h, parser));
        }
        // a head only guessed from the sentence's words does not keep a term from being a
        // referent resolved in it ("Her pain is heavy.": "heavy" names a person in WordNet)
        let compared = if heads.get(item).is_some() { head.as_deref() } else { None };
        if let Some(known) = self.earlier(facts.name.as_deref(), &cls, compared, resolved) {
            let referent = &mut self.referents[known];
            referent.last_mention = sentence;
            for cond in &facts.own {
                let renamed = if referent.var == item { cond.clone() } else { Regex::cached(&format!("{}(?![\\w-])", regex::quote(item))).replace_all(cond, &regex::quote_replacement(&referent.var)) };
                if !referent.conditions.contains(&renamed) {
                    referent.conditions.push(renamed);
                }
            }
            self.mentioned.push(known);
            return Some(known);
        }
        let label = format!("x{}", self.next_label);
        self.next_label += 1;
        let mut referent = Referent {
            label,
            var: item.to_string(),
            cls,
            name: facts.name.clone(),
            head,
            plural_head: None,
            constant_name: None,
            gender,
            plural,
            subject: facts.subject,
            conditions: facts.own.clone(),
            sentence,
            last_mention: sentence,
        };
        if plural {
            referent.plural_head = as_written;
        }
        if !item.starts_with('?') && facts.name.is_none() {
            let word = self.head_in(english, item, parser);
            referent.constant_name = Some(match word {
                Some(word) => word.split(' ').map(jstr::capitalize).collect::<Vec<_>>().join(" "),
                None => item.to_string(),
            });
        }
        self.referents.push(referent);
        Some(self.referents.len() - 1)
    }

    //=======================================
    /// What a statement says about a term alone: its class, name, gender, whether it is the
    /// agent, and those atoms.
    ///
    /// * `item` - the term
    /// * `atoms` - the atoms it is in
    ///
    /// Returns the facts.
    fn facts(&self, item: &str, atoms: &[Vec<Kif>]) -> Facts {
        let tax = &self.g.taxonomy;
        let mut facts = Facts { cls: None, member_cls: None, name: None, gender: '?', subject: false, own: Vec::new() };
        for list in atoms {
            let rel = list.first().map(kif_compare::str).unwrap_or_default();
            if rel == "instance" && list.len() == 3 && list[1].is(item) {
                if let Some(cls) = list[2].atom() {
                    if facts.cls.as_ref().is_none_or(|current| tax.is_subclass(cls, current)) {
                        facts.cls = Some(cls.to_string());
                    }
                    facts.own.push(kif_compare::str(&Kif::List(list.clone())));
                }
            } else if rel == "names" && list.len() == 3 && list[2].is(item) {
                if let Some(label) = list[1].atom() {
                    facts.name = Some(regex::replace_all(label, "^\"|\"$", ""));
                    facts.own.push(kif_compare::str(&Kif::List(list.clone())));
                }
            } else if rel == "attribute" && list.len() == 3 && list[1].is(item) {
                if list[2].is("Male") {
                    facts.gender = 'M';
                }
                if list[2].is("Female") {
                    facts.gender = 'F';
                }
                // the bearer of a finding ("A woman has a fever.") is the subject
                if list[2].atom().is_some_and(|attr| tax.is_finding(attr)) {
                    facts.subject = true;
                }
                facts.own.push(kif_compare::str(&Kif::List(list.clone())));
            } else if rel == "memberType" && list.len() == 3 && list[1].is(item) {
                facts.member_cls = list[2].atom().map(str::to_string);
                facts.own.push(kif_compare::str(&Kif::List(list.clone())));
            } else if rel == "possesses" && list.len() == 3 && list[2].is(item) {
                facts.own.push(kif_compare::str(&Kif::List(list.clone())));
            } else if (rel == "agent" || rel == "experiencer") && list.len() == 3 && list[2].is(item) {
                facts.subject = true;
            }
        }
        if facts.cls.is_none() && !item.starts_with('?') {
            facts.cls = tax.classes_of(item).iter().next().cloned();
        }
        facts
    }

    //=======================================
    /// An earlier referent a term names again: one resolved in the sentence, or one of the
    /// same name.
    ///
    /// * `name` - the term's name, if any
    /// * `cls` - its class
    /// * `head` - its head noun, if any
    /// * `resolved` - the references resolved in the sentence
    ///
    /// Returns the referent's index, or None.
    fn earlier(&self, name: Option<&str>, cls: &str, head: Option<&str>, resolved: &[Resolution]) -> Option<usize> {
        for resolution in resolved {
            let referent = &self.referents[resolution.referent];
            let same = match name {
                Some(name) => referent.name.as_deref() == Some(name),
                None => referent.name.is_none() && referent.cls == cls && (referent.head.is_none() || head.is_none() || referent.head.as_deref() == head),
            };
            if same {
                return Some(resolution.referent);
            }
        }
        if let Some(name) = name {
            for drs in self.boxes.iter().rev() {
                for &r in &drs.referents {
                    if self.referents[r].name.as_deref() == Some(name) {
                        return Some(r);
                    }
                }
            }
        }
        None
    }

    //=======================================
    /// Whether a constant of an atom is an entity a pronoun can refer to.
    ///
    /// * `item` - the constant
    /// * `atom` - the atom
    ///
    /// Returns true if it is.
    fn is_entity_constant(&self, item: &str, atom: &[Kif]) -> bool {
        if item.starts_with('?') || item.starts_with('"') || !jstr::is_upper(jstr::first_char(item)) {
            return false;
        }
        let tax = &self.g.taxonomy;
        if tax.is_class(item) {
            return false;
        }
        let rel = atom.first().map(kif_compare::str).unwrap_or_default();
        if rel == "instance" || rel == "names" {
            return true;
        }
        tax.is_known(item) && !tax.is_instance(item, "Attribute") && !tax.is_instance(item, "Relation") && !tax.is_instance(item, "TimePosition")
    }

    //=======================================
    /// Whether a class is of events, times or attributes (not referred to by pronouns).
    ///
    /// * `cls` - the class
    ///
    /// Returns true if it is.
    fn is_event(&self, cls: &str) -> bool {
        let tax = &self.g.taxonomy;
        cls == "Process" || tax.is_subclass(cls, "Process") || tax.is_subclass(cls, "TimePosition") || cls == "TimeInterval" || tax.is_subclass(cls, "Attribute")
    }

    //=======================================
    /// The gender of a referent by its name or class.
    ///
    /// * `cls` - the class
    /// * `name` - the name, if any
    ///
    /// Returns M, F, ? or N.
    fn gender_of(&self, cls: &str, name: Option<&str>) -> char {
        if let Some(name) = name {
            let first = regex::split(name, "\\s+").into_iter().next().unwrap_or_default();
            match self.g.gender(&jstr::lower(&first)) {
                Some("M") => return 'M',
                Some("F") => return 'F',
                _ => {}
            }
        }
        let tax = &self.g.taxonomy;
        if ["Man", "Boy", "Male"].iter().any(|male| cls == *male || tax.is_subclass(cls, male)) {
            return 'M';
        }
        if ["Woman", "Girl", "Female"].iter().any(|female| cls == *female || tax.is_subclass(cls, female)) {
            return 'F';
        }
        if cls == "Human" || tax.is_subclass(cls, "Human") || tax.is_subclass(cls, "Animal") {
            return '?';
        }
        'N'
    }

    //=======================================
    /// The words of a sentence that name a class (two words before one).
    ///
    /// * `english` - the sentence
    /// * `cls` - the class
    /// * `parser` - the parser
    ///
    /// Returns the words, or None.
    fn head_in(&self, english: &str, cls: &str, parser: &Parser) -> Option<String> {
        let words = regex::split(&jstr::lower(english), "[^a-z'-]+");
        for count in [2usize, 1] {
            let mut index = 0;
            while index + count <= words.len() {
                let phrase = words[index..index + count].join(" ");
                index += 1;
                if jstr::is_blank(&phrase) {
                    continue;
                }
                let mut forms = vec![phrase.clone()];
                if count == 1 {
                    forms.extend(parser.singulars_of(&phrase));
                }
                if forms.iter().any(|form| self.g.lookup_term(form).iter().any(|sym| sym == cls)) {
                    return Some(phrase);
                }
            }
        }
        None
    }

    //=======================================
    /// The singular of a head noun the lexicon has.
    ///
    /// * `head` - the noun
    /// * `parser` - the parser
    ///
    /// Returns the singular, or the noun.
    fn singular(&self, head: &str, parser: &Parser) -> String {
        for form in parser.singulars_of(head) {
            if form != head && !self.g.lookup_term(&form).is_empty() {
                return form;
            }
        }
        head.to_string()
    }
}

/// What a statement says about a term alone.
struct Facts {
    cls: Option<String>,
    member_cls: Option<String>,
    name: Option<String>,
    gender: char,
    subject: bool,
    own: Vec<String>,
}

//=======================================
/// The readings that keep every resolved referent what it is (all, if none do).
///
/// * `results` - the readings
/// * `resolved` - the resolutions
/// * `discourse` - the discourse
///
/// Returns the readings.
pub fn keeping(results: Vec<ParseResult>, resolved: &[Resolution], discourse: &Discourse) -> Vec<ParseResult> {
    let out: Vec<ParseResult> = results.iter().filter(|result| resolved.iter().filter(|r| !r.possessive).all(|r| keeps(&result.kif, discourse.referent(r.referent)))).cloned().collect();
    if out.is_empty() {
        results
    } else {
        out
    }
}

//=======================================
/// Collect the atoms of a formula (and the atoms nested in them).
///
/// * `term` - the formula
/// * `out` - the atoms
fn collect<'a>(term: &'a Kif, out: &mut Vec<&'a Vec<Kif>>) {
    let Kif::List(list) = term else { return };
    if list.is_empty() {
        return;
    }
    match list[0].atom() {
        Some("and" | "or" | "not" | "=>" | "<=>") => {
            for item in &list[1..] {
                collect(item, out);
            }
        }
        Some("exists" | "forall") if list.len() == 3 => collect(&list[2], out),
        _ => {
            out.push(list);
            for item in list {
                collect(item, out);
            }
        }
    }
}

//=======================================
/// A variable name not in a formula (base, base2, ...).
///
/// * `kif` - the formula
/// * `base` - the name
///
/// Returns the name.
fn fresh(kif: &str, base: &str) -> String {
    let mut value = base.to_string();
    let mut count = 2;
    while occurs(kif, &value) {
        value = format!("{}{}", base, count);
        count += 1;
    }
    value
}

//=======================================
/// The accessible atoms of a formula (inside existentials, conjunctions and holdsDuring)
/// and its existential variables.
///
/// * `term` - the formula
/// * `atoms` - the atoms
/// * `vars` - the variables
fn accessible(term: &Kif, atoms: &mut Vec<Kif>, vars: &mut Vec<String>) {
    let Kif::List(list) = term else { return };
    if list.is_empty() {
        return;
    }
    let head = list[0].atom();
    if head == Some("exists") && list.len() == 3 {
        if let Kif::List(declared) = &list[1] {
            for value in declared {
                let text = kif_compare::str(value);
                if !vars.contains(&text) {
                    vars.push(text);
                }
            }
        }
        accessible(&list[2], atoms, vars);
    } else if head == Some("and") {
        for item in &list[1..] {
            accessible(item, atoms, vars);
        }
    } else if head == Some("holdsDuring") && list.len() == 3 {
        accessible(&list[2], atoms, vars);
    } else if matches!(head, Some("not" | "=>" | "<=>" | "or" | "forall")) {
        // not accessible
    } else {
        atoms.push(term.clone());
    }
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("Discourse class: the referents of earlier sentences, and the pronouns that refer to them");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  r <grammar> \"<sentence>\"... \"<last sentence>\" - translate the sentences in turn, then");
    println!("      resolve the pronouns of the last one; print each discourse box and the rewrite");
    println!("  p \"<sentence>\" - print the positions of the pronouns of a sentence");
}

//=======================================
/// The command line: resolve a last sentence after some, or find pronouns.
///
/// * `args` - the arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    if args[0] == "-p" {
        for pos in pronouns(&tokenizer::tokenize(&args[1])) {
            println!("{}", pos);
        }
        return Ok(0);
    }
    if args[0] != "-r" || args.len() < 4 {
        show_help();
        return Ok(0);
    }
    let grammar = Rc::new(crate::main_cmd::load_grammar(std::path::Path::new(&args[1]))?);
    let mut parser = Parser::new(grammar.clone());
    let mut discourse = Discourse::new(grammar);
    for index in 2..args.len() - 1 {
        let results = parser.parse(&args[index]);
        let Some(best) = results.first() else {
            println!("no translation of: {}", args[index]);
            return Ok(0);
        };
        let tense = tense_of(&args[index], &parser);
        if let Some(drs) = discourse.add(index - 1, &args[index], &best.kif, &best.heads, &tense, &parser, &[]) {
            println!("{}", discourse.show(drs));
        }
    }
    let last = &args[args.len() - 1];
    let tense = tense_of(last, &parser);
    let Some(rewrite) = discourse.resolve(last, &mut parser, &tense) else {
        println!("no pronoun resolved in: {}", last);
        return Ok(0);
    };
    println!("read as: {}", rewrite.sentence);
    for resolution in &rewrite.resolutions {
        println!("  {} = {}", resolution.pronoun, discourse.referent(resolution.referent).describe());
    }
    Ok(0)
}

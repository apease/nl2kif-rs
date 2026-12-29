//! Constructions read by rewriting a sentence or by composing plain readings: appositions,
//! kinship nouns, frequency adverbs, adverbs before their verb, the most specific attribute
//! relation, definitions ("a saw is a tool", "used to"), device states, causation with
//! complex sides, comparison and measurement, "too many", "only at", "because of",
//! purposes, weather and feelings, passives, and events in order.

use super::*;
use crate::kif_compare::{self, Term as Kif};

//=======================================
/// A compiled regular expression (cached).
///
/// * `pattern` - the Java regular expression
///
/// Returns the expression.
pub(crate) fn re(pattern: &str) -> Rc<Regex> {
    Regex::cached(pattern)
}

//=======================================
/// Java's string concatenation of a possibly null string.
///
/// * `value` - the value
///
/// Returns its text, or "null".
pub(crate) fn s(value: &Option<String>) -> &str {
    value.as_deref().unwrap_or("null")
}

//=======================================
/// Remove the first occurrence of an item from a list (Java's `List.remove(Object)`).
///
/// * `list` - the list
/// * `item` - the item
pub(crate) fn remove_first(list: &mut Vec<String>, item: &str) {
    if let Some(pos) = list.iter().position(|value| value == item) {
        list.remove(pos);
    }
}

//=======================================
/// Whether a text is one or more ASCII word characters (Java's `\w+`).
///
/// * `text` - the text
///
/// Returns true if it is.
pub(crate) fn is_word(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

//=======================================
/// Join words with spaces, with no space before punctuation.
///
/// * `words` - the words
///
/// Returns the text.
pub(crate) fn join_words(words: &[String]) -> String {
    re(" ([.,;!?])").replace_all(&words.join(" "), "$1")
}

//=======================================
/// The attribute a frequency adverb gives the likelihood of its clause.
///
/// * `phrase` - the adverb, lower case
///
/// Returns Likely or Unlikely, or None.
pub(crate) fn frequency_of(phrase: &str) -> Option<&'static str> {
    Some(match phrase {
        "usually" | "often" | "frequently" | "generally" | "normally" | "typically" | "commonly" | "mostly" => "Likely",
        "rarely" | "infrequently" | "seldom" | "hardly ever" | "scarcely ever" => "Unlikely",
        _ => return None,
    })
}

//=======================================
/// Whether a noun is a kinship noun.
///
/// * `word` - the noun, lower case
///
/// Returns true if it is.
pub(crate) fn is_kinship(word: &str) -> bool {
    matches!(
        word,
        "mother" | "father" | "parent" | "son" | "daughter" | "brother" | "sister" | "sibling" | "uncle" | "aunt" | "niece" | "nephew" | "grandfather" | "grandmother" | "grandparent" | "husband" | "wife" | "spouse"
    )
}

//=======================================
/// Whether an -ly word is never a manner adverb.
///
/// * `word` - the word, lower case
///
/// Returns true if it is not one.
fn not_manner(word: &str) -> bool {
    matches!(
        word,
        "only" | "early" | "likely" | "unlikely" | "family" | "fly" | "ally" | "july" | "italy" | "really" | "infrequently" | "frequently" | "generally" | "normally" | "typically" | "commonly" | "mostly" | "seldom" | "nearly" | "rarely" | "hardly" | "barely" | "merely" | "simply" | "truly" | "usually" | "actually" | "certainly" | "probably" | "possibly" | "clearly" | "apparently" | "obviously" | "recently" | "finally" | "already" | "daily" | "weekly" | "monthly" | "yearly" | "supply" | "reply" | "apply" | "rely" | "lily" | "holy" | "ugly" | "silly" | "jelly" | "belly" | "bully" | "rally" | "tally"
    )
}

//=======================================
/// The object pronoun of a possessive ("my" -> "me").
///
/// * `word` - the possessive, lower case
///
/// Returns the pronoun, or None.
fn object_pronoun(word: &str) -> Option<&'static str> {
    Some(match word {
        "my" => "me",
        "your" => "you",
        "our" => "us",
        "his" => "him",
        "her" => "her",
        "its" => "it",
        "their" => "them",
        _ => return None,
    })
}

/// A formula opened up: its quantified variables and conjuncts, and the parts a
/// construction composes (the event, the bearer of a condition, the patient and its text).
#[derive(Clone, Debug, Default)]
pub(crate) struct Open {
    pub vars: Vec<String>,
    pub conj: Vec<String>,
    pub event: Option<String>,
    pub bearer: Option<String>,
    pub patient: Option<String>,
    pub patient_text: Option<String>,
    pub generic: bool,
    pub score: f64,
}

impl Open {
    //=======================================
    /// The formula again: the conjunction, with its variables quantified.
    ///
    /// Returns the KIF.
    pub fn closed(&self) -> String {
        let body = if self.conj.len() == 1 { self.conj[0].clone() } else { format!("(and {})", self.conj.join(" ")) };
        if self.vars.is_empty() {
            body
        } else {
            format!("(exists ({}) {})", self.vars.join(" "), body)
        }
    }
}

//=======================================
/// Open a formula: an existential's variables, and the conjuncts of its body.
///
/// * `kif` - the formula
///
/// Returns the opened formula.
pub(crate) fn open(kif: &str) -> Open {
    let mut opened = Open::default();
    let mut term = match kif_compare::parse(kif) {
        Ok(term) => term,
        Err(_) => {
            opened.conj.push(kif.to_string());
            return opened;
        }
    };
    if let Kif::List(items) = &term {
        if items.len() == 3 && items[0].is("exists") {
            if let Kif::List(vars) = &items[1] {
                for value in vars {
                    opened.vars.push(kif_compare::str(value));
                }
                term = items[2].clone();
            }
        }
    }
    match &term {
        Kif::List(items) if !items.is_empty() && items[0].is("and") => {
            for conjunct in &items[1..] {
                opened.conj.push(kif_compare::str(conjunct));
            }
        }
        _ => opened.conj.push(kif_compare::str(&term)),
    }
    opened
}

//=======================================
/// The variable and class of an atom (instance ?V C).
///
/// * `cond` - the atom
///
/// Returns (variable, class), or None.
pub(crate) fn instance_var(cond: &str) -> Option<(&str, &str)> {
    let rest = cond.strip_prefix("(instance ?")?.strip_suffix(')')?;
    let (var, cls) = rest.split_once(' ')?;
    if is_word(var) && is_word(cls) {
        Some((&cond[10..11 + var.len()], cls))
    } else {
        None
    }
}

//=======================================
/// Rename a variable throughout an opened formula.
///
/// * `opened` - the formula
/// * `from` - the old name
/// * `to` - the new name
pub(crate) fn rename_var(opened: &mut Open, from: &str, to: &str) {
    let pattern = re(&format!("{}(?![\\w-])", crate::jre::regex::quote(from)));
    let replacement = crate::jre::regex::quote_replacement(to);
    for conjunct in opened.conj.iter_mut() {
        *conjunct = pattern.replace_all(conjunct, &replacement);
    }
    for value in opened.vars.iter_mut() {
        if value == from {
            *value = to.to_string();
        }
    }
    if opened.event.as_deref() == Some(from) {
        opened.event = Some(to.to_string());
    }
    if opened.patient.as_deref() == Some(from) {
        opened.patient = Some(to.to_string());
    }
}

//=======================================
/// Rename the variables of a formula apart from those used elsewhere. Side effect: adds
/// its variables to the used set.
///
/// * `opened` - the formula
/// * `used` - the variables used elsewhere
pub(crate) fn rename_apart(opened: &mut Open, used: &mut HashSet<String>) {
    for value in opened.vars.clone() {
        if !used.contains(&value) {
            used.insert(value);
            continue;
        }
        let base = re("\\d+$").replace_all(&value, "");
        let mut pos = 2;
        let mut word;
        loop {
            word = format!("{}{}", base, pos);
            pos += 1;
            if !(used.contains(&word) || opened.vars.contains(&word)) {
                break;
            }
        }
        rename_var(opened, &value, &word);
        used.insert(word);
    }
}

//=======================================
/// Merge two opened formulas (the second's new variables and conjuncts after the first's).
///
/// * `opened` - the first
/// * `other` - the second
///
/// Returns the merged formula.
pub(crate) fn merge_open(opened: &Open, other: &Open) -> Open {
    let mut all = Open::default();
    all.vars.extend(opened.vars.iter().cloned());
    for value in &other.vars {
        if !all.vars.contains(value) {
            all.vars.push(value.clone());
        }
    }
    all.conj.extend(opened.conj.iter().cloned());
    for cond in &other.conj {
        if !all.conj.contains(cond) {
            all.conj.push(cond.clone());
        }
    }
    all
}

//=======================================
/// The atoms of a formula's body: the conjuncts of an existential's conjunction.
///
/// * `term` - the formula
///
/// Returns the atoms.
fn flat_atoms(term: &Kif) -> Vec<Kif> {
    if let Kif::List(items) = term {
        if !items.is_empty() {
            if items[0].is("and") {
                return items[1..].iter().flat_map(flat_atoms).collect();
            }
            if items[0].is("exists") && items.len() == 3 {
                return flat_atoms(&items[2]);
            }
        }
    }
    vec![term.clone()]
}

//=======================================
/// The variables of a top-level existential.
///
/// * `term` - the formula
///
/// Returns them.
fn vars_of(term: &Kif) -> Vec<String> {
    if let Kif::List(items) = term {
        if items.len() == 3 && items[0].is("exists") {
            if let Kif::List(vars) = &items[1] {
                return vars.iter().map(kif_compare::str).collect();
            }
        }
    }
    Vec::new()
}

//=======================================
/// Rename atoms of a formula.
///
/// * `term` - the formula
/// * `renaming` - old -> new
///
/// Returns the renamed formula.
fn rename_vars(term: &Kif, renaming: &HashMap<String, String>) -> Kif {
    match term {
        Kif::Atom(text) => Kif::Atom(renaming.get(text).cloned().unwrap_or_else(|| text.clone())),
        Kif::List(items) => Kif::List(items.iter().map(|item| rename_vars(item, renaming)).collect()),
    }
}

//=======================================
/// Collect the class of each variable from its (instance ?V C) atoms (the first wins).
///
/// * `term` - the formula
/// * `out` - variable -> class
fn collect_instances(term: &Kif, out: &mut HashMap<String, String>) {
    if let Kif::List(items) = term {
        if items.is_empty() {
            return;
        }
        if items.len() == 3 && items[0].is("instance") {
            if let (Some(var), Some(cls)) = (items[1].atom(), items[2].atom()) {
                out.entry(var.to_string()).or_insert_with(|| cls.to_string());
            }
        }
        for item in items {
            collect_instances(item, out);
        }
    }
}

impl Parser {
    // ------------------------------------------------------------------ kinship nouns

    //=======================================
    /// Rewrite a possessive kinship sentence with "the N of": "Mary is John's mother" ->
    /// "Mary is the mother of John."
    ///
    /// * `sentence` - the sentence
    ///
    /// Returns the rewrite, or None.
    pub(crate) fn kinship_rewrite(&self, sentence: &str) -> Option<String> {
        let item = re("[.!]$").replace_all(jstr::strip(sentence), "");
        let be = "(is|was|are|were|will be)";
        if let Some(m) = re(&format!("^(.+?) {} (.+?)(?:'s|s') (\\w+)$", be)).full_captures(&item) {
            if !m.group(3).contains(" of ") {
                return Some(format!("{} {} the {} of {}.", m.group(1), m.group(2), jstr::lower(m.group(4)), owner_phrase(m.group(3))));
            }
        }
        if let Some(m) = re(&format!("^(.+?)(?:'s|s') (\\w+) {} (.+)$", be)).full_captures(&item) {
            if crate::jre::regex::split(m.group(1), " ").len() <= 3 {
                return Some(format!("{} {} the {} of {}.", jstr::capitalize(m.group(4)), m.group(3), jstr::lower(m.group(2)), owner_phrase(m.group(1))));
            }
        }
        if let Some(m) = re(&format!("(?i)^(.+?) {} (my|your|our|his|her|their) (\\w+)$", be)).full_captures(&item) {
            if is_kinship(&jstr::lower(m.group(4))) {
                return Some(format!("{} {} the {} of {}.", m.group(1), m.group(2), jstr::lower(m.group(4)), object_pronoun(&jstr::lower(m.group(3))).unwrap_or("null")));
            }
        }
        if let Some(m) = re(&format!("(?i)^(.+?) {} (?:a|an) (\\w+)$", be)).full_captures(&item) {
            if is_kinship(&jstr::lower(m.group(3))) {
                return Some(format!("{} {} the {} of someone.", m.group(1), m.group(2), jstr::lower(m.group(3))));
            }
        }
        None
    }

    // ------------------------------------------------------------------ appositions

    //=======================================
    /// Read an apposition ("John, my brother, smiled."): the main clause, joined with the
    /// copula "John is the brother of me".
    ///
    /// * `sentence` - the sentence
    ///
    /// Returns the readings, or none.
    pub(crate) fn apposition_readings(&mut self, sentence: &str) -> Vec<ParseResult> {
        let terms = tokenizer::tokenize(sentence);
        let stripped = jstr::strip(sentence);
        let end = if crate::jre::regex::matches(stripped, ".*[.!]$") { stripped[stripped.len() - 1..].to_string() } else { ".".to_string() };
        if stripped.ends_with('?') {
            return Vec::new();
        }
        let Some((comma, close)) = apposition_span(&terms) else { return Vec::new() };
        let starts = apposition_starts(&terms, comma);
        if starts.is_empty() {
            return Vec::new();
        }
        let mut main: Vec<String> = terms[..comma].to_vec();
        if close < terms.len() {
            main.extend(terms[close + 1..].iter().cloned());
        }
        if main.len() < 2 || frequency_of(&jstr::lower(&terms[0])).is_some() {
            return Vec::new();
        }
        let main_sentence = join_words(&main) + &end;
        let np2_text = apposition_predicate(&join_words(&terms[comma + 1..close]));
        self.in_apposition = true;
        let out = self.apposition_join(&main_sentence, &np2_text, &terms, &starts, comma);
        self.in_apposition = false;
        out
    }

    //=======================================
    /// Join the main clause's readings with the copula's, for the first start of the first
    /// noun phrase that gives readings.
    ///
    /// * `main_sentence` - the main clause
    /// * `np2_text` - the predicate of the copula
    /// * `terms` - the sentence's tokens
    /// * `starts` - where the first noun phrase may start
    /// * `comma` - the position of the comma
    ///
    /// Returns the readings, or none.
    fn apposition_join(&mut self, main_sentence: &str, np2_text: &str, terms: &[String], starts: &[usize], comma: usize) -> Vec<ParseResult> {
        let mains = self.parse(main_sentence);
        if mains.is_empty() {
            return Vec::new();
        }
        for &start in starts {
            let np1 = &terms[start..comma];
            let cops = self.parse(&format!("{} is {}.", jstr::capitalize(&join_words(np1)), np2_text));
            if cops.is_empty() {
                continue;
            }
            let mut out = Vec::new();
            for result in &mains[..mains.len().min(3)] {
                for copula in &cops[..cops.len().min(2)] {
                    if let Some(joined) = self.join_apposition(result, copula, np1) {
                        out.push(joined);
                    }
                }
            }
            if out.is_empty() {
                continue;
            }
            let mut all = JMap::linked();
            merge_best(&mut all, out);
            let mut out: Vec<ParseResult> = all.values().cloned().collect();
            sort_results(&mut out);
            out.truncate(self.max_results);
            return out;
        }
        Vec::new()
    }

    //=======================================
    /// The term of a reading that the first noun phrase names: its (names ...) variable,
    /// the variable of its head noun, or a SUMO constant.
    ///
    /// * `result` - the reading
    /// * `np1` - the noun phrase's words
    ///
    /// Returns the term, or None.
    fn subject_in(&self, result: &ParseResult, np1: &[String]) -> Option<String> {
        let text = np1.join(" ");
        let pattern = format!("\\(names \"{}\" (\\?[\\w-]+)\\)", crate::jre::regex::quote(&text));
        if let Some(m) = re(&pattern).find(&result.kif) {
            return Some(m.group(1).to_string());
        }
        let head = jstr::lower(np1.last().unwrap());
        for (key, value) in result.heads.iter() {
            if jstr::eq_ignore_case(value, &head) || self.singulars_of(&head).contains(&jstr::lower(value)) {
                return Some(key.clone());
            }
        }
        if jstr::is_upper(jstr::first_char(&text)) {
            let tree = kif_compare::parse(&result.kif).ok()?;
            let joined = text.replace(' ', "");
            let key = tokenizer::key(&tokenizer::tokenize_lower(&text));
            for first in flat_atoms(&tree) {
                if let Kif::List(items) = &first {
                    for item in items {
                        if let Kif::Atom(sym) = item {
                            if !sym.starts_with('?') && !sym.starts_with('"') && (jstr::eq_ignore_case(sym, &joined) || self.g.lookup_term(&key).contains(sym)) {
                                return Some(sym.clone());
                            }
                        }
                    }
                }
            }
        }
        None
    }

    //=======================================
    /// Join a main reading and a copula reading on the term the first noun phrase names.
    ///
    /// * `main` - the main reading
    /// * `cop` - the copula reading
    /// * `np1` - the noun phrase's words
    ///
    /// Returns the joined reading, or None.
    fn join_apposition(&self, main: &ParseResult, cop: &ParseResult, np1: &[String]) -> Option<ParseResult> {
        let main_var = self.subject_in(main, np1)?;
        let cop_var = self.subject_in(cop, np1)?;
        if main_var.starts_with('?') != cop_var.starts_with('?') {
            return None;
        }
        let main_tree = kif_compare::parse(&main.kif).ok()?;
        let cop_tree = kif_compare::parse(&cop.kif).ok()?;
        let main_vars = vars_of(&main_tree);
        let cop_vars = vars_of(&cop_tree);
        if main_var.starts_with('?') && !main_vars.contains(&main_var) {
            return None;
        }
        if cop_var.starts_with('?') && !cop_vars.contains(&cop_var) {
            return None;
        }
        let mut renaming = HashMap::default();
        renaming.insert(cop_var.clone(), main_var.clone());
        let mut used: HashSet<String> = main_vars.iter().cloned().collect();
        for found in re("\\?[\\w-]+").find_all(&main.kif) {
            used.insert(found.group(0).to_string());
        }
        for value in &cop_vars {
            if *value == cop_var {
                continue;
            }
            let mut fresh = value.clone();
            let mut pos = 2;
            while used.contains(&fresh) {
                fresh = format!("{}{}", value, pos);
                pos += 1;
            }
            used.insert(fresh.clone());
            renaming.insert(value.clone(), fresh);
        }
        let mut vars = main_vars.clone();
        for value in &cop_vars {
            if *value != cop_var {
                vars.push(renaming[value].clone());
            }
        }
        let mut conj: JSet<String> = JSet::linked();
        for item in flat_atoms(&main_tree) {
            conj.insert(kif_compare::str(&item));
        }
        for item in flat_atoms(&rename_vars(&cop_tree, &renaming)) {
            conj.insert(kif_compare::str(&item));
        }
        let conj = conj.to_vec();
        let body = if conj.len() == 1 { conj[0].clone() } else { format!("(and {})", conj.join(" ")) };
        let kif = if vars.is_empty() { body } else { format!("(exists ({}) {})", vars.join(" "), body) };
        let mut unknown = main.unknown_terms.clone();
        unknown.extend(cop.unknown_terms.iter().cloned());
        let mut heads = JMap::hashed();
        for (key, value) in cop.heads.iter() {
            heads.insert(renaming.get(key).cloned().unwrap_or_else(|| key.clone()), value.clone());
        }
        for (key, value) in main.heads.iter() {
            heads.insert(key.clone(), value.clone());
        }
        Some(ParseResult::new(kif, main.score + cop.score / 2.0, dedupe(unknown)).with_heads(Rc::new(heads)))
    }

    // ------------------------------------------------------------------ adverbs of frequency

    //=======================================
    /// Read a frequency adverb ("John usually walks") as how likely the clause is.
    ///
    /// * `sentence` - the sentence
    ///
    /// Returns the readings, or none.
    pub(crate) fn frequency_readings(&mut self, sentence: &str) -> Vec<ParseResult> {
        let words = tokenizer::tokenize(sentence);
        if words.is_empty() || words[words.len() - 1] == "?" {
            return Vec::new();
        }
        let Some((at, len)) = find_frequency_adverb(&words) else { return Vec::new() };
        let attr = frequency_of(&jstr::lower(&words[at..at + len].join(" "))).unwrap();
        for word in &words {
            if jstr::eq_ignore_case(word, "not") || jstr::eq_ignore_case(word, "n't") || jstr::eq_ignore_case(word, "never") {
                return Vec::new();
            }
        }
        if self.template_has_adverb(sentence, &jstr::lower(&words[at])) {
            return Vec::new();
        }
        let Some(plain) = without_adverb(&words, at, len) else { return Vec::new() };
        let mut out = self.frequency_with_subject(&plain, attr);
        if out.is_empty() {
            out = self.frequency_without_subject(&plain, attr);
        }
        sort_results(&mut out);
        out.truncate(self.max_results);
        out
    }

    //=======================================
    /// Whether a template whose own words include the adverb reads the sentence.
    ///
    /// * `sentence` - the sentence
    /// * `adv_word` - the adverb, lower case
    ///
    /// Returns true if one does.
    fn template_has_adverb(&mut self, sentence: &str, adv_word: &str) -> bool {
        self.normalize(&tokenizer::tokenize(sentence));
        self.memo = Memo::default();
        self.var_class = HashMap::default();
        let count = self.toks.len();
        for reading in self.template_span(0, count, 0, false).iter() {
            for pos in reading.words.positions() {
                if pos < self.toks.len() && jstr::eq_ignore_case(&self.toks[pos], adv_word) {
                    return true;
                }
            }
        }
        false
    }

    //=======================================
    /// Read a frequency adverb's clause with its subject outside the modal formula.
    ///
    /// * `plain` - the sentence without the adverb
    /// * `attr` - Likely or Unlikely
    ///
    /// Returns the readings, or none.
    fn frequency_with_subject(&mut self, plain: &str, attr: &str) -> Vec<ParseResult> {
        let pairs = tokenizer::normalize(&tokenizer::tokenize(plain));
        let tokens: Vec<String> = pairs.iter().map(|pair| pair.0.clone()).collect();
        let lower: Vec<String> = pairs.iter().map(|pair| pair.1.clone()).collect();
        let mut end = tokens.len();
        while end > 0 && matches!(tokens[end - 1].as_str(), "." | "!" | ";") {
            end -= 1;
        }
        let mut out = Vec::new();
        let weather = if lower[0] == "it" { self.weather(&tokenizer::tokenize(plain)) } else { None };
        if let Some(weather) = weather {
            out.push(ParseResult::new(format!("(modalAttribute {} {})", weather.kif, attr), weather.score + 1.5, weather.unknown_terms));
            return out;
        }
        let mut mid = 1;
        while mid < end && out.is_empty() {
            if self.verb_lemmas(&lower[mid]).is_empty() && !is_be_form(&lower[mid]) || is_determiner(&lower[mid - 1]) {
                mid += 1;
                continue;
            }
            let results = self.modal(plain, &tokens, &lower, 0, mid, None, mid, end, &format!("frequency:{}", attr), false, usize::MAX);
            let found = !results.is_empty();
            out.extend(results);
            if found || !jstr::is_upper(jstr::first_char(&tokens[0])) || mid > 3 {
                break;
            }
            mid += 1;
        }
        out
    }

    //=======================================
    /// Read a frequency adverb's clause as a whole formula ("It is raining").
    ///
    /// * `plain` - the sentence without the adverb
    /// * `attr` - Likely or Unlikely
    ///
    /// Returns the readings.
    fn frequency_without_subject(&mut self, plain: &str, attr: &str) -> Vec<ParseResult> {
        let saved = self.tense_mode;
        self.inner_depth += 1;
        self.tense_mode = TenseMode::Ignore;
        let inner = self.parse_plain(plain);
        self.tense_mode = saved;
        self.inner_depth -= 1;
        inner
            .into_iter()
            .map(|result| ParseResult::new(format!("(modalAttribute {} {})", result.kif, attr), result.score + 1.5, result.unknown_terms.clone()).with_heads(result.heads.clone()))
            .collect()
    }

    // ------------------------------------------------------------------ adverbs and adjectives

    //=======================================
    /// Move a manner adverb before its verb to the end of its clause ("John quickly throws
    /// the ball" -> "John throws the ball quickly").
    ///
    /// * `sentence` - the sentence
    ///
    /// Returns the rewrite, or None.
    pub fn adverb_after_clause(&self, sentence: &str) -> Option<String> {
        let tokens = tokenizer::tokenize(sentence);
        let mut pos = 1;
        while pos + 1 < tokens.len() {
            let word = jstr::lower(&tokens[pos]);
            let skip = !word.ends_with("ly") || word.chars().count() < 4 || not_manner(&word) || (self.g.word_net_senses('r', &word).is_empty() && self.adjective_of_adverb(&word).is_none()) || {
                let next = jstr::lower(&tokens[pos + 1]);
                self.verb_lemmas(&next).is_empty() && !is_be_form(&next)
            } || is_determiner(&jstr::lower(&tokens[pos - 1]));
            if skip {
                pos += 1;
                continue;
            }
            let mut end = pos + 1;
            while end < tokens.len() && !matches!(jstr::lower(&tokens[end]).as_str(), "and" | "or" | "but" | "," | ";" | "." | "!" | "?" | "then") {
                end += 1;
            }
            let mut out = tokens.clone();
            let adv = out.remove(pos);
            out.insert(end - 1, adv);
            return Some(join_words(&out));
        }
        None
    }

    //=======================================
    /// The adjective of an -ly adverb ("happily" -> happy, "gently" -> gentle).
    ///
    /// * `adv` - the adverb
    ///
    /// Returns the adjective, or None.
    pub(crate) fn adjective_of_adverb(&self, adv: &str) -> Option<String> {
        if !adv.ends_with("ly") || adv.chars().count() < 4 {
            return None;
        }
        let stem = &adv[..adv.len() - 2];
        let mut candidates = Vec::new();
        if stem.ends_with('i') {
            candidates.push(format!("{}y", &stem[..stem.len() - 1]));
        }
        if adv.ends_with("ally") {
            candidates.push(format!("{}al", &adv[..adv.len() - 4]));
        }
        if adv.ends_with("bly") || adv.ends_with("ply") || adv.ends_with("tly") || adv.ends_with("dly") || adv.ends_with("gly") {
            candidates.push(format!("{}e", &adv[..adv.len() - 1]));
        }
        candidates.push(stem.to_string());
        candidates.into_iter().find(|candidate| !self.g.word_net_senses('a', candidate).is_empty() || self.g.taxonomy.is_known(&jstr::capitalize(candidate)))
    }

    //=======================================
    /// The attributes a manner adverb names: the one named after its adjective first.
    ///
    /// * `adv` - the adverb
    ///
    /// Returns the attributes.
    pub(crate) fn adverb_attributes(&self, adv: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let Some(adj) = self.adjective_of_adverb(adv) else { return out };
        let tax = &self.g.taxonomy;
        let named = jstr::capitalize(&adj);
        if tax.is_known(&named) && !tax.is_class(&named) && tax.is_instance(&named, "Attribute") {
            out.push(named);
        }
        for sense in self.g.word_net_senses('a', &adj) {
            if !sense.complement() && !tax.is_class(&sense.term) && tax.is_instance(&sense.term, "Attribute") && !out.contains(&sense.term) {
                out.push(sense.term.clone());
            }
        }
        out
    }

    //=======================================
    /// Replace (attribute X V) by the most specific subrelation of attribute that fits V
    /// (and X): (color ?C Green).
    ///
    /// * `kif` - the formula
    ///
    /// Returns the formula, changed or not.
    pub fn specific_attributes(&mut self, kif: &str) -> String {
        if !kif.contains("(attribute ") {
            return kif.to_string();
        }
        let Ok(term) = kif_compare::parse(kif) else { return kif.to_string() };
        let mut var_cls = HashMap::default();
        collect_instances(&term, &mut var_cls);
        if self.attribute_relations.is_none() {
            self.attribute_relations = Some(self.g.taxonomy.subrelations_of("attribute").into_iter().collect());
        }
        let mut changed = false;
        let result = self.narrow_attributes(&term, &var_cls, &mut changed);
        if changed {
            kif_compare::str(&result)
        } else {
            kif.to_string()
        }
    }

    //=======================================
    /// Narrow each (attribute X V) of a formula.
    ///
    /// * `term` - the formula
    /// * `var_cls` - the class of each variable
    /// * `changed` - set when an atom changes
    ///
    /// Returns the formula.
    fn narrow_attributes(&self, term: &Kif, var_cls: &HashMap<String, String>, changed: &mut bool) -> Kif {
        let Kif::List(items) = term else { return term.clone() };
        if items.is_empty() {
            return term.clone();
        }
        if items.len() == 3 && items[0].is("attribute") {
            if let (Some(thing), Some(value)) = (items[1].atom(), items[2].atom()) {
                if let Some(rel) = self.specific_attribute_relation(thing, value, var_cls) {
                    *changed = true;
                    return Kif::List(vec![Kif::Atom(rel), Kif::Atom(thing.to_string()), Kif::Atom(value.to_string())]);
                }
                return term.clone();
            }
        }
        Kif::List(items.iter().map(|item| self.narrow_attributes(item, var_cls, changed)).collect())
    }

    //=======================================
    /// The most specific subrelation of attribute whose value domain holds the value (and
    /// whose first domain holds the thing).
    ///
    /// * `item` - the thing
    /// * `value` - the attribute
    /// * `var_cls` - the class of each variable
    ///
    /// Returns the relation, or None.
    fn specific_attribute_relation(&self, item: &str, value: &str, var_cls: &HashMap<String, String>) -> Option<String> {
        let tax = &self.g.taxonomy;
        let value_cls = if value.starts_with('?') { var_cls.get(value) } else { None };
        if value.starts_with('?') && value_cls.is_none() {
            return None;
        }
        if !value.starts_with('?') && (!tax.is_known(value) || tax.is_class(value)) {
            return None;
        }
        let mut best: Option<String> = None;
        let mut best_domain = String::new();
        for rel in self.attribute_relations.as_ref().unwrap() {
            let Some(value_domain) = tax.own_domain(rel, 2) else { continue };
            if value_domain == "Attribute" || !tax.is_known(&value_domain) {
                continue;
            }
            let fits = match value_cls {
                Some(cls) => *cls == value_domain || tax.is_subclass(cls, &value_domain),
                None => tax.is_instance(value, &value_domain),
            };
            if !fits {
                continue;
            }
            if let Some(thing_domain) = tax.domain(rel, 1) {
                if tax.is_known(&thing_domain) {
                    let thing_cls = if item.starts_with('?') { var_cls.get(item) } else { None };
                    if let Some(thing_cls) = thing_cls {
                        if tax.is_known(thing_cls) && *thing_cls != thing_domain && !tax.is_subclass(thing_cls, &thing_domain) {
                            continue;
                        }
                    }
                    if !item.starts_with('?') && tax.is_known(item) && !tax.is_class(item) && !tax.is_instance(item, &thing_domain) {
                        continue;
                    }
                }
            }
            if best.is_none() || tax.is_subclass(&value_domain, &best_domain) {
                best = Some(rel.clone());
                best_domain = value_domain;
            }
        }
        best
    }

    // ------------------------------------------------------------------ definitions

    //=======================================
    /// Read "a saw is a tool" as (subclass Saw Tool).
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn generic_copula(&self, raw_words: &[String]) -> Option<ParseResult> {
        let text = re("\\s*[.!]$").replace_all(&raw_words.join(" "), "");
        let m = re("(?i)^(?:a|an)\\s+(.+?)\\s+is\\s+(?:a|an)\\s+([a-z][a-z -]*)$").full_captures(&text)?;
        let sub = self.class_of_noun(&jstr::lower(m.group(1)))?;
        let sup = self.class_of_noun(&jstr::lower(m.group(2)))?;
        let tax = &self.g.taxonomy;
        if sub == sup || !tax.is_known(&sub) || !tax.is_known(&sup) || !tax.is_class(&sub) || !tax.is_class(&sup) {
            return None;
        }
        if tax.is_subclass(&sub, "Attribute") || tax.is_subclass(&sup, "Attribute") || tax.is_subclass(&sup, &sub) {
            return None;
        }
        if self.role_noun(&jstr::lower(m.group(2))) || self.role_noun(&jstr::lower(m.group(1))) {
            return None;
        }
        Some(ParseResult::new(format!("(subclass {} {})", sub, sup), 20.0, Vec::new()))
    }

    //=======================================
    /// Whether a noun names a role (an attribute such as Doctor).
    ///
    /// * `noun` - the noun
    ///
    /// Returns true if it does.
    fn role_noun(&self, noun: &str) -> bool {
        let tax = &self.g.taxonomy;
        let mut forms = vec![noun.to_string()];
        forms.extend(self.singulars(noun));
        forms.iter().any(|form| self.g.lookup_term(form).iter().any(|text| !tax.is_class(text) && tax.is_known(text) && tax.is_instance(text, "Attribute")))
    }

    //=======================================
    /// Read "X is used to/for VP" and "X is for VP" as the purpose of X.  A thing that
    /// is for something done to it ("a flag is for display") is its patient; a device,
    /// or a thing used, is the instrument.
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn used_for(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        let text = re("\\s*[.!]$").replace_all(&raw_words.join(" "), "");
        let m = re("(?i)^(.+?)\\s+(?:is|are|was|were)\\s+(?:mainly\\s+|mostly\\s+|often\\s+|usually\\s+)?(used\\s+)?(to|for)\\s+(.+)$").full_captures(&text)?;
        let used = m.get(2).is_some();
        let to = jstr::eq_ignore_case(m.group(3), "to");
        if to && !used {
            return None;
        }
        let subject = m.group(1).to_string();
        let mut words: Vec<String> = crate::jre::regex::split(m.group(4), "\\s+");
        let verb = jstr::lower(&words.remove(0));
        if !to && !verb.ends_with("ing") {
            if used || !words.is_empty() {
                return None;
            }
            let (cls, thing, opened) = self.used_thing(&subject)?;
            let role = self.purpose_role(&cls, false);
            let purpose = self.noun_purpose(&verb, &thing, role)?;
            return Some(purpose_rule(&cls, &thing, opened, &purpose));
        }
        let lemmas = self.verb_lemmas(&verb);
        if lemmas.is_empty() {
            return None;
        }
        drop_vague_object(&mut words);
        let (cls, thing, opened) = self.used_thing(&subject)?;
        let role = self.purpose_role(&cls, used || !words.is_empty());
        let purpose = self.purpose_with(&lemmas[0], &words, &thing, role)?;
        Some(purpose_rule(&cls, &thing, opened, &purpose))
    }

    //=======================================
    /// Read "X is a N for Ms" as the purpose of X: to hold Ms when N is a container or
    /// building ("a dollhouse is a house for dolls"), or to do what a gerund says ("a saw
    /// is a tool for cutting wood").
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn kind_for(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        let text = re("\\s*[.!]$").replace_all(&raw_words.join(" "), "");
        let m = re("(?i)^(.+?)\\s+(?:is|are)\\s+(?:a|an)\\s+(.+?)\\s+for\\s+(.+)$").full_captures(&text)?;
        let subject = m.group(1).to_string();
        let head = jstr::lower(m.group(2).split_whitespace().last()?);
        let mut words: Vec<String> = crate::jre::regex::split(m.group(3), "\\s+");
        let first = jstr::lower(&words[0]);
        let lemmas = if first.ends_with("ing") { self.verb_lemmas(&first) } else { Vec::new() };
        let (cls, thing, opened) = self.used_thing(&subject)?;
        let purpose = if let Some(lemma) = lemmas.first() {
            words.remove(0);
            drop_vague_object(&mut words);
            let role = self.purpose_role(&cls, !words.is_empty());
            self.purpose_with(lemma, &words, &thing, role)?
        } else {
            let holder = self.class_of_noun(&head)?;
            let tax = &self.g.taxonomy;
            if words.len() != 1 || !["Container", "Building", "TrapOrCage"].iter().any(|kind| holder == *kind || tax.is_subclass(&holder, kind)) {
                return None;
            }
            let held = self.singulars(&first).iter().find_map(|form| self.class_of_noun(form))?;
            if !(held == "Object" || self.g.taxonomy.is_subclass(&held, "Object")) {
                return None;
            }
            let mut var = format!("?{}", jstr::upper(&jstr::first_char(&held).to_string()));
            if var == thing {
                var.push('2');
            }
            format!("(exists ({}) (and (instance {} {}) (contains {} {})))", var, var, held, thing, var)
        };
        Some(purpose_rule(&cls, &thing, opened, &purpose))
    }

    //=======================================
    /// Read "X is a N with A, B and C" as what every X has: a part for each physical
    /// noun ("a bottle is a container with a narrow neck and mouth"), a `hole` for a
    /// HoleRegion (SUMO's holes do not overlap their hosts, so are not parts), and an
    /// attribute for each attribute noun.  N and the nouns' modifiers are dropped.
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn kind_with(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        let text = re("\\s*[.!]$").replace_all(&raw_words.join(" "), "");
        let m = re("(?i)^(.+?)\\s+(?:is|are)\\s+(?:a|an)\\s+(.+?)\\s+with\\s+(.+)$").full_captures(&text)?;
        let subject = m.group(1).to_string();
        let kind = jstr::lower(m.group(2));
        let items = crate::jre::regex::split(&jstr::lower(m.group(3)), "\\s*,\\s*(?:and\\s+)?|\\s+and\\s+");
        let determiner = |word: &str| matches!(word, "a" | "an" | "the" | "some");
        if items.iter().chain(std::iter::once(&kind)).any(|phrase| phrase.split_whitespace().any(|word| !determiner(word) && (super::is_function_word(word) || super::sentence::is_preposition(word)))) {
            return None;
        }
        let head = kind.split_whitespace().last()?;
        self.class_of_noun(head)?;
        let (cls, thing, opened) = self.used_thing(&subject)?;
        let mut vars: Vec<String> = Vec::new();
        let mut conj: Vec<String> = Vec::new();
        for item in &items {
            let words: Vec<&str> = item.split_whitespace().skip_while(|word| determiner(word)).collect();
            let last = words.last()?.to_string();
            let phrase = words.join(" ");
            if let Some(part) = self.part_sense(&phrase, &cls).or_else(|| self.part_sense(&last, &cls)) {
                let mut var = format!("?{}", jstr::upper(&jstr::first_char(&part).to_string()));
                let base = var.clone();
                let mut n = 2;
                while var == thing || vars.contains(&var) {
                    var = format!("{}{}", base, n);
                    n += 1;
                }
                let relation = if self.g.taxonomy.is_subclass(&part, "HoleRegion") || part == "HoleRegion" { "hole" } else { "part" };
                conj.push(format!("(instance {} {})", var, part));
                conj.push(format!("({} {} {})", relation, var, thing));
                vars.push(var);
            } else {
                let attribute = self.attribute_sense(&phrase).or_else(|| self.attribute_sense(&last))?;
                conj.push(format!("(attribute {} {})", thing, attribute));
            }
        }
        let body = if conj.len() == 1 { conj.remove(0) } else { format!("(and {})", conj.join(" ")) };
        let has = if vars.is_empty() { body } else { format!("(exists ({}) {})", vars.join(" "), body) };
        Some(match opened {
            None => ParseResult::new(format!("(=> (instance {} {}) {})", thing, cls, has), 20.0, Vec::new()),
            Some(mut opened) => {
                opened.conj.push(has);
                ParseResult::new(opened.closed(), 20.0, Vec::new())
            }
        })
    }

    //=======================================
    /// Read "this is a N" and "these are Ns", with a bare demonstrative subject, as
    /// something there that is such a thing: the predicate noun phrase, as a referent.
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn deictic_copula(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        let text = re("\\s*[.!]$").replace_all(&raw_words.join(" "), "");
        let m = re("(?i)^(?:this|that|these|those)\\s+(?:is|are|was|were)\\s+((?:a|an)\\s+.+|[a-z][a-z ]*s)$").full_captures(&text)?;
        let opened = self.np_open(m.group(1))?;
        let patient = s(&opened.patient).to_string();
        if !opened.vars.contains(&patient) {
            return None;
        }
        Some(ParseResult::new(opened.closed(), 20.0, Vec::new()))
    }

    //=======================================
    /// The class of a noun as a part of a thing: an Object that is not a place, an agent
    /// or an organism, nor a body part of a thing that is not alive (the "neck" of a
    /// bottle).
    ///
    /// * `noun` - the noun, singular or plural
    /// * `whole` - the class of the thing
    ///
    /// Returns the most likely class, or None.
    fn part_sense(&self, noun: &str, whole: &str) -> Option<String> {
        let tax = &self.g.taxonomy;
        let living = whole == "Organism" || tax.is_subclass(whole, "Organism");
        let mut forms = vec![noun.to_string()];
        forms.extend(self.singulars(noun));
        let mut best = None;
        let mut best_prior = -1.0;
        for form in &forms {
            for sym in self.g.lookup_term(form) {
                let under = |kind: &str| sym == kind || tax.is_subclass(sym, kind);
                if !tax.is_class(sym) || !tax.is_known(sym) || !under("Object") || under("Process") || under("GeographicArea") || under("Agent") || under("Organism") || !living && under("AnatomicalStructure") {
                    continue;
                }
                let prior = self.g.prior(form, sym);
                if prior > best_prior {
                    best_prior = prior;
                    best = Some(sym.clone());
                }
            }
        }
        best
    }

    //=======================================
    /// The attribute a noun names ("courage").
    ///
    /// * `noun` - the noun
    ///
    /// Returns the attribute, or None.
    fn attribute_sense(&self, noun: &str) -> Option<String> {
        let tax = &self.g.taxonomy;
        self.g.lookup_term(noun).iter().find(|sym| !tax.is_class(sym) && tax.is_known(sym) && tax.is_instance(sym, "Attribute")).cloned()
    }

    //=======================================
    /// Whether a thing of a class is the instrument of what it is for, rather than its
    /// patient: a device, unless it bears content (a book is read, a flag displayed).
    ///
    /// * `cls` - the class
    ///
    /// Returns true for a device that bears no content.
    fn is_device(&self, cls: &str) -> bool {
        let tax = &self.g.taxonomy;
        let under = |kind: &str| cls == kind || tax.is_subclass(cls, kind);
        under("Device") && !under("ContentBearingPhysical")
    }

    //=======================================
    /// The relation of a thing to what it is for: where it happens for a place ("a kitchen
    /// is for cooking"), else the instrument for a device or a thing used on something,
    /// else the patient.
    ///
    /// * `cls` - the thing's class
    /// * `used_on` - whether the thing is used on something ("used for", or an object follows)
    ///
    /// Returns the relation.
    fn purpose_role(&self, cls: &str, used_on: bool) -> &'static str {
        let tax = &self.g.taxonomy;
        if ["Room", "Building", "GeographicArea"].iter().any(|kind| cls == *kind || tax.is_subclass(cls, kind)) {
            "eventLocated"
        } else if used_on || self.is_device(cls) {
            "instrument"
        } else {
            "patient"
        }
    }

    //=======================================
    /// The purpose a noun names when it names a process ("display", "sacrifices"); a noun
    /// for a thing ("trees", "pictures") names none.
    ///
    /// * `noun` - the noun, singular or plural
    /// * `thing` - the thing that is for it
    /// * `role` - the thing's relation to the process
    ///
    /// Returns the formula, or None.
    fn noun_purpose(&self, noun: &str, thing: &str, role: &str) -> Option<String> {
        let mut forms = vec![noun.to_string()];
        forms.extend(self.singulars(noun));
        let cls = forms.iter().find_map(|form| self.class_of_noun(form))?;
        if !self.g.taxonomy.is_known(&cls) || !self.is_process_class(&cls) {
            return None;
        }
        let mut var = format!("?{}", jstr::upper(&jstr::first_char(&cls).to_string()));
        if var == thing {
            var.push('2');
        }
        Some(format!("(exists ({}) (and (instance {} {}) ({} {} {})))", var, var, cls, role, var, thing))
    }

    //=======================================
    /// The subject of "used to": a kind ("a saw", "saws") or a particular thing ("the
    /// saw").
    ///
    /// * `subject` - the subject's words
    ///
    /// Returns (class, term, opened noun phrase for a particular thing), or None.
    fn used_thing(&mut self, subject: &str) -> Option<(String, String, Option<Open>)> {
        let low_subj = jstr::lower(subject);
        let lower_initial = jstr::is_lower(jstr::first_char(subject));
        let an = crate::jre::regex::matches(&low_subj, "^(a|an)\\s+.*");
        let generic = an || !crate::jre::regex::matches(&low_subj, "^(the|this|that|my|your|his|her|its|our|their)\\s+.*") && lower_initial || crate::jre::regex::matches(&low_subj, "^[a-z]+s$");
        let noun = crate::jre::regex::replace_first(&low_subj, "^(a|an)\\s+", "");
        let mut cls = None;
        let mut opened = None;
        if generic {
            cls = self.class_of_noun(&noun);
            if cls.is_none() {
                for singular in self.singulars(&noun) {
                    cls = self.class_of_noun(&singular);
                    if cls.is_some() {
                        break;
                    }
                }
            }
        }
        if cls.is_none() {
            if generic && !an && lower_initial && self.class_of_noun(&noun).is_none() {
                return None;
            }
            let np = self.np_open(subject)?;
            cls = self.class_of_term(&np);
            opened = Some(np);
        }
        let cls = cls?;
        let tax = &self.g.taxonomy;
        if !tax.is_known(&cls) || !(cls == "Object" || tax.is_subclass(&cls, "Object")) {
            return None;
        }
        let mut thing = match &opened {
            None => format!("?{}", jstr::upper(&jstr::first_char(&cls).to_string())),
            Some(np) => s(&np.patient).to_string(),
        };
        if thing == "?X" {
            thing = "?OBJ".to_string();
        }
        Some((cls, thing, opened))
    }

    //=======================================
    /// The process of a purpose, done by someone with the thing.
    ///
    /// * `lemma` - the verb
    /// * `words` - the words after it
    /// * `thing` - the thing used
    /// * `role` - the thing's relation to the process: instrument or patient
    ///
    /// Returns the formula, or None.
    fn purpose_with(&mut self, lemma: &str, words: &[String], thing: &str, role: &str) -> Option<String> {
        let clause = format!("?SOMEONE {}{}", lemma, if words.is_empty() { String::new() } else { format!(" {}", words.join(" ")) });
        let result = self.plain_best(&clause)?;
        let mut process = open(&result.kif);
        if process.vars.iter().any(|value| value == thing) {
            let mut used: HashSet<String> = HashSet::default();
            used.insert(thing.to_string());
            rename_apart(&mut process, &mut used);
        }
        let event = self.agented_event(&process).or_else(|| self.var_of(&process, |cls| self.is_process_class(cls)))?;
        remove_first(&mut process.vars, "?SOMEONE");
        let someone = re("^\\(\\w+ \\S+ \\?SOMEONE\\)$");
        process.conj.retain(|conjunct| !(someone.is_match_full(conjunct) || conjunct.starts_with("(instance ?SOMEONE ")));
        process.conj.push(format!("({} {} {})", role, event, thing));
        Some(process.closed())
    }

    //=======================================
    /// The process ?SOMEONE does in an opened clause ("commit" in "?SOMEONE commits a
    /// crime", not the crime).
    ///
    /// * `process` - the opened clause
    ///
    /// Returns its variable, or None.
    fn agented_event(&self, process: &Open) -> Option<String> {
        process.conj.iter().find_map(|conjunct| {
            let parts: Vec<&str> = conjunct.split_whitespace().collect();
            let event = parts.get(1)?;
            if parts.len() != 3 || parts[2] != "?SOMEONE)" || !process.vars.iter().any(|var| var == event) {
                return None;
            }
            let instance = format!("(instance {} ", event);
            process.conj.iter().filter_map(|cond| cond.strip_prefix(&instance)?.strip_suffix(')')).any(|cls| self.is_process_class(cls)).then(|| event.to_string())
        })
    }

    //=======================================
    /// Read "the light is on" as a device state.
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn device_state(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        let text = re("\\s*[.!]$").replace_all(&raw_words.join(" "), "");
        let m = re("(?i)^(.+?)\\s+(?:is|are|was|were)\\s+(not\\s+)?(on|off|open|closed|switched on|switched off|turned on|turned off)$").full_captures(&text)?;
        let state = match jstr::lower(m.group(3)).as_str() {
            "on" | "switched on" | "turned on" => "DeviceOn",
            "off" | "switched off" | "turned off" => "DeviceOff",
            "open" => "DeviceOpen",
            _ => "DeviceClosed",
        };
        if !self.g.taxonomy.is_known(state) {
            return None;
        }
        let negated = m.get(2).is_some();
        let subject = m.group(1).to_string();
        let mut opened = self.np_open(&subject)?;
        let cls = self.class_of_term(&opened)?;
        let tax = &self.g.taxonomy;
        if !tax.is_known(&cls) || !(cls == "Device" || tax.is_subclass(&cls, "Device")) {
            return None;
        }
        let atom = format!("(deviceState {} {})", s(&opened.patient), state);
        opened.conj.push(if negated { format!("(not {})", atom) } else { atom });
        Some(ParseResult::new(opened.closed(), 20.0, Vec::new()))
    }

    // ------------------------------------------------------------------ causation with complex sides

    //=======================================
    /// The first variable of an opened formula whose class passes a test.
    ///
    /// * `opened` - the formula
    /// * `class_test` - the test
    ///
    /// Returns the variable, or None.
    pub(crate) fn var_of(&self, opened: &Open, class_test: impl Fn(&str) -> bool) -> Option<String> {
        for cond in &opened.conj {
            if let Some((var, cls)) = instance_var(cond) {
                if opened.vars.iter().any(|value| value == var) && class_test(cls) {
                    return Some(var.to_string());
                }
            }
        }
        None
    }

    //=======================================
    /// The class of a variable in an opened formula.
    ///
    /// * `opened` - the formula
    /// * `var` - the variable
    ///
    /// Returns the class, or None.
    pub(crate) fn class_of(&self, opened: &Open, var: &str) -> Option<String> {
        let prefix = format!("(instance {} ", var);
        for cond in &opened.conj {
            if let Some(rest) = cond.strip_prefix(&prefix).and_then(|rest| rest.strip_suffix(')')) {
                if is_word(rest) {
                    return Some(rest.to_string());
                }
            }
        }
        None
    }

    //=======================================
    /// The best plain reading of a text that invents nothing (new names are fine).
    ///
    /// * `text` - the text
    ///
    /// Returns the reading, or None.
    pub(crate) fn plain_best(&mut self, text: &str) -> Option<ParseResult> {
        self.inner_depth += 1;
        let results = self.parse_plain(text);
        self.inner_depth -= 1;
        results.into_iter().find(|result| invented(result).is_empty())
    }

    //=======================================
    /// A noun phrase opened up, as the object of "?Q owns NP": its patient is the term the
    /// phrase names.
    ///
    /// * `np` - the noun phrase
    ///
    /// Returns the opened phrase, or None.
    pub(crate) fn np_open(&mut self, np: &str) -> Option<Open> {
        let result = self.plain_best(&format!("?Q owns {}", np))?;
        let mut opened = open(&result.kif);
        let mut found = None;
        opened.conj.retain(|cond| match cond.strip_prefix("(possesses ?Q ").and_then(|rest| rest.strip_suffix(')')) {
            Some(rest) if !rest.is_empty() && !rest.chars().any(|c| matches!(c, ' ' | '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r')) => {
                found = Some(rest.to_string());
                false
            }
            _ => true,
        });
        opened.patient = Some(found?);
        opened.score = result.score;
        Some(opened)
    }

    //=======================================
    /// The cause of "X caused Y": a gerund clause, a condition, or a thing.
    ///
    /// * `items` - the words before "caused"
    ///
    /// Returns the opened cause, or None.
    fn cause_side(&mut self, items: &[String]) -> Option<Open> {
        if items.is_empty() {
            return None;
        }
        let first = jstr::lower(&items[0]);
        if first.ends_with("ing") && !self.verb_lemmas(&first).is_empty() && items.len() > 1 {
            return self.gerund_cause(items, &first);
        }
        if let Some(condition) = self.condition_cause(items) {
            return Some(condition);
        }
        self.thing_cause(items)
    }

    //=======================================
    /// A gerund cause: "Heating the water while in Denver to 203°F".
    ///
    /// * `items` - the words
    /// * `first` - the gerund, lower case
    ///
    /// Returns the opened cause, or None.
    fn gerund_cause(&mut self, items: &[String], first: &str) -> Option<Open> {
        let mut rest = items[1..].join(" ");
        let mut temp = None;
        let temperature = re("(?i)\\bto\\s+(\\d+(?:\\.\\d+)?)\\s*(?:°|º|\\?|\\uFFFD|degrees?\\s*)?\\s*(F|C|K|Fahrenheit|Celsius|Kelvin)\\b(?:\\s+degrees?)?");
        if let Some(m) = temperature.find(&rest) {
            let unit = jstr::upper(m.group(2));
            temp = Some((m.group(1).to_string(), if unit.starts_with('F') { "FahrenheitDegree" } else if unit.starts_with('C') { "CelsiusDegree" } else { "KelvinDegree" }));
            rest = jstr::trim(&format!("{}{}", &rest[..m.start()], &rest[m.end()..])).to_string();
        }
        let mut location = None;
        if let Some(m) = re("\\b(?:while\\s+)?in\\s+([A-Z][\\w.]*(?:\\s+[A-Z][\\w.]*)*)").find(&rest) {
            location = Some(m.group(1).to_string());
            let joined = format!("{}{}", &rest[..m.start()], &rest[m.end()..]);
            rest = jstr::trim(&re("\\s+").replace_all(&joined, " ")).to_string();
        }
        let lemma = self.verb_lemmas(first)[0].clone();
        let result = self.plain_best(&format!("?SOMEONE {} {}", lemma, rest))?;
        let mut opened = open(&result.kif);
        opened.conj.retain(|conjunct| !conjunct.contains("?SOMEONE"));
        opened.event = self.var_of(&opened, |cls| self.is_process_class(cls));
        let event = opened.event.clone()?;
        let prefix = format!("(patient {} ", event);
        for cond in &opened.conj {
            if let Some(rest) = cond.strip_prefix(&prefix).and_then(|rest| rest.strip_suffix(')')) {
                if rest.starts_with('?') && is_word(&rest[1..]) {
                    opened.patient = Some(rest.to_string());
                }
            }
        }
        opened.patient_text = Some(re("^(.*?\\b(?:the|a|an|my|some)\\s+\\w+).*$").replace_all(&rest, "$1"));
        if let Some(location) = location {
            if let Some(loc) = self.location_term(&location) {
                opened.conj.push(format!("(eventLocated {} {})", event, loc));
            }
        }
        if let (Some((number, unit)), Some(patient)) = (&temp, &opened.patient) {
            opened.conj.push(format!("(holdsDuring (EndFn (WhenFn {})) (measure {} (MeasureFn {} {})))", event, patient, number, unit));
        }
        opened.score = result.score + 2.0;
        Some(opened)
    }

    //=======================================
    /// A condition as cause: "high blood pressure" (an attribute such as a disease).
    ///
    /// * `items` - the words
    ///
    /// Returns the opened cause, or None.
    fn condition_cause(&self, items: &[String]) -> Option<Open> {
        let phrase = items.join(" ");
        let key = re("^(the|a|an)\\s+").replace_all(&jstr::lower(&phrase), "");
        let tax = &self.g.taxonomy;
        for sym in self.g.lookup_term(&key) {
            if !tax.is_class(sym) && tax.is_instance(sym, "Attribute") {
                let mut opened = Open { generic: true, bearer: Some("?X".to_string()), ..Open::default() };
                opened.conj.push(format!("(attribute ?X {})", sym));
                opened.score = KNOWN + 0.5 * items.len() as f64 + 2.0;
                return Some(opened);
            }
        }
        None
    }

    //=======================================
    /// A thing as cause, maybe described by a participle: "the broken pipe" -> a breaking
    /// of a pipe.
    ///
    /// * `items` - the words
    ///
    /// Returns the opened cause, or None.
    fn thing_cause(&mut self, items: &[String]) -> Option<Open> {
        let mut words: Vec<String> = items.to_vec();
        let mut participle_class = None;
        let mut index = 0;
        while index + 1 < words.len() {
            let low_word = jstr::lower(&words[index]);
            if low_word.ends_with("en") || low_word.ends_with("ed") {
                if let Some(process) = self.process_of_verb(&low_word) {
                    participle_class = Some(process);
                    words.remove(index);
                    break;
                }
            }
            index += 1;
        }
        let mut opened = self.np_open(&words.join(" "))?;
        let thing = opened.patient.take().unwrap_or_default();
        if let Some(cls) = participle_class {
            opened.vars.push("?BR".to_string());
            opened.conj.push(format!("(instance ?BR {})", cls));
            opened.conj.push(format!("(patient ?BR {})", thing));
            opened.event = Some("?BR".to_string());
        } else if thing.starts_with('?') && self.class_of(&opened, &thing).is_some_and(|cls| self.is_process_class(&cls)) {
            opened.event = Some(thing);
        } else {
            opened.vars.push("?INV".to_string());
            opened.conj.push("(instance ?INV Process)".to_string());
            opened.conj.push(format!("(involvedInEvent ?INV {})", thing));
            opened.event = Some("?INV".to_string());
        }
        Some(opened)
    }

    //=======================================
    /// The effect of "X caused Y": a clause ("it to boil"), a nominal event ("water damage
    /// to the house"), or for a condition a process ("strokes").
    ///
    /// * `words` - the words after "caused"
    /// * `cause` - the cause
    ///
    /// Returns the opened effect, or None.
    fn effect_side(&mut self, words: &[String], cause: &Open) -> Option<Open> {
        for tense in 1..words.len().saturating_sub(1) {
            if jstr::eq_ignore_case(&words[tense], "to") && !self.verb_lemmas(&jstr::lower(&words[tense + 1])).is_empty() {
                return self.clause_effect(words, tense, cause);
            }
        }
        if let Some(nominal) = self.nominal_effect(words) {
            return nominal;
        }
        if cause.generic {
            return self.process_effect(words, cause);
        }
        None
    }

    //=======================================
    /// A clause as effect: "it to boil", "the water to boil".
    ///
    /// * `words` - the words
    /// * `to_pos` - the position of "to"
    /// * `cause` - the cause
    ///
    /// Returns the opened effect, or None.
    fn clause_effect(&mut self, words: &[String], to_pos: usize, cause: &Open) -> Option<Open> {
        let np = words[..to_pos].join(" ");
        let pronoun = crate::jre::regex::matches(&np, "(?i)it|them|this|that");
        if pronoun && (cause.patient_text.is_none() || cause.patient.is_none()) {
            return None;
        }
        let subject = if pronoun { cause.patient_text.clone().unwrap() } else { np };
        let result = self.plain_best(&format!("{} {}", subject, words[to_pos + 1..].join(" ")))?;
        let mut opened = open(&result.kif);
        opened.event = self.var_of(&opened, |cls| self.is_process_class(cls));
        opened.event.as_ref()?;
        if pronoun {
            let patient = cause.patient.clone().unwrap();
            if let Some(cls) = self.class_of(cause, &patient) {
                if let Some(same) = self.var_of(&opened, |other| other == cls) {
                    let atom = format!("(instance {} {})", same, cls);
                    opened.conj.retain(|conjunct| *conjunct != atom);
                    remove_first(&mut opened.vars, &same);
                    rename_var(&mut opened, &same, &patient);
                }
            }
        }
        opened.score = result.score;
        Some(opened)
    }

    //=======================================
    /// A nominal event as effect: "water damage to the house".
    ///
    /// * `words` - the words
    ///
    /// Returns None (not one), Some(None) (one whose object has no reading), or the opened
    /// effect.
    fn nominal_effect(&mut self, words: &[String]) -> Option<Option<Open>> {
        let mut prep = words.len();
        for index in 1..words.len() {
            if matches!(jstr::lower(&words[index]).as_str(), "to" | "of" | "on") {
                prep = index;
                break;
            }
        }
        let mut start = 0;
        while start < prep && (is_determiner(&jstr::lower(&words[start])) || quantifier_of(&jstr::lower(&words[start])).is_some()) {
            start += 1;
        }
        if start >= prep {
            return None;
        }
        let process = self.process_of_noun(&jstr::lower(&words[prep - 1]))?;
        let mut opened = Open::default();
        opened.vars.push("?EV".to_string());
        opened.conj.push(format!("(instance ?EV {})", process));
        opened.event = Some("?EV".to_string());
        for index in start..prep - 1 {
            let Some(instrument_cls) = self.class_of_noun(&jstr::lower(&words[index])) else { continue };
            let instrument_var = format!("?M{}", index);
            opened.vars.push(instrument_var.clone());
            opened.conj.push(format!("(instance {} {})", instrument_var, instrument_cls));
            opened.conj.push(format!("(instrument ?EV {})", instrument_var));
        }
        if prep + 1 < words.len() {
            let Some(np) = self.np_open(&words[prep + 1..].join(" ")) else { return Some(None) };
            opened.vars.extend(np.vars.iter().cloned());
            opened.conj.extend(np.conj.iter().cloned());
            opened.conj.push(format!("(patient ?EV {})", s(&np.patient)));
        }
        opened.score = KNOWN + 0.5 * words.len() as f64;
        Some(Some(opened))
    }

    //=======================================
    /// A kind of process caused in whoever has the condition: "strokes".
    ///
    /// * `words` - the words
    /// * `cause` - the cause
    ///
    /// Returns the opened effect, or None.
    fn process_effect(&mut self, words: &[String], cause: &Open) -> Option<Open> {
        let mut opened = self.np_open(&words.join(" "))?;
        let patient = opened.patient.clone().unwrap_or_default();
        if !patient.starts_with('?') || !self.class_of(&opened, &patient).is_some_and(|cls| self.is_process_class(&cls)) {
            return None;
        }
        opened.event = Some(patient.clone());
        let cls = self.class_of(&opened, &patient).unwrap();
        let tax = &self.g.taxonomy;
        let role = if tax.is_subclass(&cls, "PathologicProcess") || tax.is_subclass(&cls, "PsychologicalProcess") { "experiencer" } else { "patient" };
        opened.conj.push(format!("({} {} {})", role, patient, s(&cause.bearer)));
        Some(opened)
    }

    //=======================================
    /// Read "SUBJ caused OBJ" with sides that are not simply processes.
    ///
    /// * `subj` - the words before the verb
    /// * `obj` - the words after it
    ///
    /// Returns the reading, or None.
    pub(crate) fn causal(&mut self, subj: &[String], obj: &[String]) -> Option<ParseResult> {
        let cause = self.cause_side(subj)?;
        let mut effect = self.effect_side(obj, &cause)?;
        if cause.generic {
            let bearer = s(&cause.bearer).to_string();
            let cls = effect.event.as_ref().and_then(|event| self.class_of(&effect, event));
            let linked = effect.conj.iter().any(|conjunct| conjunct.contains(&bearer));
            if let Some(cls) = cls {
                if !linked {
                    let tax = &self.g.taxonomy;
                    let role = if tax.is_subclass(&cls, "PathologicProcess") || tax.is_subclass(&cls, "PsychologicalProcess") { "experiencer" } else { "patient" };
                    effect.conj.push(format!("({} {} {})", role, s(&effect.event), bearer));
                }
            }
        }
        let mut used: HashSet<String> = cause.vars.iter().cloned().collect();
        if let Some(bearer) = &cause.bearer {
            used.insert(bearer.clone());
        }
        rename_apart(&mut effect, &mut used);
        let kif = if cause.generic {
            format!("(causesProposition {} {})", cause.closed(), effect.closed())
        } else {
            let mut all = Open::default();
            all.vars.extend(cause.vars.iter().cloned());
            all.vars.extend(effect.vars.iter().cloned());
            all.conj.extend(cause.conj.iter().cloned());
            all.conj.extend(effect.conj.iter().cloned());
            all.conj.push(format!("(causes {} {})", s(&cause.event), s(&effect.event)));
            all.closed()
        };
        Some(ParseResult::new(kif, cause.score + effect.score + 6.0, Vec::new()))
    }

    //=======================================
    /// The process a verb form names (its likeliest WordNet sense that is a process).
    ///
    /// * `form` - the verb form
    ///
    /// Returns the process class, or None.
    pub(crate) fn process_of_verb(&self, form: &str) -> Option<String> {
        let mut best = None;
        let mut best_prior = -1.0;
        for lemma in self.verb_lemmas(form) {
            for sense in self.g.word_net_senses('v', &lemma) {
                if !self.is_process_class(&sense.term) {
                    continue;
                }
                let value = sense.prior * if sense.mark == '=' { 4.0 } else { 1.0 };
                if value > best_prior {
                    best_prior = value;
                    best = Some(sense.term.clone());
                }
            }
        }
        best
    }

    //=======================================
    /// The process a noun names ("strokes" -> Stroke; "damage" -> Damaging, the verb's).
    ///
    /// * `noun` - the noun
    ///
    /// Returns the process class, or None.
    pub(crate) fn process_of_noun(&self, noun: &str) -> Option<String> {
        let g = &self.g;
        let mut forms = vec![noun.to_string()];
        let singular = self.singular_guess(noun);
        if singular != noun {
            forms.push(singular);
        }
        let mut top: Option<&String> = None;
        let mut term_prior = -1.0;
        for form in &forms {
            for sym in g.lookup_term(form) {
                if g.prior(form, sym) > term_prior {
                    term_prior = g.prior(form, sym);
                    top = Some(sym);
                }
            }
        }
        let verbal = match top {
            Some(top) if !self.is_process_class(top) => self.process_of_verb(noun),
            _ => None,
        };
        if let Some(verbal) = verbal {
            for form in &forms {
                if g.lookup_term(form).contains(&verbal) {
                    return Some(verbal);
                }
            }
        }
        let mut best = None;
        let mut best_prior = -1.0;
        for form in &forms {
            for sym in g.lookup_term(form) {
                if self.is_process_class(sym) && g.prior(form, sym) > best_prior {
                    best_prior = g.prior(form, sym);
                    best = Some(sym.clone());
                }
            }
        }
        best
    }

    //=======================================
    /// The class a noun names ("water" -> Water, "christmas" -> ChristmasDay).
    ///
    /// * `noun` - the noun, lower case
    ///
    /// Returns the class, or None.
    pub(crate) fn class_of_noun(&self, noun: &str) -> Option<String> {
        if noun.is_empty() {
            return None;
        }
        let tax = &self.g.taxonomy;
        let named = jstr::capitalize(noun);
        let squashed = noun.replace(' ', "");
        let mut best = None;
        let mut best_prior = -1.0;
        for sym in self.g.lookup_term(noun) {
            if !tax.is_class(sym) {
                continue;
            }
            let value = self.g.prior(noun, sym) + if *sym == named { 0.5 } else { 0.0 } + if jstr::lower(sym).starts_with(&squashed) { 0.5 } else { 0.0 };
            if value > best_prior {
                best_prior = value;
                best = Some(sym.clone());
            }
        }
        best
    }

    //=======================================
    /// The constant a place name names.
    ///
    /// * `name` - the name
    ///
    /// Returns the constant, or None.
    fn location_term(&self, name: &str) -> Option<String> {
        self.g.lookup_term(&jstr::lower(name)).iter().find(|sym| !self.g.taxonomy.is_class(sym)).cloned()
    }

    // ------------------------------------------------------------------ comparison, measurement, quantity

    //=======================================
    /// The measure relation of a gradable adjective's parts for a class.
    ///
    /// * `parts` - (adjective, relation or SIZE, direction)
    /// * `cls` - the class of the thing, if known
    ///
    /// Returns the relation.
    fn measure_relation(&self, parts: (&str, &str, &str), cls: Option<&str>) -> String {
        if parts.1 != "SIZE" {
            return parts.1.to_string();
        }
        let tax = &self.g.taxonomy;
        match cls {
            Some(cls) if tax.is_known(cls) && tax.is_subclass(cls, "AstronomicalBody") => "diameter".to_string(),
            _ => "measure".to_string(),
        }
    }

    //=======================================
    /// The class of the term an opened noun phrase names.
    ///
    /// * `np` - the phrase
    ///
    /// Returns the class, or None.
    pub(crate) fn class_of_term(&self, np: &Open) -> Option<String> {
        let patient = s(&np.patient).to_string();
        if patient.starts_with('?') {
            return self.class_of(np, &patient);
        }
        let prefix = format!("(instance {} ", patient);
        for cond in &np.conj {
            if cond.starts_with(&prefix) && cond.ends_with(')') {
                return Some(cond[prefix.len()..cond.len() - 1].to_string());
            }
        }
        self.g.taxonomy.classes_of(&patient).iter().next().cloned()
    }

    //=======================================
    /// Read comparison and measurement: "Kim is taller than Lee", "Kim is six feet tall",
    /// "XJ6 is a small asteroid", "Kim is very tall".
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn gradable(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        let be = (1..raw_words.len().saturating_sub(1)).find(|&pos| is_be_form(&jstr::lower(&raw_words[pos])))?;
        let rest: Vec<String> = raw_words[be + 1..].to_vec();
        let mut low_rest: Vec<String> = rest.iter().map(|word| jstr::lower(word)).collect();
        while !low_rest.is_empty() && matches!(low_rest[0].as_str(), "very" | "quite" | "extremely") {
            low_rest.remove(0);
        }
        if low_rest.is_empty() {
            return None;
        }
        let subject = raw_words[..be].join(" ");
        let named_head = self.named_with_head(&subject);
        if low_rest.len() >= 3 && comparative_of(&low_rest[0]).is_some() && low_rest[1] == "than" {
            return self.comparative(&subject, &rest, &low_rest);
        }
        if low_rest.len() == 3 && unit_of(&low_rest[1]).is_some() && gradable_of(&low_rest[2]).is_some() {
            return self.measured(&subject, &low_rest);
        }
        if low_rest.len() >= 3 && (low_rest[0] == "a" || low_rest[0] == "an") && gradable_of(&low_rest[1]).is_some() {
            return self.compared_with_class(&subject, &low_rest);
        }
        if low_rest.len() == 1 {
            if let Some(parts) = gradable_of(&low_rest[0]) {
                let plural = matches!(jstr::lower(&raw_words[be]).as_str(), "are" | "were");
                if let Some(cls) = self.generic_class(&subject, plural) {
                    return Some(self.compared_generic(&cls, parts));
                }
                if plural {
                    if let Some(one) = self.group_member_phrase(&subject) {
                        return self.compared_in_group(&one, parts);
                    }
                }
                let opened = match named_head {
                    Some(head) => Some(head),
                    None => self.np_open(&subject),
                };
                return self.compared_with_kind(opened, parts);
            }
        }
        None
    }

    //=======================================
    /// Read "X is taller than Y".
    ///
    /// * `subject` - X
    /// * `rest` - the words after "is"
    /// * `low_rest` - the same in lower case, without "very"
    ///
    /// Returns the reading, or None.
    fn comparative(&mut self, subject: &str, rest: &[String], low_rest: &[String]) -> Option<ParseResult> {
        let parts = gradable_of(comparative_of(&low_rest[0]).unwrap()).unwrap();
        let opened = self.np_open(subject);
        let other = self.np_open(&rest[rest.len() - (low_rest.len() - 2)..].join(" "));
        let (opened, mut other) = (opened?, other?);
        if parts.1 == "SIZE" {
            rename_apart(&mut other, &mut opened.vars.iter().cloned().collect());
            let mut all = merge_open(&opened, &other);
            all.conj.push(format!("({}{} {})", if parts.2 == "+" { "larger " } else { "smaller " }, s(&opened.patient), s(&other.patient)));
            return Some(ParseResult::new(all.closed(), 20.0, Vec::new()));
        }
        let rel = self.measure_relation(parts, self.class_of_term(&opened).as_deref());
        rename_apart(&mut other, &mut opened.vars.iter().cloned().collect());
        let mut all = merge_open(&opened, &other);
        all.conj.push(format!("({} {} (MeasureFn ?N1 ?U))", rel, s(&opened.patient)));
        all.conj.push(format!("({} {} (MeasureFn ?N2 ?U))", rel, s(&other.patient)));
        all.conj.push(size_order(parts).to_string());
        all.vars.extend(["?N1", "?N2", "?U"].iter().map(|v| v.to_string()));
        Some(ParseResult::new(all.closed(), 20.0, Vec::new()))
    }

    //=======================================
    /// Read "X is six feet tall".
    ///
    /// * `subject` - X
    /// * `low_rest` - the number, unit and adjective
    ///
    /// Returns the reading, or None.
    fn measured(&mut self, subject: &str, low_rest: &[String]) -> Option<ParseResult> {
        let num = if crate::jre::regex::matches(&low_rest[0], "\\d+(\\.\\d+)?") {
            low_rest[0].clone()
        } else {
            NUMBER_WORDS.iter().position(|word| *word == low_rest[0])?.to_string()
        };
        let mut opened = self.np_open(subject)?;
        let rel = self.measure_relation(gradable_of(&low_rest[2]).unwrap(), self.class_of_term(&opened).as_deref());
        opened.conj.push(format!("({} {} (MeasureFn {} {}))", rel, s(&opened.patient), num, unit_of(&low_rest[1]).unwrap()));
        Some(ParseResult::new(opened.closed(), 20.0, Vec::new()))
    }

    //=======================================
    /// Read "XJ6 is a small asteroid": smaller than most asteroids.
    ///
    /// * `subject` - X
    /// * `low_rest` - the article, adjective and noun
    ///
    /// Returns the reading, or None.
    fn compared_with_class(&mut self, subject: &str, low_rest: &[String]) -> Option<ParseResult> {
        let parts = gradable_of(&low_rest[1]).unwrap();
        let noun = low_rest[2..].join(" ");
        let cls = self.class_of_noun(&noun)?;
        let mut opened = self.np_open(subject)?;
        let rel = self.measure_relation(parts, Some(&cls));
        let patient = s(&opened.patient).to_string();
        let rule = format!(
            "(=> (and ({} {} (MeasureFn ?D1 ?U)) (instance ?A {}) ({} ?A (MeasureFn ?D2 ?U)) (not (equal {} ?A))) (modalAttribute {} Likely))",
            rel,
            patient,
            cls,
            rel,
            patient,
            if parts.2 == "-" { "(greaterThan ?D2 ?D1)" } else { "(greaterThan ?D1 ?D2)" }
        );
        let atom = format!("(instance {} {})", patient, cls);
        if !patient.starts_with('?') || !opened.conj.contains(&atom) {
            opened.conj.push(atom);
        }
        opened.conj.push(rule);
        Some(ParseResult::new(opened.closed(), 20.0, Vec::new()))
    }

    //=======================================
    /// Read "X is very tall": likely taller than others of its kind.
    ///
    /// * `opened` - X opened, if it has a reading
    /// * `parts` - the adjective's parts
    ///
    /// Returns the reading, or None.
    fn compared_with_kind(&self, opened: Option<Open>, parts: (&str, &str, &str)) -> Option<ParseResult> {
        let mut opened = opened?;
        let rule = self.kind_rule(&opened, parts)?;
        opened.conj.push(rule);
        Some(ParseResult::new(opened.closed(), 20.0, Vec::new()))
    }

    //=======================================
    /// Read "my dogs are big": a collection of dogs I possess, each of which is likely bigger
    /// than other dogs.
    ///
    /// * `one` - the phrase for one member ("my dog")
    /// * `parts` - the adjective's parts
    ///
    /// Returns the reading, or None.
    fn compared_in_group(&mut self, one: &str, parts: (&str, &str, &str)) -> Option<ParseResult> {
        let opened = self.np_open(one)?;
        let rule = self.kind_rule(&opened, parts)?;
        let cls = self.class_of_term(&opened)?;
        let member = s(&opened.patient).to_string();
        let mut group = "?G".to_string();
        let mut count = 2;
        while opened.vars.contains(&group) {
            group = format!("?G{}", count);
            count += 1;
        }
        let mentions = re(&format!("{}(?![\\w-])", crate::jre::regex::quote(&member)));
        let typed = format!("(instance {} {})", member, cls);
        let mut outer = Vec::new();
        let mut antecedent = vec![typed.clone(), format!("(member {} {})", member, group)];
        for cond in &opened.conj {
            if !mentions.is_match(cond) {
                outer.push(cond.clone());
            } else if cond.starts_with("(possesses ") {
                outer.push(mentions.replace_all(cond, group.as_str()));
            } else if *cond != typed {
                antecedent.push(cond.clone());
            }
        }
        outer.push(format!("(instance {} Collection)", group));
        outer.push(format!("(memberType {} {})", group, cls));
        outer.push(format!("(forall ({}) (=> (and {}) {}))", member, antecedent.join(" "), rule));
        let mut vars: Vec<String> = opened.vars.iter().filter(|var| **var != member).cloned().collect();
        vars.push(group);
        let grouped = Open { vars, conj: outer, ..Open::default() };
        Some(ParseResult::new(grouped.closed(), 20.0, Vec::new()))
    }

    //=======================================
    /// The phrase for one member of a definite or possessive plural: "my dogs" -> "my dog",
    /// "these dogs" -> "this dog".
    ///
    /// * `subject` - the plural phrase
    ///
    /// Returns the phrase, or None.
    fn group_member_phrase(&self, subject: &str) -> Option<String> {
        let words: Vec<&str> = subject.split_whitespace().collect();
        if words.len() < 2 {
            return None;
        }
        let first = jstr::lower(words[0]);
        let determiner = match first.as_str() {
            "these" => "this".to_string(),
            "those" => "that".to_string(),
            "the" => first.clone(),
            _ if possessive_of(&first).is_some() => first.clone(),
            _ => return None,
        };
        let last = jstr::lower(words[words.len() - 1]);
        let singular = self.singulars(&last).into_iter().next()?;
        let middle = &words[1..words.len() - 1];
        Some(std::iter::once(determiner.as_str()).chain(middle.iter().copied()).chain(std::iter::once(singular.as_str())).collect::<Vec<_>>().join(" "))
    }

    //=======================================
    /// The rule that a thing is likely larger or smaller than others of its kind (of its
    /// sex and fully formed, for a person).
    ///
    /// * `opened` - the thing, opened
    /// * `parts` - the adjective's parts
    ///
    /// Returns the rule, or None.
    fn kind_rule(&self, opened: &Open, parts: (&str, &str, &str)) -> Option<String> {
        let cls = self.class_of_term(opened)?;
        let rel = self.measure_relation(parts, Some(&cls));
        let mut kind = vec![format!("(instance ?Y {})", cls)];
        let tax = &self.g.taxonomy;
        let person = tax.is_known(&cls) && tax.is_subclass(&cls, "Human");
        if person {
            kind.push("(attribute ?Y FullyFormed)".to_string());
            let mut name = None;
            for cond in &opened.conj {
                if let Some(m) = re("^\\(names \"([^\" ]+)").find(cond) {
                    name = Some(m.group(1).to_string());
                }
            }
            if let Some(gender) = name.and_then(|name| self.g.gender(&jstr::lower(&name)).map(str::to_string)) {
                kind.push(format!("(attribute ?Y {})", if gender == "F" { "Female" } else { "Male" }));
            }
        }
        let patient = s(&opened.patient);
        Some(format!(
            "(=> (and ({} {} (MeasureFn ?N1 ?U)) {} ({} ?Y (MeasureFn ?N2 ?U)) (not (equal {} ?Y))) (modalAttribute {} Likely))",
            rel,
            patient,
            kind.join(" "),
            rel,
            patient,
            size_order(parts)
        ))
    }

    //=======================================
    /// Read "dogs are small" as a rule about every member of the class: likely smaller than
    /// the other members of its superordinate class (other animals that are not dogs),
    /// measured in the same unit.
    ///
    /// * `cls` - the class the plural names
    /// * `parts` - the adjective's parts
    ///
    /// Returns the reading.
    fn compared_generic(&self, cls: &str, parts: (&str, &str, &str)) -> ParseResult {
        let rel = self.measure_relation(parts, Some(cls));
        let var = match jstr::first_char(cls) {
            'N' | 'U' | 'Y' => "?X".to_string(),
            c => format!("?{}", c),
        };
        let other = match self.superordinate(cls) {
            Some(sup) => format!("(instance ?Y {}) (not (instance ?Y {}))", sup, cls),
            None => format!("(instance ?Y {})", cls),
        };
        let rule = format!(
            "(=> (and (instance {var} {cls}) ({rel} {var} (MeasureFn ?N1 ?U)) {other} ({rel} ?Y (MeasureFn ?N2 ?U)) (not (equal {var} ?Y))) (modalAttribute {cmp} Likely))",
            cmp = size_order(parts),
        );
        ParseResult::new(rule, 20.0, Vec::new())
    }

    //=======================================
    /// The superordinate-level class (in Rosch's sense) a class falls under: Animal for
    /// DomesticDog, Furniture for Chair, Vehicle for Automobile. Of the listed classes above
    /// it, the most specific (Beverage rather than Food, Weapon rather than Device).
    ///
    /// * `cls` - the class
    ///
    /// Returns the superordinate class, or None.
    fn superordinate(&self, cls: &str) -> Option<String> {
        const SUPERORDINATES: [&str; 14] = [
            "Animal",
            "Plant",
            "Furniture",
            "Vehicle",
            "Clothing",
            "Fruit",
            "FruitOrVegetable",
            "Beverage",
            "Food",
            "MusicalInstrument",
            "Weapon",
            "Building",
            "Device",
            "AstronomicalBody",
        ];
        let tax = &self.g.taxonomy;
        if !tax.is_known(cls) {
            return None;
        }
        let above: Vec<&str> = SUPERORDINATES.iter().copied().filter(|sup| cls != *sup && tax.is_known(sup) && tax.is_subclass(cls, sup)).collect();
        above.iter().find(|sup| !above.iter().any(|other| other != *sup && tax.is_subclass(other, sup))).map(|sup| sup.to_string())
    }

    //=======================================
    /// The class a generic subject names: a bare plural ("dogs" -> DomesticDog) or a
    /// universal ("every dog", "all dogs"). Not a phrase with another determiner or a
    /// possessive, nor a name.
    ///
    /// * `subject` - the subject's words
    /// * `plural` - whether the verb is plural (a bare plural needs "are" or "were")
    ///
    /// Returns the class, or None.
    fn generic_class(&self, subject: &str, plural: bool) -> Option<String> {
        let low = jstr::lower(jstr::trim(subject));
        let mut words: Vec<&str> = low.split_whitespace().collect();
        let universal = quantifier_of(words.first()?) == Some(Quant::Every);
        if universal {
            words.remove(0);
        } else if !plural || is_determiner(words[0]) || possessive_of(words[0]).is_some() || self.named_with_head(subject).is_some() {
            return None;
        }
        let last = *words.last()?;
        let head = words[..words.len() - 1].join(" ");
        let with_head = |noun: &str| if head.is_empty() { noun.to_string() } else { format!("{} {}", head, noun) };
        let singular = self.singulars(last).iter().find_map(|singular| self.class_of_noun(&with_head(singular)));
        if universal {
            singular.or_else(|| self.class_of_noun(&with_head(last)))
        } else {
            singular
        }
    }

    //=======================================
    /// A name with a head noun ("the Hubble telescope"): a constant of the noun's class.
    ///
    /// * `subject` - the words
    ///
    /// Returns the opened phrase, or None.
    fn named_with_head(&self, subject: &str) -> Option<Open> {
        let m = re("^(?:[Tt]he\\s+)?((?!The\\s)(?:[A-Z][\\w-]*\\s+)+)([a-z]+)$").full_captures(jstr::trim(subject))?;
        let first = jstr::lower(m.group(1).split_whitespace().next()?);
        if is_determiner(&first) || possessive_of(&first).is_some() || is_function_word(&first) {
            return None;
        }
        let head = m.group(2);
        let cls = self.process_of_noun(head).or_else(|| self.class_of_noun(head))?;
        let name = format!("{} {}", jstr::trim(m.group(1)), head);
        let mut sym = String::new();
        for word in crate::jre::regex::split(&name, "\\s+") {
            let mut chars = word.chars();
            if let Some(first) = chars.next() {
                sym.push_str(&first.to_uppercase().collect::<String>());
                sym.push_str(&chars.as_str().replace('-', ""));
            }
        }
        let mut opened = Open { patient: Some(sym.clone()), ..Open::default() };
        opened.conj.push(format!("(instance {} {})", sym, cls));
        opened.conj.push(format!("(names \"{}\" {})", jstr::trim(m.group(1)), sym));
        Some(opened)
    }

    //=======================================
    /// Read "X is neither A nor B".
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn neither_nor(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        let text = re("[.!]$").replace_all(&raw_words.join(" "), "");
        let m = re("(?i)^(.+?)\\s+(?:is|are|was|were)\\s+neither\\s+(\\w+)\\s+nor\\s+(\\w+)$").full_captures(&text)?;
        let adjectives = [jstr::lower(m.group(2)), jstr::lower(m.group(3))];
        let subject = m.group(1).to_string();
        let mut opened = self.np_open(&subject)?;
        let tax = &self.g.taxonomy;
        for adj in &adjectives {
            let attr = self.g.word_net_senses('a', adj).iter().find(|sense| !tax.is_class(&sense.term) && tax.is_instance(&sense.term, "Attribute")).map(|sense| sense.term.clone())?;
            opened.conj.push(format!("(not (attribute {} {}))", s(&opened.patient), attr));
        }
        Some(ParseResult::new(opened.closed(), 20.0, Vec::new()))
    }

    //=======================================
    /// Read "X has too many Ns": X wants fewer.
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn too_many(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        for pos in 1..raw_words.len().saturating_sub(2) {
            if !(jstr::eq_ignore_case(&raw_words[pos], "too") && jstr::eq_ignore_case(&raw_words[pos + 1], "many")) {
                continue;
            }
            let noun = re("[.!]$").replace_all(&jstr::lower(&raw_words[pos + 2..].join(" ")), "");
            let mut cls = self.class_of_noun(&self.singular_guess(&noun)).or_else(|| self.class_of_noun(&noun))?;
            let mut words: Vec<String> = raw_words.to_vec();
            words.remove(pos + 1);
            words.remove(pos);
            let result = self.plain_best(&words.join(" "))?;
            let mut opened = open(&result.kif);
            let owner = self.subject_term(&opened)?;
            let mut item = None;
            let tax = &self.g.taxonomy;
            for (index, cond) in opened.conj.iter().enumerate() {
                if let Some(rest) = cond.strip_prefix("(instance ?").and_then(|rest| rest.strip_suffix(')')) {
                    let fields: Vec<&str> = rest.split(' ').collect();
                    if fields.len() != 2 || fields[0].is_empty() || fields[1].is_empty() || fields.iter().any(|f| f.chars().any(|c| c.is_ascii_whitespace())) {
                        continue;
                    }
                    let (var, found) = (format!("?{}", fields[0]), fields[1].to_string());
                    if var != owner && tax.is_known(&found) && (found == cls || tax.is_subclass(&found, &cls) || tax.is_subclass(&cls, &found)) {
                        item = Some((index, var));
                        cls = found;
                        break;
                    }
                }
            }
            let (index, item_text) = item?;
            opened.conj.remove(index);
            remove_first(&mut opened.vars, &item_text);
            let pattern = re(&format!("{}(?=[\\s)])", crate::jre::regex::quote(&item_text)));
            for conjunct in opened.conj.iter_mut() {
                *conjunct = pattern.replace_all(conjunct, "?C");
            }
            opened.vars.extend(["?C", "?N", "?A"].iter().map(|v| v.to_string()));
            opened.conj.push("(instance ?C Collection)".to_string());
            opened.conj.push("(memberCount ?C ?N)".to_string());
            opened.conj.push(format!("(memberType ?C {})", cls));
            opened.conj.push(format!(
                "(desires ?A (exists (?C2 ?N2) (and (instance ?C2 Collection) (not (possesses {} ?C)) (possesses {} ?C2) (memberCount ?C2 ?N2) (memberType ?C2 {}) (greaterThan ?N ?N2))))",
                owner, owner, cls
            ));
            return Some(ParseResult::new(opened.closed(), result.score + 5.0, result.unknown_terms));
        }
        None
    }

    //=======================================
    /// The agent or experiencer of an opened formula's process.
    ///
    /// * `opened` - the formula
    ///
    /// Returns the term, or None.
    pub(crate) fn subject_term(&self, opened: &Open) -> Option<String> {
        let expr = self.var_of(opened, |cls| self.is_process_class(cls))?;
        let pattern = re(&format!("^\\((agent|experiencer) {} (\\S+)\\)$", crate::jre::regex::quote(&expr)));
        opened.conj.iter().find_map(|cond| pattern.full_captures(cond).map(|m| m.group(2).to_string()))
    }

    //=======================================
    /// Read "X only VPs at T1 and T2": not at any other time.
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn only_at(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        let mut only: i64 = -1;
        let mut at: i64 = -1;
        for (pos, word) in raw_words.iter().enumerate() {
            if jstr::eq_ignore_case(word, "only") && only < 0 {
                only = pos as i64;
            }
            if only >= 0 && pos as i64 > only && (jstr::eq_ignore_case(word, "at") || jstr::eq_ignore_case(word, "on")) {
                at = pos as i64;
            }
        }
        if only < 1 || at < 0 || at >= raw_words.len() as i64 - 1 {
            return None;
        }
        let (only, at) = (only as usize, at as usize);
        let mut clause: Vec<String> = raw_words[..at].to_vec();
        clause.remove(only);
        let result = self.plain_best(&clause.join(" "))?;
        let mut opened = open(&result.kif);
        let expr = self.var_of(&opened, |cls| self.is_process_class(cls))?;
        let times = re("[.!]$").replace_all(&raw_words[at + 1..].join(" "), "");
        let mut count = 0;
        for text in crate::jre::regex::split(&times, "\\s*(?:,|\\band\\b|\\bor\\b)\\s*") {
            if jstr::is_blank(&text) {
                continue;
            }
            let cls = self.class_of_noun(&jstr::lower(jstr::trim(&text)))?;
            count += 1;
            let value = format!("?OCC{}", count);
            opened.vars.push(value.clone());
            opened.conj.push(format!("(instance {} {})", value, cls));
            opened.conj.push(format!("(not (during (WhenFn {}) {}))", expr, value));
        }
        Some(ParseResult::new(format!("(not {})", opened.closed()), result.score + 5.0, result.unknown_terms))
    }

    // ------------------------------------------------------------------ because of, purposes

    //=======================================
    /// Read "S because of NP": a feeling or condition, or a process, causes the event.
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the readings, or none.
    pub(crate) fn because_of(&mut self, raw_words: &[String]) -> Vec<ParseResult> {
        let mut out = Vec::new();
        for until in 1..raw_words.len().saturating_sub(2) {
            if !(jstr::eq_ignore_case(&raw_words[until], "because") && jstr::eq_ignore_case(&raw_words[until + 1], "of")) {
                continue;
            }
            let Some(result) = self.plain_best(&raw_words[..until].join(" ")) else { return out };
            let np = re("[.!]$").replace_all(&raw_words[until + 2..].join(" "), "");
            let np = re("(?i)^(the|a|an|his|her|their)\\s+").replace_all(&np, "");
            let opened = open(&result.kif);
            let Some(expr) = self.var_of(&opened, |cls| self.is_process_class(cls)) else { return out };
            let pattern = re(&format!("^\\((agent|experiencer|patient) {} (\\S+)\\)$", crate::jre::regex::quote(&expr)));
            let mut role_atom = None;
            let mut who = String::new();
            for cls in &opened.conj {
                if let Some(m) = pattern.full_captures(cls) {
                    role_atom = Some(cls.clone());
                    who = m.group(2).to_string();
                    break;
                }
            }
            let word = jstr::lower(&np);
            if word.is_empty() {
                return out;
            }
            let feeling = format!("Feeling{}", jstr::capitalize(&word));
            let tax = &self.g.taxonomy;
            let mut conditions: Vec<String> = Vec::new();
            if tax.is_known(&feeling) {
                conditions.push(feeling);
            }
            for sym in self.g.lookup_term(&word) {
                if !tax.is_class(sym) && tax.is_instance(sym, "Attribute") && !conditions.contains(sym) {
                    conditions.push(sym.clone());
                }
            }
            let mut score = result.score + 6.0;
            if let Some(role_atom) = &role_atom {
                for cond in &conditions {
                    let mut other = open(&result.kif);
                    remove_first(&mut other.conj, role_atom);
                    other.conj.push(format!("(causesProposition (attribute {} {}) {})", who, cond, role_atom));
                    out.push(ParseResult::new(other.closed(), score, result.unknown_terms.clone()));
                    score -= 1.0;
                }
            }
            for sym in self.g.lookup_term(&word) {
                if self.is_process_class(sym) {
                    let mut other = open(&result.kif);
                    other.vars.push("?CAUSE".to_string());
                    other.conj.push(format!("(instance ?CAUSE {})", sym));
                    other.conj.push(format!("(causes ?CAUSE {})", expr));
                    out.push(ParseResult::new(other.closed(), score - 1.0, result.unknown_terms.clone()));
                    break;
                }
            }
            return out;
        }
        out
    }

    //=======================================
    /// Read "S to VP" as the purpose of the event of S for its agent.
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn purpose(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        for tense in 2..raw_words.len().saturating_sub(1) {
            if !jstr::eq_ignore_case(&raw_words[tense], "to") {
                continue;
            }
            let verb = jstr::lower(&raw_words[tense + 1]);
            let verb_lemmas = self.verb_lemmas(&verb);
            if verb_lemmas.is_empty() {
                continue;
            }
            let main = &raw_words[..tense];
            let complement = main.iter().any(|word| self.verb_lemmas(&jstr::lower(word)).iter().any(|lemma| is_infinitive_verb(lemma)));
            if complement || is_be_form(&jstr::lower(&main[main.len() - 1])) {
                continue;
            }
            let mut opened = self.purpose_main(&main.join(" "))?;
            let patient = s(&opened.patient).to_string();
            let formula = self.purpose_formula(&verb_lemmas[0], &raw_words[tense + 1..], &patient)?;
            opened.conj.push(format!("(hasPurposeForAgent {} {} {})", s(&opened.event), patient, formula));
            return Some(ParseResult::new(opened.closed(), opened.score, Vec::new()));
        }
        None
    }

    //=======================================
    /// The main clause of a purpose: its event and agent ("X did it": some process).
    ///
    /// * `main_text` - the clause
    ///
    /// Returns the opened clause, or None.
    fn purpose_main(&mut self, main_text: &str) -> Option<Open> {
        if let Some(m) = re("(?i)^(.+?)\\s+(?:did|does|do)\\s+(?:it|that|this|so)$").full_captures(main_text) {
            let subject = m.group(1).to_string();
            let mut opened = self.np_open(&subject)?;
            let who = s(&opened.patient).to_string();
            opened.vars.push("?ACT".to_string());
            opened.conj.push("(instance ?ACT Process)".to_string());
            opened.conj.push(format!("(agent ?ACT {})", who));
            opened.event = Some("?ACT".to_string());
            opened.patient = Some(who);
            opened.score += 4.0;
            return Some(opened);
        }
        let result = self.plain_best(main_text)?;
        let mut opened = open(&result.kif);
        opened.event = self.var_of(&opened, |cls| self.is_process_class(cls));
        opened.patient = self.subject_term(&opened);
        if opened.event.is_none() || opened.patient.is_none() {
            return None;
        }
        opened.score = result.score + 4.0;
        Some(opened)
    }

    //=======================================
    /// The formula a purpose's verb phrase states (a result state for "save", "kill").
    ///
    /// * `lemma` - the verb
    /// * `vp` - the verb phrase's words
    /// * `agent` - the agent
    ///
    /// Returns the formula, or None.
    fn purpose_formula(&mut self, lemma: &str, vp: &[String], agent: &str) -> Option<String> {
        if let Some(state) = result_state(lemma) {
            if vp.len() >= 2 {
                let obj_text = re("[.!]$").replace_all(&vp[1..].join(" "), "");
                let obj = if crate::jre::regex::matches(&obj_text, "(?i)himself|herself|themselves|myself|yourself|itself") {
                    agent.to_string()
                } else {
                    let phrase = self.np_open(&obj_text)?;
                    if !phrase.vars.is_empty() {
                        return None;
                    }
                    s(&phrase.patient).to_string()
                };
                return Some(state.replace("%O", &obj));
            }
        }
        let result = self.plain_best(&format!("{} {}", agent, vp.join(" ")))?;
        let mut inner = open(&result.kif);
        remove_first(&mut inner.vars, agent);
        let prefix = format!("(instance {} ", agent);
        inner.conj.retain(|conjunct| !conjunct.starts_with(&prefix));
        Some(inner.closed())
    }

    // ------------------------------------------------------------------ weather, passive, event order

    //=======================================
    /// Read "It's cold today" as the weather here.
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn weather(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        let (adj, when) = weather_match(raw_words)?;
        let tax = &self.g.taxonomy;
        let attr = self
            .g
            .word_net_senses('a', &adj)
            .iter()
            .find(|sense| !tax.is_class(&sense.term) && (tax.is_instance(&sense.term, "TemperatureAttribute") || tax.is_instance(&sense.term, "WeatherAttribute")))
            .map(|sense| sense.term.clone())?;
        Some(self.situated(raw_words, "here", &attr, &when, 3.0))
    }

    //=======================================
    /// Read "It's cold today" as how the speaker feels.
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn feeling(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        let (adj, when) = weather_match(raw_words)?;
        let form = format!("Feeling{}", jstr::capitalize(&adj));
        if !self.g.taxonomy.is_known(&form) {
            return None;
        }
        Some(self.situated(raw_words, "i", &form, &when, 2.0))
    }

    //=======================================
    /// An attribute of a deictic term, now or at a past time.
    ///
    /// * `raw_words` - the tokens
    /// * `who` - the deictic word
    /// * `attr` - the attribute
    /// * `when` - today, now, tonight, yesterday, or empty
    /// * `bonus` - the score bonus
    ///
    /// Returns the reading.
    fn situated(&mut self, raw_words: &[String], who: &str, attr: &str, when: &str, bonus: f64) -> ParseResult {
        let past = crate::jre::regex::matches(&jstr::lower(&raw_words.join(" ")), ".*\\bwas\\b.*") || when == "yesterday";
        let r = self.deictic(who);
        let atom = format!("(attribute {} {})", r.var, attr);
        self.aliases = HashMap::default();
        let body = if past {
            format!(
                "(exists (?T) (and (instance ?T {}) {} (holdsDuring ?T {})))",
                if when == "yesterday" { "Day" } else { "TimeInterval" },
                if when == "yesterday" { "(exists (?D) (and (instance ?D Day) (during Now ?D) (meetsTemporally ?T ?D)))" } else { "(earlier ?T Now)" },
                atom
            )
        } else if !when.is_empty() || self.tense_mode != TenseMode::Ignore {
            format!("(holdsDuring Now {})", atom)
        } else {
            atom
        };
        let quantified = quantify(&[r], vec![Cond::Atom(body)], false);
        let rendered = self.render(&quantified, &mut JMap::linked(), false, true);
        let kif = self.name_variables(&rendered, &HashSet::default());
        ParseResult::new(kif, 10.0 + bonus, Vec::new())
    }

    //=======================================
    /// Read a passive ("Bill was fired", "The ball was kicked by John") as the active.
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    pub(crate) fn passive(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        for mid in 1..raw_words.len().saturating_sub(1) {
            if !is_be_form(&jstr::lower(&raw_words[mid])) {
                continue;
            }
            let part = jstr::lower(&raw_words[mid + 1]);
            if part.ends_with("ing") || !(part.ends_with("ed") || part.ends_with("en") || part.ends_with('t') || part.ends_with('n')) {
                return None;
            }
            let lemmas = self.verb_lemmas(&part);
            if lemmas.is_empty() || passive_deontic(&part).is_some() {
                return None;
            }
            // "is brown", "is green", "is open": a base form that is also an adjective is not a participle
            if !part.ends_with('t') && lemmas.contains(&part) && !self.g.word_net_senses('a', &part).is_empty() {
                return None;
            }
            // a template that uses the participle as one of its words reads the sentence itself
            self.normalize(&tokenizer::tokenize(&raw_words.join(" ")));
            self.memo = Memo::default();
            self.var_class = HashMap::default();
            let count = self.toks.len();
            for reading in self.template_span(0, count, 0, false).iter() {
                for pos in reading.words.positions() {
                    if self.low[pos] == part {
                        return None;
                    }
                }
            }
            let subject = raw_words[..mid].join(" ");
            let mut rest: Vec<String> = raw_words[mid + 2..].to_vec();
            let mut agent = "?SOMEONE".to_string();
            if let Some(by_pos) = rest.iter().position(|word| jstr::lower(word) == "by") {
                let mut end = by_pos + 1;
                while end < rest.len() && !is_time_preposition(&jstr::lower(&rest[end])) {
                    end += 1;
                }
                agent = rest[by_pos + 1..end].join(" ");
                let mut kept: Vec<String> = rest[..by_pos].to_vec();
                kept.extend(rest[end..].iter().cloned());
                rest = kept;
            }
            let past = jstr::eq_ignore_case(&raw_words[mid], "was") || jstr::eq_ignore_case(&raw_words[mid], "were");
            let verb = if past { part.clone() } else { format!("{}s", lemmas[0]) };
            let text = format!("{} {} {}{}", agent, verb, subject, if rest.is_empty() { String::new() } else { format!(" {}", rest.join(" ")) });
            let result = self.plain_best(&text)?;
            let mut kif = result.kif.clone();
            if agent == "?SOMEONE" {
                let mut opened = open(&kif);
                opened.conj.retain(|conjunct| !conjunct.contains("?SOMEONE"));
                if opened.conj.is_empty() {
                    return None;
                }
                kif = opened.closed();
            }
            return Some(ParseResult::new(kif, result.score + 1.0, result.unknown_terms));
        }
        None
    }

    //=======================================
    /// Read two clauses with "after", "before" or "while": their events in order.
    ///
    /// * `first` - the first clause's words
    /// * `second` - the second clause's words
    /// * `connective` - after, before or while
    ///
    /// Returns the reading, or None.
    pub(crate) fn temporal_order(&mut self, first: &[String], second: &[String], connective: &str) -> Option<ParseResult> {
        let first_subj = self.subject_words(first);
        let second_subj = self.subject_words(second);
        let first_text = resolve_pronouns(first, second_subj.as_deref());
        let second_text = resolve_pronouns(second, first_subj.as_deref());
        let first_results = self.parse(&first_text);
        let second_results = self.parse(&second_text);
        if first_results.is_empty() || second_results.is_empty() {
            return None;
        }
        let mut first_open = open(&first_results[0].kif);
        let mut second_open = open(&second_results[0].kif);
        first_open.event = self.var_of(&first_open, |cls| self.is_process_class(cls));
        second_open.event = self.var_of(&second_open, |cls| self.is_process_class(cls));
        let (first_event, _) = (first_open.event.clone()?, second_open.event.clone()?);
        let mut used: HashSet<String> = first_open.vars.iter().cloned().collect();
        rename_apart(&mut second_open, &mut used);
        // the same named individual in both clauses
        let names = re("^\\(names (\"[^\"]*\") (\\?\\w+)\\)$");
        for cond in second_open.conj.clone() {
            let Some(m) = names.full_captures(&cond) else { continue };
            let (quoted, var) = (m.group(1).to_string(), m.group(2).to_string());
            let same = re(&format!("^\\(names {} (\\?\\w+)\\)$", crate::jre::regex::quote(&quoted)));
            for first_cond in first_open.conj.clone() {
                if let Some(found) = same.full_captures(&first_cond) {
                    let target = found.group(1).to_string();
                    rename_var(&mut second_open, &var, &target);
                    remove_first(&mut second_open.vars, &target);
                }
            }
        }
        let mut all = merge_open(&first_open, &second_open);
        let first_time = format!("(WhenFn {})", first_event);
        let second_time = format!("(WhenFn {})", s(&second_open.event));
        all.conj.push(match connective {
            "after" => format!("(earlier {} {})", second_time, first_time),
            "before" => format!("(earlier {} {})", first_time, second_time),
            _ => format!("(overlapsTemporally {} {})", first_time, second_time),
        });
        let mut unknown = first_results[0].unknown_terms.clone();
        unknown.extend(second_results[0].unknown_terms.iter().cloned());
        Some(ParseResult::new(all.closed(), first_results[0].score + second_results[0].score + 3.0, dedupe(unknown)))
    }

    //=======================================
    /// The subject of a clause: the words before its first verb or form of be.
    ///
    /// * `clause` - the clause's words
    ///
    /// Returns the subject, or None.
    fn subject_words(&self, clause: &[String]) -> Option<String> {
        let mut pos = 0;
        while pos < clause.len() && !is_be_form(&jstr::lower(&clause[pos])) && (pos == 0 || self.verb_lemmas(&jstr::lower(&clause[pos])).is_empty() || jstr::is_upper(jstr::first_char(&clause[pos]))) {
            pos += 1;
        }
        if pos == 0 {
            None
        } else {
            Some(clause[..pos].join(" "))
        }
    }

    //=======================================
    /// Read "S1 because S2": (causesProposition F2 F1), for the two best readings of each.
    ///
    /// * `effect` - S1
    /// * `reason` - S2
    ///
    /// Returns the readings.
    pub(crate) fn because(&mut self, effect: &str, reason: &str) -> Vec<ParseResult> {
        self.inner_depth += 1;
        let effects = self.parse_plain(effect);
        let reasons = self.parse_plain(reason);
        self.inner_depth -= 1;
        let mut out = Vec::new();
        for result in &effects[..effects.len().min(2)] {
            for reason_result in &reasons[..reasons.len().min(2)] {
                let mut unknown = result.unknown_terms.clone();
                unknown.extend(reason_result.unknown_terms.iter().cloned());
                out.push(ParseResult::new(format!("(causesProposition {} {})", reason_result.kif, result.kif), result.score + reason_result.score + 2.0, dedupe(unknown)));
            }
        }
        out
    }
}

//=======================================
/// The owner of a possessive, with a leading article in lower case.
///
/// * `owner` - the owner's words
///
/// Returns the phrase.
fn owner_phrase(owner: &str) -> String {
    let out = jstr::strip(owner);
    if crate::jre::regex::matches(out, "(?i)(the|a|an) .*") {
        return jstr::lower(&out[..1]) + &out[1..];
    }
    out.to_string()
}

//=======================================
/// Where an apposition is: the comma before it and the comma (or end) after it.
///
/// * `terms` - the tokens
///
/// Returns (comma, close), or None.
fn apposition_span(terms: &[String]) -> Option<(usize, usize)> {
    let comma = terms.iter().position(|term| term == ",")?;
    if comma < 1 {
        return None;
    }
    let mut close = comma + 1;
    while close < terms.len() && terms[close] != "," {
        close += 1;
    }
    let np2 = &terms[comma + 1..close];
    if np2.is_empty() || np2.len() > 7 {
        return None;
    }
    let mut poss = false;
    for word in np2 {
        let lower = jstr::lower(word);
        if matches!(
            lower.as_str(),
            "who" | "whom" | "whose" | "which" | "that" | "is" | "are" | "was" | "were" | "and" | "or" | "but" | "when" | "where" | "while" | "if" | "because" | "although" | "though" | "since" | "after" | "before"
        ) {
            return None;
        }
        if word.ends_with("'s") || word.ends_with("s'") {
            poss = true;
        }
    }
    if !is_apposition_start(&jstr::lower(&np2[0])) && !poss {
        return None;
    }
    if close + 1 < terms.len() && matches!(jstr::lower(&terms[close + 1]).as_str(), "and" | "or") {
        return None;
    }
    if close + 1 == terms.len() {
        return None;
    }
    Some((comma, close))
}

//=======================================
/// Whether a word can start an apposition.
///
/// * `word` - the word, lower case
///
/// Returns true if it can.
fn is_apposition_start(word: &str) -> bool {
    matches!(word, "a" | "an" | "the" | "my" | "your" | "his" | "her" | "its" | "our" | "their")
}

//=======================================
/// Where the noun phrase before an apposition may start: each word of a name, or the
/// determiner of a phrase.
///
/// * `terms` - the tokens
/// * `comma` - the position of the comma
///
/// Returns the positions.
fn apposition_starts(terms: &[String], comma: usize) -> Vec<usize> {
    let mut starts = Vec::new();
    let capital = |word: &String| jstr::is_upper(jstr::first_char(word)) && !is_determiner(&jstr::lower(word));
    if capital(&terms[comma - 1]) {
        let mut first = comma - 1;
        while first > 0 && capital(&terms[first - 1]) {
            first -= 1;
        }
        starts.extend(first..comma);
    } else {
        let low = comma.saturating_sub(5);
        for pos in (low..comma).rev() {
            if is_apposition_start(&jstr::lower(&terms[pos])) {
                starts.push(pos);
                break;
            }
        }
    }
    starts
}

//=======================================
/// The predicate of the copula an apposition makes: "the professor's son" -> "the son of
/// the professor", "my brother" -> "the brother of me".
///
/// * `np2_text` - the apposition
///
/// Returns the predicate.
fn apposition_predicate(np2_text: &str) -> String {
    let mut text = np2_text.to_string();
    if let Some(m) = re("^(.*?)(?:'s|s') (.+)$").full_captures(&text) {
        let owner = m.group(1);
        let owner_text = if crate::jre::regex::matches(owner, "(?i)(the|a|an) .*") { jstr::lower(&owner[..1]) + &owner[1..] } else { owner.to_string() };
        let pronoun = object_pronoun(&jstr::lower(&owner_text));
        text = format!("the {} of {}", m.group(2), pronoun.map(str::to_string).unwrap_or(owner_text));
    }
    if let Some(m) = re("(?i)^(my|your|our) (.+)$").full_captures(&text) {
        text = format!("the {} of {}", m.group(2), object_pronoun(&jstr::lower(m.group(1))).unwrap());
    }
    text
}

//=======================================
/// Where the first frequency adverb is.
///
/// * `words` - the tokens
///
/// Returns (position, number of words), or None.
fn find_frequency_adverb(words: &[String]) -> Option<(usize, usize)> {
    for index in 0..words.len() {
        let word = jstr::lower(&words[index]);
        if index + 1 < words.len() && frequency_of(&format!("{} {}", word, jstr::lower(&words[index + 1]))).is_some() {
            return Some((index, 2));
        }
        if frequency_of(&word).is_some() {
            return Some((index, 1));
        }
    }
    None
}

//=======================================
/// The sentence without its frequency adverb (and the comma that set it off).
///
/// * `words` - the tokens
/// * `at` - the adverb's position
/// * `len` - its number of words
///
/// Returns the sentence, or None if too little is left.
fn without_adverb(words: &[String], at: usize, len: usize) -> Option<String> {
    let mut rest: Vec<String> = words.to_vec();
    for _ in 0..len {
        rest.remove(at);
    }
    if at < rest.len() && rest[at] == "," {
        rest.remove(at);
    }
    if at > 0 && at <= rest.len() && rest[at - 1] == "," && (at == rest.len() || rest[at] == "." || rest[at] == "!") {
        rest.remove(at - 1);
    }
    if !rest.is_empty() && at == 0 {
        rest[0] = jstr::capitalize(&rest[0]);
    }
    if rest.len() < 2 {
        return None;
    }
    Some(join_words(&rest))
}

//=======================================
/// The rule giving a thing's purpose: for every member of a kind, or for a particular
/// thing.
///
/// * `cls` - the kind
/// * `thing` - the thing's term
/// * `opened` - the opened noun phrase of a particular thing
/// * `purpose` - the purpose formula
///
/// Returns the reading.
fn purpose_rule(cls: &str, thing: &str, opened: Option<Open>, purpose: &str) -> ParseResult {
    match opened {
        None => ParseResult::new(format!("(=> (instance {} {}) (hasPurpose {} {}))", thing, cls, thing, purpose), 20.0, Vec::new()),
        Some(mut opened) => {
            opened.conj.push(format!("(hasPurpose {} {})", s(&opened.patient), purpose));
            ParseResult::new(opened.closed(), 20.0, Vec::new())
        }
    }
}

//=======================================
/// Drop a vague object ("things", "stuff") at the end of a verb phrase.
///
/// * `words` - the words
fn drop_vague_object(words: &mut Vec<String>) {
    let vague = |word: &str| matches!(jstr::lower(word).as_str(), "things" | "thing" | "stuff" | "something" | "anything" | "objects" | "items" | "materials" | "material");
    while !words.is_empty() && vague(&words[words.len() - 1]) && (words.len() == 1 || is_determiner(&jstr::lower(&words[words.len() - 2]))) {
        words.pop();
    }
    if words.len() == 1 && vague(&words[0]) {
        words.clear();
    }
    if !words.is_empty() && is_determiner(&jstr::lower(&words[words.len() - 1])) {
        words.pop();
    }
}

//=======================================
/// The relation and direction of a gradable adjective.
///
/// * `adj` - the adjective
///
/// Returns (adjective, relation or SIZE, + or -), or None.
pub(crate) fn gradable_of(adj: &str) -> Option<(&'static str, &'static str, &'static str)> {
    const GRADABLE: [(&str, &str, &str); 18] = [
        ("tall", "height", "+"),
        ("short", "height", "-"),
        ("long", "length", "+"),
        ("wide", "width", "+"),
        ("narrow", "width", "-"),
        ("deep", "depth", "+"),
        ("shallow", "depth", "-"),
        ("heavy", "weight", "+"),
        ("light", "weight", "-"),
        ("expensive", "monetaryValue", "+"),
        ("cheap", "monetaryValue", "-"),
        ("costly", "monetaryValue", "+"),
        ("old", "age", "+"),
        ("young", "age", "-"),
        ("big", "SIZE", "+"),
        ("large", "SIZE", "+"),
        ("small", "SIZE", "-"),
        ("little", "SIZE", "-"),
    ];
    GRADABLE.iter().find(|parts| parts.0 == adj).copied()
}

//=======================================
/// The order of the measures ?N1 (the thing described) and ?N2 (what it is compared with)
/// that a gradable adjective asserts.
///
/// * `parts` - the adjective's parts
///
/// Returns the comparison.
fn size_order(parts: (&str, &str, &str)) -> &'static str {
    if parts.2 == "+" {
        "(greaterThan ?N1 ?N2)"
    } else {
        "(greaterThan ?N2 ?N1)"
    }
}

//=======================================
/// The adjective of a comparative ("taller" -> tall).
///
/// * `word` - the comparative
///
/// Returns the adjective, or None.
fn comparative_of(word: &str) -> Option<&'static str> {
    Some(match word {
        "taller" => "tall",
        "shorter" => "short",
        "longer" => "long",
        "wider" => "wide",
        "narrower" => "narrow",
        "deeper" => "deep",
        "heavier" => "heavy",
        "lighter" => "light",
        "cheaper" => "cheap",
        "older" => "old",
        "younger" => "young",
        "bigger" => "big",
        "larger" => "large",
        "smaller" => "small",
        _ => return None,
    })
}

//=======================================
/// The SUMO unit of a unit word.
///
/// * `word` - the word
///
/// Returns the unit, or None.
fn unit_of(word: &str) -> Option<&'static str> {
    Some(match word {
        "foot" | "feet" => "FootLength",
        "inch" | "inches" => "Inch",
        "meter" | "meters" | "metre" | "metres" => "Meter",
        "centimeter" | "centimeters" => "Centimeter",
        "pound" | "pounds" => "PoundMass",
        "kilogram" | "kilograms" | "kg" => "Kilogram",
        "dollar" | "dollars" => "UnitedStatesDollar",
        "year" | "years" => "YearDuration",
        _ => return None,
    })
}

pub(crate) const NUMBER_WORDS: [&str; 13] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];

//=======================================
/// Whether a verb takes an infinitive complement ("allows John to drive").
///
/// * `lemma` - the verb
///
/// Returns true if it does.
fn is_infinitive_verb(lemma: &str) -> bool {
    matches!(
        lemma,
        "allow" | "permit" | "let" | "require" | "forbid" | "oblige" | "force" | "want" | "like" | "love" | "hate" | "prefer" | "wish" | "need" | "ask" | "tell" | "order" | "expect" | "try" | "attempt" | "plan" | "decide" | "hope" | "intend" | "promise" | "agree" | "refuse" | "begin" | "start" | "continue" | "learn" | "teach" | "help" | "enable" | "encourage" | "persuade" | "cause" | "seem" | "appear" | "have" | "ought" | "obliged" | "allowed" | "forbidden" | "required" | "able"
    )
}

//=======================================
/// The state a purpose verb brings about ("save" -> not dead).
///
/// * `lemma` - the verb
///
/// Returns the formula with %O, or None.
fn result_state(lemma: &str) -> Option<&'static str> {
    Some(match lemma {
        "save" | "rescue" => "(not (attribute %O Dead))",
        "kill" => "(attribute %O Dead)",
        "heal" | "cure" => "(attribute %O Healthy)",
        _ => return None,
    })
}

//=======================================
/// Match "It's ADJ [today]".
///
/// * `raw_words` - the tokens
///
/// Returns (adjective, when), or None.
fn weather_match(raw_words: &[String]) -> Option<(String, String)> {
    let text = raw_words.join(" ").replace(" 's", "'s");
    let m = re("(?i)^it\\s*(?:'s|’s|\\s+is|\\s+was)\\s+(\\w+)(?:\\s+(today|now|tonight|yesterday))?\\s*[.!]?$").full_captures(&text)?;
    Some((jstr::lower(m.group(1)), m.get(2).map(jstr::lower).unwrap_or_default()))
}

//=======================================
/// The kind of right or duty of a passive deontic participle ("allowed" -> right).
///
/// * `word` - the participle
///
/// Returns right, obligation or prohibition, or None.
pub(crate) fn passive_deontic(word: &str) -> Option<&'static str> {
    Some(match word {
        "allowed" | "permitted" | "authorized" | "entitled" => "right",
        "required" | "obliged" | "obligated" | "ordered" | "forced" => "obligation",
        "forbidden" | "prohibited" | "banned" => "prohibition",
        _ => return None,
    })
}

//=======================================
/// Replace pronouns of a clause by the other clause's subject.
///
/// * `clause` - the clause's words
/// * `antecedent` - the other subject, if any
///
/// Returns the clause.
fn resolve_pronouns(clause: &[String], antecedent: Option<&str>) -> String {
    clause
        .iter()
        .map(|word| match antecedent {
            Some(antecedent) if matches!(jstr::lower(word).as_str(), "he" | "she" | "him" | "her" | "they" | "them" | "it") => antecedent.to_string(),
            _ => word.clone(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

//=======================================
/// Quantify referents over a body (see [`super::sentence`]).
///
/// * `refs` - the referents
/// * `body` - the body
/// * `negated` - whether it is negated
///
/// Returns the box.
pub(crate) fn quantify(refs: &[RefP], body: Vec<Cond>, negated: bool) -> Bx {
    super::sentence::quantify(refs, body, negated)
}

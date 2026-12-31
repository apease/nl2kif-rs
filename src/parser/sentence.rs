//! The sentence level: connectives (if/then, or, and), clauses from templates, copulas and
//! WordNet verbs, tense and time phrases, quantifier scope, and the case roles of events
//! (from the ProcessTypes sheet when there is one).

use super::clauses::{re, s};
use super::*;
use crate::grammar::WnSense;
use crate::kif_compare::{self, Term as Kif};
use crate::process_types::{Row, Slot};

/// A clause's object choice: recipient and object, with their words.
#[derive(Clone)]
struct ObjChoice {
    rec: Option<TermP>,
    obj: Option<TermP>,
    rec_text: Option<String>,
    obj_text: Option<String>,
}

/// A clause's phrase choice: a preposition and its noun phrase, and maybe a second.
#[derive(Clone)]
struct PpChoice {
    prep: String,
    np: TermP,
    text: String,
    second: Option<(String, TermP, String)>,
}

/// A role assignment of an event's participants, its extra conditions and its bonus.
#[derive(Clone, Debug)]
struct Assign {
    subj_role: Option<String>,
    obj_role: Option<String>,
    rec_role: Option<String>,
    np_role: Option<String>,
    conds: Vec<String>,
    bonus: f64,
}

/// What an event reading's parts share.
struct EventFrame {
    index: usize,
    inner: usize,
    value: usize,
    tense: i32,
    negated: bool,
    process: bool,
    sense: WnSense,
    text: String,
    expr: String,
    subj_text: String,
    verb_desc: String,
    subj: TermP,
    base: f64,
}

/// The participants of an event, with their words, for fitting rows.
struct Participants<'a> {
    proc: &'a str,
    subj: &'a TermP,
    rec: Option<&'a TermP>,
    obj: Option<&'a TermP>,
    prep: Option<&'a str>,
    np: Option<&'a TermP>,
    subj_text: &'a str,
    rec_text: Option<&'a str>,
    obj_text: Option<&'a str>,
    np_text: Option<&'a str>,
}

//=======================================
/// Whether a word is a preposition (with a sheet, any of these may introduce a role).
///
/// * `word` - the word
///
/// Returns true if it is.
pub(crate) fn is_preposition(word: &str) -> bool {
    matches!(word, "to" | "into" | "onto" | "on" | "from" | "off" | "with" | "in" | "at" | "through" | "along" | "across" | "over" | "via" | "by" | "for" | "about" | "against" | "toward" | "towards")
}

//=======================================
/// The frames bit set of WordNet frame numbers.
///
/// * `numbers` - the frames
///
/// Returns the bits.
const fn frames(numbers: &[u32]) -> u64 {
    let mut bits = 0u64;
    let mut index = 0;
    while index < numbers.len() {
        bits |= 1u64 << numbers[index];
        index += 1;
    }
    bits
}

const INTRANSITIVE: u64 = frames(&[1, 2, 3, 4, 6, 7, 12, 13, 22, 23, 27]);
const TRANSITIVE: u64 = frames(&[8, 9, 10, 11, 15, 16, 17, 18, 19, 20, 21, 31]);
const DITRANSITIVE: u64 = frames(&[14]);

//=======================================
/// The prior of a verb sense for a clause shape: an exact mapping counts more; a sense
/// WordNet lists no frame of this shape for counts a third.
///
/// * `sense` - the sense
/// * `shape` - the frames of the clause's shape
///
/// Returns the prior.
fn frame_prior(sense: &WnSense, shape: u64) -> f64 {
    let value = if sense.mark == '=' { sense.prior * 1.25 } else { sense.prior };
    if sense.frames == 0 || (sense.frames & shape) != 0 {
        return value;
    }
    value / 3.0
}

//=======================================
/// Sort sentence readings best first and keep the beam.
///
/// * `items` - the readings
///
/// Returns the beam.
fn beam(mut items: Vec<Sem>) -> Vec<Sem> {
    items.sort_by(|a, b| (-a.score).total_cmp(&(-b.score)));
    items.truncate(BEAM);
    items
}

//=======================================
/// Two lists joined.
///
/// * `first` - the first
/// * `second` - the second
///
/// Returns the list.
fn concat(first: &[String], second: &[String]) -> Vec<String> {
    let mut out = first.to_vec();
    out.extend(second.iter().cloned());
    out
}

//=======================================
/// Two boxes merged.
///
/// * `first` - the first
/// * `other` - the second
///
/// Returns the box.
fn merge_box(first: &Bx, other: &Bx) -> Bx {
    let mut refs = first.refs.clone();
    refs.extend(other.refs.iter().cloned());
    let mut conds = first.conds.clone();
    conds.extend(other.conds.iter().cloned());
    bx(refs, conds)
}

//=======================================
/// The best of some noun phrase readings.
///
/// * `terms` - the readings
/// * `count` - how many
///
/// Returns them.
pub(crate) fn top(terms: &[TermP], count: usize) -> Vec<TermP> {
    let mut list = terms.to_vec();
    list.sort_by(|a, b| (-a.score).total_cmp(&(-b.score)));
    list.truncate(count);
    list
}

//=======================================
/// Every combination of one option from each list.
///
/// * `choices` - the lists
///
/// Returns the combinations.
pub(crate) fn product<T: Clone>(choices: &[Vec<T>]) -> Vec<Vec<T>> {
    let mut out: Vec<Vec<T>> = vec![Vec::new()];
    for options in choices {
        let mut next = Vec::new();
        for partial in &out {
            for option in options {
                let mut list = partial.clone();
                list.push(option.clone());
                next.push(list);
            }
        }
        out = next;
    }
    out
}

//=======================================
/// Quantify referents over a body: presupposed ones outside, the rest in order of
/// position; a negation goes inside the quantifiers and outside the indefinites.
///
/// * `refs` - the referents
/// * `body` - the body
/// * `negated` - whether it is negated
///
/// Returns the box.
pub(crate) fn quantify(refs: &[RefP], body: Vec<Cond>, negated: bool) -> Bx {
    let mut outside = Vec::new();
    let mut scoped = Vec::new();
    let mut seen = HashSet::default();
    for r in refs {
        if seen.insert(r.var.clone()) {
            if r.presupposed() {
                outside.push(r.clone());
            } else {
                scoped.push(r.clone());
            }
        }
    }
    scoped.sort_by_key(|r| r.pos);
    let inner = if !negated {
        scope(&scoped, body)
    } else {
        let (indefinites, quantifiers): (Vec<RefP>, Vec<RefP>) = scoped.into_iter().partition(|r| r.quant == Quant::Exists);
        scope(&quantifiers, vec![Cond::Not(bx(indefinites, body))])
    };
    let mut top = outside;
    top.extend(inner.refs.iter().cloned());
    bx(top, inner.conds.clone())
}

//=======================================
/// Nest referents' quantifiers around a body, the first outermost.
///
/// * `refs` - the referents
/// * `body` - the body
///
/// Returns the box.
pub(crate) fn scope(refs: &[RefP], body: Vec<Cond>) -> Bx {
    if refs.is_empty() {
        return bx(Vec::new(), body);
    }
    let r = refs[0].clone();
    let inner = scope(&refs[1..], body);
    let mut with_r = vec![r.clone()];
    with_r.extend(inner.refs.iter().cloned());
    match r.quant {
        Quant::Every => bx(Vec::new(), vec![Cond::Imp(bx(vec![r], Vec::new()), inner)]),
        Quant::No => bx(Vec::new(), vec![Cond::Not(bx(with_r, inner.conds.clone()))]),
        Quant::Few => bx(Vec::new(), vec![Cond::Few(r, inner)]),
        _ => bx(with_r, inner.conds.clone()),
    }
}

//=======================================
/// Quantify a state's referents with its time: the state holds during the time.
///
/// * `refs` - the referents
/// * `body` - the body
/// * `negated` - whether it is negated
/// * `time_ref` - the time's referent, if any
/// * `time_conds` - the time's conditions
/// * `time_const` - the time term, if not the referent's variable
///
/// Returns the box.
fn quantify_state(refs: &[RefP], body: Vec<Cond>, negated: bool, time_ref: Option<RefP>, time_conds: Vec<Cond>, time_const: Option<String>) -> Bx {
    let mut outside = Vec::new();
    let mut quantifiers = Vec::new();
    let mut indefinites = Vec::new();
    let mut seen = HashSet::default();
    for r in refs {
        if !seen.insert(r.var.clone()) {
            continue;
        }
        if r.presupposed() {
            outside.push(r.clone());
        } else if r.quant == Quant::Exists {
            indefinites.push(r.clone());
        } else {
            quantifiers.push(r.clone());
        }
    }
    quantifiers.sort_by_key(|r| r.pos);
    indefinites.sort_by_key(|r| r.pos);
    let formula = if negated { bx(Vec::new(), vec![Cond::Not(bx(indefinites, body))]) } else { bx(indefinites, body) };
    let mut core = time_conds;
    let time = time_const.unwrap_or_else(|| time_ref.as_ref().map(|r| r.var.clone()).unwrap_or_default());
    core.push(Cond::HoldsDuring(time, formula));
    let mut queue = quantifiers;
    if let Some(time_ref) = time_ref {
        queue.push(time_ref);
    }
    let inner = scope(&queue, core);
    let mut top = outside;
    top.extend(inner.refs.iter().cloned());
    bx(top, inner.conds.clone())
}

//=======================================
/// A date as KIF.
///
/// * `date` - the date
///
/// Returns (DayFn D (MonthFn M (YearFn Y))).
fn day_expr(date: &LocalDateTime) -> String {
    format!("(DayFn {} (MonthFn {} (YearFn {})))", date.day, MONTHS[date.month as usize - 1], date.year)
}

//=======================================
/// A minute as KIF.
///
/// * `time` - the time
///
/// Returns (MinuteFn M (HourFn H DAY)).
fn minute_expr(time: &LocalDateTime) -> String {
    format!("(MinuteFn {} (HourFn {} {}))", time.minute, time.hour, day_expr(time))
}

//=======================================
/// The conditions of a time phrase on a time variable (each conjunct its own).
///
/// * `date` - the time phrase
/// * `var` - the variable
///
/// Returns the conditions.
fn date_conds(date: &DateSpec, var: &str) -> Vec<String> {
    let Some(extra) = &date.extra else { return Vec::new() };
    let item = extra.replace("%T", var);
    if item.starts_with("(and ") {
        if let Ok(Kif::List(items)) = kif_compare::parse(&item) {
            return items[1..].iter().map(kif_compare::str).collect();
        }
    }
    vec![item]
}

//=======================================
/// Whether a word is today, yesterday or tomorrow.
///
/// * `word` - the word
///
/// Returns true if it is.
pub(crate) fn is_relative_day(word: &str) -> bool {
    word == "today" || word == "yesterday" || word == "tomorrow"
}

//=======================================
/// The month a word names ("jan", "sept.").
///
/// * `word` - the word
///
/// Returns 0 to 11, or None.
fn month_index(word: &str) -> Option<usize> {
    let item = word.replace('.', "");
    (0..12).find(|&mid| {
        let name = jstr::lower(MONTHS[mid]);
        name == item || (item.chars().count() == 3 && name.starts_with(&item)) || (mid == 8 && item == "sept")
    })
}

//=======================================
/// The weekday a word names.
///
/// * `word` - the word
///
/// Returns 0 (Monday) to 6, or None.
pub(crate) fn weekday_index(word: &str) -> Option<usize> {
    (0..7).find(|&day| jstr::lower(WEEKDAYS[day]) == word)
}

//=======================================
/// A weekday or a date ("Tuesday", "2026-11-25", "June 5 2026", "5th June 2026").
///
/// * `words` - the words
///
/// Returns the KIF of the day, or none.
fn day_or_weekday(words: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let count = words.len();
    if count == 1 && weekday_index(&words[0]).is_some() {
        out.push(WEEKDAYS[weekday_index(&words[0]).unwrap()].to_string());
    } else if count == 1 && crate::jre::regex::matches(&words[0], "\\d{4}-\\d{1,2}-\\d{1,2}") {
        let fields: Vec<&str> = words[0].split('-').collect();
        let mid: i64 = fields[1].parse().unwrap_or(0);
        if (1..=12).contains(&mid) {
            out.push(format!("(DayFn {} (MonthFn {} (YearFn {})))", fields[2].parse::<i64>().unwrap_or(0), MONTHS[mid as usize - 1], fields[0]));
        }
    } else if count == 3 {
        let year = &words[2];
        let ordinal = "\\d{1,2}(st|nd|rd|th)?";
        let (mut mid, mut day) = (None, None);
        if month_index(&words[0]).is_some() && crate::jre::regex::matches(&words[1], ordinal) {
            mid = month_index(&words[0]);
            day = Some(&words[1]);
        } else if month_index(&words[1]).is_some() && crate::jre::regex::matches(&words[0], ordinal) {
            mid = month_index(&words[1]);
            day = Some(&words[0]);
        }
        if let (Some(mid), Some(day)) = (mid, day) {
            if crate::jre::regex::matches(year, "\\d{3,4}") {
                out.push(format!("(DayFn {} (MonthFn {} (YearFn {})))", re("\\D").replace_all(day, ""), MONTHS[mid], year));
            }
        }
    }
    out
}

//=======================================
/// A time of day ("3:50pm", "3 pm", "noon").
///
/// * `words` - one or two words
///
/// Returns (hour, minute or -1), or None.
fn time_of_day(words: &[String]) -> Option<(i64, i64)> {
    if words.len() == 1 && words[0] == "noon" {
        return Some((12, -1));
    }
    if words.len() == 1 && words[0] == "midnight" {
        return Some((0, -1));
    }
    if words.is_empty() || words.len() > 2 {
        return None;
    }
    let m = re("(\\d{1,2})(?::(\\d{2}))?(am|pm|a\\.m|p\\.m)?").full_captures(&words[0])?;
    if m.get(3).is_some() && words.len() == 2 {
        return None;
    }
    let suffix = match m.get(3) {
        Some(found) => Some(found.replace('.', "")),
        None if words.len() == 2 => Some(words[1].replace('.', "")),
        None => None,
    };
    if words.len() == 2 && suffix.as_deref() != Some("am") && suffix.as_deref() != Some("pm") {
        return None;
    }
    if m.get(2).is_none() && suffix.is_none() {
        return None;
    }
    let mut hour: i64 = m.group(1).parse().ok()?;
    let min: i64 = match m.get(2) {
        Some(found) => found.parse().ok()?,
        None => -1,
    };
    if suffix.as_deref() == Some("pm") && hour < 12 {
        hour += 12;
    }
    if suffix.as_deref() == Some("am") && hour == 12 {
        hour = 0;
    }
    if hour > 23 || min > 59 {
        return None;
    }
    Some((hour, min))
}

//=======================================
/// Whether a verb names its process ("graduate" -> Graduation).
///
/// * `cls` - the process class
/// * `lemma` - the verb
///
/// Returns true if it does.
fn named_after(cls: &str, lemma: &str) -> bool {
    if lemma.chars().count() < 3 {
        return false;
    }
    let stem = if lemma.ends_with('e') { &lemma[..lemma.len() - 1] } else { lemma };
    let cond = jstr::lower(cls);
    cond.starts_with(stem) && cond.chars().count() <= stem.chars().count() + 5 && (cond.ends_with("ing") || cond.ends_with("ion") || cond.ends_with("ment") || cond == lemma)
}

//=======================================
/// The first word of a text, lower case.
///
/// * `text` - the text
///
/// Returns the word.
fn first_word(text: &str) -> String {
    let term = jstr::lower(jstr::trim(text));
    match term.find(' ') {
        Some(space) => term[..space].to_string(),
        None => term,
    }
}

//=======================================
/// A case role atom (causes takes its filler first).
///
/// * `role` - the role
/// * `expr` - the event
/// * `filler` - the filler
///
/// Returns the atom.
fn role_atom(role: Option<&str>, expr: &str, filler: &str) -> String {
    match role {
        Some("causes") => format!("(causes {} {})", filler, expr),
        _ => format!("({} {} {})", role.unwrap_or("null"), expr, filler),
    }
}

//=======================================
/// A slot's role, or a fallback when it names none.
///
/// * `slot` - the slot
/// * `fallback` - the fallback
///
/// Returns the role.
fn slot_role(slot: &Slot, fallback: &str) -> String {
    if slot.role.is_empty() {
        fallback.to_string()
    } else {
        slot.role.clone()
    }
}

//=======================================
/// A row's slots in words.
///
/// * `row` - the row
///
/// Returns the summary.
fn row_summary(row: &Row) -> String {
    format!(
        "subject {}{}{}",
        row.subject,
        if row.object.is_empty() { String::new() } else { format!(", object {}", row.object) },
        if row.indirect.is_empty() { String::new() } else { format!(", {}", row.indirect) }
    )
}

//=======================================
/// The article of a class name.
///
/// * `cls` - the class
///
/// Returns "a" or "an".
fn article(cls: &str) -> &'static str {
    if "AEIOU".contains(jstr::first_char(cls)) {
        "an"
    } else {
        "a"
    }
}

//=======================================
/// Whether a noun phrase is a name of unknown type.
///
/// * `term` - the noun phrase
///
/// Returns true if it is.
fn untyped_name(term: &Term) -> bool {
    term.refs.iter().any(|r| r.var == term.kif && r.cls.is_none())
}

impl Parser {
    //=======================================
    /// Set the tokens of the current sentence: normalized, without a comma before then,
    /// and or or.
    ///
    /// * `input` - the tokens
    pub(crate) fn normalize(&mut self, input: &[String]) {
        let pairs = tokenizer::normalize(input);
        let mut tokens = Vec::new();
        let mut lowered = Vec::new();
        for index in 0..pairs.len() {
            let lower = &pairs[index].1;
            let next = if index + 1 < pairs.len() { pairs[index + 1].1.as_str() } else { "" };
            if lower == "," && (next == "then" || next == "and" || next == "or") {
                continue;
            }
            tokens.push(pairs[index].0.clone());
            lowered.push(lower.clone());
        }
        self.toks = tokens;
        self.low = Rc::new(lowered);
    }

    // ------------------------------------------------------------------ sentence level

    //=======================================
    /// The readings of a span as a sentence: a disjunction, or "if S then S" (also "if S,
    /// S", "when S then S" and "when S, S").
    ///
    /// * `index` - the start
    /// * `end` - the end
    ///
    /// Returns the readings.
    pub(crate) fn sentence(&mut self, index: usize, end: usize) -> Rc<Vec<Sem>> {
        if let Some(found) = self.memo.sem.get(&(0, index, end)) {
            return found.clone();
        }
        let mut out: Vec<Sem> = self.disjunction(index, end).to_vec();
        if end - index >= 4 && matches!(self.low[index].as_str(), "if" | "when") {
            for mark in index + 2..end - 1 {
                if self.low[mark] != "then" && self.low[mark] != "," {
                    continue;
                }
                let left = self.sentence(index + 1, mark);
                for sem in left.iter() {
                    let right = self.sentence(mark + 1, end);
                    for rest in right.iter() {
                        out.push(Sem { bx: bx(Vec::new(), vec![Cond::Imp(sem.bx.clone(), rest.bx.clone())]), score: sem.score + rest.score + 2.0 * CONNECTIVE, unknown: concat(&sem.unknown, &rest.unknown) });
                    }
                }
            }
        }
        let out = Rc::new(beam(out));
        self.memo.sem.insert((0, index, end), out.clone());
        out
    }

    //=======================================
    /// The readings of a span as a disjunction of conjunctions.
    ///
    /// * `index` - the start
    /// * `end` - the end
    ///
    /// Returns the readings.
    fn disjunction(&mut self, index: usize, end: usize) -> Rc<Vec<Sem>> {
        if let Some(found) = self.memo.sem.get(&(1, index, end)) {
            return found.clone();
        }
        let mut out: Vec<Sem> = self.conjunction(index, end).to_vec();
        for mark in index + 1..end.saturating_sub(1) {
            if self.low[mark] != "or" {
                continue;
            }
            let left = self.conjunction(index, mark);
            for sem in left.iter() {
                let right = self.disjunction(mark + 1, end);
                for rest in right.iter() {
                    out.push(Sem { bx: bx(Vec::new(), vec![Cond::Or(sem.bx.clone(), rest.bx.clone())]), score: sem.score + rest.score + CONNECTIVE, unknown: concat(&sem.unknown, &rest.unknown) });
                }
            }
        }
        let out = Rc::new(beam(out));
        self.memo.sem.insert((1, index, end), out.clone());
        out
    }

    //=======================================
    /// The readings of a span as a conjunction of clauses.
    ///
    /// * `index` - the start
    /// * `end` - the end
    ///
    /// Returns the readings.
    fn conjunction(&mut self, index: usize, end: usize) -> Rc<Vec<Sem>> {
        if let Some(found) = self.memo.sem.get(&(2, index, end)) {
            return found.clone();
        }
        let mut out: Vec<Sem> = self.timed_clause(index, end).to_vec();
        for mark in index + 1..end.saturating_sub(1) {
            if self.low[mark] != "and" {
                continue;
            }
            let left = self.timed_clause(index, mark);
            for sem in left.iter() {
                let right = self.conjunction(mark + 1, end);
                for rest in right.iter() {
                    out.push(Sem { bx: merge_box(&sem.bx, &rest.bx), score: sem.score + rest.score + CONNECTIVE, unknown: concat(&sem.unknown, &rest.unknown) });
                }
            }
        }
        let out = Rc::new(beam(out));
        self.memo.sem.insert((2, index, end), out.clone());
        out
    }

    //=======================================
    /// A new clause reading, with a fresh identity.
    ///
    /// Returns the reading.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn csem(&mut self, refs: Vec<RefP>, body: Vec<Cond>, negated: bool, tense: i32, event: Option<String>, tenseless: bool, score: f64, unknown: Vec<String>) -> CSem {
        let id = self.fresh_id();
        CSem { refs, body, negated, tense, event, tenseless, score, unknown, id }
    }

    //=======================================
    /// The readings of a span as a clause without tense: template readings, copulas and
    /// event clauses, the best first.
    ///
    /// * `index` - the start
    /// * `end` - the end
    ///
    /// Returns the readings.
    fn raw_clause(&mut self, index: usize, end: usize) -> Rc<Vec<CSem>> {
        if let Some(found) = self.memo.csem.get(&(index, end)) {
            return found.clone();
        }
        let mut out: Vec<CSem> = Vec::new();
        let mut template_words = BitSet::default();
        let readings = self.template_span(index, end, 0, false);
        for reading in readings.iter() {
            // "approves the bill": the verb stays open for an event reading the sheet vets
            let mut typed = true;
            for (arg, term) in &reading.args {
                if self.process_types.is_some() && self.misfit(&reading.accept.relation, *arg, Some(term)) {
                    typed = false;
                }
            }
            if typed {
                template_words.or(&reading.words);
            }
            let mut refs: Vec<RefP> = Vec::new();
            let mut physical = false;
            for term in reading.args.values() {
                refs.extend(term.refs.iter().cloned());
                physical |= self.possibly_physical(term);
            }
            let args = self.coerce_args(&reading.accept.relation, &reading.args, &mut refs);
            let atom = Cond::Atom(super::render::build(&reading.accept, &args));
            let csem = self.csem(refs, vec![atom], reading.accept.negated, reading.tense, None, !physical, reading.score, reading.unknown.clone());
            out.push(csem);
        }
        self.copula(index, end, &mut out);
        self.finding_clauses(index, end, &mut out);
        self.event_clause(index, end, &template_words, &mut out);
        out.sort_by(|a, b| (-a.score).total_cmp(&(-b.score)));
        out.truncate(BEAM);
        let out = Rc::new(out);
        self.memo.csem.insert((index, end), out.clone());
        out
    }

    //=======================================
    /// The readings of a span as a clause with tense.
    ///
    /// * `index` - the start
    /// * `end` - the end
    ///
    /// Returns the readings.
    fn clause(&mut self, index: usize, end: usize) -> Vec<Sem> {
        let raw = self.raw_clause(index, end);
        raw.iter().map(|sem| self.finish(sem, None)).collect()
    }

    //=======================================
    /// The readings of a span as a clause with tense, and with a time phrase after or
    /// before it.
    ///
    /// * `index` - the start
    /// * `end` - the end
    ///
    /// Returns the readings.
    fn timed_clause(&mut self, index: usize, end: usize) -> Rc<Vec<Sem>> {
        if let Some(found) = self.memo.sem.get(&(3, index, end)) {
            return found.clone();
        }
        let mut out = self.clause(index, end);
        for depth in index + 1..end {
            let word = self.low[depth].clone();
            if !is_time_preposition(&word) && !is_relative_day(&word) && weekday_index(&word).is_none() && !self.is_relative_time(depth, end) {
                continue;
            }
            let specs = self.date_phrase(depth, end);
            for spec in specs.iter() {
                let raw = self.raw_clause(index, depth);
                for sem in raw.iter() {
                    out.push(self.finish(sem, Some(spec)));
                }
            }
        }
        for depth in index + 1..end.saturating_sub(1) {
            let start = if self.low[depth] == "," { depth + 1 } else { depth };
            if start >= end {
                continue;
            }
            let specs = self.date_phrase(index, depth);
            for spec in specs.iter() {
                let raw = self.raw_clause(start, end);
                for sem in raw.iter() {
                    out.push(self.finish(sem, Some(spec)));
                }
            }
        }
        let out = Rc::new(beam(out));
        self.memo.sem.insert((3, index, end), out.clone());
        out
    }

    //=======================================
    /// Whether a noun phrase may be physical (so a state of it may change in time).
    ///
    /// * `term` - the noun phrase
    ///
    /// Returns true if it may.
    pub(crate) fn possibly_physical(&self, term: &Term) -> bool {
        let tax = &self.g.taxonomy;
        if let Some(constant) = &term.constant {
            return !tax.is_known(constant) || tax.is_instance(constant, "Physical");
        }
        if let Some(cls) = &term.var_class {
            return !tax.is_known(cls) || tax.is_subclass(cls, "Physical");
        }
        false
    }

    //=======================================
    /// A clause reading with its tense or time phrase: a process during the time, a state
    /// holding during it.
    ///
    /// * `sem` - the clause reading
    /// * `date` - the time phrase, if any
    ///
    /// Returns the sentence reading.
    fn finish(&mut self, sem: &CSem, date: Option<&DateSpec>) -> Sem {
        let mut refs = sem.refs.clone();
        let mut body = sem.body.clone();
        let score = sem.score + date.map_or(0.0, |d| d.score);
        let time = if sem.tense & 3 == 0 { PRESENT } else { sem.tense & 3 };
        let use_tense = self.tense_mode != TenseMode::Ignore;
        let time_var = match &sem.event {
            Some(event) => format!("?@nt{}", &event[4..]),
            None => format!("?@ntx{:x}", sem.id),
        };
        if let Some(event) = &sem.event {
            let when = format!("(WhenFn {})", event);
            if let Some(date) = date {
                self.var_class.insert(time_var.clone(), "Time".to_string());
                refs.push(Ref::new(&time_var, Some(&date.cls), Quant::Exists, false, 200000, date_conds(date, &time_var)));
                body.push(Cond::Atom(format!("(during {} {})", when, date.term(&time_var))));
            } else if use_tense {
                let name = self.now_term(&mut refs);
                body.push(Cond::Atom(match time {
                    PAST => format!("(earlier {} {})", when, name),
                    FUTURE => format!("(earlier {} {})", name, when),
                    _ => format!("(during {} {})", name, when),
                }));
            }
            return Sem { bx: quantify(&refs, body, sem.negated), score, unknown: sem.unknown.clone() };
        }
        // a state
        if date.is_none() && (!use_tense || (sem.tenseless && time == PRESENT)) {
            return Sem { bx: quantify(&refs, body, sem.negated), score, unknown: sem.unknown.clone() };
        }
        if date.is_none() && time == PRESENT {
            let name = self.now_term(&mut refs);
            return Sem { bx: quantify_state(&refs, body, sem.negated, None, Vec::new(), Some(name)), score, unknown: sem.unknown.clone() };
        }
        self.var_class.insert(time_var.clone(), "Time".to_string());
        let mut conds = Vec::new();
        match date {
            Some(date) => {
                for cond in date_conds(date, &time_var) {
                    conds.push(Cond::Atom(cond));
                }
            }
            None => {
                let name = self.now_term(&mut refs);
                conds.push(Cond::Atom(if time == PAST { format!("(earlier {} {})", time_var, name) } else { format!("(earlier {} {})", name, time_var) }));
            }
        }
        let cls = date.map_or("TimeInterval".to_string(), |d| d.cls.clone());
        let time_ref = Ref::new(&time_var, Some(&cls), Quant::Exists, false, 200000, Vec::new());
        let time_const = date.map(|d| d.term(&time_var));
        Sem { bx: quantify_state(&refs, body, sem.negated, Some(time_ref), conds, time_const), score, unknown: sem.unknown.clone() }
    }

    //=======================================
    /// The term for now: Now, or for clock tense a referent for the current minute.
    ///
    /// * `refs` - the referents, added to
    ///
    /// Returns the term.
    fn now_term(&self, refs: &mut Vec<RefP>) -> String {
        if self.tense_mode != TenseMode::Clock {
            return "Now".to_string();
        }
        let value = "?@NOW";
        refs.push(Ref::new(value, Some(&minute_expr(&self.now)), Quant::Def, false, -2, Vec::new()));
        value.to_string()
    }

    // ------------------------------------------------------------------ time phrases

    //=======================================
    /// Whether a span is "last June" or "next Tuesday".
    ///
    /// * `depth` - the start
    /// * `end` - the end
    ///
    /// Returns true if it is.
    pub(crate) fn is_relative_time(&self, depth: usize, end: usize) -> bool {
        end == depth + 2 && (self.low[depth] == "last" || self.low[depth] == "next") && (month_index(&self.low[depth + 1]).is_some() || weekday_index(&self.low[depth + 1]).is_some())
    }

    //=======================================
    /// The readings of a span as a time phrase.
    ///
    /// * `index` - the start
    /// * `end` - the end
    ///
    /// Returns the time phrases.
    fn date_phrase(&mut self, index: usize, end: usize) -> Rc<Vec<DateSpec>> {
        if let Some(found) = self.memo.date.get(&(index, end)) {
            return found.clone();
        }
        let out = self.date_phrase0(index, end);
        let out = Rc::new(out);
        self.memo.date.insert((index, end), out.clone());
        out
    }

    //=======================================
    /// The readings of a span as a time phrase (not memoized).
    ///
    /// * `index` - the start
    /// * `end` - the end
    ///
    /// Returns the time phrases.
    fn date_phrase0(&mut self, index: usize, end: usize) -> Vec<DateSpec> {
        if end - index == 1 && is_relative_day(&self.low[index]) {
            return vec![self.relative_day(index)];
        }
        if self.is_relative_time(index, end) {
            return vec![self.last_or_next(index)];
        }
        let parts = self.part_of_day_phrase(index, end);
        if !parts.is_empty() {
            return parts;
        }
        let mut out = Vec::new();
        let score = 1.5 * (end - index) as f64;
        let from = if is_time_preposition(&self.low[index]) && end - index >= 2 {
            index + 1
        } else if weekday_index(&self.low[index]).is_some() {
            index
        } else {
            return out;
        };
        for cls in self.date_expr(from, end) {
            match cls.find('|') {
                None => out.push(DateSpec { cls, extra: None, score, wrap: None }),
                Some(bar) => out.push(DateSpec { cls: cls[..bar].to_string(), extra: None, score, wrap: Some(cls[bar + 1..].to_string()) }),
            }
        }
        out
    }

    //=======================================
    /// The readings of a span as a part of a day. "in" takes a part of any day ("in the
    /// morning", "in the early morning", "at night"); "on" takes a part of a particular day,
    /// one a date names ("on the morning of June 8, 2025", "on the evening of the 8th") or
    /// one a description picks out ("on a cold morning"). "on the morning" and "in the
    /// morning of DATE" have no reading. "early" and "late" narrow the time within the part
    /// of the day, so they are read as the part itself.
    ///
    /// * `index` - the start (the preposition)
    /// * `end` - the end
    ///
    /// Returns the time phrases.
    fn part_of_day_phrase(&mut self, index: usize, end: usize) -> Vec<DateSpec> {
        let words: Vec<String> = self.low[index..end].iter().filter(|word| *word != ",").cloned().collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let score = 1.5 * (end - index) as f64;
        let of_day = |func: &str, extra: Option<String>, score: f64| DateSpec { cls: "Day".to_string(), extra, score, wrap: Some(format!("({} %T)", func)) };
        match words.as_slice() {
            // scored as "in the night", over the place readings of WordNet's other nights (Nox)
            ["at", "night"] => return vec![of_day("EveningFn", None, score + 1.5)],
            ["in", "the", part] | ["in", "the", "early" | "late", part] => return part_of_day(part).map(|func| of_day(func, None, score)).into_iter().collect(),
            _ => {}
        }
        if words.len() < 3 || words[0] != "on" {
            return Vec::new();
        }
        if words[1] == "the" && words.len() > 4 && words[3] == "of" {
            let Some(func) = part_of_day(words[2]) else { return Vec::new() };
            let of = index + (1..end - index).find(|&at| self.low[index + at] == "of").unwrap_or(0);
            return self.named_day(of + 1, end).into_iter().map(|cls| DateSpec { cls, extra: None, score, wrap: Some(format!("({} %T)", func)) }).collect();
        }
        let Some(func) = part_of_day(words[words.len() - 1]) else { return Vec::new() };
        if !matches!(words[1], "a" | "an" | "the" | "that" | "one") || (words.len() == 3 && words[1] == "the") || words.len() > 6 {
            return Vec::new();
        }
        let target = format!("({} %T)", func);
        let mut choices = Vec::new();
        for (at, word) in words[2..words.len() - 1].iter().enumerate() {
            if *word == "and" {
                continue;
            }
            let senses = self.attribute_senses('a', word, "attribute", &target, &format!("d{}x{}", index, at));
            if senses.is_empty() {
                return Vec::new();
            }
            choices.push(senses);
        }
        product(&choices)
            .into_iter()
            .map(|combo| {
                let conds: Vec<&str> = combo.iter().map(|(cond, _)| cond.as_str()).collect();
                let extra = match conds.len() {
                    0 => None,
                    1 => Some(conds[0].to_string()),
                    _ => Some(format!("(and {})", conds.join(" "))),
                };
                let priors: f64 = combo.iter().map(|(_, prior)| 1.0 + PRIOR_WEIGHT * prior).sum();
                of_day(func, extra, score + priors)
            })
            .collect()
    }

    //=======================================
    /// The classes of a span naming one day: a date or weekday the other time phrases read,
    /// or a day of a month without its year ("June 8", "the 8th").
    ///
    /// * `begin` - the start
    /// * `until` - the end
    ///
    /// Returns the classes.
    fn named_day(&self, begin: usize, until: usize) -> Vec<String> {
        let mut out: Vec<String> = self.date_expr(begin, until).into_iter().filter(|cls| cls.starts_with("(DayFn ") || weekday_index(&cls.to_lowercase()).is_some()).collect();
        if !out.is_empty() {
            return out;
        }
        let words: Vec<&str> = self.low[begin..until].iter().map(String::as_str).filter(|word| *word != ",").collect();
        let ordinal = |word: &str| -> Option<u32> {
            if !crate::jre::regex::matches(word, "\\d{1,2}(st|nd|rd|th)?") {
                return None;
            }
            re("\\D").replace_all(word, "").parse().ok().filter(|day| (1..=31).contains(day))
        };
        let month_of = |word: &str| month_index(word).map(|mid| MONTHS[mid]);
        let (day, month) = match words.as_slice() {
            ["the", day] => (ordinal(day), Some("Month")),
            ["the", day, "of", month] => (ordinal(day), month_of(month)),
            [first, second] if month_of(first).is_some() => (ordinal(second), month_of(first)),
            [first, second] => (ordinal(first), month_of(second)),
            _ => (None, None),
        };
        if let (Some(day), Some(month)) = (day, month) {
            out.push(format!("(DayFn {} {})", day, month));
        }
        out
    }

    //=======================================
    /// Today, yesterday or tomorrow.
    ///
    /// * `index` - the word's position
    ///
    /// Returns the time phrase.
    fn relative_day(&mut self, index: usize) -> DateSpec {
        let score = 2.5;
        let shift = match self.low[index].as_str() {
            "today" => 0,
            "yesterday" => -1,
            _ => 1,
        };
        if self.tense_mode == TenseMode::Clock {
            return DateSpec { cls: day_expr(&self.now.plus_days(shift)), extra: None, score, wrap: None };
        }
        if shift == 0 {
            return DateSpec { cls: "Day".to_string(), extra: Some("(during Now %T)".to_string()), score, wrap: None };
        }
        let today = format!("?@nday{}", index);
        self.var_class.insert(today.clone(), "Day".to_string());
        let rel = if shift < 0 { format!("(meetsTemporally %T {})", today) } else { format!("(meetsTemporally {} %T)", today) };
        DateSpec { cls: "Day".to_string(), extra: Some(format!("(exists ({}) (and (instance {} Day) (during Now {}) {}))", today, today, today, rel)), score, wrap: None }
    }

    //=======================================
    /// "last June", "next Tuesday": the most recent one before now, or the first after.
    ///
    /// * `index` - the position of last or next
    ///
    /// Returns the time phrase.
    fn last_or_next(&mut self, index: usize) -> DateSpec {
        let last = self.low[index] == "last";
        let month = month_index(&self.low[index + 1]);
        let cls = match month {
            Some(mid) => MONTHS[mid].to_string(),
            None => WEEKDAYS[weekday_index(&self.low[index + 1]).unwrap()].to_string(),
        };
        let score = 3.5;
        if self.tense_mode == TenseMode::Clock {
            let today = self.now;
            if let Some(mid) = month {
                let month_number = mid as u32 + 1;
                let mut year = today.year;
                if last {
                    if month_number >= today.month {
                        year -= 1;
                    }
                } else if month_number <= today.month {
                    year += 1;
                }
                return DateSpec { cls: format!("(MonthFn {} (YearFn {}))", cls, year), extra: None, score, wrap: None };
            }
            let weekday = weekday_index(&self.low[index + 1]).unwrap() as u32 + 1;
            let day = if last { today.previous(weekday) } else { today.next(weekday) };
            return DateSpec { cls: day_expr(&day), extra: None, score, wrap: None };
        }
        let other = format!("?@nother{}", index);
        self.var_class.insert(other.clone(), cls.clone());
        let extra = if last {
            format!("(and (earlier %T Now) (not (exists ({}) (and (instance {} {}) (earlier %T {}) (earlier {} Now)))))", other, other, cls, other, other)
        } else {
            format!("(and (earlier Now %T) (not (exists ({}) (and (instance {} {}) (earlier Now {}) (earlier {} %T)))))", other, other, cls, other, other)
        };
        DateSpec { cls, extra: Some(extra), score, wrap: None }
    }

    //=======================================
    /// The KIF of a time expression: a time of day (on a day), a part of a day, a year, a
    /// month, a weekday or a date. A part of a day comes as "CLASS|WRAP".
    ///
    /// * `begin` - the start
    /// * `until` - the end
    ///
    /// Returns the expressions.
    fn date_expr(&self, begin: usize, until: usize) -> Vec<String> {
        let mut out = Vec::new();
        let words: Vec<String> = self.low[begin..until].iter().filter(|item| *item != ",").cloned().collect();
        let count = words.len();
        if count == 0 {
            return out;
        }
        let on_pos = words.iter().position(|word| word == "on");
        let time_part: &[String] = match on_pos {
            Some(pos) if pos > 0 => &words[..pos],
            _ => &words,
        };
        let hour_minute = time_of_day(time_part);
        if hour_minute.is_none() && on_pos.is_none() {
            for pos in 1..count {
                let values = time_of_day(&words[..pos]);
                let dirs = if values.is_none() { Vec::new() } else { day_or_weekday(&words[pos..]) };
                if !dirs.is_empty() {
                    let (hour, minute) = values.unwrap();
                    let hour_text = format!("(HourFn {} {})", hour, dirs[0]);
                    out.push(if minute < 0 { hour_text } else { format!("(MinuteFn {} {})", minute, hour_text) });
                    return out;
                }
            }
        }
        if count == 2 && weekday_index(&words[0]).is_some() && part_of_day(&words[1]).is_some() {
            out.push(format!("{}|({} %T)", WEEKDAYS[weekday_index(&words[0]).unwrap()], part_of_day(&words[1]).unwrap()));
            return out;
        }
        if let Some((hour, minute)) = hour_minute {
            let mut day_cls = "Day".to_string();
            match on_pos {
                Some(pos) if pos > 0 => {
                    let rest = day_or_weekday(&words[pos + 1..]);
                    if rest.is_empty() {
                        return out;
                    }
                    day_cls = rest[0].clone();
                }
                _ => {
                    if time_part.len() != count {
                        return out;
                    }
                }
            }
            let hour_text = format!("(HourFn {} {})", hour, day_cls);
            out.push(if minute < 0 { hour_text } else { format!("(MinuteFn {} {})", minute, hour_text) });
            return out;
        }
        if count == 1 && crate::jre::regex::matches(&words[0], "\\d{3,4}") {
            out.push(format!("(YearFn {})", words[0]));
            return out;
        }
        if count == 1 && month_index(&words[0]).is_some() {
            out.push(MONTHS[month_index(&words[0]).unwrap()].to_string());
            return out;
        }
        if count == 2 && month_index(&words[0]).is_some() && crate::jre::regex::matches(&words[1], "\\d{3,4}") {
            out.push(format!("(MonthFn {} (YearFn {}))", MONTHS[month_index(&words[0]).unwrap()], words[1]));
            return out;
        }
        out.extend(day_or_weekday(&words));
        out
    }

    // ------------------------------------------------------------------ copulas

    //=======================================
    /// Add the readings of special predicates: "equidistant from X and Y", "ADJ at the
    /// wheel".
    #[allow(clippy::too_many_arguments)]
    fn special_predicate(&mut self, index: usize, point: usize, other: usize, end: usize, negated: bool, tense: i32, out: &mut Vec<CSem>) {
        if self.low[other] == "equidistant" && other + 3 < end && self.low[other + 1] == "from" {
            for begin in other + 3..end - 1 {
                if self.low[begin] != "and" {
                    continue;
                }
                let things = top(&self.read_term(index, point, 0), 2);
                for thing in &things {
                    let firsts = top(&self.read_term(other + 2, begin, 0), 2);
                    for first in &firsts {
                        let seconds = top(&self.read_term(begin + 1, end, 0), 2);
                        for second in &seconds {
                            let mut refs = thing.refs.clone();
                            refs.extend(first.refs.iter().cloned());
                            refs.extend(second.refs.iter().cloned());
                            let first_num = format!("?@nq1x{}", other);
                            let second_num = format!("?@nq2x{}", other);
                            let unit_var = format!("?@nqux{}", other);
                            self.var_class.insert(first_num.clone(), "=N1".to_string());
                            self.var_class.insert(second_num.clone(), "=N2".to_string());
                            self.var_class.insert(unit_var.clone(), "=U".to_string());
                            for value in [&first_num, &second_num, &unit_var] {
                                refs.push(Ref::new(value, None, Quant::Exists, false, 100000 + other as i64, Vec::new()));
                            }
                            let body = vec![
                                Cond::Atom(format!("(distance {} {} (MeasureFn {} {}))", thing.kif, first.kif, first_num, unit_var)),
                                Cond::Atom(format!("(distance {} {} (MeasureFn {} {}))", thing.kif, second.kif, second_num, unit_var)),
                                Cond::Atom(format!("(equal {} {})", first_num, second_num)),
                            ];
                            let mut unknown = thing.unknown.clone();
                            unknown.extend(first.unknown.iter().cloned());
                            unknown.extend(second.unknown.iter().cloned());
                            let csem = self.csem(refs, body, negated, tense, None, false, thing.score + first.score + second.score + 3.0, unknown);
                            out.push(csem);
                        }
                    }
                }
                break;
            }
        }
        if end >= other + 4 && self.low[end - 3] == "at" && self.low[end - 2] == "the" && self.low[end - 1] == "wheel" {
            let g = self.g.clone();
            let tax = &g.taxonomy;
            let adj = self.join(other, end - 3);
            let mut attr = g.word_net_senses('a', &adj).iter().find(|sense| sense.mark == '=' && tax.is_instance(&sense.term, "Attribute")).map(|sense| sense.term.clone());
            if attr.is_none() {
                attr = g.lookup_term(&adj).iter().find(|sym| !tax.is_class(sym) && tax.is_instance(sym, "Attribute")).cloned();
            }
            let Some(attr) = attr else { return };
            let things = top(&self.read_term(index, point, 0), 2);
            for thing in &things {
                let mut refs = thing.refs.clone();
                let driving = format!("?@ndr{}", other);
                self.var_class.insert(driving.clone(), "=DR".to_string());
                refs.push(Ref::new(&driving, Some("Driving"), Quant::Exists, false, 100000 + other as i64, Vec::new()));
                let body = vec![Cond::Atom(format!("(agent {} {})", driving, thing.kif)), Cond::Atom(format!("(attribute {} {})", thing.kif, attr))];
                let csem = self.csem(refs, body, negated, tense, None, false, thing.score + (end - other) as f64 + 2.0, thing.unknown.clone());
                out.push(csem);
            }
        }
    }

    //=======================================
    /// Add the readings of copulas: "X is ADJ", "X is a N", "every N is a M" (subclass),
    /// and the special predicates.
    ///
    /// * `index` - the start
    /// * `end` - the end
    /// * `out` - the readings, added to
    fn copula(&mut self, index: usize, end: usize, out: &mut Vec<CSem>) {
        let mut mark = index + 1;
        while mark + 1 < end && mark < index + 8 {
            let Some((tokens, tense)) = self.be_group(mark, end) else {
                mark += 1;
                continue;
            };
            let mut other = mark + tokens;
            if other >= end {
                mark += 1;
                continue;
            }
            let negated = self.low[other] == "not";
            if negated {
                other += 1;
            }
            if other >= end {
                mark += 1;
                continue;
            }
            self.adjective_predicate(index, mark, other, end, negated, tense, out);
            self.special_predicate(index, mark, other, end, negated, tense, out);
            let article = self.low[other] == "a" || self.low[other] == "an";
            if article {
                other += 1;
            }
            if other >= end || (!article && self.singulars(&self.low[end - 1]).is_empty()) {
                mark += 1;
                continue;
            }
            let words = ((other - mark) + 1) as f64;
            let preds = self.predicate_noun(other, end);
            for pred in &preds {
                let subjects = self.read_term(index, mark, 0);
                for subj in subjects.iter() {
                    let score = words + subj.score + pred.score;
                    let mut unknown = subj.unknown.clone();
                    if let Some(rest) = pred.cls.strip_prefix('+') {
                        unknown.push(rest.to_string());
                    }
                    let cls = pred.cls.strip_prefix('+').unwrap_or(&pred.cls).to_string();
                    let only = if subj.refs.len() == 1 { Some(subj.refs[0].clone()) } else { None };
                    if let Some(only) = &only {
                        if subj.kif == only.var && pred.conds.is_empty() && (only.quant == Quant::Every || only.quant == Quant::No) {
                            let disjoint = negated || only.quant == Quant::No;
                            if negated && only.quant == Quant::No {
                                continue;
                            }
                            let rel = if disjoint { "disjoint" } else { "subclass" };
                            let csem = self.csem(Vec::new(), vec![Cond::Atom(format!("({} {} {})", rel, s(&only.cls), cls))], false, tense, None, true, score + 1.0, unknown);
                            out.push(csem);
                            continue;
                        }
                    }
                    let mut body = Vec::new();
                    let mut refs = subj.refs.clone();
                    // "She is a woman.": the referent's class narrows to Woman, rather than
                    // stating both Human and Woman
                    let narrower = match &only {
                        Some(only) if !negated && !pred.attribute_noun && subj.kif == only.var => only.cls.as_deref().is_some_and(|wider| wider != cls && self.g.taxonomy.is_subclass(&cls, wider)),
                        _ => false,
                    };
                    if narrower {
                        refs = vec![Rc::new(Ref { cls: Some(cls.clone()), ..(*refs[0]).clone() })];
                    } else if !pred.attribute_noun {
                        body.push(Cond::Atom(format!("(instance {} {})", subj.kif, cls)));
                    }
                    for cond in &pred.conds {
                        body.push(Cond::Atom(cond.replace("%V", &subj.kif)));
                    }
                    let physical = self.possibly_physical(subj);
                    let csem = self.csem(refs, body, negated, tense, None, !physical, score + 1.0, unknown);
                    out.push(csem);
                }
            }
            mark += 1;
        }
    }

    //=======================================
    /// A form of be at a position: (tokens, tense).
    ///
    /// * `mark` - the position
    /// * `end` - the end of the span
    ///
    /// Returns the group, or None.
    fn be_group(&self, mark: usize, end: usize) -> Option<(usize, i32)> {
        let word = self.low[mark].as_str();
        if be_present(word) {
            return Some((1, PRESENT));
        }
        if be_past(word) {
            return Some((1, PAST));
        }
        if word == "will" && mark + 1 < end && self.low[mark + 1] == "be" {
            return Some((2, FUTURE));
        }
        None
    }

    //=======================================
    /// Add the readings of "X is ADJ (ADJ ...)".
    #[allow(clippy::too_many_arguments)]
    fn adjective_predicate(&mut self, index: usize, mark: usize, other: usize, end: usize, negated: bool, tense: i32, out: &mut Vec<CSem>) {
        if end - other > 3 {
            return;
        }
        let mut choices = Vec::new();
        for begin in other..end {
            let word = self.low[begin].clone();
            let senses = self.attribute_senses('a', &word, "attribute", "%V", &format!("a{}", begin));
            if senses.is_empty() {
                return;
            }
            choices.push(senses);
        }
        // "walking" after a form of be is first a progressive verb
        let mut participle = 0.0;
        for begin in other..end {
            if self.low[begin].ends_with("ing") && !self.verb_lemmas(&self.low[begin]).is_empty() {
                participle -= 2.0;
            }
        }
        for combo in product(&choices) {
            let subjects = self.read_term(index, mark, 0);
            for subj in subjects.iter() {
                let mut score = ((other - mark) + 1) as f64 + subj.score + participle;
                let mut body = Vec::new();
                for (cond, prior) in &combo {
                    body.push(Cond::Atom(cond.replace("%V", &subj.kif)));
                    score += 1.0 + PRIOR_WEIGHT * prior;
                }
                let physical = self.possibly_physical(subj);
                let csem = self.csem(subj.refs.clone(), body, negated, tense, None, !physical, score, subj.unknown.clone());
                out.push(csem);
            }
        }
    }

    //=======================================
    /// The attribute conditions a word's senses give (the three likeliest): an attribute
    /// instance, or a variable of an attribute class.
    ///
    /// * `pos` - the part of speech (a or r)
    /// * `word` - the word
    /// * `rel` - attribute or manner
    /// * `target` - the thing (or %V)
    /// * `key` - a key for fresh variables
    ///
    /// Returns (condition, prior) pairs.
    pub(crate) fn attribute_senses(&mut self, pos: char, word: &str, rel: &str, target: &str, key: &str) -> Vec<(String, f64)> {
        let g = self.g.clone();
        let tax = &g.taxonomy;
        let mut senses: Vec<WnSense> = g.word_net_senses(pos, word).to_vec();
        senses.sort_by(|a, b| (-a.prior).total_cmp(&(-b.prior)));
        let mut out = Vec::new();
        let mut seen = HashSet::default();
        if pos == 'r' {
            for arg in self.adverb_attributes(word) {
                if seen.insert(arg.clone()) {
                    out.push((format!("({} {} {})", rel, target, arg), 1.0));
                }
            }
        }
        let mut count = 0;
        for sense in &senses {
            let text = &sense.term;
            let instance = tax.is_instance(text, "Attribute") && !tax.is_class(text);
            let cls = !instance && tax.is_class(text) && tax.is_subclass(text, "Attribute");
            if !instance && !cls {
                continue;
            }
            if instance && !seen.insert(text.clone()) {
                continue;
            }
            let cond = if instance {
                format!("({} {} {})", rel, target, text)
            } else {
                let arg = format!("?@na{}x{}", key, count);
                count += 1;
                self.var_class.insert(arg.clone(), "Attribute".to_string());
                format!("(exists ({}) (and (instance {} {}) ({} {} {})))", arg, arg, text, rel, target, arg)
            };
            out.push((if sense.complement() { format!("(not {})", cond) } else { cond }, sense.prior));
            if out.len() == 3 {
                break;
            }
        }
        out
    }

    //=======================================
    /// The classes of a predicate noun ("a mammal"), or an invented one.
    ///
    /// * `other` - the start
    /// * `end` - the end
    ///
    /// Returns the nominals.
    fn predicate_noun(&mut self, other: usize, end: usize) -> Vec<Nominal> {
        let mut out = Vec::new();
        for nom in self.noun_classes(other, end).iter() {
            out.push(Nominal { cls: nom.cls.clone(), score: KNOWN + 0.5 * (end - other) as f64 + nom.score, conds: nom.conds.clone(), attribute_noun: nom.attribute_noun });
        }
        if out.is_empty() && self.allow_unknown_terms && self.inventable(other, end) {
            let cls = self.camel(other, end, true);
            if !cls.is_empty() {
                out.push(nominal(&format!("+{}", cls), -2.0 - 0.75 * (end - other - 1) as f64, Vec::new()));
            }
        }
        out
    }

    // ------------------------------------------------------------------ event clauses (WordNet verbs)

    //=======================================
    /// Add the readings of event clauses: a subject, a verb group, objects, phrases and a
    /// trailing adverb, for each verb sense.
    ///
    /// * `index` - the start
    /// * `end` - the end
    /// * `template_words` - the tokens templates matched as their own words
    /// * `out` - the readings, added to
    fn event_clause(&mut self, index: usize, end: usize, template_words: &BitSet, out: &mut Vec<CSem>) {
        let g = self.g.clone();
        if !g.lookup_term(&self.join(index, end)).is_empty() {
            return;
        }
        for mark in index + 1..end {
            for (value, negated, tense) in self.verb_groups(mark, end) {
                if value >= end || is_be(&self.low[value]) || is_function_word(&self.low[value]) {
                    continue;
                }
                if template_words.get(value) {
                    continue;
                }
                if value == mark && !g.lookup_term(&self.join(value - 1, value + 1)).is_empty() {
                    continue;
                }
                let mut subjects: Option<Rc<Vec<TermP>>> = None;
                let mut seen = HashSet::default();
                for (sense, v_end, source) in self.verb_senses(value, end) {
                    let text = sense.term.clone();
                    if !seen.insert(format!("{}@{}", text, v_end)) {
                        continue;
                    }
                    let tax = &g.taxonomy;
                    let process = tax.is_subclass(&text, "Process") && tax.is_class(&text);
                    if subjects.is_none() {
                        subjects = Some(self.read_term(index, mark, 0));
                    }
                    let list = subjects.clone().unwrap();
                    if list.is_empty() {
                        break;
                    }
                    let verb_text = self.toks[mark..v_end + 1].join(" ");
                    for subj in list.iter() {
                        self.event_rest(index, end, mark, value, v_end, negated, tense, &sense, process, subj, &format!("{}\" ({})", verb_text, source), out);
                    }
                }
            }
        }
    }

    //=======================================
    /// The senses of a verb: its WordNet senses that are processes or relations (and a
    /// preferred process WordNet does not list), and its verb forms in the ProcessTypes
    /// sheet.
    ///
    /// * `value` - the verb's position
    /// * `end` - the end of the clause
    ///
    /// Returns (sense, the verb group's last position, source) triples.
    fn verb_senses(&mut self, value: usize, end: usize) -> Vec<(WnSense, usize, String)> {
        let g = self.g.clone();
        let tax = &g.taxonomy;
        let mut out = Vec::new();
        let word = self.low[value].clone();
        for lemma in self.verb_lemmas(&word) {
            let mut senses: Vec<WnSense> = g.word_net_senses('v', &lemma).to_vec();
            if !senses.is_empty() {
                for sym in g.lookup_term(&lemma) {
                    let prior_value = g.prior(&lemma, sym);
                    if prior_value <= 1.0 || !tax.is_class(sym) || !tax.is_subclass(sym, "Process") {
                        continue;
                    }
                    if !senses.iter().any(|sense| sense.term == *sym) {
                        senses.push(WnSense::new(sym, '=', prior_value));
                    }
                }
            }
            senses.sort_by(|a, b| (-a.prior).total_cmp(&(-b.prior)));
            let mut used = 0;
            for sense in &senses {
                if sense.complement() {
                    continue;
                }
                let text = &sense.term;
                let process = tax.is_subclass(text, "Process") && tax.is_class(text);
                let relation = jstr::is_lower(jstr::first_char(text)) && tax.is_instance(text, "Relation") && text != "instance" && text != "equal";
                if !process && !relation {
                    continue;
                }
                used += 1;
                if used > 4 {
                    break;
                }
                let mut sense = sense.clone();
                if process && named_after(text, &lemma) && sense.prior < 0.9 {
                    sense = WnSense { term: text.clone(), mark: sense.mark, prior: 0.9, frames: sense.frames };
                }
                let preferred = g.prior(&lemma, text);
                if preferred > sense.prior && preferred > 1.0 {
                    sense = WnSense { term: text.clone(), mark: sense.mark, prior: preferred, frames: sense.frames };
                }
                out.push((sense, value, format!("WordNet sense of \"{}\"", lemma)));
            }
        }
        if self.process_types.is_some() {
            let idx = self.sheet_verb_index();
            let mut forms = self.verb_candidates(&word);
            if !forms.contains(&word) {
                forms.push(word.clone());
            }
            for lemma in &forms {
                let Some(pairs) = idx.get(lemma) else { continue };
                for (proc, particle_text) in pairs {
                    let particles: Vec<&str> = if particle_text.is_empty() { Vec::new() } else { particle_text.split(' ').filter(|p| !p.is_empty()).collect() };
                    let mut pos = value + 1;
                    let mut accepted = true;
                    for particle in &particles {
                        if pos >= end || self.low[pos] != *particle {
                            accepted = false;
                            break;
                        }
                        pos += 1;
                    }
                    if !accepted {
                        continue;
                    }
                    let mut prior: f64 = 0.1;
                    for sense in g.word_net_senses('v', lemma) {
                        if sense.term == *proc {
                            prior = prior.max(sense.prior);
                        }
                    }
                    if named_after(proc, lemma) {
                        prior = prior.max(0.9);
                    }
                    out.push((WnSense::new(proc, '=', prior), pos - 1, format!("ProcessTypes verb form of {}", proc)));
                }
            }
        }
        out
    }

    //=======================================
    /// The sheet's verb forms by lemma: (process, particles) pairs.
    ///
    /// Returns the index.
    fn sheet_verb_index(&mut self) -> Rc<HashMap<String, Vec<(String, String)>>> {
        if let Some(index) = &self.sheet_verbs {
            return index.clone();
        }
        let g = self.g.clone();
        let tax = &g.taxonomy;
        let sheet = self.process_types.clone().unwrap();
        let mut verbs: HashMap<String, Vec<(String, String)>> = HashMap::default();
        let mut seen = HashSet::default();
        for (proc, rows) in sheet.all().iter() {
            if !tax.is_class(proc) || !tax.is_subclass(proc, "Process") {
                continue;
            }
            for row in rows {
                let mut words = tokenizer::tokenize_lower(&row.verb_form);
                let helper = tokenizer::tokenize_lower(&row.helper);
                if !helper.is_empty() && (words.is_empty() || words[0] != helper[0]) {
                    let mut elems = helper.clone();
                    elems.extend(words);
                    words = elems;
                }
                if words.is_empty() || words[0] == "it" || words.len() > 4 {
                    continue;
                }
                let first = words[0].clone();
                let mut particles: Vec<String> = words[1..].to_vec();
                for prep in [first_word(&row.indirect.prep), first_word(&row.object.prep)] {
                    if !particles.is_empty() && particles[particles.len() - 1] == prep {
                        particles.pop();
                    }
                }
                let lemma = self
                    .verb_candidates(&first)
                    .into_iter()
                    .find(|cond| !g.word_net_senses('v', cond).is_empty())
                    .unwrap_or_else(|| if first.ends_with('s') && first.chars().count() > 3 { first[..first.len() - 1].to_string() } else { first.clone() });
                let key = format!("{}|{}|{}", lemma, proc, particles.join(" "));
                if seen.insert(key) {
                    verbs.entry(lemma).or_default().push((proc.clone(), particles.join(" ")));
                }
            }
        }
        let verbs = Rc::new(verbs);
        self.sheet_verbs = Some(verbs.clone());
        verbs
    }

    //=======================================
    /// The verb groups at a position: (verb position, negated, tense) for "doesn't",
    /// "didn't", "will (not/be)", progressive be, or a finite verb.
    ///
    /// * `mark` - the position
    /// * `end` - the end of the clause
    ///
    /// Returns the groups.
    fn verb_groups(&self, mark: usize, end: usize) -> Vec<(usize, bool, i32)> {
        let mut out = Vec::new();
        let word = self.low[mark].as_str();
        let next = mark + 1 < end;
        match word {
            "doesn't" => {
                if next {
                    out.push((mark + 1, true, PRESENT));
                }
                return out;
            }
            "didn't" => {
                if next {
                    out.push((mark + 1, true, PAST));
                }
                return out;
            }
            "will" => {
                if next && self.low[mark + 1] == "not" && mark + 2 < end {
                    out.push((mark + 2, true, FUTURE));
                } else if next && self.low[mark + 1] == "be" && mark + 2 < end {
                    let neg = self.low[mark + 2] == "not";
                    let value = mark + 2 + usize::from(neg);
                    if value < end && self.low[value].ends_with("ing") {
                        out.push((value, neg, FUTURE | PROGRESSIVE));
                    }
                } else if next {
                    out.push((mark + 1, false, FUTURE));
                }
                return out;
            }
            _ => {}
        }
        if be_present(word) || be_past(word) {
            let tense = (if be_past(word) { PAST } else { PRESENT }) | PROGRESSIVE;
            let neg = next && self.low[mark + 1] == "not";
            let value = mark + 1 + usize::from(neg);
            if value < end && self.low[value].ends_with("ing") {
                out.push((value, neg, tense));
            }
            return out;
        }
        if word.ends_with("ing") {
            return out;
        }
        out.push((mark, false, if self.is_past_form(word) { PAST } else { PRESENT }));
        out
    }

    //=======================================
    /// Whether a word is a past verb form.
    ///
    /// * `word` - the word
    ///
    /// Returns true if it is.
    pub(crate) fn is_past_form(&self, word: &str) -> bool {
        if word.ends_with("ing") || (word.ends_with('s') && !word.ends_with("ss")) {
            return false;
        }
        if word.ends_with("ed") {
            return true;
        }
        self.g.exception_bases('v', word).iter().any(|base| base != word)
    }

    //=======================================
    /// Add the event readings of a subject and verb: each object and phrase choice, with
    /// and without a trailing manner adverb.
    #[allow(clippy::too_many_arguments)]
    fn event_rest(&mut self, index: usize, inner: usize, mark: usize, value: usize, v_end: usize, negated: bool, tense: i32, sense: &WnSense, process: bool, subj: &TermP, verb_desc: &str, out: &mut Vec<CSem>) {
        let expr = format!("?@ne{}", value);
        let subj = self.as_instance(Some(subj)).unwrap();
        self.var_class.insert(expr.clone(), self.toks[value].clone());
        let base = subj.score + (v_end - mark) as f64 + 1.0 - EVENT_PENALTY;
        let frame = EventFrame { index, inner, value, tense, negated, process, sense: sense.clone(), text: sense.term.clone(), expr: expr.clone(), subj_text: self.words(index, mark), verb_desc: verb_desc.to_string(), subj, base };
        // trailing adverb (optional)
        let mut advs: Vec<Option<(String, f64)>> = vec![None];
        if process && inner - 1 > v_end {
            let word = self.low[inner - 1].clone();
            let args = self.attribute_senses('r', &word, "manner", &expr, &format!("r{}", inner - 1));
            advs.extend(args.into_iter().map(Some));
        }
        for adv in &advs {
            let c_end = if adv.is_none() { inner } else { inner - 1 };
            let adv_score = match adv {
                None => 0.0,
                Some((_, prior)) => 1.0 + PRIOR_WEIGHT * prior,
            };
            for other in v_end + 1..=c_end {
                let has_obj = other > v_end + 1;
                let Some(objs) = self.object_choices(v_end, other, process) else { continue };
                if objs.is_empty() {
                    continue;
                }
                let pps = self.phrase_choices(other, c_end, process);
                if pps.is_empty() {
                    continue;
                }
                if !process && (!has_obj || other != c_end || adv.is_some()) {
                    continue;
                }
                for pair in &objs {
                    for pp in &pps {
                        self.add_event_readings(&frame, adv.as_ref(), adv_score, pair, pp.as_ref(), out);
                    }
                }
            }
        }
    }

    //=======================================
    /// The object choices after a verb: none, one object, or a recipient and an object.
    ///
    /// * `v_end` - the verb group's last position
    /// * `other` - where the objects end
    /// * `process` - whether the verb names a process
    ///
    /// Returns the choices, or None where the words are a time or a phrase.
    fn object_choices(&mut self, v_end: usize, other: usize, process: bool) -> Option<Vec<ObjChoice>> {
        let mut objs = Vec::new();
        if other == v_end + 1 {
            objs.push(ObjChoice { rec: None, obj: None, rec_text: None, obj_text: None });
            return Some(objs);
        }
        if other == v_end + 2 && is_relative_day(&self.low[v_end + 1]) {
            return None;
        }
        if other == v_end + 3 && self.is_relative_time(v_end + 1, other) {
            return None;
        }
        if is_preposition(&self.low[v_end + 1]) {
            return None;
        }
        let objects = self.read_term(v_end + 1, other, 0);
        for object in objects.iter() {
            if !self.is_relation_name(Some(object)) {
                objs.push(ObjChoice { rec: None, obj: Some(object.clone()), rec_text: None, obj_text: Some(self.words(v_end + 1, other)) });
            }
        }
        if process {
            for row in v_end + 2..other {
                if !self.full_noun_phrase_start(row) {
                    continue;
                }
                let recs = self.read_term(v_end + 1, row, 0);
                for rec in recs.iter() {
                    let objects = self.read_term(row, other, 0);
                    for object in objects.iter() {
                        objs.push(ObjChoice { rec: Some(rec.clone()), obj: Some(object.clone()), rec_text: Some(self.words(v_end + 1, row)), obj_text: Some(self.words(row, other)) });
                    }
                }
            }
        }
        Some(objs)
    }

    //=======================================
    /// The phrase choices after the objects: nothing, PREP NP, or two phrases.
    ///
    /// * `other` - where the phrases start
    /// * `c_end` - where they end
    /// * `process` - whether the verb names a process
    ///
    /// Returns the choices (None for nothing).
    fn phrase_choices(&mut self, other: usize, c_end: usize, process: bool) -> Vec<Option<PpChoice>> {
        let mut pps = Vec::new();
        if other == c_end {
            pps.push(None);
            return pps;
        }
        if !process {
            return pps;
        }
        let mut prep = self.low[other].clone();
        let mut np_start = other + 1;
        if prep == "out" && other + 1 < c_end && self.low[other + 1] == "of" {
            prep = "out of".to_string();
            np_start = other + 2;
        }
        let known = if self.process_types.is_some() { is_preposition(&prep) || prep == "out of" } else { preposition_role(&prep).is_some() };
        if known && np_start < c_end {
            let nps = self.read_term(np_start, c_end, 0);
            for np in nps.iter() {
                if !self.is_relation_name(Some(np)) {
                    pps.push(Some(PpChoice { prep: prep.clone(), np: np.clone(), text: self.words(np_start, c_end), second: None }));
                }
            }
        }
        // a second phrase: "through the field to the house"
        if known && self.process_types.is_some() {
            let mut row = np_start + 1;
            while row + 1 < c_end {
                if !is_preposition(&self.low[row]) {
                    row += 1;
                    continue;
                }
                let firsts = top(&self.read_term(np_start, row, 0), 2);
                for np1 in &firsts {
                    let seconds = top(&self.read_term(row + 1, c_end, 0), 2);
                    for np2 in &seconds {
                        if !self.is_relation_name(Some(np1)) && !self.is_relation_name(Some(np2)) && !self.is_time(np2) && !self.is_time(np1) {
                            pps.push(Some(PpChoice {
                                prep: prep.clone(),
                                np: np1.clone(),
                                text: self.words(np_start, row),
                                second: Some((self.low[row].clone(), np2.clone(), self.words(row + 1, c_end))),
                            }));
                        }
                    }
                }
                row += 1;
            }
        }
        pps
    }

    //=======================================
    /// Add the event readings of one object choice and one phrase choice: a relation's
    /// atom, or the process's roles by the sheet or by default.
    fn add_event_readings(&mut self, frame: &EventFrame, adv: Option<&(String, f64)>, adv_score: f64, pair: &ObjChoice, pp: Option<&PpChoice>, out: &mut Vec<CSem>) {
        let rec = self.as_instance(pair.rec.as_ref());
        let obj = self.as_instance(pair.obj.as_ref());
        if !frame.process && rec.is_some() {
            return;
        }
        let subj = frame.subj.clone();
        let mut refs = subj.refs.clone();
        if let Some(rec) = &rec {
            refs.extend(rec.refs.iter().cloned());
        }
        if let Some(obj) = &obj {
            refs.extend(obj.refs.iter().cloned());
        }
        let np = pp.and_then(|pp| self.as_instance(Some(&pp.np)));
        let prep = pp.map(|pp| pp.prep.clone());
        if let Some(np) = &np {
            refs.extend(np.refs.iter().cloned());
        }
        let np2 = pp.and_then(|pp| pp.second.as_ref()).and_then(|second| self.as_instance(Some(&second.1)));
        let prep2 = np2.as_ref().map(|_| pp.unwrap().second.as_ref().unwrap().0.clone());
        if let Some(np2) = &np2 {
            refs.extend(np2.refs.iter().cloned());
        }
        let shape = if rec.is_some() {
            DITRANSITIVE
        } else if obj.is_some() {
            TRANSITIVE
        } else {
            INTRANSITIVE
        };
        let score = frame.base
            + adv_score
            + obj.as_ref().map_or(0.0, |o| o.score)
            + np.as_ref().map_or(0.0, |n| 1.0 + n.score)
            + np2.as_ref().map_or(0.0, |n| 1.0 + n.score)
            + rec.as_ref().map_or(0.0, |r| r.score)
            + PRIOR_WEIGHT * frame_prior(&frame.sense, shape);
        let mut unknown = subj.unknown.clone();
        for part in [&rec, &obj, &np].into_iter().flatten() {
            unknown.extend(part.unknown.iter().cloned());
        }
        let text = frame.text.clone();
        let expr = frame.expr.clone();
        if !frame.process {
            let fit = (self.fit(&text, 1, Some(&subj)) + self.fit(&text, 2, obj.as_ref())) as f64;
            let obj_kif = obj.as_ref().map_or("null".to_string(), |o| o.kif.clone());
            let atom = Cond::Atom(format!("({} {} {})", text, subj.kif, obj_kif));
            let physical = self.possibly_physical(&subj) || obj.as_ref().is_some_and(|o| self.possibly_physical(o));
            let csem = self.csem(refs, vec![atom], frame.negated, frame.tense, None, !physical, score + fit, unknown);
            out.push(csem);
            return;
        }
        refs.push(Ref::new(&expr, Some(&text), Quant::Exists, false, 100000 + frame.value as i64, Vec::new()));
        let clause_text = self.words(frame.index, frame.inner);
        let mut assigns = None;
        if self.process_types.is_some() {
            let parts = Participants {
                proc: &text,
                subj: &subj,
                rec: rec.as_ref(),
                obj: obj.as_ref(),
                prep: prep.as_deref(),
                np: np.as_ref(),
                subj_text: &frame.subj_text,
                rec_text: pair.rec_text.as_deref(),
                obj_text: pair.obj_text.as_deref(),
                np_text: pp.map(|pp| pp.text.as_str()),
            };
            assigns = self.assign_roles(&parts, &frame.verb_desc, &clause_text, score);
        }
        let assigns = assigns.unwrap_or_else(|| self.default_assigns(&text, obj.as_ref(), rec.as_ref(), prep.as_deref(), np.as_ref()));
        for first in &assigns {
            if let Some(assign) = self.second_phrase(first, &expr, &text, prep.as_deref(), np2.as_ref(), prep2.as_deref()) {
                let csem = self.event_reading(&assign, &expr, &text, &subj, rec.as_ref(), obj.as_ref(), np.as_ref(), adv, refs.clone(), frame.negated, frame.tense, score, unknown.clone());
                out.push(csem);
            }
        }
    }

    //=======================================
    /// The default roles of an event without a sheet: the subject as agent, experiencer or
    /// patient, the object as patient, the recipient as destination, the phrase by its
    /// preposition.
    fn default_assigns(&self, text: &str, obj: Option<&TermP>, rec: Option<&TermP>, prep: Option<&str>, np: Option<&TermP>) -> Vec<Assign> {
        let mut out = Vec::new();
        for (role, bonus) in SUBJECT_ROLES {
            if obj.is_some() && role == "patient" {
                continue;
            }
            let np_role = np.and_then(|np| prep.and_then(preposition_role).map(str::to_string).or_else(|| self.general_rule(prep, np, text).map(str::to_string)));
            if np.is_some() && np_role.is_none() {
                continue;
            }
            out.push(Assign {
                subj_role: Some(role.to_string()),
                obj_role: obj.map(|_| "patient".to_string()),
                rec_role: rec.map(|_| "destination".to_string()),
                np_role,
                conds: Vec::new(),
                bonus,
            });
        }
        out
    }

    //=======================================
    /// A class constant as an indefinite instance of the class (for an event's
    /// participants).
    ///
    /// * `term` - the noun phrase, if any
    ///
    /// Returns the noun phrase, changed or not.
    pub(crate) fn as_instance(&mut self, term: Option<&TermP>) -> Option<TermP> {
        let term = term?;
        let Some(constant) = &term.constant else { return Some(term.clone()) };
        if term.kif != *constant || !self.g.taxonomy.is_class(constant) {
            return Some(term.clone());
        }
        let var = format!("?@ni{}", constant);
        self.var_class.insert(var.clone(), constant.clone());
        let hash = crate::jre::jmap::string_hash(constant);
        let r = Ref::new(&var, Some(constant), Quant::Exists, false, 50000 + (hash % 10000).abs() as i64, Vec::new());
        let mut refs = term.refs.clone();
        refs.push(r);
        Some(term7(&var, term.score, term.unknown.clone(), refs, None, Some(constant), None))
    }

    //=======================================
    /// Add a second phrase's role to an assignment; "through" a place without motion to
    /// or from is where it happens.
    fn second_phrase(&self, assign: &Assign, expr: &str, proc: &str, prep: Option<&str>, np2: Option<&TermP>, prep2: Option<&str>) -> Option<Assign> {
        let mut second_role = None;
        if let Some(np2) = np2 {
            second_role = Some(self.general_rule(prep2, np2, proc)?);
        }
        let mut np_role = assign.np_role.clone();
        let goes = second_role == Some("destination") || second_role == Some("origin");
        if prep == Some("through") && np_role.as_deref() == Some("path") && !goes {
            np_role = Some("located".to_string());
        }
        if np2.is_none() && np_role == assign.np_role {
            return Some(assign.clone());
        }
        let mut conds = assign.conds.clone();
        if let Some(np2) = np2 {
            conds.push(role_atom(second_role, expr, &np2.kif));
        }
        Some(Assign { np_role, conds, ..assign.clone() })
    }

    //=======================================
    /// An event reading: the role atoms of its participants, with the fit of each.
    #[allow(clippy::too_many_arguments)]
    fn event_reading(&mut self, assign: &Assign, expr: &str, text: &str, subj: &TermP, rec: Option<&TermP>, obj: Option<&TermP>, np: Option<&TermP>, adv: Option<&(String, f64)>, refs: Vec<RefP>, negated: bool, tense: i32, score: f64, unknown: Vec<String>) -> CSem {
        let mut body = Vec::new();
        let mut fit = assign.bonus;
        body.push(Cond::Atom(role_atom(assign.subj_role.as_deref(), expr, &subj.kif)));
        fit += self.role_fit(assign.subj_role.as_deref(), text, Some(subj));
        if let Some(obj) = obj {
            body.push(Cond::Atom(role_atom(assign.obj_role.as_deref(), expr, &obj.kif)));
            fit += self.role_fit(assign.obj_role.as_deref(), text, Some(obj));
        }
        if let Some(rec) = rec {
            body.push(Cond::Atom(role_atom(assign.rec_role.as_deref(), expr, &rec.kif)));
            fit += self.role_fit(assign.rec_role.as_deref(), text, Some(rec));
        }
        if let Some(np) = np {
            body.push(Cond::Atom(role_atom(assign.np_role.as_deref(), expr, &np.kif)));
            fit += self.role_fit(assign.np_role.as_deref(), text, Some(np));
        }
        for cond in &assign.conds {
            body.push(Cond::Atom(cond.clone()));
        }
        if let Some((cond, _)) = adv {
            body.push(Cond::Atom(cond.clone()));
        }
        self.csem(refs, body, negated, tense, Some(expr.to_string()), false, score + fit, unknown)
    }

    //=======================================
    /// The roles of an event by the sheet's rows for its process (or the nearest
    /// superclass with rows). Side effect: notes rejections and accepted processes.
    ///
    /// * `parts` - the participants
    /// * `verb_desc` - the verb and the source of its sense
    /// * `clause_text` - the clause's words
    /// * `score` - the reading's score
    ///
    /// Returns the accepted assignments, or None without rows.
    fn assign_roles(&mut self, parts: &Participants, verb_desc: &str, clause_text: &str, score: f64) -> Option<Vec<Assign>> {
        let g = self.g.clone();
        let sheet = self.process_types.clone().unwrap();
        let gov = sheet.governing(parts.proc, &g.taxonomy)?;
        if parts.np.is_some_and(|np| self.is_time(np)) {
            return Some(Vec::new());
        }
        let mut accepted = Vec::new();
        let mut reasons = Vec::new();
        for row in sheet.rows_of(&gov) {
            let mut why = Vec::new();
            let assign = self.fit_row(&row, parts, &mut why);
            if why.is_empty() {
                accepted.push(assign);
            } else {
                reasons.push(format!("line {} ({}): {}", row.line, row_summary(&row), why.join("; ")));
            }
        }
        let key = format!("{}|{}", clause_text, parts.proc);
        if !accepted.is_empty() {
            let entry = self.accepted_processes.entry(key).or_insert(score);
            if score > *entry {
                *entry = score;
            }
        } else {
            self.note_rejection(&key, parts.proc, &gov, verb_desc, clause_text, score, &reasons);
        }
        Some(accepted)
    }

    //=======================================
    /// Fit the participants to a row.
    ///
    /// * `row` - the row
    /// * `parts` - the participants
    /// * `why` - the reasons it does not fit, added to
    ///
    /// Returns the assignment (meaningful when there are no reasons).
    fn fit_row(&self, row: &Row, parts: &Participants, why: &mut Vec<String>) -> Assign {
        let mut conds = Vec::new();
        let mut bonus = 0.0;
        let proc = parts.proc;
        let subj_slot = &row.subject;
        let mut subj_role = subj_slot.role.clone();
        if subj_slot.cls.is_empty() {
            why.push("the row has no subject".to_string());
        } else {
            self.check(parts.subj, subj_slot, "subject", parts.subj_text, why, &mut conds);
        }
        if subj_role.is_empty() {
            subj_role = if self.is_a(parts.subj, "AutonomousAgent") { "agent".to_string() } else { "patient".to_string() };
        }
        let (obj_role, rec_role) = self.object_roles(row, parts, why, &mut conds, &mut bonus);
        let np_role = self.phrase_role(row, parts, why, &mut conds, &mut bonus);
        Assign {
            subj_role: self.fit_role(Some(subj_role), proc),
            obj_role: self.fit_role(obj_role, proc),
            rec_role: self.fit_role(rec_role, proc),
            np_role: self.fit_role(np_role, proc),
            conds,
            bonus,
        }
    }

    //=======================================
    /// The roles of the object and recipient by a row.
    ///
    /// Returns (object role, recipient role).
    fn object_roles(&self, row: &Row, parts: &Participants, why: &mut Vec<String>, conds: &mut Vec<String>, bonus: &mut f64) -> (Option<String>, Option<String>) {
        let mut obj_role = None;
        let mut rec_role = None;
        let obj_slot = &row.object;
        let ind_slot = &row.indirect;
        let obj_text = parts.obj_text.unwrap_or("null");
        let rec_text = parts.rec_text.unwrap_or("null");
        match (parts.obj, parts.rec) {
            (Some(obj), None) => {
                if obj_slot.is_empty() {
                    why.push(format!("the row takes no object, but \"{}\" is one", obj_text));
                } else if !obj_slot.prep.is_empty() {
                    why.push(format!("its object is introduced by \"{}\", not direct", obj_slot.prep));
                } else if self.check(obj, obj_slot, "object", obj_text, why, conds) {
                    obj_role = Some(slot_role(obj_slot, "patient"));
                    *bonus += 0.5;
                }
            }
            (Some(obj), Some(rec)) => {
                let ind_prep = first_word(&ind_slot.prep);
                if !ind_slot.is_empty() && (ind_prep == "to" || ind_prep == "for") && !obj_slot.is_empty() && obj_slot.prep.is_empty() {
                    let rec_ok = self.check(rec, ind_slot, "recipient", rec_text, why, conds);
                    let obj_ok = self.check(obj, obj_slot, "object", obj_text, why, conds);
                    if rec_ok && obj_ok {
                        rec_role = Some(slot_role(ind_slot, "destination"));
                        obj_role = Some(slot_role(obj_slot, "patient"));
                        *bonus += 1.0;
                    }
                } else if !obj_slot.is_empty() && (obj_slot.role == "destination" || obj_slot.role == "serviceRecipient") {
                    if self.check(rec, obj_slot, "recipient", rec_text, why, conds) {
                        rec_role = Some(obj_slot.role.clone());
                        obj_role = Some("patient".to_string());
                        *bonus += 0.5;
                    }
                } else if obj_slot.is_empty() {
                    why.push(format!("the row takes no object, but \"{}\" and \"{}\" would be two", rec_text, obj_text));
                } else {
                    why.push(format!("the row names no recipient (no \"to\" or \"for\" phrase) for \"{}\"", rec_text));
                }
            }
            _ => {}
        }
        (obj_role, rec_role)
    }

    //=======================================
    /// The role of the phrase by a row: a slot with its preposition, or the general rule.
    ///
    /// Returns the role, or None.
    fn phrase_role(&self, row: &Row, parts: &Participants, why: &mut Vec<String>, conds: &mut Vec<String>, bonus: &mut f64) -> Option<String> {
        let np = parts.np?;
        let prep = parts.prep.unwrap_or("null");
        let np_text = parts.np_text.unwrap_or("null");
        let proc = parts.proc;
        if self.is_time(np) {
            why.push(format!("\"{} {}\" is a time, which is when the process happens, not one of its case roles", prep, np_text));
            return None;
        }
        let obj_slot = &row.object;
        let ind_slot = &row.indirect;
        let matched = if !ind_slot.is_empty() && first_word(&ind_slot.prep) == prep {
            Some(ind_slot)
        } else if parts.obj.is_none() && !obj_slot.is_empty() && first_word(&obj_slot.prep) == prep {
            Some(obj_slot)
        } else {
            None
        };
        if let Some(slot) = matched {
            if !self.check(np, slot, &format!("\"{}\" phrase", prep), np_text, why, conds) {
                return None;
            }
            *bonus += 0.5;
            return Some(slot_role(slot, self.general_rule(parts.prep, np, proc).unwrap_or("patient")));
        }
        let np_role = self.general_rule(parts.prep, np, proc);
        if np_role.is_none() {
            why.push(format!("the row has no \"{}\" phrase, and no general preposition rule places \"{} {}\" in {}", prep, prep, np_text, proc));
        }
        np_role.map(str::to_string)
    }

    //=======================================
    /// Note why the sheet rejected a process for some words (the likeliest reading only).
    #[allow(clippy::too_many_arguments)]
    fn note_rejection(&mut self, key: &str, proc: &str, gov: &str, verb_desc: &str, clause_text: &str, score: f64, reasons: &[String]) {
        if let Some((prev, _)) = self.pending_rejections.get(key) {
            if *prev >= score {
                return;
            }
        }
        let mut builder = format!("\"{}\": rejected {} for \"{} -- ", clause_text, proc, verb_desc);
        if gov != proc {
            builder.push_str(&format!("using the rows of its superclass {} -- ", gov));
        }
        builder.push_str(&if reasons.len() == 1 { "the only row does not fit: ".to_string() } else { format!("no row of {} fits: ", reasons.len()) });
        builder.push_str(&reasons[..reasons.len().min(4)].join(" | "));
        if reasons.len() > 4 {
            builder.push_str(&format!(" | and {} more rows", reasons.len() - 4));
        }
        self.pending_rejections.insert(key.to_string(), (score, builder));
    }

    //=======================================
    /// A role the process can have: one whose domain the process is not under becomes
    /// patient (agent stays).
    ///
    /// * `role` - the role
    /// * `proc` - the process
    ///
    /// Returns the role.
    fn fit_role(&self, role: Option<String>, proc: &str) -> Option<String> {
        let role = role?;
        if role == "causes" {
            return Some(role);
        }
        let tax = &self.g.taxonomy;
        let Some(domain) = tax.domain(&role, 1) else { return Some(role) };
        if !tax.is_known(&domain) || tax.is_subclass(proc, &domain) || proc == domain {
            return Some(role);
        }
        if role == "agent" {
            Some(role)
        } else {
            Some("patient".to_string())
        }
    }

    //=======================================
    /// Check a participant against a slot's class. Side effect: adds the reason it does
    /// not fit, or the slot's conditions.
    ///
    /// Returns true if it fits.
    fn check(&self, term: &TermP, slot: &Slot, position: &str, text: &str, why: &mut Vec<String>, conds: &mut Vec<String>) -> bool {
        let tax = &self.g.taxonomy;
        let cls = &slot.cls;
        if !cls.is_empty() && (tax.is_known(cls) || cls == "Entity") {
            let mut what = None;
            if let Some(constant) = term.constant.as_ref().filter(|c| tax.is_known(c)) {
                if !(tax.is_instance(constant, cls) || (tax.is_class(constant) && tax.is_subclass(constant, cls))) {
                    what = Some(constant.clone());
                }
            } else if let Some(var_class) = term.var_class.as_ref().filter(|c| tax.is_known(c)) {
                if !tax.is_subclass(var_class, cls) && !tax.is_subclass(cls, var_class) {
                    what = Some(format!("a {}", var_class));
                }
            } else if term.class_under.as_ref().is_some_and(|c| tax.is_known(c)) {
                what = Some("a class".to_string());
            }
            if let Some(what) = what {
                why.push(format!("the {} \"{}\" is {}, not {} {}", position, text, re("^a ([AEIOU])").replace_first(&what, "an $1"), article(cls), cls));
                return false;
            }
        }
        if !slot.attr.is_empty() {
            conds.push(format!("(attribute {} {})", term.kif, slot.attr));
        }
        if untyped_name(term) && !cls.is_empty() && cls != "Entity" {
            conds.push(format!("(instance {} {})", term.kif, cls));
        }
        true
    }

    //=======================================
    /// Whether a noun phrase misfits a relation's argument (or is an attributed Object
    /// where the argument is not one).
    ///
    /// * `rel` - the relation
    /// * `count` - the argument number
    /// * `term` - the noun phrase
    ///
    /// Returns true if it misfits.
    pub(crate) fn misfit(&self, rel: &str, count: usize, term: Option<&TermP>) -> bool {
        let flags = self.fit(rel, count, term);
        if flags < 0 {
            return true;
        }
        let Some(term) = term else { return false };
        if flags > 0 {
            return false;
        }
        let tax = &self.g.taxonomy;
        for r in &term.refs {
            if r.var == term.kif && r.cls.as_deref() == Some("Object") {
                if let Some(domain) = tax.domain(rel, count) {
                    if domain != "Object" && !tax.is_subclass("Object", &domain) && r.conds.iter().any(|cond| cond.starts_with("(attribute ")) {
                        return true;
                    }
                }
            }
        }
        false
    }

    //=======================================
    /// Whether a noun phrase is a time.
    ///
    /// * `term` - the noun phrase
    ///
    /// Returns true if it is.
    pub(crate) fn is_time(&self, term: &Term) -> bool {
        let tax = &self.g.taxonomy;
        if let Some(constant) = term.constant.as_ref().filter(|c| tax.is_known(c)) {
            return tax.is_instance(constant, "TimePosition") || (tax.is_class(constant) && tax.is_subclass(constant, "TimePosition"));
        }
        term.var_class.as_ref().is_some_and(|c| tax.is_known(c) && tax.is_subclass(c, "TimePosition"))
    }

    //=======================================
    /// Whether a noun phrase is an attribute.
    ///
    /// * `term` - the noun phrase
    ///
    /// Returns true if it is.
    fn is_attribute_filler(&self, term: &Term) -> bool {
        let tax = &self.g.taxonomy;
        if let Some(constant) = term.constant.as_ref().filter(|c| tax.is_known(c)) {
            return !tax.is_class(constant) && tax.is_instance(constant, "Attribute");
        }
        term.var_class.as_ref().is_some_and(|c| tax.is_known(c) && tax.is_subclass(c, "Attribute"))
    }

    //=======================================
    /// Whether a noun phrase is the name of a relation.
    ///
    /// * `term` - the noun phrase, if any
    ///
    /// Returns true if it is.
    pub(crate) fn is_relation_name(&self, term: Option<&TermP>) -> bool {
        let Some(term) = term else { return false };
        let tax = &self.g.taxonomy;
        match &term.constant {
            Some(constant) => term.kif == *constant && tax.is_known(constant) && jstr::is_lower(jstr::first_char(constant)) && tax.is_instance(constant, "Relation"),
            None => false,
        }
    }

    //=======================================
    /// Whether a noun phrase is of a class.
    ///
    /// * `term` - the noun phrase
    /// * `cls` - the class
    ///
    /// Returns true if it is.
    pub(crate) fn is_a(&self, term: &Term, cls: &str) -> bool {
        let tax = &self.g.taxonomy;
        if let Some(constant) = term.constant.as_ref().filter(|c| tax.is_known(c)) {
            return tax.is_instance(constant, cls);
        }
        if let Some(var_class) = term.var_class.as_ref().filter(|c| tax.is_known(c)) {
            return tax.is_subclass(var_class, cls);
        }
        false
    }

    //=======================================
    /// The role a preposition's phrase has in a process, by general rules.
    ///
    /// * `prep` - the preposition, if any
    /// * `np` - the phrase's noun phrase
    /// * `proc` - the process
    ///
    /// Returns the role, or None.
    fn general_rule(&self, prep: Option<&str>, np: &Term, proc: &str) -> Option<&'static str> {
        let prep = prep?;
        let tax = &self.g.taxonomy;
        let agent = self.is_a(np, "AutonomousAgent");
        let motion = tax.is_subclass(proc, "Motion");
        let exchange = tax.is_subclass(proc, "ChangeOfPossession") || tax.is_subclass(proc, "Transfer") || tax.is_subclass(proc, "Communication");
        match prep {
            "with" => {
                if agent {
                    if tax.is_subclass(proc, "IntentionalProcess") || motion {
                        Some("agent")
                    } else {
                        None
                    }
                } else if self.is_attribute_filler(np) {
                    Some("manner")
                } else {
                    Some("instrument")
                }
            }
            "in" | "at" => Some("eventLocated"),
            "on" => Some(if motion { "destination" } else { "eventLocated" }),
            "to" => (motion || exchange).then_some("destination"),
            "toward" | "towards" => Some("destination"),
            "into" | "onto" => motion.then_some("destination"),
            "from" | "off" | "out of" => (motion || exchange).then_some("origin"),
            "through" | "along" | "across" | "over" | "via" => motion.then_some("path"),
            "by" => {
                if agent {
                    Some("agent")
                } else if self.is_a(np, "TransportationDevice") {
                    Some("instrument")
                } else {
                    None
                }
            }
            "for" => {
                if !agent {
                    None
                } else if tax.is_subclass(proc, "ServiceProcess") {
                    Some("serviceRecipient")
                } else {
                    Some("benefits")
                }
            }
            "about" => (tax.is_subclass(proc, "Communication") || tax.is_subclass(proc, "PsychologicalProcess")).then_some("refers"),
            "against" => tax.is_subclass(proc, "Contest").then_some("contestParticipant"),
            _ => None,
        }
    }

    //=======================================
    /// The original words of a span.
    ///
    /// * `begin` - the start
    /// * `until` - the end
    ///
    /// Returns them joined.
    pub(crate) fn words(&self, begin: usize, until: usize) -> String {
        self.toks[begin..until].join(" ")
    }

    //=======================================
    /// Whether a full noun phrase may start at a position (a determiner, a name, a number).
    ///
    /// * `row` - the position
    ///
    /// Returns true if one may.
    fn full_noun_phrase_start(&self, row: usize) -> bool {
        let word = &self.low[row];
        is_determiner(word) || possessive_of(word).is_some() || deictic_of(word).is_some() || crate::jre::regex::matches(word, NUMBER) || jstr::is_upper(jstr::first_char(&self.toks[row])) || self.toks[row].starts_with('?')
    }

    //=======================================
    /// The fit of a role to a process and a filler: the process side only counts against.
    ///
    /// * `role` - the role
    /// * `process` - the process
    /// * `filler` - the filler
    ///
    /// Returns the fit.
    fn role_fit(&self, role: Option<&str>, process: &str, filler: Option<&TermP>) -> f64 {
        let role = role.unwrap_or("null");
        (self.g.taxonomy.fit(role, 1, None, Some(process), None).min(0) + self.fit(role, 2, filler)) as f64
    }

    //=======================================
    /// The fit of a noun phrase to a relation's argument.
    ///
    /// * `rel` - the relation
    /// * `count` - the argument number
    /// * `term` - the noun phrase, if any
    ///
    /// Returns the fit (0 for none).
    pub(crate) fn fit(&self, rel: &str, count: usize, term: Option<&TermP>) -> i32 {
        match term {
            None => 0,
            Some(term) => self.g.taxonomy.fit(rel, count, term.constant.as_deref(), term.var_class.as_deref(), term.class_under.as_deref()),
        }
    }

    //=======================================
    /// The verb lemmas of a word that WordNet has.
    ///
    /// * `word` - the word
    ///
    /// Returns them.
    pub(crate) fn verb_lemmas(&self, word: &str) -> Vec<String> {
        self.verb_candidates(word).into_iter().filter(|cond| !self.g.word_net_senses('v', cond).is_empty()).collect()
    }

    //=======================================
    /// The possible lemmas of a verb form, by exceptions and suffixes.
    ///
    /// * `word` - the word
    ///
    /// Returns them, without repeats.
    pub(crate) fn verb_candidates(&self, word: &str) -> Vec<String> {
        let mut cands: Vec<String> = Vec::new();
        let mut add = |item: String| {
            if !cands.contains(&item) {
                cands.push(item);
            }
        };
        add(word.to_string());
        for base in self.g.exception_bases('v', word) {
            add(base.clone());
        }
        let count = word.chars().count();
        let cut = |n: usize| -> &str {
            let mut end = word.len();
            for _ in 0..n {
                end = word[..end].char_indices().last().map_or(0, |(i, _)| i);
            }
            &word[..end]
        };
        if word.ends_with("ies") && count > 4 {
            add(format!("{}y", cut(3)));
        }
        if word.ends_with("es") && count > 3 {
            add(cut(2).to_string());
        }
        if word.ends_with('s') && count > 2 {
            add(cut(1).to_string());
        }
        if word.ends_with("ied") && count > 4 {
            add(format!("{}y", cut(3)));
        }
        for suffix in ["ed", "ing"] {
            let min = if suffix == "ed" { 3 } else { 4 };
            if word.ends_with(suffix) && count > min {
                let stem = cut(suffix.len());
                add(stem.to_string());
                add(format!("{}e", stem));
                let chars: Vec<char> = stem.chars().collect();
                if chars.len() > 2 && chars[chars.len() - 1] == chars[chars.len() - 2] {
                    add(chars[..chars.len() - 1].iter().collect());
                }
            }
        }
        cands
    }

    //=======================================
    /// Coerce a template's arguments: a process class where a formula belongs becomes an
    /// existential; an indefinite where a subclass belongs becomes its class.
    ///
    /// * `rel` - the relation
    /// * `args` - the arguments
    /// * `refs` - the referents (an indefinite made a class is removed)
    ///
    /// Returns the arguments.
    fn coerce_args(&mut self, rel: &str, args: &BTreeMap<usize, TermP>, refs: &mut Vec<RefP>) -> BTreeMap<usize, TermP> {
        let mut out: Option<BTreeMap<usize, TermP>> = None;
        let g = self.g.clone();
        let tax = &g.taxonomy;
        for (&count, arg) in args {
            let term_ref = arg;
            let dom = tax.domain(rel, count);
            let sub = tax.domain_subclass(rel, count);
            let mut repl = None;
            if dom.as_deref() == Some("Formula") && term_ref.constant.as_ref().is_some_and(|c| tax.is_class(c) && tax.is_subclass(c, "Process")) {
                let constant = term_ref.constant.clone().unwrap();
                let value = format!("?@nf{}{}", count, constant);
                self.var_class.insert(value.clone(), constant.clone());
                repl = Some(term(&format!("(exists ({}) (instance {} {}))", value, value, constant), term_ref.score, term_ref.unknown.clone(), term_ref.refs.clone(), None, None));
            } else if sub.is_some() && term_ref.constant.is_none() && term_ref.var_class.is_some() && term_ref.refs.len() == 1 && term_ref.refs[0].var == term_ref.kif && term_ref.refs[0].quant == Quant::Exists && term_ref.refs[0].conds.is_empty() {
                let target = term_ref.refs[0].clone();
                if let Some(pos) = refs.iter().position(|r| **r == *target) {
                    refs.remove(pos);
                }
                let cls = term_ref.var_class.clone().unwrap();
                repl = Some(term7(&cls, term_ref.score, term_ref.unknown.clone(), Vec::new(), Some(&cls), None, Some(&cls)));
            }
            if let Some(repl) = repl {
                out.get_or_insert_with(|| args.clone()).insert(count, repl);
            }
        }
        out.unwrap_or_else(|| args.clone())
    }
}

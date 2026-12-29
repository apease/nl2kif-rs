//! Clinical findings of a person or animal: "X has F", "X is/was/felt ADJ", "X VERBed",
//! "X lost (her) N" and "X takes DRUG". A finding SUMO defines as an instance of
//! BiologicalAttribute (Fever, Syncope, Confusion) is `(attribute X F)`; one it defines as a
//! class of BiologicalProcess (Headache, Coughing) is an instance of the class whose
//! `experiencer` is X ([`crate::taxonomy::Taxonomy::is_finding`]). A finding ruled out
//! ("She had no fever.", "She denies chest pain.", "She is afebrile.") is the negation of
//! that formula, with the bearer outside the negation.
use super::sentence::top;
use super::*;
use crate::grammar::ABSENCE;

/// What a finding reading scores above its bearer's reading and the clause's words, so that
/// it outranks the general readings of "have" (Damaging, possesses, propertyAmenity), of
/// adjectives (some DiseaseOrSyndrome) and of verbs (some Process).
const FINDING_BONUS: f64 = 3.0;

/// What a finding SUMO defines as an instance (Rash, a ClinicalFinding) scores above a class
/// of process the same phrase names (SkinEruption), which is less specific.
const INSTANCE_BONUS: f64 = 0.25;

/// Whether a word negates its clause.
///
/// * `word` - the word, in lower case
///
/// Returns true for not, no, never, nor, without and the contractions with n't.
fn is_negation(word: &str) -> bool {
    matches!(word, "not" | "no" | "never" | "nor" | "without") || word.ends_with("n't")
}

/// What a finding read with its body site ("pain in her abdomen") scores above one without:
/// it explains the place phrase more specifically than a reading of "have" with a place.
const SITE_BONUS: f64 = 1.0;

/// Sentence adverbs that may stand between a subject and its verb, and are dropped ("She
/// also has a fever.").
const SENTENCE_ADVERBS: [&str; 9] = ["also", "still", "again", "then", "later", "subsequently", "initially", "now", "currently"];

/// Possessives and articles that may come before the object of "lost" ("lost her appetite").
const LOST_DETERMINERS: [&str; 8] = ["her", "his", "their", "my", "your", "its", "the", "some"];

/// A member of a list of findings: the finding, the position of its last word, its prior.
type Member = (String, usize, f64);

/// One finding of a reading: the symbol, the position of its last word, whether it is ruled
/// out, and its body site (a class of AnatomicalStructure and the position of its word).
#[derive(Clone)]
struct Item {
    sym: String,
    at: usize,
    ruled_out: bool,
    site: Option<(String, usize)>,
}

/// A duration: the number, the unit (DayDuration) and the position of the unit's word.
#[derive(Clone)]
struct Duration {
    number: String,
    unit: String,
    at: usize,
}

/// A reading of an object that names findings: the findings, whether one of them holds
/// rather than all, a duration, and the mean prior of the findings' phrases.
struct ObjectReading {
    items: Vec<Item>,
    disjunction: bool,
    duration: Option<Duration>,
    prior: f64,
}

impl Parser {
    //=======================================
    /// Add the readings of a span as a clinical finding of its subject.
    ///
    /// * `index` - the start
    /// * `end` - the end
    /// * `out` - the readings, added to
    pub(crate) fn finding_clauses(&mut self, index: usize, end: usize, out: &mut Vec<CSem>) {
        if end < index + 2 {
            return;
        }
        let negations = (index..end).filter(|&i| is_negation(&self.low[i])).count();
        if negations > 1 {
            return;
        }
        for mark in index + 1..end {
            if negations == 1 {
                self.ruled_out(index, mark, end, out);
                continue;
            }
            let word = self.low[mark].clone();
            let next = self.low.get(mark + 1).cloned().unwrap_or_default();
            match word.as_str() {
                "has" | "have" if next == "had" => self.have_finding(index, mark, mark + 2, end, PAST, false, out),
                "has" | "have" => self.have_finding(index, mark, mark + 1, end, PRESENT, false, out),
                "had" => self.have_finding(index, mark, mark + 1, end, PAST, false, out),
                "feel" | "feels" => self.adjective_finding(index, mark, mark + 1, end, PRESENT, false, out),
                "felt" => self.adjective_finding(index, mark, mark + 1, end, PAST, false, out),
                _ => {
                    if be_present(&word) {
                        self.adjective_finding(index, mark, mark + 1, end, PRESENT, false, out);
                    } else if be_past(&word) {
                        self.adjective_finding(index, mark, mark + 1, end, PAST, false, out);
                    }
                }
            }
            let lemmas = self.verb_lemmas(&word);
            let tense = if self.is_past_form(&word) { PAST } else { PRESENT };
            if mark + 1 == end {
                self.verb_finding(index, mark, &lemmas, tense, out);
            } else if lemmas.iter().any(|lemma| lemma == "lose") {
                self.lost_finding(index, mark, end, tense, out);
            } else if lemmas.iter().any(|lemma| lemma == "take") {
                self.taking_drug(index, mark, end, tense, out);
            } else if lemmas.iter().any(|lemma| lemma == "deny") {
                self.denied_finding(index, mark, end, tense, out);
            } else if (next == "with" && lemmas.iter().any(|lemma| lemma == "present")) || (next == "of" && lemmas.iter().any(|lemma| lemma == "complain")) {
                // "presented with F", "complained of F": F of the subject
                self.have_finding(index, mark, mark + 2, end, tense, false, out);
            } else if (be_present(&word) || be_past(&word)) && next == "admitted" && self.low.get(mark + 2).map(String::as_str) == Some("with") {
                // "was admitted with F"
                self.have_finding(index, mark, mark + 3, end, tense, false, out);
            }
        }
    }

    //=======================================
    /// Add the readings of a clause with one negation word that rules a finding out: "X
    /// does not (doesn't, did not, didn't) have F", "X has (had) no F", "X has F without G",
    /// "X is (was, feels, felt) not ADJ", "X is (was) negative for F".
    ///
    /// * `index` - the start
    /// * `mark` - the position of the verb
    /// * `end` - the end
    /// * `out` - the readings, added to
    fn ruled_out(&mut self, index: usize, mark: usize, end: usize, out: &mut Vec<CSem>) {
        let word = self.low[mark].clone();
        let next = |k: usize| self.low.get(mark + k).filter(|_| mark + k < end).cloned().unwrap_or_default();
        let aux_tense = match word.as_str() {
            "does" | "do" | "doesn't" | "don't" => Some(PRESENT),
            "did" | "didn't" => Some(PAST),
            _ => None,
        };
        if let Some(tense) = aux_tense {
            if matches!(word.as_str(), "does" | "do" | "did") && next(1) == "not" && next(2) == "have" {
                self.have_finding(index, mark, mark + 3, end, tense, true, out);
            } else if word.ends_with("n't") && next(1) == "have" {
                self.have_finding(index, mark, mark + 2, end, tense, true, out);
            }
            return;
        }
        let tense = if word == "had" || be_past(&word) || word == "felt" { PAST } else { PRESENT };
        if matches!(word.as_str(), "has" | "have" | "had") {
            if next(1) == "no" {
                self.have_finding(index, mark, mark + 2, end, tense, true, out);
            } else {
                // "X has F without G": the without is in the object
                self.have_finding(index, mark, mark + 1, end, tense, false, out);
            }
        } else if (be_present(&word) || be_past(&word) || matches!(word.as_str(), "feel" | "feels" | "felt")) && next(1) == "not" {
            self.adjective_finding(index, mark, mark + 2, end, tense, true, out);
        }
    }

    //=======================================
    /// The readings of a subject that can bear a finding: an organism, or a term whose class
    /// is a class of organisms (a person, "the patient"; not "it", an Object).
    ///
    /// * `index` - the start
    /// * `mark` - the end
    ///
    /// Returns the best two such readings, as instances.
    fn bearers(&mut self, index: usize, mark: usize) -> Vec<TermP> {
        // a sentence adverb before the verb: "She also has a fever."
        let mark = if mark > index + 1 && SENTENCE_ADVERBS.contains(&self.low[mark - 1].as_str()) { mark - 1 } else { mark };
        // "a woman with diabetes": the noun phrase, and the findings after "with"
        let with = (index + 1..mark).find(|&i| self.low[i] == "with");
        let head_end = with.unwrap_or(mark);
        let extra = match with {
            Some(w) => match self.object_items(w + 1, mark, false) {
                // not a finding ruled out in the subject ("a woman with diabetes but no fever")
                Some(readings) if readings.iter().all(|r| r.items.iter().all(|item| !item.ruled_out) && r.duration.is_none()) => readings.into_iter().next(),
                _ => return Vec::new(),
            },
            None => None,
        };
        let g = self.g.clone();
        let tax = &g.taxonomy;
        let mut out = Vec::new();
        // the best two readings that are organisms ("a female": Female, not FemaleConnector)
        let organisms: Vec<TermP> = self
            .read_term(index, head_end, 0)
            .iter()
            .filter(|term| match (&term.constant, &term.var_class) {
                (Some(constant), _) => tax.is_instance(constant, "Organism"),
                (None, Some(cls)) => cls == "Organism" || tax.is_subclass(cls, "Organism"),
                _ => false,
            })
            .cloned()
            .collect();
        for term in top(&organisms, 2) {
            let Some(term) = self.as_instance(Some(&term)) else { continue };
            match &extra {
                Some(reading) => out.push(self.with_findings(&term, &reading.items)),
                None => out.push(term),
            }
        }
        out
    }

    //=======================================
    /// A bearer with the findings a "with" phrase gives it ("a woman with diabetes"): the
    /// findings become conditions on the bearer's referent, or referents of their own.
    ///
    /// * `term` - the bearer
    /// * `items` - the findings
    ///
    /// Returns the bearer with them.
    fn with_findings(&mut self, term: &TermP, items: &[Item]) -> TermP {
        let mut refs: Vec<RefP> = Vec::new();
        let mut conds: Vec<String> = Vec::new();
        let mut added: Vec<RefP> = Vec::new();
        for item in items {
            let (more, parts, _) = self.finding_parts(term, &item.sym, item.at);
            let atoms: Vec<String> = parts.iter().filter_map(|cond| if let Cond::Atom(text) = cond { Some(text.clone()) } else { None }).collect();
            if item.ruled_out || !more.is_empty() {
                // a process, or a finding ruled out: its own referent carries the condition
                for r in more {
                    added.push(Ref::new(&r.var, r.cls.as_deref(), r.quant, r.definite, r.pos, atoms.clone()));
                }
            } else {
                conds.extend(atoms);
            }
        }
        for r in &term.refs {
            if r.var == term.kif {
                let mut all = r.conds.clone();
                all.extend(conds.iter().cloned());
                refs.push(Ref::new(&r.var, r.cls.as_deref(), r.quant, r.definite, r.pos, all));
            } else {
                refs.push(r.clone());
            }
        }
        refs.extend(added);
        term7(&term.kif, term.score + 1.0, term.unknown.clone(), refs, term.constant.as_deref(), term.var_class.as_deref(), term.class_under.as_deref())
    }

    //=======================================
    /// The findings a noun phrase names, the most specific source first: a termFormat of a
    /// finding ("syncope", "stiff neck"), else a finding its WordNet synset names ("fever",
    /// "cough" with "coughing"), else a WordNet mapping that is one.
    ///
    /// * `begin` - the start of the phrase, after any article
    /// * `end` - the end
    ///
    /// Returns (finding, prior) pairs.
    fn noun_findings(&self, begin: usize, end: usize) -> Vec<(String, f64)> {
        let g = self.g.clone();
        let tax = &g.taxonomy;
        let head = if end - begin > 1 { format!("{} ", self.join(begin, end - 1)) } else { String::new() };
        let mut keys = vec![self.join(begin, end)];
        keys.extend(self.singulars(&self.low[end - 1]).into_iter().map(|form| format!("{}{}", head, form)));
        if begin > 0 && matches!(self.low[begin - 1].as_str(), "a" | "an") {
            keys.push(format!("{} {}", self.low[begin - 1], self.join(begin, end)));
        }
        for tier in 0..3 {
            let mut out: Vec<(String, f64)> = Vec::new();
            for key in &keys {
                let found: Vec<(String, f64)> = match tier {
                    0 => g.lookup_term(key).iter().filter(|sym| g.is_term_format(key, sym) && tax.is_finding(sym)).map(|sym| (sym.clone(), g.prior(key, sym))).collect(),
                    1 => g.findings('n', key).iter().map(|sym| (sym.clone(), 1.0)).collect(),
                    _ => g.lookup_term(key).iter().filter(|sym| tax.is_finding(sym)).map(|sym| (sym.clone(), g.prior(key, sym))).collect(),
                };
                for (sym, prior) in found {
                    if !out.iter().any(|(have, _)| *have == sym) {
                        out.push((sym, prior));
                    }
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
        Vec::new()
    }

    //=======================================
    /// The parts of a finding of a subject: `(attribute X F)`, or an instance of F that X
    /// experiences (its referent, and its variable).
    ///
    /// * `subj` - the bearer
    /// * `sym` - the finding
    /// * `at` - the position of the word that names it, for the variable
    ///
    /// Returns the referents it adds, its conditions, and the instance's variable.
    fn finding_parts(&mut self, subj: &TermP, sym: &str, at: usize) -> (Vec<RefP>, Vec<Cond>, Option<String>) {
        if self.g.taxonomy.is_class(sym) {
            let var = format!("?@nfd{}", at);
            self.var_class.insert(var.clone(), self.toks[at].clone());
            let r = Ref::new(&var, Some(sym), Quant::Exists, false, 100000 + at as i64, Vec::new());
            (vec![r], vec![Cond::Atom(format!("(experiencer {} {})", var, subj.kif))], Some(var))
        } else {
            (Vec::new(), vec![Cond::Atom(format!("(attribute {} {})", subj.kif, sym))], None)
        }
    }

    //=======================================
    /// A reading of findings of a subject: their formulas joined with `and`, or with `or`
    /// when `disjunction`; a finding ruled out is `(not ...)` of its formula, with its own
    /// instance (and site) inside and the bearer outside. With a duration, the whole holds
    /// during a TimeInterval of that duration.
    ///
    /// * `subj` - the bearer
    /// * `items` - the findings
    /// * `disjunction` - whether one of them holds, rather than all
    /// * `duration` - the duration, (number, unit, position), if any
    /// * `tense` - the clause's tense
    /// * `score` - the reading's score, before [`INSTANCE_BONUS`]
    ///
    /// Returns the reading.
    #[allow(clippy::too_many_arguments)]
    fn build_findings(&mut self, subj: &TermP, items: &[Item], disjunction: bool, duration: Option<&Duration>, tense: i32, score: f64) -> CSem {
        let mut refs: Vec<RefP> = Vec::new();
        let mut body = Vec::new();
        let mut boxes = Vec::new();
        let mut event = None;
        let score = match items.first() {
            Some(item) if !self.g.taxonomy.is_class(&item.sym) => score + INSTANCE_BONUS,
            _ => score,
        };
        for item in items {
            let (mut more, mut conds, var) = self.finding_parts(subj, &item.sym, item.at);
            if let Some((part, at)) = &item.site {
                let site = format!("?@nfs{}", at);
                self.var_class.insert(site.clone(), self.toks[*at].clone());
                more.push(Ref::new(&site, Some(part), Quant::Exists, false, 100000 + *at as i64, vec![format!("(part {} {})", site, subj.kif)]));
                conds.push(Cond::Atom(match &var {
                    Some(var) => format!("(eventLocated {} {})", var, site),
                    None => format!("(attribute {} {})", site, item.sym),
                }));
            }
            if disjunction {
                boxes.push(bx(more, conds));
            } else if item.ruled_out {
                body.push(Cond::Not(bx(more, conds)));
            } else {
                refs.extend(more);
                body.extend(conds);
                event = event.or(var);
            }
        }
        let mut cond: Option<Bx> = None;
        for b in boxes.into_iter().rev() {
            cond = Some(match cond {
                None => b,
                Some(rest) => bx(Vec::new(), vec![Cond::Or(b, rest)]),
            });
        }
        if let Some(cond) = cond {
            body.extend(cond.conds.iter().cloned());
        }
        let mut all = subj.refs.clone();
        if let Some(duration) = duration {
            let time = format!("?@nft{}", duration.at);
            self.var_class.insert(time.clone(), "T".to_string());
            all.push(Ref::new(&time, Some("TimeInterval"), Quant::Exists, false, 100000 + duration.at as i64, vec![format!("(duration {} (MeasureFn {} {}))", time, duration.number, duration.unit)]));
            body = vec![Cond::HoldsDuring(time, bx(refs, body))];
            event = None;
        } else {
            all.extend(refs);
        }
        self.csem(all, body, false, tense, event, false, score, subj.unknown.clone())
    }

    //=======================================
    /// A reading of one finding of a subject, stated or ruled out.
    fn finding_reading(&mut self, subj: &TermP, sym: &str, at: usize, tense: i32, score: f64, negated: bool) -> CSem {
        let item = Item { sym: sym.to_string(), at, ruled_out: negated, site: None };
        self.build_findings(subj, &[item], false, None, tense, score)
    }

    //=======================================
    /// "X has (a) F", or with `negated` "X has no F" and "X does not have F": the findings of
    /// the object ([`Parser::object_items`]), stated or ruled out, of X.
    ///
    /// * `index` - the start of the subject
    /// * `mark` - the end of the subject
    /// * `object` - the start of the object
    /// * `end` - the end
    /// * `tense` - the tense
    /// * `negated` - whether the first findings are ruled out
    /// * `out` - the readings, added to
    #[allow(clippy::too_many_arguments)]
    fn have_finding(&mut self, index: usize, mark: usize, object: usize, end: usize, tense: i32, negated: bool, out: &mut Vec<CSem>) {
        let Some(object_readings) = self.object_items(object, end, negated) else { return };
        for subj in self.bearers(index, mark) {
            for reading in &object_readings {
                let sites = reading.items.iter().filter(|item| item.site.is_some()).count() as f64;
                let score = subj.score + (end - index) as f64 + FINDING_BONUS + PRIOR_WEIGHT * reading.prior + SITE_BONUS * sites;
                let csem = self.build_findings(&subj, &reading.items, reading.disjunction, reading.duration.as_ref(), tense, score);
                out.push(csem);
            }
        }
    }

    //=======================================
    /// The readings of an object that names findings: a finding or a list of them ("fever,
    /// cough and dyspnea"), then any further findings stated ("with chills", "but a rash")
    /// or ruled out ("without a rash", "but no rash"), each perhaps at a body site ("a rash
    /// on her chest", "edema in her legs"), and a final duration ("for three days"). The
    /// first finding's other senses give further readings; the rest take their best.
    ///
    /// * `object` - the start
    /// * `end` - the end
    /// * `negated` - whether the first findings are ruled out ("no F")
    ///
    /// Returns the readings, or None if a part names no finding.
    fn object_items(&self, object: usize, end: usize, negated: bool) -> Option<Vec<ObjectReading>> {
        let (end, duration) = match self.duration(object, end) {
            Some((at, duration)) => (at, Some(duration)),
            None => (end, None),
        };
        // the segments: (start, end, ruled out)
        let mut segments: Vec<(usize, usize, bool)> = Vec::new();
        let mut start = object;
        let mut ruled_out = negated;
        let mut i = object;
        while i < end {
            let word = self.low[i].as_str();
            let (skip, next_ruled_out) = match word {
                "with" => (1, false),
                "without" => (1, true),
                "but" if self.low.get(i + 1).map(String::as_str) == Some("no") => (2, true),
                "but" => (1, false),
                _ => {
                    i += 1;
                    continue;
                }
            };
            if i <= start {
                return None;
            }
            segments.push((start, i, ruled_out));
            start = i + skip;
            ruled_out = next_ruled_out;
            i = start;
        }
        if start >= end {
            return None;
        }
        segments.push((start, end, ruled_out));
        // one segment that is a list: its members
        if segments.len() == 1 {
            if let Some((members, disjunction)) = self.finding_list(object, end) {
                let prior = members.iter().map(|(_, _, prior)| prior).sum::<f64>() / members.len() as f64;
                let items = members.into_iter().map(|(sym, at, _)| Item { sym, at, ruled_out: negated, site: None }).collect();
                return Some(vec![ObjectReading { items, disjunction: disjunction && !negated, duration, prior }]);
            }
        }
        let mut firsts: Vec<(Item, f64)> = Vec::new();
        let mut rest: Vec<Item> = Vec::new();
        for (number, (begin, until, ruled_out)) in segments.into_iter().enumerate() {
            let (until, site) = match self.site(begin, until) {
                Some((at, site)) => (at, Some(site)),
                None => (until, None),
            };
            let found = self.object_findings(begin, until)?;
            let item = |sym: &str| Item { sym: sym.to_string(), at: until - 1, ruled_out, site: site.clone() };
            if number == 0 {
                firsts = found.iter().map(|(sym, prior)| (item(sym), *prior)).collect();
            } else {
                let (sym, _) = self.best_finding(&found)?;
                rest.push(item(&sym));
            }
        }
        Some(
            firsts
                .into_iter()
                .map(|(first, prior)| {
                    let mut items = vec![first];
                    items.extend(rest.iter().cloned());
                    ObjectReading { items, disjunction: false, duration: duration.clone(), prior }
                })
                .collect(),
        )
    }

    //=======================================
    /// The best of a phrase's findings: the highest prior, an instance before a class.
    ///
    /// * `found` - the findings, with their priors
    ///
    /// Returns the best, or None if there are none.
    fn best_finding(&self, found: &[(String, f64)]) -> Option<(String, f64)> {
        let tax = &self.g.taxonomy;
        let weight = |(sym, prior): &(String, f64)| prior + if tax.is_class(sym) { 0.0 } else { INSTANCE_BONUS };
        found.iter().fold(None::<&(String, f64)>, |best, item| match best {
            Some(b) if weight(b) >= weight(item) => Some(b),
            _ => Some(item),
        }).cloned()
    }

    //=======================================
    /// A body site at the end of a finding's phrase: "in/on (her, his, their, the) PART",
    /// where PART names a class of AnatomicalStructure ("abdomen", "legs").
    ///
    /// * `begin` - the start of the phrase
    /// * `end` - its end
    ///
    /// Returns where the finding's words end, and the site's class and the position of its
    /// word, or None.
    fn site(&self, begin: usize, end: usize) -> Option<(usize, (String, usize))> {
        let tax = &self.g.taxonomy;
        let at = (begin + 1..end).rev().find(|&i| matches!(self.low[i].as_str(), "in" | "on"))?;
        let part = if at + 2 < end && matches!(self.low[at + 1].as_str(), "her" | "his" | "their" | "the") { at + 2 } else { at + 1 };
        if part + 1 != end {
            return None;
        }
        let mut forms = vec![self.low[part].clone()];
        forms.extend(self.singulars(&self.low[part]));
        for form in forms {
            for sym in self.g.lookup_term(&form) {
                if tax.is_class(sym) && tax.is_subclass(sym, "AnatomicalStructure") {
                    return Some((at, (sym.clone(), part)));
                }
            }
        }
        None
    }

    //=======================================
    /// A duration at the end of a span: "for NUMBER UNIT" ("for three days", "for 2 weeks").
    ///
    /// * `begin` - the start of the span
    /// * `end` - its end
    ///
    /// Returns where the span's other words end, and the duration, or None.
    fn duration(&self, begin: usize, end: usize) -> Option<(usize, Duration)> {
        if end < begin + 4 || self.low[end - 3] != "for" {
            return None;
        }
        let word = self.low[end - 2].as_str();
        let number = match super::clauses::NUMBER_WORDS.iter().position(|w| *w == word) {
            Some(n) => n.to_string(),
            None if !word.is_empty() && word.chars().all(|c| c.is_ascii_digit()) => word.to_string(),
            None => return None,
        };
        let unit = match self.low[end - 1].trim_end_matches('s') {
            "minute" => "MinuteDuration",
            "hour" => "HourDuration",
            "day" => "DayDuration",
            "week" => "WeekDuration",
            "month" => "MonthDuration",
            "year" => "YearDuration",
            _ => return None,
        };
        Some((end - 3, Duration { number, unit: unit.to_string(), at: end - 1 }))
    }

    //=======================================
    /// The findings of an object noun phrase, after an optional article or "any".
    ///
    /// * `object` - its start
    /// * `end` - its end
    ///
    /// Returns them, or None if it names none.
    fn object_findings(&self, object: usize, end: usize) -> Option<Vec<(String, f64)>> {
        let begin = if object + 1 < end && matches!(self.low[object].as_str(), "a" | "an" | "any") { object + 1 } else { object };
        if begin >= end {
            return None;
        }
        let found = self.noun_findings(begin, end);
        if found.is_empty() {
            None
        } else {
            Some(found)
        }
    }

    //=======================================
    /// The members of a list of findings, "A, B(,) and C" or "A, B or C": each the best
    /// finding its noun phrase names (the highest prior; an instance before a class), with
    /// the position of its last word and its prior. The connective must stand before the
    /// last member, and the others be separated by commas.
    ///
    /// * `object` - the start of the list
    /// * `end` - its end
    ///
    /// Returns the members and whether the list is a disjunction, or None if the span is not
    /// such a list or a member names no finding.
    fn finding_list(&self, object: usize, end: usize) -> Option<(Vec<Member>, bool)> {
        let mut parts = Vec::new();
        let mut start = object;
        let mut connective = None;
        for i in object..end {
            let word = self.low[i].as_str();
            if !matches!(word, "," | "and" | "or") {
                continue;
            }
            if word != "," {
                if connective.is_some() {
                    return None;
                }
                connective = Some(word == "or");
            }
            if i > start {
                parts.push((start, i));
            }
            start = i + 1;
        }
        let disjunction = connective?;
        if start >= end || parts.is_empty() || !matches!(self.low[start - 1].as_str(), "and" | "or") {
            return None;
        }
        parts.push((start, end));
        let tax = &self.g.taxonomy;
        let mut members = Vec::new();
        for (begin, until) in parts {
            let found = self.object_findings(begin, until)?;
            let weight = |(sym, prior): &(String, f64)| prior + if tax.is_class(sym) { 0.0 } else { INSTANCE_BONUS };
            let best = found.iter().fold(None::<&(String, f64)>, |best, item| match best {
                Some(b) if weight(b) >= weight(item) => Some(b),
                _ => Some(item),
            })?;
            members.push((best.0.clone(), until - 1, best.1));
        }
        Some((members, disjunction))
    }

    //=======================================
    /// "X denies (denied) (any) F": the findings of the object ruled out, as the patient
    /// reports; a list member by member.
    fn denied_finding(&mut self, index: usize, mark: usize, end: usize, tense: i32, out: &mut Vec<CSem>) {
        self.have_finding(index, mark, mark + 1, end, tense, true, out);
    }

    //=======================================
    /// "X is/was/felt ADJ": the finding the adjective names ("febrile": Fever), stated, or
    /// ruled out with `negated` ("not febrile") or by the adjective ("afebrile"). Only a
    /// finding SUMO defines as an attribute: an adjective's link to a process is too loose
    /// ("red", with "redness", to Inflammation). "X is negative for F" rules F out.
    #[allow(clippy::too_many_arguments)]
    fn adjective_finding(&mut self, index: usize, mark: usize, adj: usize, end: usize, tense: i32, negated: bool, out: &mut Vec<CSem>) {
        if adj + 2 < end && self.low[adj] == "negative" && self.low[adj + 1] == "for" && !negated {
            let Some(findings) = self.object_findings(adj + 2, end) else { return };
            for subj in self.bearers(index, mark) {
                for (sym, prior) in &findings {
                    let score = subj.score + (end - index) as f64 + FINDING_BONUS + PRIOR_WEIGHT * prior;
                    let reading = self.finding_reading(&subj, sym, end - 1, tense, score, true);
                    out.push(reading);
                }
            }
            return;
        }
        if adj + 1 != end {
            return;
        }
        let g = self.g.clone();
        let attributes = |pos: char| -> Vec<String> { g.findings(pos, &self.low[adj]).iter().filter(|sym| !g.taxonomy.is_class(sym)).cloned().collect() };
        let mut findings: Vec<(String, bool)> = attributes('a').into_iter().map(|sym| (sym, negated)).collect();
        findings.extend(attributes(ABSENCE).into_iter().map(|sym| (sym, !negated)));
        if findings.is_empty() {
            return;
        }
        for subj in self.bearers(index, mark) {
            for (sym, ruled_out) in &findings {
                let score = subj.score + (end - index) as f64 + FINDING_BONUS;
                let reading = self.finding_reading(&subj, sym, adj, tense, score, *ruled_out);
                out.push(reading);
            }
        }
    }

    //=======================================
    /// "X VERBed", with no object: the finding the verb names ("fainted": Syncope). Not when
    /// one of the verb's own senses is the finding's process ("died": Death), which the event
    /// reading already states.
    fn verb_finding(&mut self, index: usize, mark: usize, lemmas: &[String], tense: i32, out: &mut Vec<CSem>) {
        let g = self.g.clone();
        let mut findings: Vec<String> = Vec::new();
        for lemma in lemmas {
            let named = g.findings('v', lemma);
            if g.word_net_senses('v', lemma).iter().any(|sense| named.contains(&sense.term)) {
                continue;
            }
            for sym in named {
                if !findings.contains(sym) {
                    findings.push(sym.clone());
                }
            }
        }
        if findings.is_empty() {
            return;
        }
        for subj in self.bearers(index, mark) {
            for sym in &findings {
                let score = subj.score + (mark + 1 - index) as f64 + FINDING_BONUS;
                let reading = self.finding_reading(&subj, sym, mark, tense, score, false);
                out.push(reading);
            }
        }
    }

    //=======================================
    /// "X lost (her) N": the finding named "N loss" or "loss of N" ("lost weight":
    /// WeightLoss; "lost her appetite": LossOfAppetite).
    fn lost_finding(&mut self, index: usize, mark: usize, end: usize, tense: i32, out: &mut Vec<CSem>) {
        let begin = if LOST_DETERMINERS.contains(&self.low[mark + 1].as_str()) { mark + 2 } else { mark + 1 };
        if begin >= end {
            return;
        }
        let noun = self.join(begin, end);
        let g = self.g.clone();
        let mut findings: Vec<String> = Vec::new();
        for key in [format!("{} loss", noun), format!("loss of {}", noun)] {
            for sym in g.lookup_term(&key) {
                if g.is_term_format(&key, sym) && g.taxonomy.is_finding(sym) && !findings.contains(sym) {
                    findings.push(sym.clone());
                }
            }
        }
        for subj in self.bearers(index, mark) {
            for sym in &findings {
                let score = subj.score + (end - index) as f64 + FINDING_BONUS;
                let reading = self.finding_reading(&subj, sym, end - 1, tense, score, false);
                out.push(reading);
            }
        }
    }

    //=======================================
    /// "X takes DRUG": an Ingesting of which X is the agent and the drug the patient, when
    /// the object is a BiologicallyActiveSubstance ("She takes aspirin.").
    fn taking_drug(&mut self, index: usize, mark: usize, end: usize, tense: i32, out: &mut Vec<CSem>) {
        let g = self.g.clone();
        let tax = &g.taxonomy;
        let drugs: Vec<TermP> = top(&self.read_term(mark + 1, end, 0), 2)
            .into_iter()
            .filter(|term| {
                let cls = term.var_class.as_deref().or(term.constant.as_deref());
                cls.is_some_and(|cls| tax.is_class(cls) && tax.is_subclass(cls, "BiologicallyActiveSubstance"))
            })
            .collect();
        if drugs.is_empty() {
            return;
        }
        for subj in self.bearers(index, mark) {
            for drug in &drugs {
                let Some(drug) = self.as_instance(Some(drug)) else { continue };
                let var = format!("?@ntk{}", mark);
                self.var_class.insert(var.clone(), self.toks[mark].clone());
                let mut refs = subj.refs.clone();
                refs.extend(drug.refs.iter().cloned());
                refs.push(Ref::new(&var, Some("Ingesting"), Quant::Exists, false, 100000 + mark as i64, Vec::new()));
                let body = vec![Cond::Atom(format!("(agent {} {})", var, subj.kif)), Cond::Atom(format!("(patient {} {})", var, drug.kif))];
                let mut unknown = subj.unknown.clone();
                unknown.extend(drug.unknown.iter().cloned());
                let score = subj.score + (end - index) as f64 + FINDING_BONUS;
                let reading = self.csem(refs, body, false, tense, Some(var), false, score, unknown);
                out.push(reading);
            }
        }
    }
}

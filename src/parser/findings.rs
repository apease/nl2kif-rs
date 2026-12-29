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

/// Possessives and articles that may come before the object of "lost" ("lost her appetite").
const LOST_DETERMINERS: [&str; 8] = ["her", "his", "their", "my", "your", "its", "the", "some"];

/// A member of a list of findings: the finding, the position of its last word, its prior.
type Member = (String, usize, f64);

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
            match word.as_str() {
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
        let g = self.g.clone();
        let tax = &g.taxonomy;
        let mut out = Vec::new();
        for term in top(&self.read_term(index, mark, 0), 2) {
            let fits = match (&term.constant, &term.var_class) {
                (Some(constant), _) => tax.is_instance(constant, "Organism"),
                (None, Some(cls)) => tax.is_subclass(cls, "Organism"),
                _ => false,
            };
            if fits {
                out.extend(self.as_instance(Some(&term)));
            }
        }
        out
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
    /// A reading of findings of a subject: some stated, some ruled out. A finding ruled out is
    /// `(not ...)` of its formula, with its own instance inside and the bearer outside.
    ///
    /// * `subj` - the bearer
    /// * `stated` - the findings stated, with the positions of their words
    /// * `ruled_out` - the findings ruled out, with the positions of their words
    /// * `tense` - the clause's tense
    /// * `score` - the reading's score, before [`INSTANCE_BONUS`]
    ///
    /// Returns the reading.
    fn findings_reading(&mut self, subj: &TermP, stated: &[(String, usize)], ruled_out: &[(String, usize)], tense: i32, score: f64) -> CSem {
        let mut refs = subj.refs.clone();
        let mut body = Vec::new();
        let mut event = None;
        let first = stated.first().or(ruled_out.first()).map(|(sym, _)| sym.clone()).unwrap_or_default();
        let score = if self.g.taxonomy.is_class(&first) { score } else { score + INSTANCE_BONUS };
        for (sym, at) in stated {
            let (more, conds, var) = self.finding_parts(subj, sym, *at);
            refs.extend(more);
            body.extend(conds);
            event = event.or(var);
        }
        for (sym, at) in ruled_out {
            let (more, conds, _) = self.finding_parts(subj, sym, *at);
            body.push(Cond::Not(bx(more, conds)));
        }
        self.csem(refs, body, false, tense, event, false, score, subj.unknown.clone())
    }

    //=======================================
    /// A reading of one finding of a subject, stated or ruled out.
    fn finding_reading(&mut self, subj: &TermP, sym: &str, at: usize, tense: i32, score: f64, negated: bool) -> CSem {
        let one = [(sym.to_string(), at)];
        if negated {
            self.findings_reading(subj, &[], &one, tense, score)
        } else {
            self.findings_reading(subj, &one, &[], tense, score)
        }
    }

    //=======================================
    /// "X has (a) F", or with `negated` "X has no F" and "X does not have F": the finding F
    /// of X, stated or ruled out. "X has F without G" states F and rules G out.
    ///
    /// * `index` - the start of the subject
    /// * `mark` - the end of the subject
    /// * `object` - the start of the object
    /// * `end` - the end
    /// * `tense` - the tense
    /// * `negated` - whether the finding is ruled out
    /// * `out` - the readings, added to
    #[allow(clippy::too_many_arguments)]
    fn have_finding(&mut self, index: usize, mark: usize, object: usize, end: usize, tense: i32, negated: bool, out: &mut Vec<CSem>) {
        let without = (object..end).find(|&i| self.low[i] == "without");
        if without.is_none() && self.list_findings(index, mark, object, end, tense, negated, out) {
            return;
        }
        let first_end = without.unwrap_or(end);
        let Some(firsts) = self.object_findings(object, first_end) else { return };
        let seconds = match without {
            Some(w) if !negated => match self.object_findings(w + 1, end) {
                Some(found) => found,
                None => return,
            },
            Some(_) => return,
            None => vec![(String::new(), 0.0)],
        };
        for subj in self.bearers(index, mark) {
            for (sym, prior) in &firsts {
                for (other, _) in &seconds {
                    let score = subj.score + (end - index) as f64 + FINDING_BONUS + PRIOR_WEIGHT * prior;
                    let first = [(sym.clone(), first_end - 1)];
                    let second: Vec<(String, usize)> = if other.is_empty() { Vec::new() } else { vec![(other.clone(), end - 1)] };
                    let reading = if negated {
                        self.findings_reading(&subj, &[], &first, tense, score)
                    } else {
                        self.findings_reading(&subj, &first, &second, tense, score)
                    };
                    out.push(reading);
                }
            }
        }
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
    /// Add the reading of a list of findings of a subject: every member stated ("A, B and
    /// C"), one of them ("A or B"), or with `negated` every member ruled out ("no A, B or C").
    ///
    /// * `index` - the start of the subject
    /// * `mark` - the end of the subject
    /// * `object` - the start of the list
    /// * `end` - the end
    /// * `tense` - the tense
    /// * `negated` - whether the findings are ruled out
    /// * `out` - the readings, added to
    ///
    /// Returns true if the object is such a list.
    #[allow(clippy::too_many_arguments)]
    fn list_findings(&mut self, index: usize, mark: usize, object: usize, end: usize, tense: i32, negated: bool, out: &mut Vec<CSem>) -> bool {
        let Some((members, disjunction)) = self.finding_list(object, end) else { return false };
        let pairs: Vec<(String, usize)> = members.iter().map(|(sym, at, _)| (sym.clone(), *at)).collect();
        let priors: f64 = members.iter().map(|(_, _, prior)| prior).sum::<f64>() / members.len() as f64;
        for subj in self.bearers(index, mark) {
            let score = subj.score + (end - index) as f64 + FINDING_BONUS + PRIOR_WEIGHT * priors;
            let reading = if negated {
                self.findings_reading(&subj, &[], &pairs, tense, score)
            } else if disjunction {
                self.disjoint_findings(&subj, &pairs, tense, score)
            } else {
                self.findings_reading(&subj, &pairs, &[], tense, score)
            };
            out.push(reading);
        }
        true
    }

    //=======================================
    /// A reading that a subject has one of some findings: their formulas joined with `or`,
    /// each with its own instance.
    fn disjoint_findings(&mut self, subj: &TermP, findings: &[(String, usize)], tense: i32, score: f64) -> CSem {
        let mut boxes = Vec::new();
        for (sym, at) in findings {
            let (more, conds, _) = self.finding_parts(subj, sym, *at);
            boxes.push(bx(more, conds));
        }
        let mut cond = None;
        for b in boxes.into_iter().rev() {
            cond = Some(match cond {
                None => b,
                Some(rest) => bx(Vec::new(), vec![Cond::Or(b, rest)]),
            });
        }
        let body = cond.map(|b| b.conds.clone()).unwrap_or_default();
        let refs = subj.refs.clone();
        self.csem(refs, body, false, tense, None, false, score, subj.unknown.clone())
    }

    //=======================================
    /// "X denies (denied) (any) F": the finding F ruled out, as the patient reports; a list is
    /// ruled out member by member.
    fn denied_finding(&mut self, index: usize, mark: usize, end: usize, tense: i32, out: &mut Vec<CSem>) {
        if self.list_findings(index, mark, mark + 1, end, tense, true, out) {
            return;
        }
        let Some(findings) = self.object_findings(mark + 1, end) else { return };
        for subj in self.bearers(index, mark) {
            for (sym, prior) in &findings {
                let score = subj.score + (end - index) as f64 + FINDING_BONUS + PRIOR_WEIGHT * prior;
                let reading = self.finding_reading(&subj, sym, end - 1, tense, score, true);
                out.push(reading);
            }
        }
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

//! Clinical findings of a person or animal: "X has F", "X is/was/felt ADJ", "X VERBed",
//! "X lost (her) N" and "X takes DRUG". A finding SUMO defines as an instance of
//! BiologicalAttribute (Fever, Syncope, Confusion) is `(attribute X F)`; one it defines as a
//! class of BiologicalProcess (Headache, Coughing) is an instance of the class whose
//! `experiencer` is X ([`crate::taxonomy::Taxonomy::is_finding`]). Negated sentences are
//! left to the other constructions.
use super::sentence::top;
use super::*;

/// What a finding reading scores above its bearer's reading and the clause's words, so that
/// it outranks the general readings of "have" (Damaging, possesses, propertyAmenity), of
/// adjectives (some DiseaseOrSyndrome) and of verbs (some Process).
const FINDING_BONUS: f64 = 3.0;

/// What a finding SUMO defines as an instance (Rash, a ClinicalFinding) scores above a class
/// of process the same phrase names (SkinEruption), which is less specific.
const INSTANCE_BONUS: f64 = 0.25;

/// Possessives and articles that may come before the object of "lost" ("lost her appetite").
const LOST_DETERMINERS: [&str; 8] = ["her", "his", "their", "my", "your", "its", "the", "some"];

impl Parser {
    //=======================================
    /// Add the readings of a span as a clinical finding of its subject.
    ///
    /// * `index` - the start
    /// * `end` - the end
    /// * `out` - the readings, added to
    pub(crate) fn finding_clauses(&mut self, index: usize, end: usize, out: &mut Vec<CSem>) {
        if end < index + 2 || (index..end).any(|i| matches!(self.low[i].as_str(), "not" | "no" | "never" | "nor" | "without")) {
            return;
        }
        for mark in index + 1..end {
            let word = self.low[mark].clone();
            match word.as_str() {
                "has" | "have" => self.have_finding(index, mark, end, PRESENT, out),
                "had" => self.have_finding(index, mark, end, PAST, out),
                "feel" | "feels" => self.adjective_finding(index, mark, mark + 1, end, PRESENT, out),
                "felt" => self.adjective_finding(index, mark, mark + 1, end, PAST, out),
                _ => {
                    if be_present(&word) {
                        self.adjective_finding(index, mark, mark + 1, end, PRESENT, out);
                    } else if be_past(&word) {
                        self.adjective_finding(index, mark, mark + 1, end, PAST, out);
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
            }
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
    /// A finding of a subject: `(attribute X F)`, or an instance of F that X experiences.
    ///
    /// * `subj` - the bearer
    /// * `sym` - the finding
    /// * `at` - the position of the word that names it, for the variable
    /// * `tense` - the clause's tense
    /// * `score` - the reading's score
    ///
    /// Returns the reading.
    fn finding_reading(&mut self, subj: &TermP, sym: &str, at: usize, tense: i32, score: f64) -> CSem {
        let mut refs = subj.refs.clone();
        let score = if self.g.taxonomy.is_class(sym) { score } else { score + INSTANCE_BONUS };
        if self.g.taxonomy.is_class(sym) {
            let var = format!("?@nfd{}", at);
            self.var_class.insert(var.clone(), self.toks[at].clone());
            refs.push(Ref::new(&var, Some(sym), Quant::Exists, false, 100000 + at as i64, Vec::new()));
            let body = vec![Cond::Atom(format!("(experiencer {} {})", var, subj.kif))];
            self.csem(refs, body, false, tense, Some(var), false, score, subj.unknown.clone())
        } else {
            let body = vec![Cond::Atom(format!("(attribute {} {})", subj.kif, sym))];
            self.csem(refs, body, false, tense, None, false, score, subj.unknown.clone())
        }
    }

    //=======================================
    /// "X has (a) F": the finding F of X.
    fn have_finding(&mut self, index: usize, mark: usize, end: usize, tense: i32, out: &mut Vec<CSem>) {
        let begin = if mark + 2 < end + 1 && matches!(self.low[mark + 1].as_str(), "a" | "an") { mark + 2 } else { mark + 1 };
        if begin >= end {
            return;
        }
        let findings = self.noun_findings(begin, end);
        if findings.is_empty() {
            return;
        }
        for subj in self.bearers(index, mark) {
            for (sym, prior) in &findings {
                let score = subj.score + (end - index) as f64 + FINDING_BONUS + PRIOR_WEIGHT * prior;
                let reading = self.finding_reading(&subj, sym, end - 1, tense, score);
                out.push(reading);
            }
        }
    }

    //=======================================
    /// "X is/was/felt ADJ": the finding the adjective names ("febrile": Fever). Only a
    /// finding SUMO defines as an attribute: an adjective's link to a process is too loose
    /// ("red", with "redness", to Inflammation).
    fn adjective_finding(&mut self, index: usize, mark: usize, adj: usize, end: usize, tense: i32, out: &mut Vec<CSem>) {
        if adj + 1 != end {
            return;
        }
        let g = self.g.clone();
        let findings: Vec<String> = g.findings('a', &self.low[adj]).iter().filter(|sym| !g.taxonomy.is_class(sym)).cloned().collect();
        if findings.is_empty() {
            return;
        }
        for subj in self.bearers(index, mark) {
            for sym in &findings {
                let score = subj.score + (end - index) as f64 + FINDING_BONUS;
                let reading = self.finding_reading(&subj, sym, adj, tense, score);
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
                let reading = self.finding_reading(&subj, sym, mark, tense, score);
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
                let reading = self.finding_reading(&subj, sym, end - 1, tense, score);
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

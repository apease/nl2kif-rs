//! Template paths through the grammar's automaton (with tense on the template's verb), and
//! noun phrases: pronouns, names, numbers, known phrases, determiners and possessives,
//! bare plurals, nested function terms and invented constants.

use super::clauses::re;
use super::sentence::{product, top};
use super::*;
use crate::grammar::{is_arg_label, State};
use crate::named_entities;
use crate::template::Element;

//=======================================
/// The condition an attributive age puts on its noun: "(age %V (MeasureFn 45 YearDuration))".
///
/// * `word` - the word, in lower case
///
/// Returns the condition, or None if the word is not an age.
fn age_condition(word: &str) -> Option<String> {
    let (number, unit) = crate::tokenizer::age_of(word)?;
    Some(format!("(age %V (MeasureFn {} {}))", number, unit))
}

//=======================================
/// How well a token matches a template word (1, or 0.9 for a near form, or 0).
///
/// * `label` - the template word
/// * `tok` - the token
///
/// Returns the score.
pub(crate) fn word_match(label: &str, tok: &str) -> f64 {
    if label == tok {
        return 1.0;
    }
    match label {
        "is" => return if tok == "am" || tok == "are" { 0.9 } else { 0.0 },
        "was" => return if tok == "were" { 0.9 } else { 0.0 },
        "has" => return if tok == "have" { 0.9 } else { 0.0 },
        "does" => return if tok == "do" { 0.9 } else { 0.0 },
        "a" => return if tok == "an" { 0.9 } else { 0.0 },
        "an" => return if tok == "a" { 0.9 } else { 0.0 },
        _ => {}
    }
    if label.chars().nth(3).is_some() {
        if label.ends_with("es") && tok == &label[..label.len() - 2] {
            return 0.9;
        }
        if label.ends_with('s') && tok == &label[..label.len() - 1] {
            return 0.9;
        }
    }
    0.0
}

//=======================================
/// Merge a tense found by a template word into the path's tense.
///
/// * `old` - the path's tense
/// * `found` - the tense found
///
/// Returns the merged tense, or -1 if the times conflict.
pub(crate) fn merge_tense(old: i32, found: i32) -> i32 {
    let old_time = old & 3;
    let found_time = found & 3;
    if old_time != 0 && found_time != 0 && old_time != found_time {
        return -1;
    }
    (if old_time != 0 { old_time } else { found_time }) | ((old | found) & PROGRESSIVE) | (found & PENDING_ING)
}

//=======================================
/// Add a tense match if its tense does not conflict.
///
/// * `out` - the matches
/// * `tokens` - its number of tokens (and its score)
/// * `tense` - the path's tense
/// * `found` - the tense found
fn add_match(out: &mut Vec<(usize, f64, i32)>, tokens: usize, tense: i32, found: i32) {
    let merged = merge_tense(tense, found);
    if merged >= 0 {
        out.push((tokens, tokens as f64, merged));
    }
}

//=======================================
/// A list's conditions with a variable for %V.
///
/// * `conds` - the conditions
/// * `var` - the variable
///
/// Returns them.
fn with_var(conds: &[String], var: &str) -> Vec<String> {
    conds.iter().map(|cond| cond.replace("%V", var)).collect()
}

//=======================================
/// The singular of an irregular plural.
///
/// * `word` - the plural
///
/// Returns the singular, or None.
fn irregular_plural(word: &str) -> Option<&'static str> {
    Some(match word {
        "men" => "man",
        "women" => "woman",
        "people" => "person",
        "children" => "child",
        "mice" => "mouse",
        "feet" => "foot",
        "teeth" => "tooth",
        "geese" => "goose",
        "oxen" => "ox",
        "data" => "datum",
        "criteria" => "criterion",
        "phenomena" => "phenomenon",
        _ => return None,
    })
}

//=======================================
/// A number as a noun phrase.
///
/// * `name` - the number
///
/// Returns the reading.
fn number(name: &str) -> TermP {
    term(name, 2.0, Vec::new(), Vec::new(), None, Some(if name.contains('.') { "RealNumber" } else { "Integer" }))
}

impl Parser {
    // ------------------------------------------------------------------ template paths

    //=======================================
    /// The template readings of a span: every path through the automaton.
    ///
    /// * `from` - the start
    /// * `to` - the end
    /// * `depth` - the depth of function nesting
    /// * `functions_only` - true for function terms, false for relations
    ///
    /// Returns the readings.
    pub(crate) fn template_span(&mut self, from: usize, to: usize, depth: usize, functions_only: bool) -> Rc<Vec<Reading>> {
        if let Some(found) = self.memo.reading.get(&(from, to, depth, functions_only)) {
            return found.clone();
        }
        let mut out = Vec::new();
        let root = self.g.root();
        self.walk(root, from, to, depth, functions_only, &mut BTreeMap::new(), 0.0, &mut Vec::new(), 0, &mut BitSet::default(), &mut out);
        let out = Rc::new(out);
        self.memo.reading.insert((from, to, depth, functions_only), out.clone());
        out
    }

    //=======================================
    /// Walk the automaton from a state over the tokens from a position.
    #[allow(clippy::too_many_arguments)]
    fn walk(&mut self, state_id: usize, pos: usize, end: usize, depth: usize, functions_only: bool, args: &mut BTreeMap<usize, TermP>, score: f64, unknown: &mut Vec<String>, tense: i32, words: &mut BitSet, out: &mut Vec<Reading>) {
        let g = self.g.clone();
        let state = g.state(state_id);
        if if functions_only { !state.reaches_function } else { !state.reaches_relation } {
            return;
        }
        if pos == end && (tense & PENDING_ING) == 0 {
            self.accept(state, functions_only, args, score, unknown, tense, words, out);
        }
        for (label, &next) in state.edges.iter() {
            if !is_arg_label(label) {
                if pos < end {
                    for (tokens, match_score, match_tense) in self.word_matches(label, pos, end, tense) {
                        words.set_range(pos, pos + tokens);
                        self.walk(next, pos + tokens, end, depth, functions_only, args, score + match_score, unknown, match_tense, words, out);
                        words.clear_range(pos, pos + tokens);
                    }
                }
                continue;
            }
            let slot = Element::from_label(label);
            if slot.is_list() {
                let delim = slot.delim.clone().unwrap_or_default();
                self.walk_list(next, pos, end, depth, functions_only, args, slot.arg, 0, &delim, score, unknown, tense, words, out);
                continue;
            }
            for offset in pos + 1..=end {
                if !self.can_follow(g.state(next), offset, end) {
                    continue;
                }
                for term in self.slot_terms(&slot, pos, offset, depth) {
                    args.insert(slot.arg, term.clone());
                    let mark = unknown.len();
                    unknown.extend(term.unknown.iter().cloned());
                    self.walk(next, offset, end, depth, functions_only, args, score + term.score, unknown, tense, words, out);
                    unknown.truncate(mark);
                    args.remove(&slot.arg);
                }
            }
        }
    }

    //=======================================
    /// The ways a template word matches the tokens at a position: the word itself, or a
    /// verb group with tense ("was", "will be", "is VERBing", "didn't").
    ///
    /// * `label` - the template word
    /// * `pos` - the position
    /// * `end` - the end of the span
    /// * `tense` - the path's tense
    ///
    /// Returns (tokens, score, tense) triples.
    fn word_matches(&mut self, label: &str, pos: usize, end: usize, tense: i32) -> Vec<(usize, f64, i32)> {
        let mut out = Vec::new();
        let pending = (tense & PENDING_ING) != 0;
        let low = self.low.clone();
        let tok: &str = &low[pos];
        let value = word_match(label, tok);
        if value > 0.0 && !pending {
            out.push((1, value, tense));
        }
        if be_present(label) {
            if pending {
                return out;
            }
            if be_past(tok) {
                add_match(&mut out, 1, tense, PAST);
            }
            if tok == "will" && self.at(pos + 1, end, "be") {
                add_match(&mut out, 2, tense, FUTURE);
            }
            return out;
        }
        if label == "doesn't" {
            if pending {
                return out;
            }
            if tok == "didn't" {
                add_match(&mut out, 1, tense, PAST);
            }
            if tok == "will" && self.at(pos + 1, end, "not") {
                add_match(&mut out, 2, tense, FUTURE);
            }
            if be_present(tok) && self.at(pos + 1, end, "not") {
                add_match(&mut out, 2, tense, PRESENT | PROGRESSIVE | PENDING_ING);
            }
            if be_past(tok) && self.at(pos + 1, end, "not") {
                add_match(&mut out, 2, tense, PAST | PROGRESSIVE | PENDING_ING);
            }
            if tok == "will" && self.at(pos + 1, end, "be") && self.at(pos + 2, end, "not") {
                add_match(&mut out, 3, tense, FUTURE | PROGRESSIVE | PENDING_ING);
            }
            return out;
        }
        let lemmas = self.label_lemmas(label);
        if lemmas.is_empty() {
            return out;
        }
        if pending {
            if self.is_ing(tok, &lemmas) {
                out.push((1, 1.0, tense & !PENDING_ING));
            }
            return out;
        }
        if self.is_past_form(tok) && !lemmas.iter().any(|lemma| lemma == tok) && self.shares_lemma(tok, &lemmas) {
            add_match(&mut out, 1, tense, PAST);
        }
        if tok == "will" && pos + 1 < end && lemmas.contains(&self.low[pos + 1]) {
            add_match(&mut out, 2, tense, FUTURE);
        }
        if pos + 1 < end && self.is_ing(&self.low[pos + 1], &lemmas) {
            if be_present(tok) {
                add_match(&mut out, 2, tense, PRESENT | PROGRESSIVE);
            }
            if be_past(tok) {
                add_match(&mut out, 2, tense, PAST | PROGRESSIVE);
            }
        }
        if tok == "will" && self.at(pos + 1, end, "be") && pos + 2 < end && self.is_ing(&self.low[pos + 2], &lemmas) {
            add_match(&mut out, 3, tense, FUTURE | PROGRESSIVE);
        }
        out
    }

    //=======================================
    /// Whether a token is a given word.
    ///
    /// * `pos` - the position
    /// * `end` - the end of the span
    /// * `word` - the word
    ///
    /// Returns true if it is.
    fn at(&self, pos: usize, end: usize, word: &str) -> bool {
        pos < end && self.low[pos] == word
    }

    //=======================================
    /// The verb lemmas of a template word (cached; without WordNet, a guess from -s).
    ///
    /// * `label` - the word
    ///
    /// Returns the lemmas.
    fn label_lemmas(&mut self, label: &str) -> Rc<Vec<String>> {
        if let Some(found) = self.label_lemma_cache.get(label) {
            return found.clone();
        }
        let mut out = self.verb_lemmas(label);
        if out.is_empty() && self.g.word_net_size('v') == 0 && label.chars().count() > 3 && label.ends_with('s') && !label.ends_with("ss") {
            out.push(if label.ends_with("es") { label[..label.len() - 2].to_string() } else { label[..label.len() - 1].to_string() });
        }
        let out = Rc::new(out);
        self.label_lemma_cache.insert(label.to_string(), out.clone());
        out
    }

    //=======================================
    /// Whether a word is an -ing form of one of some lemmas.
    ///
    /// * `word` - the word
    /// * `lemmas` - the lemmas
    ///
    /// Returns true if it is.
    fn is_ing(&self, word: &str, lemmas: &[String]) -> bool {
        word.ends_with("ing") && self.shares_lemma(word, lemmas)
    }

    //=======================================
    /// Whether a word may be a form of one of some lemmas.
    ///
    /// * `word` - the word
    /// * `lemmas` - the lemmas
    ///
    /// Returns true if it may.
    fn shares_lemma(&self, word: &str, lemmas: &[String]) -> bool {
        self.verb_candidates(word).iter().any(|candidate| lemmas.contains(candidate))
    }

    //=======================================
    /// The noun phrase readings of a slot's span (a suffix such as 's stripped).
    ///
    /// * `slot` - the slot
    /// * `pos` - the start
    /// * `offset` - the end
    /// * `depth` - the depth of function nesting
    ///
    /// Returns the readings.
    fn slot_terms(&mut self, slot: &Element, pos: usize, offset: usize, depth: usize) -> Vec<TermP> {
        if slot.suffix.is_empty() {
            return self.read_term(pos, offset, depth).to_vec();
        }
        let mut out = Vec::new();
        if slot.optional_suffix {
            out.extend(self.read_term(pos, offset, depth).iter().cloned());
        }
        let last = self.low[offset - 1].clone();
        if last.len() > slot.suffix.len() && last.ends_with(&slot.suffix) {
            out.extend(self.read_term_stripped(pos, offset, &last[..last.len() - slot.suffix.len()]));
        }
        out
    }

    //=======================================
    /// Walk a list slot: items separated by the delimiter (or commas and "and").
    #[allow(clippy::too_many_arguments)]
    fn walk_list(&mut self, next: usize, pos: usize, end: usize, depth: usize, functions_only: bool, args: &mut BTreeMap<usize, TermP>, from: usize, count: usize, delim: &str, score: f64, unknown: &mut Vec<String>, tense: i32, words: &mut BitSet, out: &mut Vec<Reading>) {
        let g = self.g.clone();
        let comma_or_and = delim == "," || delim == "and";
        for offset in pos + 1..=end {
            let can_end = count >= 1 && self.can_follow(g.state(next), offset, end);
            let can_go_on = offset + 1 < end && (self.low[offset] == delim || (comma_or_and && (self.low[offset] == "," || self.low[offset] == "and")));
            if !can_end && !can_go_on {
                continue;
            }
            let terms = self.read_term(pos, offset, depth);
            for term in terms.iter() {
                args.insert(from + count, term.clone());
                let mark = unknown.len();
                unknown.extend(term.unknown.iter().cloned());
                if can_end {
                    self.walk(next, offset, end, depth, functions_only, args, score + term.score, unknown, tense, words, out);
                }
                if can_go_on {
                    self.walk_list(next, offset + 1, end, depth, functions_only, args, from, count + 1, delim, score + term.score + 0.5, unknown, tense, words, out);
                }
                unknown.truncate(mark);
                args.remove(&(from + count));
            }
        }
    }

    //=======================================
    /// Add the readings of an accepting state: each template it accepts, scored by the fit
    /// of its arguments.
    #[allow(clippy::too_many_arguments)]
    fn accept(&mut self, state: &State, functions_only: bool, args: &BTreeMap<usize, TermP>, score: f64, unknown: &[String], tense: i32, words: &BitSet, out: &mut Vec<Reading>) {
        let g = self.g.clone();
        for accepting in &state.accepts {
            if accepting.is_function() != functions_only {
                continue;
            }
            if functions_only && accepting.negated {
                continue;
            }
            let mut value = score;
            let mut all_fit = true;
            let mut ill_typed = false;
            for (&arg, term) in args {
                let flags = g.taxonomy.fit(&accepting.relation, arg, term.constant.as_deref(), term.var_class.as_deref(), term.class_under.as_deref());
                value += flags as f64;
                if flags < 1 {
                    all_fit = false;
                }
                if self.type_check && g.taxonomy.breaks_domain(&accepting.relation, arg, term.constant.as_deref(), term.var_class.as_deref()) {
                    ill_typed = true;
                }
            }
            if ill_typed || (accepting.wordless && !all_fit) {
                continue;
            }
            value += self.name_bonus(accepting);
            out.push(Reading { accept: accepting.clone(), args: args.clone(), score: value, unknown: unknown.to_vec(), tense, words: words.clone() });
        }
    }

    //=======================================
    /// A small bonus for a template whose linked words name its relation.
    ///
    /// * `accept` - the template's acceptance
    ///
    /// Returns 0.25 or 0.
    fn name_bonus(&mut self, accept: &Accept) -> f64 {
        let key = format!("{}\t{}", accept.relation, accept.template);
        if let Some(&found) = self.name_bonus_cache.get(&key) {
            return found;
        }
        let rel = jstr::lower(&accept.relation);
        let mut all = String::new();
        let mut value = None;
        for m in re("&%([A-Za-z0-9-]+)").find_all(&accept.template) {
            let word = jstr::lower(m.group(1)).replace('-', "");
            if word == rel {
                value = Some(0.25);
                break;
            }
            all.push_str(&word);
        }
        let value = value.unwrap_or(if all == rel { 0.25 } else { 0.0 });
        self.name_bonus_cache.insert(key, value);
        value
    }

    //=======================================
    /// Whether a state can continue at a position.
    ///
    /// * `state` - the state
    /// * `pos` - the position
    /// * `end` - the end of the span
    ///
    /// Returns true if it can.
    fn can_follow(&mut self, state: &State, pos: usize, end: usize) -> bool {
        if pos == end {
            return state.is_accepting() || state.has_arg_edge();
        }
        if state.has_arg_edge() {
            return true;
        }
        for label in state.edges.keys() {
            if word_match(label, &self.low[pos]) > 0.0 || !self.word_matches(label, pos, end, 0).is_empty() {
                return true;
            }
        }
        false
    }

    // ------------------------------------------------------------------ noun phrases

    //=======================================
    /// The noun phrase readings of a span.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    /// * `depth` - the depth of function nesting
    ///
    /// Returns the readings.
    pub(crate) fn read_term(&mut self, index: usize, pos: usize, depth: usize) -> Rc<Vec<TermP>> {
        if let Some(found) = self.memo.term.get(&(index, pos, depth)) {
            return found.clone();
        }
        let out = Rc::new(self.read_term0(index, pos, depth));
        self.memo.term.insert((index, pos, depth), out.clone());
        out
    }

    //=======================================
    /// The noun phrase readings of a span (not memoized).
    fn read_term0(&mut self, index: usize, pos: usize, depth: usize) -> Vec<TermP> {
        let g = self.g.clone();
        let mut out = Vec::new();
        let len = pos - index;
        let first = self.low[index].clone();
        if let Some(pronoun) = self.quantified_pronoun_term(index, pos) {
            out.push(pronoun);
            return out;
        }
        if len == 1 && deictic_of(&first).is_some() {
            let r = self.deictic(&first);
            out.push(term(&r.var.clone(), KNOWN + 0.5, Vec::new(), vec![r.clone()], None, r.cls.as_deref()));
        }
        self.first_name_term(index, pos, &mut out);
        // a proper name that SUMO and WordNet don't know
        self.named_entity(index, pos, &mut out);
        if len == 1 && crate::jre::regex::matches(&self.toks[index], NUMBER) {
            out.push(number(&self.toks[index]));
        }
        if len == 1 && self.toks[index].starts_with('?') && self.toks[index].len() > 1 {
            out.push(term(&jstr::upper(&self.toks[index]), 2.0, Vec::new(), Vec::new(), None, None));
        }
        // the whole span is a known phrase: a constant
        let whole_key = self.join(index, pos);
        let whole = g.lookup_term(&whole_key);
        for sym in whole {
            out.push(term(sym, KNOWN + 0.5 * len as f64 + PRIOR_WEIGHT * g.prior(&whole_key, sym), Vec::new(), Vec::new(), Some(sym), None));
        }
        if len >= 2 && whole.is_empty() && (is_determiner(&first) || possessive_of(&first).is_some()) {
            self.noun_phrase(index, pos, &mut out);
        }
        if whole.is_empty() && !is_determiner(&first) && possessive_of(&first).is_none() && !self.singulars(&self.low[pos - 1]).is_empty() {
            self.bare_plural(index, pos, &mut out);
        }
        if depth < self.max_function_depth {
            self.function_terms(index, pos, depth, &mut out);
        }
        // "the patient's neck", "John's dog", "my mother's car"
        if len >= 2 && whole.is_empty() {
            self.genitive(index, pos, depth, &mut out);
        }
        // invented constant for a bare unknown phrase
        if out.is_empty() && self.allow_unknown_terms && self.inventable(index, pos) {
            let sym = self.camel(index, pos, false);
            if !sym.is_empty() {
                out.push(term(&sym, -2.0 - 0.75 * (len - 1) as f64, vec![sym.clone()], Vec::new(), Some(&sym), None));
            }
        }
        out
    }

    //=======================================
    /// A genitive, "OWNER's N" ("the patient's neck", "John's dog"): the owner is read from
    /// the words up to its last "'s" (or "s'"), and the noun as after "her": a relational noun
    /// gives its relation ("the patient's mother": mother), any other one possession. Not
    /// when the "'s" word and the next are a pair of words of a template.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    /// * `depth` - the depth of function nesting
    /// * `out` - the readings, added to
    fn genitive(&mut self, index: usize, pos: usize, depth: usize, out: &mut Vec<TermP>) {
        let Some(mark) = (index..pos - 1).rev().find(|&k| self.low[k].len() > 2 && (self.low[k].ends_with("'s") || self.low[k].ends_with("s'"))) else { return };
        // a template's own words ("the father's brother's daughter of %1") are its, not a genitive
        if self.template_bigrams().contains(&format!("{} {}", self.low[mark], self.low[mark + 1])) {
            return;
        }
        let owners = top(&self.genitive_owner(index, mark, depth), 2);
        if owners.is_empty() {
            return;
        }
        let noun = mark + 1;
        let mut classes: Vec<Nominal> = self.noun_classes(noun, pos).to_vec();
        let relational = if pos - noun == 1 { relational_of(&self.low[noun]) } else { None };
        if let Some((cls, _)) = relational {
            classes = vec![nominal(cls, 1.0, Vec::new())];
        }
        let var = format!("?@n{}x{}", index, pos);
        let known = KNOWN + 0.5 * (pos - index - 1) as f64;
        for owner in &owners {
            for nom in &classes {
                let mut conds = match relational {
                    Some((_, cond)) => vec![cond.replace("%X", &var).replace("%O", &owner.kif)],
                    None => vec![format!("(possesses {} {})", owner.kif, var)],
                };
                conds.extend(with_var(&nom.conds, &var));
                let r = Ref::new(&var, Some(&nom.cls), Quant::Def, true, index as i64, conds);
                self.var_class.insert(var.clone(), self.toks[pos - 1].clone());
                let mut refs = owner.refs.clone();
                refs.push(r);
                out.push(term(&var, known + nom.score + owner.score - KNOWN, owner.unknown.clone(), refs, None, Some(&nom.cls)));
            }
        }
    }

    //=======================================
    /// The readings of a genitive's owner: the words up to one ending in "'s" (or "s'"), read
    /// without the ending, with a memo of their own.
    ///
    /// * `index` - the start
    /// * `mark` - the position of the word with the ending
    /// * `depth` - the depth of function nesting
    ///
    /// Returns the readings.
    pub(crate) fn genitive_owner(&mut self, index: usize, mark: usize, depth: usize) -> Vec<TermP> {
        let low = self.low[mark].clone();
        let cut = if low.ends_with("'s") { 2 } else { 1 };
        let (saved_tok, saved_low, saved_memo) = (self.toks[mark].clone(), self.low.clone(), std::mem::take(&mut self.memo));
        self.toks[mark] = saved_tok[..saved_tok.len() - cut].to_string();
        let mut stripped = (*saved_low).clone();
        stripped[mark] = low[..low.len() - cut].to_string();
        self.low = Rc::new(stripped);
        let owners = self.read_term(index, mark + 1, depth).to_vec();
        self.toks[mark] = saved_tok;
        self.low = saved_low;
        self.memo = saved_memo;
        owners
    }

    //=======================================
    /// "everyone", "nobody", "no one", "everything": a quantified person or thing.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    ///
    /// Returns the reading, or None.
    fn quantified_pronoun_term(&mut self, index: usize, pos: usize) -> Option<TermP> {
        let len = pos - index;
        let phrase = match len {
            1 => self.low[index].clone(),
            2 => format!("{} {}", self.low[index], self.low[index + 1]),
            _ => return None,
        };
        let (quant, cls, name) = quantified_pronoun(&phrase)?;
        let var = format!("?@n{}x{}", index, pos);
        self.var_class.insert(var.clone(), format!("={}", name));
        let r = Ref::new(&var, Some(cls), Quant::of(quant), false, index as i64, Vec::new());
        Some(term(&var, KNOWN + 1.0, Vec::new(), vec![r], None, Some(cls)))
    }

    //=======================================
    /// A person's name: a capitalized first name, and capitalized words after it.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    /// * `out` - the readings, added to
    fn first_name_term(&mut self, index: usize, pos: usize, out: &mut Vec<TermP>) {
        if !jstr::is_upper(jstr::first_char(&self.toks[index])) || self.g.first_name(&self.low[index]).is_none() {
            return;
        }
        let len = pos - index;
        let all_caps = self.toks[index..pos].iter().all(|tok| {
            let c = jstr::first_char(tok);
            jstr::is_upper(c) && jstr::is_letter(c)
        });
        if !all_caps || len > 3 {
            return;
        }
        let name = self.toks[index..pos].join(" ");
        let score = KNOWN + 0.5 * len as f64 + PRIOR_WEIGHT + 0.25;
        if self.named_individuals {
            let found = self.individual(&name, Some("Human"), index, score);
            out.push(term(&found.kif, found.score, Vec::new(), found.refs.clone(), None, Some("Human")));
            return;
        }
        let stripped = re("[^A-Za-z0-9]").replace_all(&name, "");
        let var = format!("?@nm{}", stripped);
        self.var_class.insert(var.clone(), format!("={}", if len == 1 { jstr::upper(&stripped) } else { named_entities::initials(&name) }));
        let r = Ref::new(&var, Some("Human"), Quant::Def, false, index as i64, vec![format!("(names \"{}\" {})", name, var)]);
        out.push(term(&var, score, Vec::new(), vec![r], None, Some("Human")));
    }

    //=======================================
    /// A bare plural: "cars" -> an indefinite of Automobile; an unknown lower-case plural
    /// names a new class. A bare plural that opens a sentence is generic, a universal like
    /// "all cars": "dogs are mammals" -> (subclass DomesticDog Mammal).
    ///
    /// * `index` - the start
    /// * `pos` - the end
    /// * `out` - the readings, added to
    fn bare_plural(&mut self, index: usize, pos: usize, out: &mut Vec<TermP>) {
        let len = pos - index;
        let mut classes: Vec<Nominal> = self.noun_classes(index, pos).to_vec();
        let mut unknown = Vec::new();
        let mut score = KNOWN + 0.5 * len as f64 - 0.25;
        if classes.is_empty() && self.allow_unknown_terms && self.inventable(index, pos) && jstr::is_lower(jstr::first_char(&self.toks[pos - 1])) {
            let cls = self.camel(index, pos, true);
            classes = vec![nominal(&cls, 0.0, Vec::new())];
            unknown = vec![cls];
            score = -2.0 - 0.75 * (len - 1) as f64;
        }
        let quant = if index == 0 && self.inner_depth == 0 { Quant::Every } else { Quant::Exists };
        for nom in &classes {
            let var = format!("?@n{}x{}", index, pos);
            self.var_class.insert(var.clone(), self.toks[pos - 1].clone());
            let r = Ref::new(&var, Some(&nom.cls), quant, false, index as i64, with_var(&nom.conds, &var));
            out.push(term(&var, score + nom.score, unknown.clone(), vec![r], None, Some(&nom.cls)));
        }
    }

    //=======================================
    /// Nested function terms, typed by the function's range.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    /// * `depth` - the depth of function nesting
    /// * `out` - the readings, added to
    fn function_terms(&mut self, index: usize, pos: usize, depth: usize, out: &mut Vec<TermP>) {
        let readings = self.template_span(index, pos, depth + 1, true);
        let g = self.g.clone();
        for reading in readings.iter() {
            let mut refs = Vec::new();
            for term in reading.args.values() {
                refs.extend(term.refs.iter().cloned());
            }
            let function = &reading.accept.relation;
            out.push(term7(
                &super::render::build(&reading.accept, &reading.args),
                reading.score - 0.5 - 2.0 * reading.unknown.len() as f64,
                reading.unknown.clone(),
                refs,
                None,
                g.taxonomy.range(function).as_deref(),
                g.taxonomy.range_subclass(function).as_deref(),
            ));
        }
    }

    //=======================================
    /// A proper name: with a kind ("Roaring Creek", "Acme Inc"), a person ("Narendra
    /// Modi", "Dr. Smith"), or an individual of unknown type.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    /// * `out` - the readings, added to
    fn named_entity(&mut self, index: usize, pos: usize, out: &mut Vec<TermP>) {
        let len = pos - index;
        if !self.name_span(index, pos) {
            return;
        }
        let form = self.low[index].clone();
        let first_name = self.g.first_name(&form).is_some();
        if first_name && len == 1 {
            return;
        }
        let doubt = self.name_doubt(index, pos, first_name);
        let first_bare = named_entities::bare(&form).to_string();
        let last = named_entities::bare(&self.low[pos - 1]).to_string();
        let titled = len >= 2 && (named_entities::COURTESY_TITLES.contains(first_bare.as_str()) || named_entities::OFFICE_TITLES.contains(first_bare.as_str()));
        let mut start_pos = if titled { index + 1 } else { index };
        if titled && self.toks[start_pos] == "." {
            start_pos += 1;
        }
        if start_pos >= pos {
            return;
        }
        let name = re("\\s+\\.").replace_all(&self.words(start_pos, pos), ".");
        let mut kinds: Vec<(String, f64)> = Vec::new();
        if len >= 2 && !titled {
            if named_entities::COMPANY_SUFFIXES.contains(last.as_str()) && self.g.taxonomy.is_known("Corporation") {
                kinds.push(("Corporation".to_string(), 1.0));
            } else {
                kinds.extend(self.kinds_of(&self.low[pos - 1]));
                if kinds.is_empty() && named_entities::PLACE_PREFIXES.contains(first_bare.as_str()) {
                    kinds.extend(self.kinds_of(&first_bare));
                }
            }
        }
        for (kind, prior) in &kinds {
            let var = format!("?@ne{}x{}", index, pos);
            self.var_class.insert(var.clone(), format!("={}", named_entities::initials(&name)));
            let r = Ref::new(&var, Some(kind), Quant::Def, false, index as i64, vec![format!("(names \"{}\" {})", name, var)]);
            out.push(term(&var, KNOWN + 0.5 * len as f64 + 0.25 - doubt + PRIOR_WEIGHT * prior, Vec::new(), vec![r], None, Some(kind)));
        }
        if !kinds.is_empty() || (first_name && !titled) {
            return;
        }
        // a person, or for one word an individual of unknown type
        let given = named_entities::EXTRA_GIVEN_NAMES.contains(form.as_str()) || (titled && start_pos < pos);
        let name_words = pos - start_pos;
        if titled || name_words >= 2 {
            if name_words > 4 {
                return;
            }
            let found = self.individual(&name, Some("Human"), index, KNOWN + 0.5 * len as f64 + if given { 0.5 } else { 0.25 } - doubt);
            out.push(found);
        } else {
            let found = self.individual(&name, None, index, KNOWN + 0.25 - doubt);
            out.push(found);
            if given {
                let person = self.individual(&name, Some("Human"), index, KNOWN + 0.5 - doubt);
                out.push(person);
            }
        }
    }

    //=======================================
    /// Whether a span may be a proper name: capitalized words (and connectives), no
    /// determiner or function word first, and not a whole phrase SUMO or WordNet has.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    ///
    /// Returns true if it may.
    fn name_span(&self, index: usize, pos: usize) -> bool {
        let len = pos - index;
        if len > 6 || !named_entities::capitalized(&self.toks[index]) || !named_entities::capitalized(&self.toks[pos - 1]) {
            return false;
        }
        for mark in index..pos {
            if !named_entities::capitalized(&self.toks[mark]) && !named_entities::CONNECTIVES.contains(self.low[mark].as_str()) {
                return false;
            }
        }
        let form = &self.low[index];
        if is_determiner(form) || possessive_of(form).is_some() || quantifier_of(form).is_some() || deictic_of(form).is_some() || is_function_word(form) || is_be(form) || quantified_pronoun(form).is_some() || (len >= 2 && quantified_pronoun(&format!("{} {}", form, self.low[index + 1])).is_some()) {
            return false;
        }
        self.g.lookup_term(&self.join(index, pos)).is_empty()
    }

    //=======================================
    /// The doubt of a capitalized name at the start of a clause whose words are all known
    /// ("Smith approves": the capital may only start the sentence).
    ///
    /// * `index` - the start
    /// * `pos` - the end
    /// * `first_name` - whether it starts with a first name
    ///
    /// Returns 1.5 or 0.
    fn name_doubt(&self, index: usize, pos: usize, first_name: bool) -> f64 {
        let clause_start = index == 0 || is_clause_opener(&self.low[index - 1]);
        if !clause_start || first_name {
            return 0.0;
        }
        for mark in index..pos {
            if !self.known_word_at(mark) {
                return 0.0;
            }
        }
        1.5
    }

    //=======================================
    /// A named individual: a constant (with its names atom), or without invented terms a
    /// definite variable.
    ///
    /// * `name` - the name
    /// * `cls` - its class, if known
    /// * `pos` - its position
    /// * `score` - the score
    ///
    /// Returns the reading.
    fn individual(&mut self, name: &str, cls: Option<&str>, pos: usize, score: f64) -> TermP {
        let mut sym = re("[^A-Za-z0-9]").replace_all(name, "");
        if sym.is_empty() {
            sym = "Name".to_string();
        }
        if !jstr::is_letter(jstr::first_char(&sym)) {
            sym = format!("N{}", sym);
        }
        if !self.allow_unknown_terms {
            let var = format!("?@nm{}", sym);
            self.var_class.insert(var.clone(), format!("={}", if name.contains(' ') { named_entities::initials(name) } else { jstr::upper(&sym) }));
            let r = Ref::new(&var, Some(cls.unwrap_or("Entity")), Quant::Def, false, pos as i64, vec![format!("(names \"{}\" {})", name, var)]);
            return term(&var, score, Vec::new(), vec![r], None, cls);
        }
        let tax = &self.g.taxonomy;
        if tax.is_known(&sym) && !cls.is_some_and(|cls| tax.is_instance(&sym, cls)) {
            sym.push('1');
        }
        let r = Ref::new(&sym, cls, Quant::Def, false, pos as i64, vec![format!("(names \"{}\" {})", name, sym)]);
        term(&sym, score, vec![sym.clone()], vec![r], None, cls)
    }

    //=======================================
    /// The kinds a head word of a name gives (classes of objects, agents or regions).
    ///
    /// * `word` - the word
    ///
    /// Returns the two likeliest (class, prior) pairs.
    fn kinds_of(&self, word: &str) -> Vec<(String, f64)> {
        let tax = &self.g.taxonomy;
        let mut out = Vec::new();
        for sym in self.g.lookup_term(word) {
            if !tax.is_class(sym) || !(tax.is_subclass(sym, "Object") || tax.is_subclass(sym, "Agent") || tax.is_subclass(sym, "Region")) {
                continue;
            }
            let prior = self.g.prior(word, sym);
            if prior < 0.2 {
                continue;
            }
            out.push((sym.clone(), prior));
        }
        out.sort_by(|a, b| (-a.1).total_cmp(&(-b.1)));
        out.truncate(2);
        out
    }

    //=======================================
    /// Whether the words of a span are all in lower case.
    ///
    /// * `begin` - the start
    /// * `until` - the end
    ///
    /// Returns true if they are.
    fn lower_case(&self, begin: usize, until: usize) -> bool {
        (begin..until).all(|mark| self.toks[mark] == self.low[mark])
    }

    //=======================================
    /// Whether the lexicon knows the word at a position (as a term, an adjective or adverb,
    /// or a verb).
    ///
    /// * `mark` - the position
    ///
    /// Returns true if it does.
    pub(crate) fn known_word_at(&self, mark: usize) -> bool {
        let word = &self.low[mark];
        if named_entities::CONNECTIVES.contains(word.as_str()) || !self.g.lookup_term(word).is_empty() || crate::tokenizer::age_of(word).is_some() {
            return true;
        }
        if ['a', 'r'].iter().any(|&pos| !self.g.word_net_senses(pos, word).is_empty()) {
            return true;
        }
        self.verb_lemmas(word).iter().any(|lemma| !self.g.word_net_senses('v', lemma).is_empty())
    }

    //=======================================
    /// The readings of a span whose last word lost a suffix ('s).
    ///
    /// * `index` - the start
    /// * `pos` - the end
    /// * `last_stem` - the last word without the suffix
    ///
    /// Returns the readings.
    fn read_term_stripped(&self, index: usize, pos: usize, last_stem: &str) -> Vec<TermP> {
        let mut out = Vec::new();
        if pos - index == 1 && crate::jre::regex::matches(last_stem, NUMBER) {
            out.push(number(last_stem));
        }
        let phrase = format!("{}{}", if pos - index > 1 { format!("{} ", self.join(index, pos - 1)) } else { String::new() }, last_stem);
        for sym in self.g.lookup_term(&phrase) {
            out.push(term(sym, KNOWN + 0.5 * (pos - index) as f64 + PRIOR_WEIGHT * self.g.prior(&phrase, sym), Vec::new(), Vec::new(), Some(sym), None));
        }
        out
    }

    //=======================================
    /// Whether a symbol may name the class of a noun (a class, or an unknown capitalized
    /// symbol).
    ///
    /// * `sym` - the symbol
    ///
    /// Returns true if it may.
    fn nameable(&self, sym: &str) -> bool {
        let tax = &self.g.taxonomy;
        tax.is_class(sym) || (!tax.is_known(sym) && jstr::is_upper(jstr::first_char(sym)))
    }

    //=======================================
    /// A determiner or possessive with a noun: a quantified referent of the noun's class,
    /// or a constant ("the arcsine").
    ///
    /// * `index` - the start
    /// * `pos` - the end
    /// * `out` - the readings, added to
    fn noun_phrase(&mut self, index: usize, pos: usize, out: &mut Vec<TermP>) {
        let g = self.g.clone();
        let tax = &g.taxonomy;
        let first = self.low[index].clone();
        let mut noun = index + 1;
        let possessive = possessive_of(&first).is_some();
        let definite = first == "the" || is_demonstrative(&first);
        let quant = if possessive || definite {
            Quant::Def
        } else if first == "a" && self.low[index + 1] == "few" {
            noun = index + 2;
            Quant::Few
        } else {
            quantifier_of(&first).unwrap_or(Quant::Exists)
        };
        if noun >= pos {
            return;
        }
        let var = format!("?@n{}x{}", index, pos);
        let owner = if possessive { Some(self.deictic(possessive_of(&first).unwrap())) } else { None };
        let mut known = KNOWN + 0.5 * (pos - index - 1) as f64;
        let mut classes: Vec<Nominal> = self.noun_classes(noun, pos).to_vec();
        if possessive && pos - noun == 1 {
            if let Some((cls, _)) = relational_of(&self.low[noun]) {
                classes = vec![nominal(cls, 1.0, Vec::new())];
            }
        }
        let noun_key = self.join(noun, pos);
        if !possessive && (quant == Quant::Exists || quant == Quant::Some || quant == Quant::Def) {
            for sym in g.lookup_term(&noun_key) {
                if !self.nameable(sym) && !(self.lower_case(noun, pos) && tax.is_instance(sym, "AutonomousAgent")) {
                    out.push(term(sym, known - 0.5 + PRIOR_WEIGHT * g.prior(&noun_key, sym), Vec::new(), Vec::new(), Some(sym), None));
                }
            }
        }
        let mut unknown = Vec::new();
        if classes.is_empty() && self.allow_unknown_terms && self.inventable(noun, pos) && (out.is_empty() || possessive) {
            let cls = self.camel(noun, pos, true);
            if cls.is_empty() {
                return;
            }
            classes.push(nominal(&cls, 0.0, Vec::new()));
            unknown = vec![cls];
            known = -2.0 - 0.75 * (pos - noun - 1) as f64;
        }
        let plural = index == 0 && (matches!(first.as_str(), "these" | "those") || ((possessive || definite) && !self.singulars(&self.low[pos - 1]).is_empty()));
        for nom in &classes {
            let mut conds = Vec::new();
            let relational = if possessive { relational_of(&self.low[pos - 1]) } else { None };
            if let Some((cls, _)) = relational {
                if nom.cls != cls {
                    continue;
                }
            }
            if plural && relational.is_none() {
                let group = self.group(index, pos, &var, &nom.cls, owner.as_ref(), definite, with_var(&nom.conds, &var));
                out.push(term(&var, known + nom.score + if possessive { 0.5 } else { 0.0 }, unknown.clone(), group, None, Some(&nom.cls)));
                continue;
            }
            if let Some((_, cond)) = relational {
                conds.push(cond.replace("%X", &var).replace("%O", &owner.as_ref().unwrap().var));
            } else if let Some(owner) = &owner {
                conds.push(format!("(possesses {} {})", owner.var, var));
            }
            conds.extend(with_var(&nom.conds, &var));
            let r = Ref::new(&var, Some(&nom.cls), quant, definite, index as i64, conds);
            self.var_class.insert(var.clone(), self.toks[pos - 1].clone());
            let refs = match &owner {
                Some(owner) => vec![owner.clone(), r],
                None => vec![r],
            };
            out.push(term(&var, known + nom.score + if possessive { 0.5 } else { 0.0 }, unknown.clone(), refs, None, Some(&nom.cls)));
        }
    }

    //=======================================
    /// The referents of a definite or possessive plural ("my dogs", "these dogs"): a
    /// presupposed Collection whose memberType is the noun's class (and which the owner
    /// possesses), and its members, each of which the clause is about.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    /// * `member` - the members' variable
    /// * `cls` - the noun's class
    /// * `owner` - the owner of a possessive
    /// * `definite` - whether it may join an earlier collection like it
    /// * `member_conds` - the noun's conditions on a member
    ///
    /// Returns the referents: the owner, the collection, then the member.
    #[allow(clippy::too_many_arguments)]
    fn group(&mut self, index: usize, pos: usize, member: &str, cls: &str, owner: Option<&RefP>, definite: bool, member_conds: Vec<String>) -> Vec<RefP> {
        let collection = format!("?@ng{}x{}", index, pos);
        self.var_class.insert(collection.clone(), "=G".to_string());
        self.var_class.insert(member.to_string(), self.toks[pos - 1].clone());
        let mut group_conds = vec![format!("(memberType {} {})", collection, cls)];
        if let Some(owner) = owner {
            group_conds.push(format!("(possesses {} {})", owner.var, collection));
        }
        let mut conds = vec![format!("(member {} {})", member, collection)];
        conds.extend(member_conds);
        let mut refs: Vec<RefP> = owner.into_iter().cloned().collect();
        refs.push(Ref::new(&collection, Some("Collection"), Quant::Def, definite, index as i64, group_conds));
        refs.push(Ref::new(member, Some(cls), Quant::Every, false, index as i64, conds));
        refs
    }

    //=======================================
    /// The classes a span names as adjectives and a head noun.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    ///
    /// Returns the nominals.
    pub(crate) fn noun_classes(&mut self, index: usize, pos: usize) -> Rc<Vec<Nominal>> {
        if let Some(found) = self.memo.nominal.get(&(index, pos)) {
            return found.clone();
        }
        let mut out = Vec::new();
        let mut mid = index;
        // the longest known phrase: a multiword termFormat ("stiff neck", NeckStiffness) is
        // not also read as an adjective and a shorter head (a Neck that is stiff)
        let last = if pos - index >= 2 && self.whole_term_format(index, pos) { index } else { index + 3 };
        while mid < pos && mid <= last {
            let heads = self.head_classes(mid, pos);
            if heads.is_empty() {
                mid += 1;
                continue;
            }
            let mut adjs = Vec::new();
            let mut accepted = true;
            for begin in index..mid {
                let word = self.low[begin].clone();
                if let Some(age) = age_condition(&word) {
                    adjs.push(vec![(age, 1.0)]);
                    continue;
                }
                let senses = self.attribute_senses('a', &word, "attribute", "%V", &format!("a{}", begin));
                if senses.is_empty() {
                    accepted = false;
                    break;
                }
                adjs.push(senses);
            }
            if !accepted {
                mid += 1;
                continue;
            }
            for (cls, prior, attr) in &heads {
                for combo in product(&adjs) {
                    let mut score = PRIOR_WEIGHT * prior;
                    let mut conds = Vec::new();
                    if let Some(attr) = attr {
                        conds.push(format!("(attribute %V {})", attr));
                    }
                    for (cond, cond_prior) in &combo {
                        conds.push(cond.clone());
                        score += PRIOR_WEIGHT * cond_prior;
                    }
                    out.push(Nominal { cls: cls.clone(), score, conds, attribute_noun: attr.is_some() });
                }
            }
            mid += 1;
        }
        // an age alone names a person of that age ("an eight-year-old")
        if pos == index + 1 && out.is_empty() {
            if let Some(age) = age_condition(&self.low[index]) {
                out.push(Nominal { cls: "Human".to_string(), score: 0.0, conds: vec![age], attribute_noun: false });
            }
        }
        let out = Rc::new(out);
        self.memo.nominal.insert((index, pos), out.clone());
        out
    }

    //=======================================
    /// Whether a span, with its last word or one of the last word's singulars, is a
    /// termFormat phrase of some symbol.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    ///
    /// Returns true if it is.
    fn whole_term_format(&self, index: usize, pos: usize) -> bool {
        let head = if pos - index > 1 { format!("{} ", self.join(index, pos - 1)) } else { String::new() };
        let mut forms = vec![self.low[pos - 1].clone()];
        forms.extend(self.singulars(&self.low[pos - 1]));
        forms.iter().any(|form| self.g.names_term_format(&format!("{}{}", head, form)))
    }

    //=======================================
    /// The classes a head noun names (its singular forms too); an attribute noun names a
    /// person, organism or object with the attribute.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    ///
    /// Returns (class, prior, attribute) triples.
    fn head_classes(&self, index: usize, pos: usize) -> Vec<(String, f64, Option<String>)> {
        let tax = &self.g.taxonomy;
        let mut out = Vec::new();
        let mut seen = HashSet::default();
        let head = if pos - index > 1 { format!("{} ", self.join(index, pos - 1)) } else { String::new() };
        let mut forms = vec![self.low[pos - 1].clone()];
        forms.extend(self.singulars(&self.low[pos - 1]));
        for form in &forms {
            let key = format!("{}{}", head, form);
            for sym in self.g.lookup_term(&key) {
                let prior = self.g.prior(&key, sym);
                if self.nameable(sym) && seen.insert(sym.clone()) {
                    out.push((sym.clone(), prior, None));
                } else if !tax.is_class(sym) && tax.is_instance(sym, "Attribute") && seen.insert(sym.clone()) {
                    // a social role is a person's; a biological attribute ("a male", "a
                    // diabetic") an organism's
                    let bearer = if tax.is_instance(sym, "SocialRole") {
                        "Human"
                    } else if tax.is_instance(sym, "BiologicalAttribute") {
                        "Organism"
                    } else {
                        "Object"
                    };
                    out.push((bearer.to_string(), prior, Some(sym.clone())));
                }
            }
        }
        out
    }

    //=======================================
    /// A guess at a noun's singular.
    ///
    /// * `word` - the noun
    ///
    /// Returns the singular (the word itself if it is not plural).
    pub(crate) fn singular_guess(&self, word: &str) -> String {
        if let Some(irr) = irregular_plural(word) {
            return irr.to_string();
        }
        if self.singulars(word).is_empty() {
            return word.to_string();
        }
        if word.ends_with("ies") && word.chars().count() > 4 {
            return format!("{}y", &word[..word.len() - 3]);
        }
        if crate::jre::regex::matches(word, ".*(ch|sh|x|z|ss)es") {
            return word[..word.len() - 2].to_string();
        }
        word[..word.len() - 1].to_string()
    }

    //=======================================
    /// The possible singulars of a noun (noun.exc, irregular plurals, suffixes).
    ///
    /// * `word` - the noun
    ///
    /// Returns them (none if the word is not plural).
    pub(crate) fn singulars(&self, word: &str) -> Vec<String> {
        let mut out: Vec<String> = self.g.exception_bases('n', word).to_vec();
        if let Some(irr) = irregular_plural(word) {
            if !out.iter().any(|item| item == irr) {
                out.push(irr.to_string());
            }
        }
        if !out.is_empty() {
            return out;
        }
        if word.chars().count() < 3 || !word.ends_with('s') || word.ends_with("ss") || word.ends_with("us") || word.ends_with("is") {
            return out;
        }
        if word.ends_with("ies") && word.chars().count() > 4 {
            out.push(format!("{}y", &word[..word.len() - 3]));
        }
        if word.ends_with("ves") {
            out.push(format!("{}f", &word[..word.len() - 3]));
            out.push(format!("{}fe", &word[..word.len() - 3]));
        }
        if word.ends_with("es") {
            out.push(word[..word.len() - 2].to_string());
        }
        out.push(word[..word.len() - 1].to_string());
        out
    }

    //=======================================
    /// The referent of a deictic word.
    ///
    /// * `word` - the word
    ///
    /// Returns the referent.
    pub(crate) fn deictic(&self, word: &str) -> RefP {
        let (name, cls) = deictic_of(word).unwrap_or(("X", "Entity"));
        Ref::new(&format!("?@{}", name), Some(cls), Quant::Def, false, -1, Vec::new())
    }

    //=======================================
    /// Whether a span may be an invented term: capitalized words or numbers, no function
    /// word, and not a known word that only starts the sentence.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    ///
    /// Returns true if it may.
    pub(crate) fn inventable(&self, index: usize, pos: usize) -> bool {
        for mark in index..pos {
            if is_function_word(&self.low[mark]) {
                return false;
            }
            let initial = jstr::first_char(&self.toks[mark]);
            if !jstr::is_upper(initial) && !jstr::is_digit(initial) {
                return false;
            }
            if mark == 0 && jstr::is_upper(initial) && self.known_word(&self.low[mark]) {
                return false;
            }
        }
        true
    }

    //=======================================
    /// Whether the lexicon knows a word in any part of speech.
    ///
    /// * `word` - the word
    ///
    /// Returns true if it does.
    fn known_word(&self, word: &str) -> bool {
        if !self.g.lookup_term(word).is_empty() {
            return true;
        }
        if ['n', 'v', 'a', 'r'].iter().any(|&pos| !self.g.word_net_senses(pos, word).is_empty()) {
            return true;
        }
        if self.singulars(word).iter().any(|singular| !self.g.lookup_term(singular).is_empty()) {
            return true;
        }
        !self.verb_lemmas(word).is_empty()
    }

    //=======================================
    /// The lower-case words of a span.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    ///
    /// Returns them joined.
    pub(crate) fn join(&self, index: usize, pos: usize) -> String {
        self.low[index..pos].join(" ")
    }
}

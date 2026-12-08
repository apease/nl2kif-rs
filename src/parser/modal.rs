//! Modality and the other constructions read before the plain readings: "because" clauses,
//! special constructions, events in order, passives, causation, modal verbs ("can",
//! "must"), deontic participles ("is allowed to"), conferring verbs ("allows X to"), and
//! attitudes ("wants to", "likes eggs").

use super::clauses::{passive_deontic, re};
use super::*;

//=======================================
/// The modal a negated modal contracts ("can't" -> can).
///
/// * `word` - the word
///
/// Returns the modal, or None.
fn negated_modal(word: &str) -> Option<&'static str> {
    Some(match word {
        "cannot" | "can't" => "can",
        "couldn't" => "could",
        "mustn't" => "must",
        "shouldn't" => "should",
        "mightn't" => "might",
        _ => return None,
    })
}

//=======================================
/// The kind of right or duty a conferring verb gives ("allows" -> right).
///
/// * `word` - the verb form
///
/// Returns right, obligation or prohibition, or None.
fn conferring(word: &str) -> Option<&'static str> {
    Some(match word {
        "allow" | "allows" | "allowed" | "permit" | "permits" | "permitted" | "authorize" | "authorizes" | "authorized" | "entitle" | "entitles" | "entitled" | "let" | "lets" => "right",
        "require" | "requires" | "required" | "oblige" | "obliges" | "obliged" | "obligate" | "obligates" | "obligated" | "order" | "orders" | "ordered" | "force" | "forces" | "forced" | "command" | "commands" | "commanded" | "compel" | "compels" | "compelled" => "obligation",
        "forbid" | "forbids" | "forbade" | "forbidden" | "prohibit" | "prohibits" | "prohibited" | "ban" | "bans" | "banned" => "prohibition",
        _ => return None,
    })
}

//=======================================
/// Whether a word is an attitude verb ("wants", "likes").
///
/// * `word` - the word
///
/// Returns true if it is.
pub(crate) fn is_attitude(word: &str) -> bool {
    matches!(
        word,
        "want" | "wants" | "wanted" | "like" | "likes" | "liked" | "love" | "loves" | "loved" | "desire" | "desires" | "desired" | "wish" | "wishes" | "wished" | "enjoy" | "enjoys" | "enjoyed"
    )
}

impl Parser {
    //=======================================
    /// The readings of constructions other than plain spans: because, special
    /// constructions, because of, purposes, weather, events in order, passives, causation
    /// and modal words.
    ///
    /// * `sentence` - the sentence
    ///
    /// Returns the readings, or none.
    pub(crate) fn modal_readings(&mut self, sentence: &str) -> Vec<ParseResult> {
        let raw_words = tokenizer::tokenize(sentence);
        if let Some(because) = self.because_clause(&raw_words) {
            return because;
        }
        let mut out = Vec::new();
        if let Some(special) = self.special_construction(&raw_words) {
            out.push(special);
            return out;
        }
        let because_of = self.because_of(&raw_words);
        if !because_of.is_empty() {
            out.extend(because_of);
            return out;
        }
        if let Some(purpose) = self.purpose(&raw_words) {
            out.push(purpose);
        }
        // "It's cold today": the weather here, or how the speaker feels
        if let Some(weather) = self.weather(&raw_words) {
            out.push(weather);
            if let Some(feel) = self.feeling(&raw_words) {
                out.push(feel);
            }
            return out;
        }
        if let Some(ordered) = self.temporal_clauses(&raw_words) {
            out.push(ordered);
            return out;
        }
        if let Some(passive) = self.passive(&raw_words) {
            out.push(passive);
        }
        if let Some(caused) = self.causal_clause(&raw_words) {
            out.push(caused);
        }
        self.add_modal_word_readings(sentence, &mut out);
        out
    }

    //=======================================
    /// Read "S1 because S2" and "Because S2, S1".
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the readings, or None if there is no such clause.
    fn because_clause(&mut self, raw_words: &[String]) -> Option<Vec<ParseResult>> {
        let len = raw_words.len();
        for until in 0..len {
            if !jstr::eq_ignore_case(&raw_words[until], "because") {
                continue;
            }
            if until + 1 < len && jstr::eq_ignore_case(&raw_words[until + 1], "of") {
                return None;
            }
            let (effect, reason);
            if until == 0 {
                let comma = (1..len).find(|&col| raw_words[col] == ",")?;
                if comma < 2 || comma >= len - 1 {
                    return None;
                }
                reason = raw_words[1..comma].join(" ");
                effect = raw_words[comma + 1..].join(" ");
            } else if until < len - 1 {
                effect = re("\\s*,$").replace_all(&raw_words[..until].join(" "), "");
                reason = raw_words[until + 1..].join(" ");
            } else {
                return None;
            }
            return Some(self.because(&effect, &reason));
        }
        None
    }

    //=======================================
    /// The special constructions: used for, a kind for or with, "this is a N", definitions, device states, comparison and
    /// measurement, neither/nor, too many, only at.
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the first reading found, or None.
    fn special_construction(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        if let Some(found) = self.used_for(raw_words) {
            return Some(found);
        }
        if let Some(found) = self.kind_for(raw_words) {
            return Some(found);
        }
        if let Some(found) = self.kind_with(raw_words) {
            return Some(found);
        }
        if let Some(found) = self.deictic_copula(raw_words) {
            return Some(found);
        }
        if let Some(found) = self.generic_copula(raw_words) {
            return Some(found);
        }
        if let Some(found) = self.device_state(raw_words) {
            return Some(found);
        }
        if let Some(found) = self.gradable(raw_words) {
            return Some(found);
        }
        if let Some(found) = self.neither_nor(raw_words) {
            return Some(found);
        }
        if let Some(found) = self.too_many(raw_words) {
            return Some(found);
        }
        self.only_at(raw_words)
    }

    //=======================================
    /// Read "S1 after S2", "After S2, S1", "S1 before S2", "S1 while S2".
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    fn temporal_clauses(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        for until in 0..raw_words.len() {
            let connective = jstr::lower(&raw_words[until]);
            if !(connective == "after" || connective == "before" || connective == "while") {
                continue;
            }
            let (first, second): (Vec<String>, Vec<String>);
            if until == 0 {
                let comma = raw_words.iter().position(|word| word == ",")?;
                if comma < 2 {
                    return None;
                }
                second = raw_words[1..comma].to_vec();
                first = raw_words[comma + 1..].to_vec();
            } else {
                first = raw_words[..until].to_vec();
                second = raw_words[until + 1..].to_vec();
            }
            if first.is_empty() || second.is_empty() {
                return None;
            }
            return self.temporal_order(&first, &second, &connective);
        }
        None
    }

    //=======================================
    /// Read "SUBJ caused OBJ".
    ///
    /// * `raw_words` - the tokens
    ///
    /// Returns the reading, or None.
    fn causal_clause(&mut self, raw_words: &[String]) -> Option<ParseResult> {
        for col in 1..raw_words.len().saturating_sub(1) {
            let word = jstr::lower(&raw_words[col]);
            if word == "cause" || word == "causes" || word == "caused" {
                return self.causal(&raw_words[..col].to_vec(), &raw_words[col + 1..].to_vec());
            }
        }
        None
    }

    //=======================================
    /// Add the readings of the first modal word, deontic participle, conferring verb or
    /// attitude verb.
    ///
    /// * `sentence` - the sentence
    /// * `out` - the readings so far
    fn add_modal_word_readings(&mut self, sentence: &str, out: &mut Vec<ParseResult>) {
        let pairs = tokenizer::normalize(&tokenizer::tokenize(sentence));
        let count = pairs.len();
        let tokens: Vec<String> = pairs.iter().map(|pair| pair.0.clone()).collect();
        let lower: Vec<String> = pairs.iter().map(|pair| pair.1.clone()).collect();
        for mid in 1..count.saturating_sub(1) {
            let word = lower[mid].clone();
            if is_attitude(&word) {
                self.add_attitude_readings(sentence, &tokens, &lower, mid, out);
                return;
            }
            let mut neg = false;
            let mut modal = None;
            let mut vp = mid + 1;
            if let Some(base) = negated_modal(&word) {
                modal = Some(base.to_string());
                neg = true;
            } else if matches!(word.as_str(), "can" | "may" | "could" | "might" | "must" | "should" | "ought") {
                modal = Some(word.clone());
                if word == "ought" && vp < count && lower[vp] == "to" {
                    vp += 1;
                }
                if vp < count && lower[vp] == "not" {
                    neg = true;
                    vp += 1;
                }
            }
            if let Some(modal) = modal {
                if vp < count {
                    let found = self.modal(sentence, &tokens, &lower, 0, mid, None, vp, count, &modal, neg, mid);
                    out.extend(found);
                    return;
                }
            }
            // "X is allowed to VP", "X is not permitted to VP"
            if matches!(word.as_str(), "is" | "are" | "am" | "was" | "were") && mid + 2 < count {
                let mut pos = mid + 1;
                let mut notted = false;
                if lower[pos] == "not" {
                    notted = true;
                    pos += 1;
                }
                if pos + 1 < count {
                    if let Some(kind) = passive_deontic(&lower[pos]) {
                        if (lower[pos + 1] == "to" || lower[pos + 1] == "from") && pos + 2 < count {
                            let found = self.modal(sentence, &tokens, &lower, 0, mid, None, pos + 2, count, &format!("passive:{}", kind), notted, pos);
                            out.extend(found);
                            return;
                        }
                    }
                }
            }
            // "Y allows X to VP"
            if let Some(kind) = conferring(&word) {
                for to in mid + 2..count.saturating_sub(1) {
                    if lower[to] == "to" || (lower[to] == "from" && kind == "prohibition") {
                        let found = self.modal(sentence, &tokens, &lower, mid + 1, to, Some((0, mid)), to + 1, count, &format!("confer:{}", kind), false, mid);
                        out.extend(found);
                        break;
                    }
                }
            }
        }
    }

    //=======================================
    /// Add the readings of an attitude: "John wants to eat eggs", "John likes eating
    /// eggs", "John likes eggs".
    ///
    /// * `sentence` - the sentence
    /// * `tokens` - its tokens
    /// * `lower` - the same in lower case
    /// * `mid` - the attitude verb's position
    /// * `out` - the readings so far
    fn add_attitude_readings(&mut self, sentence: &str, tokens: &[String], lower: &[String], mid: usize, out: &mut Vec<ParseResult>) {
        let count = tokens.len();
        if lower[mid + 1] == "to" && mid + 2 < count {
            let found = self.modal(sentence, tokens, lower, 0, mid, None, mid + 2, count, "desire", false, mid);
            out.extend(found);
            return;
        }
        if lower[mid + 1].ends_with("ing") && !self.verb_lemmas(&lower[mid + 1]).is_empty() {
            let found = self.modal(sentence, tokens, lower, 0, mid, None, mid + 1, count, "desire", false, mid);
            out.extend(found);
            if !out.is_empty() {
                return;
            }
        }
        let found = self.wants_object(sentence, 0, mid, mid + 1, count);
        out.extend(found);
    }

    //=======================================
    /// Read a modal construction: the inner clause (its subject a variable, without
    /// tense), composed with the agent (and grantor) read as terms of the whole sentence.
    ///
    /// * `sentence` - the sentence
    /// * `tokens` - its tokens
    /// * `_items` - the same in lower case
    /// * `begin` - where the agent starts
    /// * `until` - where it ends
    /// * `grantor` - where the grantor starts and ends, if any
    /// * `vp` - where the inner verb phrase starts
    /// * `end` - where it ends
    /// * `kind` - the modal kind
    /// * `neg` - whether it is negated
    /// * `key_word` - the position of the modal word
    ///
    /// Returns the readings.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn modal(&mut self, sentence: &str, tokens: &[String], _items: &[String], begin: usize, until: usize, grantor: Option<(usize, usize)>, vp: usize, end: usize, kind: &str, neg: bool, key_word: usize) -> Vec<ParseResult> {
        let agent_var = "?AGENT";
        let mut vp_words: Vec<String> = tokens[vp..end].to_vec();
        if !vp_words.is_empty() && jstr::lower(&vp_words[0]).ends_with("ing") {
            let lemmas = self.verb_lemmas(&jstr::lower(&vp_words[0]));
            if !lemmas.is_empty() {
                vp_words[0] = lemmas[0].clone();
            }
        }
        let inner = format!("{} {}", agent_var, vp_words.join(" "));
        let saved = self.tense_mode;
        self.inner_depth += 1;
        self.tense_mode = TenseMode::Ignore;
        let inner_readings = self.parse_plain(&inner);
        self.tense_mode = saved;
        self.inner_depth -= 1;
        if inner_readings.is_empty() {
            return Vec::new();
        }
        self.normalize(&tokenizer::tokenize(sentence));
        self.memo = Memo::default();
        self.var_class = HashMap::default();
        let len = self.toks.len();
        if until > len || grantor.is_some_and(|g| g.1 > len) {
            return Vec::new();
        }
        // a template whose own words include the modal word is a reading of its own
        let mut template_penalty = 0.0;
        for reading in self.template_span(0, len, 0, false).iter() {
            if key_word >= len || !reading.words.get(key_word) || reading.words.cardinality() < 2 {
                continue;
            }
            let typed = reading.args.iter().all(|(arg, term)| !self.misfit(&reading.accept.relation, *arg, Some(term)));
            if typed {
                return Vec::new();
            }
            template_penalty = 2.0;
        }
        let mut agents: Vec<TermP> = self.read_term(begin, until, 0).to_vec();
        agents.sort_by(|a, b| (-a.score).total_cmp(&(-b.score)));
        let grantors: Vec<Option<TermP>> = match grantor {
            None => vec![None],
            Some((from, to)) => {
                let mut list: Vec<TermP> = self.read_term(from, to, 0).to_vec();
                list.sort_by(|a, b| (-a.score).total_cmp(&(-b.score)));
                list.into_iter().map(Some).collect()
            }
        };
        let mut out = Vec::new();
        let mut inner_count = 0;
        for inner_reading in &inner_readings {
            if !inner_reading.kif.contains(agent_var) {
                continue;
            }
            inner_count += 1;
            if inner_count > 3 {
                continue;
            }
            for agent in &agents[..agents.len().min(3)] {
                for grantor_term in &grantors[..grantors.len().min(3)] {
                    if let Some(result) = self.compose(inner_reading, agent, grantor_term.as_ref(), kind, neg, agent_var) {
                        out.push(if template_penalty == 0.0 { result } else { ParseResult::new(result.kif, result.score - template_penalty, result.unknown_terms) });
                    }
                }
            }
        }
        out
    }

    //=======================================
    /// Compose a modal reading: the modal atom over the inner formula, the agent's (and
    /// grantor's) referents quantified outside.
    ///
    /// * `inner` - the inner reading
    /// * `agent` - the agent
    /// * `grantor` - the grantor, if any
    /// * `kind` - the modal kind
    /// * `neg` - whether it is negated
    /// * `agent_var` - the inner reading's agent variable
    ///
    /// Returns the reading, or None.
    fn compose(&mut self, inner: &ParseResult, agent: &TermP, grantor: Option<&TermP>, kind: &str, neg: bool, agent_var: &str) -> Option<ParseResult> {
        let form = inner.kif.replace(agent_var, &agent.kif);
        let is_agent = self.is_a(agent, "CognitiveAgent") || self.is_a(agent, "Human") || self.is_a(agent, "Organization");
        let mut bonus = 1.5;
        let atom = self.modal_atom(inner, agent, grantor, kind, neg, agent_var, &form, is_agent, &mut bonus)?;
        if kind.starts_with("confer:") {
            bonus += 2.5;
        }
        if (kind.starts_with("passive:") || kind.starts_with("confer:")) && !is_agent {
            bonus -= 1.0;
        }
        let mut refs: Vec<RefP> = agent.refs.clone();
        if let Some(grantor) = grantor {
            refs.extend(grantor.refs.iter().cloned());
        }
        self.aliases = HashMap::default();
        let quantified = super::sentence::quantify(&refs, vec![Cond::Atom(atom)], false);
        let reserved: HashSet<String> = re("\\?[A-Z][A-Z0-9]*").find_all(&form).iter().map(|m| m.group(0).to_string()).collect();
        let rendered = self.render(&quantified, &mut JMap::linked(), false, true);
        let resolved = self.resolve_aliases(&rendered);
        let kif = self.name_variables(&resolved, &reserved);
        let mut unknown = inner.unknown_terms.clone();
        unknown.extend(agent.unknown.iter().cloned());
        if let Some(grantor) = grantor {
            unknown.extend(grantor.unknown.iter().cloned());
        }
        let score = inner.score + agent.score + grantor.map_or(0.0, |g| g.score) + bonus;
        Some(ParseResult::new(kif, score, dedupe(unknown)))
    }

    //=======================================
    /// The atom of a modal kind.
    ///
    /// * `inner` - the inner reading
    /// * `agent` - the agent
    /// * `grantor` - the grantor, if any
    /// * `kind` - the modal kind
    /// * `neg` - whether it is negated
    /// * `agent_var` - the inner reading's agent variable
    /// * `form` - the inner formula with the agent in place
    /// * `is_agent` - whether the agent is a cognitive agent
    /// * `bonus` - the score bonus, changed
    ///
    /// Returns the atom, or None.
    #[allow(clippy::too_many_arguments)]
    fn modal_atom(&self, inner: &ParseResult, agent: &TermP, grantor: Option<&TermP>, kind: &str, neg: bool, agent_var: &str, form: &str, is_agent: bool, bonus: &mut f64) -> Option<String> {
        let grantor_kif = || grantor.map(|g| g.kif.clone()).unwrap_or_else(|| "null".to_string());
        Some(match kind {
            "can" | "could" => {
                let cap = if is_agent { self.capability_of(&inner.kif, agent_var) } else { None };
                let atom = match cap {
                    Some((cls, role)) => {
                        *bonus += 0.5;
                        format!("(capability {} {} {})", cls, role, agent.kif)
                    }
                    None => format!("(modalAttribute {} Possibility)", form),
                };
                if neg {
                    format!("(not {})", atom)
                } else {
                    atom
                }
            }
            "frequency:Likely" | "frequency:Unlikely" => format!("(modalAttribute {} {})", form, &kind[10..]),
            "may" | "might" => {
                if neg {
                    format!("(modalAttribute (not {}) Possibility)", form)
                } else {
                    format!("(modalAttribute {} Possibility)", form)
                }
            }
            "must" | "should" | "ought" => {
                let gloss = if neg { format!("(not {})", form) } else { form.to_string() };
                if is_agent {
                    format!("(holdsObligation {} {})", agent.kif, gloss)
                } else {
                    format!("(modalAttribute {} Obligation)", gloss)
                }
            }
            "passive:right" => {
                if neg {
                    format!("(not (holdsRight {} {}))", agent.kif, form)
                } else {
                    format!("(holdsRight {} {})", agent.kif, form)
                }
            }
            "passive:obligation" => {
                if neg {
                    format!("(not (holdsObligation {} {}))", agent.kif, form)
                } else {
                    format!("(holdsObligation {} {})", agent.kif, form)
                }
            }
            "passive:prohibition" => {
                if neg {
                    format!("(not (holdsObligation {} (not {})))", agent.kif, form)
                } else {
                    format!("(holdsObligation {} (not {}))", agent.kif, form)
                }
            }
            "desire" => {
                *bonus += 1.5;
                format!("(desires {} {})", agent.kif, form)
            }
            "confer:right" => format!("(confersRight {} {} {})", grantor_kif(), agent.kif, form),
            "confer:obligation" => format!("(confersObligation {} {} {})", grantor_kif(), agent.kif, form),
            "confer:prohibition" => format!("(confersObligation {} {} (not {}))", grantor_kif(), agent.kif, form),
            _ => return None,
        })
    }

    //=======================================
    /// The capability an inner reading names: a single process the agent has a role in.
    ///
    /// * `kif` - the inner reading
    /// * `agent_var` - its agent variable
    ///
    /// Returns (process class, role), or None.
    fn capability_of(&self, kif: &str, agent_var: &str) -> Option<(String, String)> {
        let pattern = format!("^\\(exists \\((\\?\\w+)\\) \\(and \\(instance \\1 (\\w+)\\) \\((\\w+) \\1 {}\\)\\)\\)$", crate::jre::regex::quote(agent_var));
        let m = re(&pattern).full_captures(jstr::strip(kif))?;
        let (cls, role) = (m.group(2).to_string(), m.group(3).to_string());
        let tax = &self.g.taxonomy;
        if !tax.is_class(&cls) || !tax.is_subclass(&cls, "Process") {
            return None;
        }
        Some((cls, role))
    }

    //=======================================
    /// Read "X wants/likes OBJ": (wants X OBJ), the object a class for a bare noun.
    ///
    /// * `sentence` - the sentence
    /// * `begin` - where the agent starts
    /// * `until` - where it ends
    /// * `obj_start` - where the object starts
    /// * `end` - where it ends
    ///
    /// Returns the readings.
    fn wants_object(&mut self, sentence: &str, begin: usize, until: usize, obj_start: usize, end: usize) -> Vec<ParseResult> {
        self.normalize(&tokenizer::tokenize(sentence));
        self.memo = Memo::default();
        self.var_class = HashMap::default();
        self.aliases = HashMap::default();
        if end > self.toks.len() {
            return Vec::new();
        }
        let mut agents: Vec<TermP> = self.read_term(begin, until, 0).to_vec();
        agents.sort_by(|a, b| (-a.score).total_cmp(&(-b.score)));
        let first = self.low[obj_start].clone();
        let bare = !is_determiner(&first) && possessive_of(&first).is_none() && quantifier_of(&first).is_none() && deictic_of(&first).is_none() && jstr::is_lower(jstr::first_char(&self.toks[obj_start]));
        let mut objects: Vec<TermP> = Vec::new();
        if bare {
            for nominal in self.noun_classes(obj_start, end).iter() {
                objects.push(term7(&nominal.cls, KNOWN + 0.5 * (end - obj_start) as f64 + nominal.score, Vec::new(), Vec::new(), Some(&nominal.cls), None, Some(&nominal.cls)));
            }
            let phrase = self.join(obj_start, end);
            let g = self.g.clone();
            for sym in g.lookup_term(&phrase) {
                if g.taxonomy.is_class(sym) {
                    objects.push(term7(sym, KNOWN + 0.5 * (end - obj_start) as f64 + PRIOR_WEIGHT * g.prior(&phrase, sym), Vec::new(), Vec::new(), Some(sym), None, Some(sym)));
                }
            }
        } else {
            objects.extend(self.read_term(obj_start, end, 0).iter().cloned());
        }
        objects.sort_by(|a, b| (-a.score).total_cmp(&(-b.score)));
        let mut out = Vec::new();
        for agent in &agents[..agents.len().min(3)] {
            for object in &objects[..objects.len().min(3)] {
                if !(self.is_a(agent, "CognitiveAgent") || self.is_a(agent, "Human") || agent.var_class.is_none() && agent.constant.is_none()) {
                    continue;
                }
                let mut refs: Vec<RefP> = agent.refs.clone();
                refs.extend(object.refs.iter().cloned());
                self.aliases = HashMap::default();
                let quantified = super::sentence::quantify(&refs, vec![Cond::Atom(format!("(wants {} {})", agent.kif, object.kif))], false);
                let rendered = self.render(&quantified, &mut JMap::linked(), false, true);
                let resolved = self.resolve_aliases(&rendered);
                let kif = self.name_variables(&resolved, &HashSet::default());
                let mut unknown = agent.unknown.clone();
                unknown.extend(object.unknown.iter().cloned());
                out.push(ParseResult::new(kif, agent.score + object.score + 4.0, dedupe(unknown)));
            }
        }
        out
    }
}

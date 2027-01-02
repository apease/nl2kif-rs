//! The state transition grammar compiled from SUMO's English format templates, with its
//! lexicon and taxonomy (the port of Grammar.java).
//!
//! Every template is expanded (see [`Template::expand`]) into a path of edges labelled with
//! words ("is", "a", "part", "of") or argument slots ("%1", "%2", "%*1|,"), starting from
//! the root; the state where the path ends accepts the relation, positive or negated. Paths
//! share their prefixes, so the templates form a tree of states. The lexicon maps English
//! phrases (from termFormat statements, WordNet, and phrases made from symbol names) to
//! SUMO symbols with priors; WordNet senses of verbs, adjectives and adverbs, irregular
//! forms, and first names are kept too. The grammar is saved to and loaded from a
//! tab-separated text file, which also records the .kif files it was built from.
//!
//! Major items: [`Grammar::add_template`], [`Grammar::add_term`], [`Grammar::lookup_term`],
//! [`Grammar::word_net_senses`], [`Grammar::save`], [`Grammar::load`], [`State`],
//! [`Accept`]. Used by `parser`, `main_cmd`, `word_net` and most other modules.

use crate::jre::jfmt;
use crate::jre::jmap::JMap;
use crate::kb_files::{self, Entry};
use crate::kif_reader::KifReader;
use crate::taxonomy::Taxonomy;
use crate::template::{Element, Template};
use crate::tokenizer;
use std::collections::BTreeMap;
use crate::jre::fxhash::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// What a state accepts: a relation, positive or negated, with its arity and template, and
/// whether the template has no words of its own.
#[derive(Clone, Debug)]
pub struct Accept {
    pub relation: String,
    pub negated: bool,
    pub arity: usize,
    pub template: String,
    pub wordless: bool,
}

impl Accept {
    //=======================================
    /// Decide whether the relation is a function.
    ///
    /// Returns true if its name ends in Fn.
    pub fn is_function(&self) -> bool {
        self.relation.ends_with("Fn")
    }
}

/// A state of the graph: its edges (label to state number), what it accepts, and whether a
/// function or a relation can be reached from it.
#[derive(Clone, Debug)]
pub struct State {
    pub id: usize,
    pub edges: JMap<String, usize>,
    pub accepts: Vec<Rc<Accept>>,
    pub reaches_function: bool,
    pub reaches_relation: bool,
}

impl State {
    //=======================================
    /// Decide whether the state accepts anything.
    ///
    /// Returns true if it does.
    pub fn is_accepting(&self) -> bool {
        !self.accepts.is_empty()
    }

    //=======================================
    /// Decide whether the state has an argument edge.
    ///
    /// Returns true if it does.
    pub fn has_arg_edge(&self) -> bool {
        self.edges.any_key(|key| is_arg_label(key))
    }
}

//=======================================
/// Decide whether an edge label is an argument slot (%1, %*1|,).
///
/// * `label` - the label
///
/// Returns true if it is.
pub fn is_arg_label(label: &str) -> bool {
    let bytes = label.as_bytes();
    bytes.len() > 1 && bytes[0] == b'%' && (bytes[1].is_ascii_digit() || bytes[1] == b'*')
}

/// A WordNet sense of a word: the SUMO term, the mapping mark (= equivalent, + subsumed, @
/// instance, : [ ] complement), the prior, and for verbs the frames.
#[derive(Clone, Debug, PartialEq)]
pub struct WnSense {
    pub term: String,
    pub mark: char,
    pub prior: f64,
    pub frames: u64,
}

impl WnSense {
    //=======================================
    /// Make a sense with no frames.
    ///
    /// * `term` - the SUMO term
    /// * `mark` - the mapping mark
    /// * `prior` - the prior
    ///
    /// Returns the sense.
    pub fn new(term: &str, mark: char, prior: f64) -> WnSense {
        WnSense { term: term.to_string(), mark, prior, frames: 0 }
    }

    //=======================================
    /// Decide whether the mapping is a complement (the word means the opposite).
    ///
    /// Returns true if it is.
    pub fn complement(&self) -> bool {
        self.mark == ':' || self.mark == '[' || self.mark == ']'
    }
}

/// The grammar.
pub struct Grammar {
    states: Vec<State>,
    lexicon: JMap<String, Vec<String>>,
    priors: HashMap<String, f64>,
    /// The "phrase key\tsymbol" pairs that come from termFormat statements (SUMO's or the
    /// project's), not from WordNet or a symbol's name.
    term_formats: std::collections::HashSet<String>,
    /// The findings an adjective or verb names, keyed "pos\tword" ("a\tfebrile": Fever),
    /// from WordNet's derivation and pertainym links ([`Grammar::add_finding`]).
    findings: BTreeMap<String, Vec<String>>,
    wordnet: HashMap<char, HashMap<String, Vec<WnSense>>>,
    first_names: BTreeMap<String, String>,
    genders: BTreeMap<String, String>,
    exceptions: HashMap<char, HashMap<String, Vec<String>>>,
    templates: Vec<Template>,
    pub taxonomy: Taxonomy,
    kb_files: Vec<Entry>,
    development: bool,
    recorded_sumo_dir: Option<String>,
}

/// Phrases made from symbol names that are not given to the symbol.
pub const STOPWORDS: [&str; 21] =
    ["a", "an", "the", "and", "or", "if", "then", "not", "is", "are", "am", "of", "to", "in", "i", "me", "my", "you", "your", "here", "there"];

/// How much more prior a termFormat phrase gets than the best other reading of the same
/// phrase, when that reading ties with it or beats it ([`Grammar::prefer_term_formats`]).
pub const TERM_FORMAT_MARGIN: f64 = 0.25;

/// The part of speech under which [`Grammar::findings`] keeps the findings an adjective rules
/// out ("afebrile": Fever), beside "a" for those it names.
pub const ABSENCE: char = 'x';

const MAGIC: &str = "SUMO-GRAMMAR";
const VERSION: i32 = 1;

impl Default for Grammar {
    fn default() -> Self {
        Grammar::new()
    }
}

impl Grammar {
    //=======================================
    /// An empty grammar, with its root state.
    ///
    /// Returns it.
    pub fn new() -> Grammar {
        let mut grammar = Grammar {
            states: Vec::new(),
            lexicon: JMap::linked(),
            priors: HashMap::default(),
            term_formats: std::collections::HashSet::new(),
            findings: BTreeMap::new(),
            wordnet: HashMap::default(),
            first_names: BTreeMap::new(),
            genders: BTreeMap::new(),
            exceptions: HashMap::default(),
            templates: Vec::new(),
            taxonomy: Taxonomy::new(),
            kb_files: Vec::new(),
            development: false,
            recorded_sumo_dir: None,
        };
        grammar.new_state();
        grammar
    }

    //=======================================
    /// Add a state. Side effect: adds it to the graph.
    ///
    /// Returns its number.
    fn new_state(&mut self) -> usize {
        let id = self.states.len();
        self.states.push(State { id, edges: JMap::linked(), accepts: Vec::new(), reaches_function: true, reaches_relation: true });
        id
    }

    //=======================================
    /// The root state's number.
    ///
    /// Returns 0.
    pub fn root(&self) -> usize {
        0
    }

    //=======================================
    /// A state.
    ///
    /// * `id` - its number
    ///
    /// Returns it.
    pub fn state(&self, id: usize) -> &State {
        &self.states[id]
    }

    //=======================================
    /// The states.
    ///
    /// Returns them.
    pub fn states(&self) -> &[State] {
        &self.states
    }

    //=======================================
    /// The templates.
    ///
    /// Returns them.
    pub fn templates(&self) -> &[Template] {
        &self.templates
    }

    //=======================================
    /// The lexicon: each phrase's symbols.
    ///
    /// Returns it.
    pub fn lexicon(&self) -> &JMap<String, Vec<String>> {
        &self.lexicon
    }

    //=======================================
    /// Add a first name. Side effect: changes the grammar.
    ///
    /// * `name` - the name
    /// * `gender` - M or F, if known
    pub fn add_first_name(&mut self, name: &str, gender: Option<&str>) {
        self.first_names.insert(name.to_lowercase(), name.to_string());
        if let Some(gender) = gender.filter(|g| !crate::jre::jstr::is_blank(g)) {
            self.genders.insert(name.to_lowercase(), crate::jre::jstr::trim(gender).to_uppercase());
        }
    }

    //=======================================
    /// The gender of a first name.
    ///
    /// * `lower` - the name in lower case
    ///
    /// Returns M, F, or None.
    pub fn gender(&self, lower: &str) -> Option<&str> {
        self.genders.get(lower).map(String::as_str)
    }

    //=======================================
    /// A first name as written.
    ///
    /// * `lower` - the name in lower case
    ///
    /// Returns it, or None if it is not a first name.
    pub fn first_name(&self, lower: &str) -> Option<&str> {
        self.first_names.get(lower).map(String::as_str)
    }

    //=======================================
    /// The number of first names.
    ///
    /// Returns it.
    pub fn first_name_count(&self) -> usize {
        self.first_names.len()
    }

    //=======================================
    /// Add a template's paths, positive and (if it has one) negated. Side effect: changes
    /// the graph.
    ///
    /// * `template` - the template
    ///
    /// Returns true if a path was added.
    pub fn add_template(&mut self, template: Template) -> bool {
        let mut added = false;
        for negated in [false, true] {
            if !usable(&template, negated) {
                continue;
            }
            let path = template.expand(negated);
            let accept = Accept {
                relation: template.relation.clone(),
                negated,
                arity: template.arity(),
                template: template.source.clone(),
                wordless: wordless(&template, &path),
            };
            self.add_path(&path, accept);
            added = true;
        }
        self.templates.push(template);
        added
    }

    //=======================================
    /// Add one path, ending in a state that accepts a meaning (once). Side effect: changes
    /// the graph.
    ///
    /// * `path` - the elements
    /// * `meaning` - what the path's end accepts
    fn add_path(&mut self, path: &[Element], meaning: Accept) {
        let mut state = self.root();
        for element in path {
            let label = element.label();
            state = match self.states[state].edges.get(label.as_str()) {
                Some(&next) => next,
                None => {
                    let next = self.new_state();
                    self.states[state].edges.insert(label, next);
                    next
                }
            };
        }
        if self.states[state].accepts.iter().any(|a| a.relation == meaning.relation && a.negated == meaning.negated) {
            return;
        }
        self.states[state].accepts.push(Rc::new(meaning));
    }

    //=======================================
    /// Add a phrase for a symbol, with prior 1. Side effect: changes the lexicon.
    ///
    /// * `symbol` - the symbol
    /// * `phrase` - the phrase
    pub fn add_term(&mut self, symbol: &str, phrase: &str) {
        self.add_term_prior(symbol, phrase, 1.0);
    }

    //=======================================
    /// Add a phrase for a symbol; the prior kept is the highest given. Side effect: changes
    /// the lexicon.
    ///
    /// * `symbol` - the symbol
    /// * `phrase` - the phrase
    /// * `prior` - the prior
    pub fn add_term_prior(&mut self, symbol: &str, phrase: &str, prior: f64) {
        let key = tokenizer::key(&tokenizer::tokenize_lower(phrase));
        if key.is_empty() {
            return;
        }
        let symbols = self.lexicon.entry_or_insert_with(key.clone(), Vec::new);
        if !symbols.iter().any(|s| s == symbol) {
            symbols.push(symbol.to_string());
        }
        let slot = self.priors.entry(format!("{}\t{}", key, symbol)).or_insert(prior);
        if prior > *slot {
            *slot = prior;
        }
    }

    //=======================================
    /// Record that a phrase is a termFormat of a symbol. Side effect: changes the record.
    ///
    /// * `symbol` - the symbol
    /// * `phrase` - the phrase
    fn mark_term_format(&mut self, symbol: &str, phrase: &str) {
        let key = tokenizer::key(&tokenizer::tokenize_lower(phrase));
        if !key.is_empty() {
            self.term_formats.insert(format!("{}\t{}", key, symbol));
        }
    }

    //=======================================
    /// Whether a phrase is a termFormat of a symbol (SUMO's or the project's).
    ///
    /// * `key` - the phrase's key
    /// * `symbol` - the symbol
    ///
    /// Returns true if it is.
    pub fn is_term_format(&self, key: &str, symbol: &str) -> bool {
        self.term_formats.contains(&format!("{}\t{}", key, symbol))
    }

    //=======================================
    /// Record that an adjective or verb names a finding: "febrile" Fever, "faint" Syncope.
    /// Side effect: changes the record.
    ///
    /// * `pos` - n, a, v, or [`ABSENCE`] for an adjective that rules the finding out
    /// * `word` - the word (a verb's lemma)
    /// * `symbol` - the finding
    pub fn add_finding(&mut self, pos: char, word: &str, symbol: &str) {
        let symbols = self.findings.entry(format!("{}\t{}", pos, word)).or_default();
        if !symbols.iter().any(|s| s == symbol) {
            symbols.push(symbol.to_string());
        }
    }

    //=======================================
    /// The findings an adjective or verb names.
    ///
    /// * `pos` - a or v
    /// * `word` - the word (a verb's lemma)
    ///
    /// Returns them, in the order found.
    pub fn findings(&self, pos: char, word: &str) -> &[String] {
        self.findings.get(&format!("{}\t{}", pos, word)).map(Vec::as_slice).unwrap_or(&[])
    }

    //=======================================
    /// Whether a phrase is a termFormat of some symbol.
    ///
    /// * `key` - the phrase's key
    ///
    /// Returns true if it is.
    pub fn names_term_format(&self, key: &str) -> bool {
        self.lookup_term(key).iter().any(|sym| self.is_term_format(key, sym))
    }

    //=======================================
    /// Give each termFormat phrase of a symbol (not a relation's) a higher prior than any other
    /// reading of the same phrase (a WordNet sense, or a name made from a symbol): "syncope" is SUMO's
    /// Syncope before WordNet's LinguisticExpression, "pallor" Pallor before ColorAttribute.
    /// A termFormat that already has the highest prior keeps it; one that ties or is beaten
    /// gets [`TERM_FORMAT_MARGIN`] more than the best reading that is no termFormat, and is put
    /// first among the phrase's symbols. Other termFormats of the phrase (a relation's or a
    /// function's, "floor" of FloorFn) are left as they are. Side effect: changes the lexicon.
    ///
    /// Returns the number of phrases changed.
    pub fn prefer_term_formats(&mut self) -> usize {
        let mut changed = 0;
        let keys: Vec<String> = self.lexicon.keys().cloned().collect();
        for key in keys {
            let symbols = self.lookup_term(&key).to_vec();
            // raised: the termFormats of things (a relation's names the relation: "url" is
            // urlString); outranked: the readings that are no termFormat at all
            let formats: Vec<&String> = symbols.iter().filter(|sym| self.is_term_format(&key, sym) && !self.taxonomy.is_relation(sym)).collect();
            let others: Vec<&String> = symbols.iter().filter(|sym| !self.is_term_format(&key, sym)).collect();
            if formats.is_empty() || others.is_empty() {
                continue;
            }
            let best_other = others.iter().map(|sym| self.prior(&key, sym)).fold(f64::MIN, f64::max);
            let mut raised = false;
            for sym in &formats {
                if self.prior(&key, sym) <= best_other {
                    self.priors.insert(format!("{}\t{}", key, sym), best_other + TERM_FORMAT_MARGIN);
                    raised = true;
                }
            }
            if raised {
                let order: Vec<String> = formats.iter().copied().chain(symbols.iter().filter(|sym| !formats.contains(sym))).cloned().collect();
                self.lexicon.insert(key.clone(), order);
                changed += 1;
            }
        }
        changed
    }

    //=======================================
    /// Make a symbol the first reading of a phrase, with a given prior, or with a prior of 0
    /// take the reading away. Side effect: changes the lexicon.
    ///
    /// * `symbol` - the symbol
    /// * `phrase` - the phrase
    /// * `prior` - the prior
    pub fn prefer_term(&mut self, symbol: &str, phrase: &str, prior: f64) {
        let key = tokenizer::key(&tokenizer::tokenize_lower(phrase));
        if key.is_empty() {
            return;
        }
        let symbols = self.lexicon.entry_or_insert_with(key.clone(), Vec::new);
        symbols.retain(|s| s != symbol);
        // a prior of 0 (or less) takes the reading away
        if prior <= 0.0 {
            self.priors.remove(&format!("{}\t{}", key, symbol));
            return;
        }
        symbols.insert(0, symbol.to_string());
        self.priors.insert(format!("{}\t{}", key, symbol), prior);
    }

    //=======================================
    /// The prior of a symbol for a phrase.
    ///
    /// * `key` - the phrase's key
    /// * `symbol` - the symbol
    ///
    /// Returns the prior, or 0.
    pub fn prior(&self, key: &str, symbol: &str) -> f64 {
        self.priors.get(&format!("{}\t{}", key, symbol)).copied().unwrap_or(0.0)
    }

    //=======================================
    /// Add a WordNet sense of a word. Side effect: changes the grammar.
    ///
    /// * `pos` - the part of speech: v, a or r
    /// * `lemma` - the word
    /// * `sense` - the sense
    pub fn add_word_net_sense(&mut self, pos: char, lemma: &str, sense: WnSense) {
        self.wordnet.entry(pos).or_default().entry(lemma.to_string()).or_default().push(sense);
    }

    //=======================================
    /// The WordNet senses of a word.
    ///
    /// * `pos` - the part of speech
    /// * `lemma` - the word
    ///
    /// Returns them (empty if none).
    pub fn word_net_senses(&self, pos: char, lemma: &str) -> &[WnSense] {
        self.wordnet.get(&pos).and_then(|words| words.get(lemma)).map(Vec::as_slice).unwrap_or(&[])
    }

    //=======================================
    /// The number of words with WordNet senses of a part of speech.
    ///
    /// * `pos` - the part of speech
    ///
    /// Returns it.
    pub fn word_net_size(&self, pos: char) -> usize {
        self.wordnet.get(&pos).map_or(0, HashMap::len)
    }

    //=======================================
    /// Add an irregular form. Side effect: changes the grammar.
    ///
    /// * `pos` - n or v
    /// * `form` - the form ("went")
    /// * `base` - its base ("go")
    pub fn add_exception(&mut self, pos: char, form: &str, base: &str) {
        let list = self.exceptions.entry(pos).or_default().entry(form.to_string()).or_default();
        if !list.iter().any(|b| b == base) {
            list.push(base.to_string());
        }
    }

    //=======================================
    /// The bases of an irregular form.
    ///
    /// * `pos` - n or v
    /// * `form` - the form
    ///
    /// Returns them (empty if it is not irregular).
    pub fn exception_bases(&self, pos: char, form: &str) -> &[String] {
        self.exceptions.get(&pos).and_then(|forms| forms.get(form)).map(Vec::as_slice).unwrap_or(&[])
    }

    //=======================================
    /// The symbols of a phrase.
    ///
    /// * `key` - the phrase's key (lower case, single spaces)
    ///
    /// Returns them, best first (empty if none).
    pub fn lookup_term(&self, key: &str) -> &[String] {
        self.lexicon.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    //=======================================
    /// The first phrase that names a symbol.
    ///
    /// * `symbol` - the symbol
    ///
    /// Returns the phrase, or None.
    pub fn phrase_for(&self, symbol: &str) -> Option<String> {
        self.lexicon.iter().find(|(_, symbols)| symbols.iter().any(|s| s == symbol)).map(|(key, _)| key.clone())
    }

    //=======================================
    /// Add everything a reader read: templates, terms, and the taxonomy. Side effect:
    /// changes the grammar.
    ///
    /// * `reader` - the reader
    pub fn add_all(&mut self, reader: &KifReader) {
        for template in &reader.templates {
            self.add_template(template.clone());
        }
        for term in &reader.terms {
            self.add_term(&term.symbol, &term.phrase);
            self.mark_term_format(&term.symbol, &term.phrase);
        }
        for pair in &reader.instances {
            self.taxonomy.add_instance(&pair.first, &pair.second);
        }
        for pair in &reader.subclasses {
            self.taxonomy.add_subclass(&pair.first, &pair.second);
        }
        for domain in &reader.domains {
            self.taxonomy.add_domain(&domain.relation, domain.arg, &domain.cls, domain.subclass);
        }
        for pair in &reader.sub_attributes {
            self.taxonomy.add_sub_attribute(&pair.first, &pair.second);
        }
        for pair in &reader.subrelations {
            self.taxonomy.add_subrelation(&pair.first, &pair.second);
        }
        for domain in &reader.ranges {
            self.taxonomy.add_range(&domain.relation, &domain.cls, domain.subclass);
        }
        self.compute_reach();
    }

    //=======================================
    /// Work out which states can reach a function and which a relation (states are numbered
    /// so that a state's successors come after it). Side effect: sets the flags.
    pub fn compute_reach(&mut self) {
        for index in (0..self.states.len()).rev() {
            let mut function = false;
            let mut relation = false;
            for accept in &self.states[index].accepts {
                if accept.is_function() { function = true; } else { relation = true; }
            }
            let nexts: Vec<usize> = self.states[index].edges.values().copied().collect();
            for next in nexts {
                function |= self.states[next].reaches_function;
                relation |= self.states[next].reaches_relation;
            }
            self.states[index].reaches_function = function;
            self.states[index].reaches_relation = relation;
        }
    }

    //=======================================
    /// Give a phrase made from its name to every taxonomy symbol that has none
    /// (PositionalAttribute gets "positional attribute"), with prior 0.5. Side effect:
    /// changes the lexicon.
    ///
    /// Returns the number of phrases added.
    pub fn add_default_phrases(&mut self) -> usize {
        let named: std::collections::HashSet<String> = self.lexicon.values().flatten().cloned().collect();
        let mut symbols: Vec<String> = self.taxonomy_symbols();
        symbols.sort();
        symbols.dedup();
        let mut count = 0;
        for sym in symbols {
            if named.contains(&sym) {
                continue;
            }
            let phrase = default_phrase(&sym);
            if phrase.is_empty() || STOPWORDS.contains(&phrase.as_str()) {
                continue;
            }
            self.add_term_prior(&sym, &phrase, 0.5);
            count += 1;
        }
        count
    }

    //=======================================
    /// The symbols with a place in the taxonomy.
    ///
    /// Returns them (unsorted, possibly repeated).
    fn taxonomy_symbols(&self) -> Vec<String> {
        let tax = &self.taxonomy;
        tax.instance_of.keys().chain(tax.subclass_of.keys()).chain(tax.sub_attribute_of.keys()).cloned().collect()
    }

    //=======================================
    /// Make a grammar from what a reader read.
    ///
    /// * `reader` - the reader
    ///
    /// Returns the grammar.
    pub fn from_reader(reader: &KifReader) -> Grammar {
        let mut grammar = Grammar::new();
        grammar.add_all(reader);
        grammar
    }

    //=======================================
    /// The .kif files the grammar was built from.
    ///
    /// Returns them.
    pub fn kb_files(&self) -> &[Entry] {
        &self.kb_files
    }

    //=======================================
    /// Whether the grammar was built with SUMO's development/ files.
    ///
    /// Returns true if it was.
    pub fn development(&self) -> bool {
        self.development
    }

    //=======================================
    /// Record the .kif files the grammar is built from. Side effect: changes the grammar.
    ///
    /// * `files` - the files
    /// * `development` - whether development/ files are included
    pub fn set_kb_files(&mut self, files: Vec<Entry>, development: bool) {
        self.kb_files = files;
        self.development = development;
    }

    //=======================================
    /// Save the grammar as a tab-separated text file: a header, the .kif files, the
    /// templates, states, edges and accepts, the terms with their priors, WordNet senses,
    /// irregular forms, first names, and the taxonomy. Side effect: writes the file.
    ///
    /// * `file` - the file
    ///
    /// Returns nothing, or an error if the file cannot be written.
    pub fn save(&self, file: &Path) -> Result<(), String> {
        let handle = std::fs::File::create(file).map_err(|error| format!("{}: {}", file.display(), error))?;
        let mut out = std::io::BufWriter::new(handle);
        let mut text = String::new();
        text.push_str(&format!("{}\t{}\n", MAGIC, VERSION));
        text.push_str(&format!("# English -> SUO-KIF state transition grammar: {} states, {} templates, {} term phrases, {} taxonomy terms\n",
                               self.states.len(), self.templates.len(), self.lexicon.len(), self.taxonomy.size()));
        self.save_kb_files(&mut text, file);
        out.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        text.clear();
        self.save_graph(&mut text);
        self.save_words(&mut text);
        self.save_taxonomy(&mut text);
        out.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())
    }

    //=======================================
    /// Write the .kif files: SUMO's by name (with SUMO's folder), the project's relative to
    /// the grammar's folder, so that a grammar copied elsewhere names the same files. Side
    /// effect: appends to the text.
    ///
    /// * `out` - the text
    /// * `file` - the grammar file
    fn save_kb_files(&self, out: &mut String, file: &Path) {
        out.push_str(&row(&["KBOPTION", "development", if self.development { "true" } else { "false" }]));
        if let Some(entry) = self.kb_files.iter().find(|entry| entry.role == "sumo") {
            if let Some(dir) = entry.path.parent() {
                out.push_str(&row(&["KBOPTION", "sumodir", &dir.to_string_lossy()]));
            }
        }
        let here = kb_files::absolute(file).parent().map(Path::to_path_buf);
        for entry in &self.kb_files {
            let name = match &here {
                Some(here) if entry.role == "project" && entry.path.starts_with(here) => {
                    entry.path.strip_prefix(here).unwrap().to_string_lossy().to_string()
                }
                _ => entry.short_name(),
            };
            out.push_str(&row(&["KBFILE", &entry.role, &name, &entry.checksum]));
        }
    }

    //=======================================
    /// Write the templates, states, edges and accepts. Side effect: appends to the text.
    ///
    /// * `out` - the text
    fn save_graph(&self, out: &mut String) {
        for template in &self.templates {
            out.push_str(&row(&["TEMPLATE", &template.language, &template.relation, &template.source]));
        }
        for state in &self.states {
            out.push_str(&row(&["STATE", &state.id.to_string()]));
        }
        for state in &self.states {
            for (label, next) in state.edges.iter() {
                out.push_str(&row(&["EDGE", &state.id.to_string(), &next.to_string(), label]));
            }
        }
        for state in &self.states {
            for accept in &state.accepts {
                out.push_str(&row(&["ACCEPT", &state.id.to_string(), &accept.relation, if accept.negated { "NEG" } else { "POS" },
                                    &accept.arity.to_string(), &accept.template, if accept.wordless { "WORDLESS" } else { "-" }]));
            }
        }
    }

    //=======================================
    /// Write the terms, WordNet senses, irregular forms and first names. Side effect:
    /// appends to the text.
    ///
    /// * `out` - the text
    fn save_words(&self, out: &mut String) {
        for (key, symbols) in self.lexicon.iter() {
            for sym in symbols {
                if self.is_term_format(key, sym) {
                    out.push_str(&row(&["TERM", sym, key, &fmt(self.prior(key, sym)), "FORMAT"]));
                } else {
                    out.push_str(&row(&["TERM", sym, key, &fmt(self.prior(key, sym))]));
                }
            }
        }
        let mut parts: Vec<&char> = self.wordnet.keys().collect();
        parts.sort();
        for pos in parts {
            let words = &self.wordnet[pos];
            let mut lemmas: Vec<&String> = words.keys().collect();
            lemmas.sort();
            for lemma in lemmas {
                for sense in &words[lemma] {
                    out.push_str(&row(&["WORDNET", &pos.to_string(), lemma, &sense.term, &sense.mark.to_string(), &fmt(sense.prior),
                                        &format!("{:x}", sense.frames)]));
                }
            }
        }
        for (key, symbols) in &self.findings {
            let (pos, word) = key.split_once('\t').unwrap_or(("", key));
            for sym in symbols {
                out.push_str(&row(&["FINDING", pos, word, sym]));
            }
        }
        let mut parts: Vec<&char> = self.exceptions.keys().collect();
        parts.sort();
        for pos in parts {
            let forms = &self.exceptions[pos];
            let mut names: Vec<&String> = forms.keys().collect();
            names.sort();
            for form in names {
                for base in &forms[form] {
                    out.push_str(&row(&["EXCEPTION", &pos.to_string(), form, base]));
                }
            }
        }
        for name in self.first_names.values() {
            match self.genders.get(&name.to_lowercase()) {
                Some(gender) => out.push_str(&row(&["NAME", name, gender])),
                None => out.push_str(&row(&["NAME", name])),
            }
        }
    }

    //=======================================
    /// Write the taxonomy. Side effect: appends to the text.
    ///
    /// * `out` - the text
    fn save_taxonomy(&self, out: &mut String) {
        let tax = &self.taxonomy;
        for (a, b) in tax.instance_rows() {
            out.push_str(&row(&["INSTANCE", &a, &b]));
        }
        for (a, b) in tax.subclass_rows() {
            out.push_str(&row(&["SUBCLASS", &a, &b]));
        }
        for (a, b) in tax.sub_attribute_rows() {
            out.push_str(&row(&["SUBATTRIBUTE", &a, &b]));
        }
        for (a, b) in tax.subrelation_rows() {
            out.push_str(&row(&["SUBRELATION", &a, &b]));
        }
        for (key, value) in tax.range.iter() {
            out.push_str(&row(&["RANGE", key, value]));
        }
        for (key, value) in tax.range_subclass.iter() {
            out.push_str(&row(&["RANGESUB", key, value]));
        }
        for (key, value) in tax.domain.iter() {
            let (rel, arg) = key.split_once('#').unwrap();
            out.push_str(&row(&["DOMAIN", rel, arg, value]));
        }
        for (key, value) in tax.domain_subclass.iter() {
            let (rel, arg) = key.split_once('#').unwrap();
            out.push_str(&row(&["DOMAINSUB", rel, arg, value]));
        }
    }

    //=======================================
    /// Load a grammar saved by [`Grammar::save`].
    ///
    /// * `file` - the file
    ///
    /// Returns the grammar, or an error naming the file and line of a bad record.
    pub fn load(file: &Path) -> Result<Grammar, String> {
        let handle = std::fs::File::open(file).map_err(|error| format!("{}: {}", file.display(), error))?;
        let reader = std::io::BufReader::with_capacity(1 << 20, handle);
        let mut lines = reader.lines();
        let first = lines.next().transpose().map_err(|e| e.to_string())?;
        if !first.as_deref().map_or(false, |line| line.starts_with(MAGIC)) {
            return Err(format!("{} is not a grammar file (missing {} header)", file.display(), MAGIC));
        }
        let mut grammar = Grammar::new();
        let mut kb_rows: Vec<Vec<String>> = Vec::new();
        let mut count = 1;
        for line in lines {
            let line = line.map_err(|e| format!("{}: {}", file.display(), e))?;
            count += 1;
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            grammar
                .read_record(&fields, &mut kb_rows)
                .map_err(|error| format!("{}:{}: bad record: {} ({})", file.display(), count, line, error))?;
        }
        grammar.compute_reach();
        grammar.resolve_kb_files(file, &kb_rows);
        Ok(grammar)
    }

    //=======================================
    /// Read one record of a grammar file. Side effect: adds it to the grammar.
    ///
    /// * `fields` - the record's fields
    /// * `kb_rows` - where KBFILE records are kept for later
    ///
    /// Returns nothing, or what is wrong with the record.
    fn read_record(&mut self, fields: &[&str], kb_rows: &mut Vec<Vec<String>>) -> Result<(), String> {
        let field = |n: usize| fields.get(n).copied().ok_or_else(|| format!("missing field {}", n));
        let number = |n: usize| -> Result<usize, String> { field(n)?.parse::<usize>().map_err(|e| e.to_string()) };
        match fields[0] {
            "TEMPLATE" => self.templates.push(Template::new(field(1)?, field(2)?, field(3)?)),
            "KBOPTION" => {
                if field(1)? == "development" {
                    self.development = field(2)? == "true";
                }
                if field(1)? == "sumodir" {
                    self.recorded_sumo_dir = Some(field(2)?.to_string());
                }
            }
            "KBFILE" => kb_rows.push(fields.iter().map(|f| f.to_string()).collect()),
            "STATE" => {
                let id = number(1)?;
                while self.states.len() <= id {
                    self.new_state();
                }
            }
            "EDGE" => {
                let (from, to) = (self.check_state(number(1)?)?, self.check_state(number(2)?)?);
                self.states[from].edges.insert(field(3)?.to_string(), to);
            }
            "ACCEPT" => {
                let state = self.check_state(number(1)?)?;
                let accept = Accept {
                    relation: field(2)?.to_string(),
                    negated: field(3)? == "NEG",
                    arity: number(4)?,
                    template: field(5)?.to_string(),
                    wordless: fields.len() > 6 && fields[6] == "WORDLESS",
                };
                self.states[state].accepts.push(Rc::new(accept));
            }
            "TERM" => {
                let prior = if fields.len() > 3 { fields[3].parse::<f64>().map_err(|e| e.to_string())? } else { 1.0 };
                self.add_term_prior(field(1)?, field(2)?, prior);
                if fields.len() > 4 && fields[4] == "FORMAT" {
                    self.mark_term_format(field(1)?, field(2)?);
                }
            }
            "WORDNET" => {
                let sense = WnSense {
                    term: field(3)?.to_string(),
                    mark: field(4)?.chars().next().unwrap_or(' '),
                    prior: field(5)?.parse::<f64>().map_err(|e| e.to_string())?,
                    frames: if fields.len() > 6 { u64::from_str_radix(fields[6], 16).map_err(|e| e.to_string())? } else { 0 },
                };
                self.add_word_net_sense(field(1)?.chars().next().unwrap_or(' '), field(2)?, sense);
            }
            "FINDING" => self.add_finding(field(1)?.chars().next().unwrap_or(' '), field(2)?, field(3)?),
            "EXCEPTION" => self.add_exception(field(1)?.chars().next().unwrap_or(' '), field(2)?, field(3)?),
            "NAME" => self.add_first_name(field(1)?, fields.get(2).copied()),
            "INSTANCE" => self.taxonomy.add_instance(field(1)?, field(2)?),
            "SUBCLASS" => self.taxonomy.add_subclass(field(1)?, field(2)?),
            "SUBATTRIBUTE" => self.taxonomy.add_sub_attribute(field(1)?, field(2)?),
            "SUBRELATION" => self.taxonomy.add_subrelation(field(1)?, field(2)?),
            "RANGE" | "RANGESUB" => self.taxonomy.add_range(field(1)?, field(2)?, fields[0] == "RANGESUB"),
            "DOMAIN" | "DOMAINSUB" => self.taxonomy.add_domain(field(1)?, number(2)?, field(3)?, fields[0] == "DOMAINSUB"),
            other => return Err(format!("unknown record {}", other)),
        }
        Ok(())
    }

    //=======================================
    /// Check that a state has been declared.
    ///
    /// * `id` - its number
    ///
    /// Returns the number, or an error.
    fn check_state(&self, id: usize) -> Result<usize, String> {
        if id >= self.states.len() {
            return Err(format!("state {} not declared", id));
        }
        Ok(id)
    }

    //=======================================
    /// Turn the KBFILE records into files: a project file relative to the grammar's folder,
    /// a SUMO file in the SUMO folder (the one recorded, SUMO_DIR, NL2KIF_HOME/sumo or
    /// ~/.nl2kif/sumo, or a sumo folder beside the project, whichever has Merge.kif).
    /// Side effect: sets the grammar's files.
    ///
    /// * `file` - the grammar file
    /// * `rows` - the records
    fn resolve_kb_files(&mut self, file: &Path, rows: &[Vec<String>]) {
        let base = kb_files::absolute(file).parent().map(Path::to_path_buf);
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Some(dir) = &self.recorded_sumo_dir {
            candidates.push(PathBuf::from(dir));
        }
        if let Ok(env) = std::env::var("SUMO_DIR") {
            if !crate::jre::jstr::is_blank(&env) {
                candidates.push(PathBuf::from(env));
            }
        }
        let home = std::env::var("HOME").unwrap_or_default();
        match std::env::var("NL2KIF_HOME") {
            Ok(dir) if !crate::jre::jstr::is_blank(&dir) => candidates.push(PathBuf::from(dir).join("sumo")),
            _ => candidates.push(PathBuf::from(&home).join(".nl2kif").join("sumo")),
        }
        if let Some(parent) = base.as_ref().and_then(|b| b.parent()) {
            candidates.push(parent.join("sumo"));
        }
        let mut sumo_dir = candidates.iter().find(|path| path.join("Merge.kif").is_file()).map(|path| kb_files::absolute(path));
        if sumo_dir.is_none() {
            sumo_dir = self.recorded_sumo_dir.as_ref().map(PathBuf::from);
        }
        for fields in rows {
            let mut path = PathBuf::from(&fields[2]);
            if !path.is_absolute() {
                path = if fields[1] == "project" {
                    base.as_ref().map_or(path.clone(), |b| b.join(&path))
                } else {
                    sumo_dir.as_ref().map_or(path.clone(), |dir| dir.join(&path))
                };
            }
            self.kb_files.push(Entry { role: fields[1].clone(), path: kb_files::normalize(&path), checksum: fields[3].clone() });
        }
    }

    //=======================================
    /// Describe the whole graph: each state, what it accepts, and its edges.
    ///
    /// Returns the description.
    pub fn describe(&self) -> String {
        let mut out = String::new();
        for state in &self.states {
            out.push_str(&format!("q{}", state.id));
            for accept in &state.accepts {
                out.push_str(&format!("  [accept {}{}]", if accept.negated { "not " } else { "" }, accept.relation));
            }
            out.push('\n');
            for (label, next) in state.edges.iter() {
                out.push_str(&format!("    --{}--> q{}\n", label, next));
            }
        }
        out
    }
}

//=======================================
/// Decide whether a path has no words of the template's own (only arguments and
/// negation): such a template would match any juxtaposition of terms.
///
/// * `template` - the template
/// * `path` - one of its paths
///
/// Returns true if it has none.
pub fn wordless(template: &Template, path: &[Element]) -> bool {
    if template.has_list() {
        return false;
    }
    path.iter().all(|element| {
        element.is_arg() || element.is_list() || matches!(element.word.as_deref(), Some("not") | Some("doesn't"))
    })
}

//=======================================
/// Decide whether a polarity of a template can be used: a negated form must exist (and
/// functions have none), and a relation's template needs words of its own.
///
/// * `template` - the template
/// * `negated` - the polarity
///
/// Returns true if it can.
pub fn usable(template: &Template, negated: bool) -> bool {
    if negated && (!template.has_negated_form() || template.is_function()) {
        return false;
    }
    template.is_function() || !wordless(template, &template.expand(negated))
}

//=======================================
/// The phrase made from a symbol's name: "PositionalAttribute" gives "positional
/// attribute", "MonthFn" gives "month".
///
/// * `sym` - the symbol
///
/// Returns the phrase.
pub fn default_phrase(sym: &str) -> String {
    let text = if sym.ends_with("Fn") && sym.len() > 2 { &sym[..sym.len() - 2] } else { sym };
    let text = text.replace('_', " ");
    let text = crate::jre::regex::replace_all(&text, "([a-z0-9])([A-Z])", "$1 $2");
    let text = crate::jre::regex::replace_all(&text, "([A-Z]+)([A-Z][a-z])", "$1 $2");
    let lower = text.to_lowercase();
    crate::jre::regex::replace_all(crate::jre::jstr::trim(&lower), r"\s+", " ")
}

//=======================================
/// Write a prior with four decimals at most, without trailing zeros.
///
/// * `value` - the prior
///
/// Returns the text.
fn fmt(value: f64) -> String {
    let text = jfmt::fixed(value, 4);
    let text = text.trim_end_matches('0');
    text.strip_suffix('.').unwrap_or(text).to_string()
}

//=======================================
/// Write a record: tab-separated fields, with tabs and newlines in them made spaces.
///
/// * `fields` - the fields
///
/// Returns the line.
fn row(fields: &[&str]) -> String {
    let mut out = String::new();
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            out.push('\t');
        }
        out.push_str(&field.replace(['\t', '\n'], " "));
    }
    out.push('\n');
    out
}

//=======================================
/// Print the command line interface.
pub fn show_help() {
    println!("Grammar class: the state transition grammar compiled from SUMO's format templates");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  s <grammar> - print the size of the grammar");
    println!("  t <grammar> \"<phrase>\" - print the SUMO symbols of an English phrase, with their priors");
    println!("  w <grammar> <v|a|r> <word> - print the WordNet senses of a verb, adjective or adverb");
    println!("  f <grammar> <n|a|v> <word> - print the findings a noun, adjective or verb names");
    println!("  d <grammar> - print the whole graph of states and transitions (long)");
    println!("  p <Symbol> - print the English phrase made from a symbol's name");
}

//=======================================
/// Run the command line interface: see [`show_help`].
///
/// * `args` - the option and its arguments
///
/// Returns the exit status, or an error if the grammar cannot be read.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    if args[0] == "-p" {
        println!("{}", default_phrase(&args[1]));
        return Ok(0);
    }
    let grammar = crate::main_cmd::load_grammar(Path::new(&args[1]))?;
    match args[0].as_str() {
        "-s" => println!("{} states, {} templates, {} term phrases, {} taxonomy terms, {} first names",
                         grammar.states().len(), grammar.templates().len(), grammar.lexicon().len(), grammar.taxonomy.size(),
                         grammar.first_name_count()),
        "-t" => {
            if args.len() < 3 {
                show_help();
                return Ok(0);
            }
            let key = tokenizer::key(&tokenizer::tokenize_lower(&args[2]));
            for symbol in grammar.lookup_term(&key) {
                println!("{}\t{}", symbol, jfmt::double(grammar.prior(&key, symbol)));
            }
        }
        "-f" => {
            if args.len() < 4 {
                show_help();
                return Ok(0);
            }
            for sym in grammar.findings(args[2].chars().next().unwrap_or(' '), &args[3].to_lowercase()) {
                println!("{}", sym);
            }
        }
        "-w" => {
            if args.len() < 4 {
                show_help();
                return Ok(0);
            }
            for sense in grammar.word_net_senses(args[2].chars().next().unwrap_or(' '), &args[3].to_lowercase()) {
                println!("{}\t{}\t{}", sense.term, sense.mark, jfmt::double(sense.prior));
            }
        }
        "-d" => print!("{}", grammar.describe()),
        _ => show_help(),
    }
    Ok(0)
}


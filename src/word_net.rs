//! Loads the WordNet to SUMO mappings into a grammar (the port of WordNet.java): from the
//! WordNetMappings30-{noun,verb,adj,adv}.txt files, each synset's SUMO term and mapping
//! mark; from index.sense, each word's senses with their frequencies, which become priors
//! (a word's weight on each SUMO term over its total weight). Nouns become lexicon phrases
//! (instance mappings make new named individuals); verbs, adjectives and adverbs become
//! WordNet senses, verbs with their frames. Irregular forms (noun.exc, verb.exc), stopwords
//! and first names (FirstNames.csv) are read too.
//!
//! Major items: [`load`], [`Stats`], [`camel`]. Used by `main_cmd`'s build command.

use crate::grammar::{Grammar, WnSense};
use crate::jre::jmap::JMap;
use crate::tokenizer;
use crate::jre::fxhash::{HashMap, HashSet};
use std::path::Path;

/// What was loaded.
#[derive(Debug)]
pub struct Stats {
    pub noun_phrases: usize,
    pub individuals: usize,
    pub verbs: usize,
    pub adjectives: usize,
    pub adverbs: usize,
    pub skipped_complement_nouns: usize,
    pub unmapped_senses: usize,
    pub stopwords: usize,
    pub first_names: usize,
}

impl std::fmt::Display for Stats {
    //=======================================
    /// Write the counts as Java's record toString does.
    ///
    /// * `out` - the formatter
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "Stats[nounPhrases={}, individuals={}, verbs={}, adjectives={}, adverbs={}, skippedComplementNouns={}, unmappedSenses={}, stopwords={}, firstNames={}]",
               self.noun_phrases, self.individuals, self.verbs, self.adjectives, self.adverbs, self.skipped_complement_nouns,
               self.unmapped_senses, self.stopwords, self.first_names)
    }
}

/// A mapped synset: its SUMO term and mark, its first word as written, its words in lower
/// case, and for verbs its frames as (frame, word number) pairs (word 0: all words).
struct Synset {
    term: String,
    mark: char,
    first_word: String,
    words: Vec<String>,
    frames: Vec<(u32, usize)>,
    /// Derivation (+) and pertainym (\\) pointers to noun synsets: the number of the word
    /// they start from (0 for every word) and the noun synset's key, "offset:n".
    links: Vec<(usize, String)>,
}

impl Synset {
    //=======================================
    /// The frames of the synset that apply to one of its words.
    ///
    /// * `lemma` - the word
    ///
    /// Returns the frames, as bits.
    fn frames_for(&self, lemma: &str) -> u64 {
        let lower = lemma.to_lowercase();
        let number = self.words.iter().position(|w| *w == lower).map_or(0, |p| p + 1);
        self.frames.iter().filter(|(_, word)| *word == 0 || *word == number).fold(0, |mask, (frame, _)| mask | (1u64 << frame))
    }
}

/// The weights read from index.sense.
struct SenseTable {
    weights: JMap<String, JMap<String, f64>>,
    totals: HashMap<String, f64>,
    individuals: HashMap<String, usize>,
    frames: HashMap<String, u64>,
    unmapped: usize,
    /// Each noun's first (most frequent) sense: lemma to "offset:n".
    first_noun_sense: HashMap<String, String>,
}

/// The counts of what was added.
#[derive(Default)]
struct Counts {
    nouns: usize,
    individuals: usize,
    complement_nouns: usize,
    verbs: HashSet<String>,
    adjectives: HashSet<String>,
    adverbs: HashSet<String>,
}

//=======================================
/// Read a file as ISO-8859-1 lines.
///
/// * `file` - the file
///
/// Returns the lines, or an error.
fn latin1_lines(file: &Path) -> Result<Vec<String>, String> {
    let bytes = std::fs::read(file).map_err(|error| format!("{}: {}", file.display(), error))?;
    let text: String = bytes.iter().map(|&b| b as char).collect();
    Ok(text.lines().map(str::to_string).collect())
}

//=======================================
/// Load the mappings in a folder into a grammar. Side effect: adds terms, senses, forms,
/// names and individuals to the grammar.
///
/// * `dir` - the WordNetMappings folder
/// * `grammar` - the grammar
///
/// Returns the counts, or an error if a file cannot be read.
pub fn load(dir: &Path, grammar: &mut Grammar) -> Result<Stats, String> {
    let mut synsets: Vec<Synset> = Vec::new();
    let mut by_key: HashMap<String, usize> = HashMap::default();
    for (name, pos) in [("noun", 'n'), ("verb", 'v'), ("adj", 'a'), ("adv", 'r')] {
        read_mappings(&dir.join(format!("WordNetMappings30-{}.txt", name)), pos, &mut synsets, &mut by_key)?;
    }
    let table = read_senses(&dir.join("index.sense"), &synsets, &by_key)?;
    let stop = read_stopwords(&dir.join("stopwords.txt"))?;
    let mut counts = Counts::default();
    for (key, weights) in table.weights.iter() {
        add_senses(key, weights, &table, &synsets, &stop, grammar, &mut counts);
    }
    add_findings(&synsets, &by_key, &table.first_noun_sense, grammar);
    read_exceptions(&dir.join("noun.exc"), 'n', grammar)?;
    read_exceptions(&dir.join("verb.exc"), 'v', grammar)?;
    let names = read_first_names(&dir.join("FirstNames.csv"), grammar)?;
    Ok(Stats {
        noun_phrases: counts.nouns,
        individuals: counts.individuals,
        verbs: counts.verbs.len(),
        adjectives: counts.adjectives.len(),
        adverbs: counts.adverbs.len(),
        skipped_complement_nouns: counts.complement_nouns,
        unmapped_senses: table.unmapped,
        stopwords: stop.len(),
        first_names: names,
    })
}

//=======================================
/// Record the findings that nouns name through their synsets, and that adjectives and
/// verbs name through WordNet's derivation and pertainym links to nouns: "febrile"
/// (pertainym of "fever") names Fever, "dizzy" Dizziness, "faint" Syncope. An adjective with
/// a negative prefix whose stem is an adjective linked to the same noun rules the finding
/// out instead ([`crate::grammar::ABSENCE`]): "afebrile" is the absence of fever, and
/// "anicteric" of jaundice. Side effect: adds to the grammar.
///
/// * `synsets` - the synsets
/// * `by_key` - each synset's number, keyed "offset:pos"
/// * `first_sense` - each noun's first sense
/// * `grammar` - the grammar
fn add_findings(synsets: &[Synset], by_key: &HashMap<String, usize>, first_sense: &HashMap<String, String>, grammar: &mut Grammar) {
    const NEGATIVE_PREFIXES: [&str; 8] = ["non", "un", "an", "a", "in", "im", "il", "ir"];
    let mut found: Vec<(char, String, String)> = Vec::new();
    // a noun names the findings its synset names ("cough", with "coughing", Coughing)
    for (synset_key, &index) in by_key.iter() {
        if !synset_key.ends_with(":n") {
            continue;
        }
        let noun = &synsets[index];
        for sym in synset_findings(noun, synset_key, first_sense, grammar) {
            for word in &noun.words {
                found.push(('n', word.replace('_', " "), sym.clone()));
            }
        }
    }
    // the links of each adjective and verb word: (pos, word, noun synset key)
    let mut links: Vec<(char, String, String)> = Vec::new();
    for (synset_key, &index) in by_key.iter() {
        let Some((_, pos)) = synset_key.split_once(':') else { continue };
        let pos = pos.chars().next().unwrap_or('n');
        let synset = &synsets[index];
        for (source, target) in &synset.links {
            for (number, word) in synset.words.iter().enumerate() {
                if *source == 0 || *source == number + 1 {
                    links.push((pos, word.replace('_', " "), target.clone()));
                }
            }
        }
    }
    let linked: HashSet<(char, String, String)> = links.iter().cloned().collect();
    for (pos, word, target) in &links {
        let negated = *pos == 'a'
            && NEGATIVE_PREFIXES.iter().any(|prefix| word.strip_prefix(prefix).is_some_and(|stem| stem.len() > 2 && linked.contains(&('a', stem.to_string(), target.clone()))));
        let Some(&noun_index) = by_key.get(target) else { continue };
        for sym in synset_findings(&synsets[noun_index], target, first_sense, grammar) {
            found.push((if negated { crate::grammar::ABSENCE } else { *pos }, word.clone(), sym));
        }
    }
    found.sort();
    for (pos, word, sym) in found {
        grammar.add_finding(pos, &word, &sym);
    }
}

//=======================================
/// The findings a noun synset names: its own mapping, if that is a finding with an
/// equivalent mapping; and the findings its words are termFormats of, where the termFormat
/// agrees with the synset's mapping (is it, an instance of it, or a subclass of it) or the
/// synset is the word's first sense. So the synset {pallor, paleness} names Pallor though
/// WordNet maps it to ColorAttribute, while {acrimony, bitterness, jaundice} does not name
/// Jaundice.
///
/// * `noun` - the synset
/// * `key` - its key, "offset:n"
/// * `first_sense` - each noun's first sense
/// * `grammar` - the grammar
///
/// Returns them.
fn synset_findings(noun: &Synset, key: &str, first_sense: &HashMap<String, String>, grammar: &Grammar) -> Vec<String> {
    let tax = &grammar.taxonomy;
    let agrees = |sym: &str| sym == noun.term || tax.is_instance(sym, &noun.term) || (tax.is_class(sym) && tax.is_subclass(sym, &noun.term));
    let mut symbols: Vec<String> = Vec::new();
    for word in &noun.words {
        let phrase = tokenizer::key(&tokenizer::tokenize_lower(&word.replace('_', " ")));
        let first = first_sense.get(word).is_some_and(|sense| sense == key);
        for sym in grammar.lookup_term(&phrase) {
            if grammar.is_term_format(&phrase, sym) && tax.is_finding(sym) && (first || agrees(sym)) && !symbols.contains(sym) {
                symbols.push(sym.clone());
            }
        }
    }
    if symbols.is_empty() && noun.mark == '=' && tax.is_finding(&noun.term) {
        symbols.push(noun.term.clone());
    }
    symbols
}

//=======================================
/// Read index.sense and sum each word's sense weights by SUMO term, using the mappings.
///
/// * `file` - the index.sense file
/// * `synsets` - the mapped synsets
/// * `by_key` - each synset's number, keyed "offset:pos"
///
/// Returns the weights.
fn read_senses(file: &Path, synsets: &[Synset], by_key: &HashMap<String, usize>) -> Result<SenseTable, String> {
    let mut table = SenseTable { weights: JMap::linked(), totals: HashMap::default(), individuals: HashMap::default(), frames: HashMap::default(), unmapped: 0, first_noun_sense: HashMap::default() };
    for line in latin1_lines(file)? {
        let fields: Vec<&str> = crate::jre::jstr::split_char(&line, ' ');
        if fields.len() < 4 {
            continue;
        }
        let Some(percent) = fields[0].find('%') else { continue };
        let lemma = &fields[0][..percent];
        let pos = match fields[0].as_bytes().get(percent + 1) {
            Some(b'1') => 'n',
            Some(b'2') => 'v',
            Some(b'3') | Some(b'5') => 'a',
            Some(b'4') => 'r',
            _ => continue,
        };
        let (Ok(count), Ok(number)) = (fields[3].parse::<i64>(), fields[2].parse::<i64>()) else { continue };
        let value = count as f64 + 0.5 / number as f64;
        if pos == 'n' && number == 1 {
            table.first_noun_sense.insert(lemma.to_string(), format!("{}:n", fields[1]));
        }
        let key = format!("{}:{}", pos, lemma);
        *table.totals.entry(key.clone()).or_insert(0.0) += value;
        let Some(&synset_index) = by_key.get(&format!("{}:{}", fields[1], pos)) else {
            table.unmapped += 1;
            continue;
        };
        let synset = &synsets[synset_index];
        let term_key = format!("{}\t{}", synset.term, synset.mark);
        *table.weights.entry_or_insert_with(key.clone(), JMap::linked).entry_or_insert_with(term_key.clone(), || 0.0) += value;
        if pos == 'v' {
            *table.frames.entry(format!("{}\t{}", key, term_key)).or_insert(0) |= synset.frames_for(lemma);
        }
        if synset.mark == '@' {
            table.individuals.insert(format!("{}\t{}", key, term_key), synset_index);
        }
    }
    Ok(table)
}

//=======================================
/// Read the stopwords: words that get no noun, adjective or adverb senses.
///
/// * `file` - stopwords.txt (it may be missing)
///
/// Returns the grammar's own stopwords and the file's, in lower case.
fn read_stopwords(file: &Path) -> Result<HashSet<String>, String> {
    let mut stop: HashSet<String> = crate::grammar::STOPWORDS.iter().map(|w| w.to_string()).collect();
    if file.exists() {
        for word in latin1_lines(file)? {
            if !crate::jre::jstr::is_blank(&word) {
                stop.insert(crate::jre::jstr::trim(&word).to_lowercase());
            }
        }
    }
    Ok(stop)
}

//=======================================
/// Add one word's senses: nouns as terms or individuals, other parts of speech as WordNet
/// senses with their priors and frames. A stopword gets no senses unless it is a verb.
/// Side effects: adds to the grammar and the counts.
///
/// * `key` - the word and its part of speech, "pos:lemma"
/// * `weights` - its weight on each "term\tmark"
/// * `table` - the sense table
/// * `synsets` - the synsets
/// * `stop` - the stopwords
/// * `grammar` - the grammar
/// * `counts` - the counts
fn add_senses(key: &str, weights: &JMap<String, f64>, table: &SenseTable, synsets: &[Synset], stop: &HashSet<String>,
              grammar: &mut Grammar, counts: &mut Counts) {
    let pos = key.chars().next().unwrap();
    let lemma = &key[2..];
    let phrase = tokenizer::key(&tokenizer::tokenize_lower(&lemma.replace('_', " ")));
    let total = table.totals[key];
    if pos != 'v' && stop.contains(&phrase) {
        return;
    }
    for (term_key, weight) in weights.iter() {
        let (term, mark) = term_key.split_once('\t').unwrap();
        let mark = mark.chars().next().unwrap();
        let prior = weight / total;
        let sense_key = format!("{}\t{}", key, term_key);
        if pos == 'n' {
            let individual = table.individuals.get(&sense_key).map(|&index| &synsets[index]);
            add_noun_sense(term, mark, &phrase, prior, individual, grammar, counts);
        } else {
            let frames = table.frames.get(&sense_key).copied().unwrap_or(0);
            grammar.add_word_net_sense(pos, &phrase, WnSense { term: term.to_string(), mark, prior, frames });
            match pos {
                'v' => counts.verbs.insert(phrase.clone()),
                'a' => counts.adjectives.insert(phrase.clone()),
                _ => counts.adverbs.insert(phrase.clone()),
            };
        }
    }
}

//=======================================
/// Add a noun sense: an equivalent or subsuming mapping gives the term the phrase; an
/// instance mapping names an individual (a new one, unless SUMO has one by that name);
/// complement mappings are counted and skipped. Side effects: adds to the grammar and the
/// counts.
///
/// * `term` - the SUMO term
/// * `mark` - the mapping mark
/// * `phrase` - the noun's phrase
/// * `prior` - its prior
/// * `individual` - the synset, for an instance mapping
/// * `grammar` - the grammar
/// * `counts` - the counts
fn add_noun_sense(term: &str, mark: char, phrase: &str, prior: f64, individual: Option<&Synset>, grammar: &mut Grammar, counts: &mut Counts) {
    if mark == '=' || mark == '+' {
        grammar.add_term_prior(term, phrase, prior);
        counts.nouns += 1;
    } else if mark == '@' {
        let Some(individual) = individual else { return };
        let name = camel(&individual.first_word);
        if name.is_empty() {
            return;
        }
        if grammar.taxonomy.is_known(&name) {
            if grammar.taxonomy.is_instance(&name, term) {
                grammar.add_term_prior(&name, phrase, prior);
            }
            return;
        }
        grammar.taxonomy.add_instance(&name, term);
        grammar.add_term_prior(&name, phrase, prior);
        counts.individuals += 1;
    } else {
        counts.complement_nouns += 1;
    }
}

//=======================================
/// Read the first names and their genders. Side effect: adds them to the grammar.
///
/// * `file` - FirstNames.csv (it may be missing)
/// * `grammar` - the grammar
///
/// Returns the number of names.
fn read_first_names(file: &Path, grammar: &mut Grammar) -> Result<usize, String> {
    let mut names = 0;
    if file.exists() {
        for line in latin1_lines(file)? {
            let cols = crate::jre::regex::split(&line, ",");
            let name = crate::jre::jstr::trim(&cols[0].replace('"', "")).to_string();
            if name.is_empty() || name == "name" {
                continue;
            }
            let gender = cols.get(1).map(|g| crate::jre::jstr::trim(&g.replace('"', "")).to_string());
            grammar.add_first_name(&name, gender.as_deref());
            names += 1;
        }
    }
    Ok(names)
}

//=======================================
/// Find a line's SUMO mapping: "&%Term=" (or + @ : [ ]) at its end.
///
/// * `line` - the line
///
/// Returns the term and the mark, or None.
fn mapping_of(line: &str) -> Option<(String, char)> {
    let trimmed = line.trim_end_matches([' ', '\t', '\n', '\u{0B}', '\u{0C}', '\r']);
    let mark = trimmed.chars().last()?;
    if !"=+@:[]".contains(mark) {
        return None;
    }
    let body = &trimmed[..trimmed.len() - 1];
    let start = body.rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).map_or(0, |k| k + 1);
    let name = &body[start..];
    if name.is_empty() || !body[..start].ends_with("&%") {
        return None;
    }
    Some((name.to_string(), mark))
}

//=======================================
/// Read one mapping file. Side effect: adds the synsets.
///
/// * `file` - a WordNetMappings30-*.txt file
/// * `pos` - its part of speech
/// * `out` - the synsets
/// * `by_key` - each synset's number, keyed "offset:pos"
fn read_mappings(file: &Path, pos: char, out: &mut Vec<Synset>, by_key: &mut HashMap<String, usize>) -> Result<(), String> {
    for line in latin1_lines(file)? {
        if line.is_empty() || !line.as_bytes()[0].is_ascii_digit() {
            continue;
        }
        let Some((term, mark)) = mapping_of(&line) else { continue };
        // offset lex_filenum ss_type w_cnt (word lex_id)* p_cnt (ptr offset pos src/tgt)* [f_cnt (+ f w)*] | gloss
        let head = match line.find(" | ") {
            Some(bar) if bar > 0 => &line[..bar],
            _ => &line[..],
        };
        let fields: Vec<&str> = crate::jre::jstr::split_char(head, ' ');
        let parse_error = || format!("{}: bad line {}", file.display(), &line[..line.len().min(40)]);
        let word_count = usize::from_str_radix(fields.get(3).ok_or_else(parse_error)?, 16).map_err(|_| parse_error())?;
        let strip_marker = |word: &str| crate::jre::regex::replace_all(word, r"\(.*\)$", "");
        let words: Vec<String> = (0..word_count).map(|w| strip_marker(fields[4 + 2 * w]).to_lowercase()).collect();
        let first_word = strip_marker(fields[4]);
        let mut field = 4 + 2 * word_count;
        let pointers: usize = fields.get(field).ok_or_else(parse_error)?.parse().map_err(|_| parse_error())?;
        let mut links = Vec::new();
        for pointer in 0..pointers {
            let at = field + 1 + 4 * pointer;
            let (Some(symbol), Some(offset), Some(target_pos), Some(ends)) = (fields.get(at), fields.get(at + 1), fields.get(at + 2), fields.get(at + 3)) else { break };
            if (*symbol == "+" || *symbol == "\\") && *target_pos == "n" && pos != 'n' {
                let source = usize::from_str_radix(ends.get(..2).unwrap_or("00"), 16).unwrap_or(0);
                links.push((source, format!("{}:n", offset)));
            }
        }
        field += 1 + 4 * pointers;
        let mut frames = Vec::new();
        if pos == 'v' && field < fields.len() {
            let frame_count: usize = fields[field].parse().map_err(|_| parse_error())?;
            for frame in 0..frame_count {
                let number: u32 = fields[field + 2 + 3 * frame].parse().map_err(|_| parse_error())?;
                let word = usize::from_str_radix(fields[field + 3 + 3 * frame], 16).map_err(|_| parse_error())?;
                frames.push((number, word));
            }
        }
        let key = format!("{}:{}", fields[0], pos);
        let synset = Synset { term, mark, first_word, words, frames, links };
        match by_key.get(&key) {
            Some(&index) => out[index] = synset,
            None => {
                by_key.insert(key, out.len());
                out.push(synset);
            }
        }
    }
    Ok(())
}

//=======================================
/// Read a file of irregular forms (the form, then its bases). Side effect: adds them.
///
/// * `file` - noun.exc or verb.exc (it may be missing)
/// * `pos` - n or v
/// * `grammar` - the grammar
fn read_exceptions(file: &Path, pos: char, grammar: &mut Grammar) -> Result<(), String> {
    if !file.exists() {
        return Ok(());
    }
    for line in latin1_lines(file)? {
        let fields = crate::jre::regex::split(crate::jre::jstr::trim(&line), r"\s+");
        for base in fields.iter().skip(1) {
            grammar.add_exception(pos, &fields[0].replace('_', " "), &base.replace('_', " "));
        }
    }
    Ok(())
}

//=======================================
/// Make a SUMO symbol from a WordNet word: "Albert_Einstein" gives AlbertEinstein;
/// characters not allowed in symbols are dropped, and a symbol not starting with a letter
/// gets a W in front.
///
/// * `word` - the word
///
/// Returns the symbol (possibly empty).
pub fn camel(word: &str) -> String {
    let mut out = String::new();
    for part in crate::jre::regex::split(word, r"[_\s]+") {
        let clean: String = part.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        let mut chars = clean.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(chars.as_str());
        }
    }
    if out.chars().next().map_or(false, |c| !crate::jre::jstr::is_letter(c)) {
        out.insert(0, 'W');
    }
    out
}

//=======================================
/// Print the command line interface.
pub fn show_help() {
    println!("WordNet class: load the WordNet to SUMO mappings into a grammar");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  l <WordNetMappingsDir> - load the mappings into an empty grammar and print the counts");
    println!("  c <word> - print the SUMO symbol made from a WordNet word (Albert_Einstein -> AlbertEinstein)");
}

//=======================================
/// Run the command line interface: see [`show_help`].
///
/// * `args` - the option and its arguments
///
/// Returns the exit status, or an error if a file cannot be read.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    match args[0].as_str() {
        "-l" => println!("{}", load(Path::new(&args[1]), &mut Grammar::new())?),
        "-c" => println!("{}", camel(&args[1])),
        _ => show_help(),
    }
    Ok(0)
}

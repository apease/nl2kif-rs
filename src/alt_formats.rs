//! Check candidate alternate wordings of SUMO format statements (the port of
//! AltFormats.java): each candidate template (and the original ones of its relation) is
//! rendered with sample arguments of the right types, parsed back, and judged: PASS (the
//! relation among the best readings), LOWER (among the readings), OTHER:REL (another
//! relation reads it), WRONG or NONE; the report is a TSV file.
//!
//! Major items: [`AltFormats`], [`run`]. Used by the alt-formats command.

use crate::grammar::{self, Grammar};
use crate::jre::jstr;
use crate::jre::regex::{self, Regex};
use crate::kif_compare::{self, Term as Kif};
use crate::parser::Parser;
use crate::template::Template;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Write;
use std::path::Path;
use std::rc::Rc;

/// A sample argument: its English, its kind (cls, const, name, formula, num, measure,
/// string) and its SUMO value.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub phrase: String,
    pub kind: String,
    pub value: String,
}

impl std::fmt::Display for Sample {
    //=======================================
    /// Write as Java's record toString.
    ///
    /// * `f` - the formatter
    ///
    /// Returns the result of writing.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Sample[phrase={}, kind={}, value={}]", self.phrase, self.kind, self.value)
    }
}

//=======================================
/// A new sample.
///
/// * `phrase` - its English
/// * `kind` - its kind
/// * `value` - its value
///
/// Returns it.
fn sample(phrase: &str, kind: &str, value: &str) -> Sample {
    Sample { phrase: phrase.to_string(), kind: kind.to_string(), value: value.to_string() }
}

/// The checker: the grammar, a strict parser, and the best common phrase of each symbol.
pub struct AltFormats {
    g: Rc<Grammar>,
    parser: Parser,
    phrase_of: HashMap<String, String>,
}

impl AltFormats {
    //=======================================
    /// A checker: the best common phrase (up to two words, in WordNet) of each symbol.
    ///
    /// * `grammar` - the grammar
    ///
    /// Returns the checker.
    pub fn new(grammar: Rc<Grammar>) -> AltFormats {
        let mut parser = Parser::new(grammar.clone());
        parser.allow_unknown_terms(false).max_results(20);
        let mut checker = AltFormats { g: grammar.clone(), parser, phrase_of: HashMap::new() };
        for (phrase, symbols) in grammar.lexicon().iter() {
            if phrase.contains('_') || phrase.chars().count() > 20 || phrase.split(' ').count() > 2 {
                continue;
            }
            if phrase.chars().count() < 4 || !regex::matches(phrase, "[a-z ]+") {
                continue;
            }
            let head = &phrase[phrase.rfind(' ').map_or(0, |p| p + 1)..];
            let common = ['n', 'a'].iter().any(|&pos| grammar.word_net_senses(pos, phrase).iter().any(|sense| sense.prior >= 0.2));
            if !common && grammar.word_net_senses('n', head).is_empty() {
                continue;
            }
            for sym in symbols {
                let score = checker.quality(phrase, sym);
                let better = match checker.phrase_of.get(sym) {
                    None => true,
                    Some(earlier) => score > checker.quality(earlier, sym) + 1e-9,
                };
                if better {
                    checker.phrase_of.insert(sym.clone(), phrase.clone());
                }
            }
        }
        checker
    }

    //=======================================
    /// How good a phrase is for a symbol: its prior, its own name, its WordNet sense.
    ///
    /// * `phrase` - the phrase
    /// * `sym` - the symbol
    ///
    /// Returns the quality.
    fn quality(&self, phrase: &str, sym: &str) -> f64 {
        let own = grammar::default_phrase(sym);
        let mut value = self.g.prior(phrase, sym);
        if jstr::eq_ignore_case(&own, phrase) {
            value += 2.0;
        }
        for sense in self.g.word_net_senses('n', phrase) {
            if sense.term == sym {
                value += sense.prior;
            }
        }
        value
    }

    //=======================================
    /// Check a template: render it with three tuples of samples, both polarities, and
    /// write a line each.
    ///
    /// * `template` - the template
    /// * `kind` - candidate or original
    /// * `out` - the report
    fn check(&mut self, template: &Template, kind: &str, out: &mut dyn Write) {
        let printed = crate::main_cmd::printed_args(template);
        let Some(&arity) = printed.iter().next_back() else { return };
        let pools: Vec<Vec<Sample>> = (1..=arity).map(|index| self.samples(&template.relation, index)).collect();
        for pos in 0..3 {
            let mut tuple: Vec<Sample> = Vec::new();
            let mut used: HashSet<String> = HashSet::new();
            for index in 0..arity {
                let parts = &pools[index];
                let mut chosen = parts[(pos + index) % parts.len()].clone();
                let mut end = 0;
                while end < parts.len() && used.contains(&chosen.phrase) {
                    chosen = parts[(pos + index + end + 1) % parts.len()].clone();
                    end += 1;
                }
                used.insert(chosen.phrase.clone());
                tuple.push(chosen);
            }
            let phrases: Vec<String> = tuple.iter().map(|s| s.phrase.clone()).collect();
            let sumo = sumo(&template.relation, &tuple);
            for negated in [false, true] {
                if !grammar::usable(template, negated) {
                    continue;
                }
                let english = tidy(&crate::main_cmd::render(template, negated, &phrases));
                let (status, reading) = if template.is_function() { ("FN".to_string(), String::new()) } else { self.judge(&english, template, &tuple, &printed, negated) };
                let _ = writeln!(
                    out,
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    status,
                    kind,
                    template.relation,
                    template.source,
                    if negated { "neg" } else { "pos" },
                    if negated { format!("(not {})", sumo) } else { sumo.clone() },
                    english,
                    reading
                );
            }
        }
        let _ = out.flush();
    }

    //=======================================
    /// Judge an English rendering: whether the relation is among the best readings.
    ///
    /// Returns (status, the best reading).
    fn judge(&mut self, english: &str, template: &Template, tuple: &[Sample], printed: &BTreeSet<usize>, negated: bool) -> (String, String) {
        let results = self.parser.parse(english);
        let mut passed = false;
        let mut reading = String::new();
        if let Some(first) = results.first() {
            let best = first.score;
            for result in &results {
                if result.score >= best - 1e-9 && self.matches(&result.kif, &template.relation, tuple, printed, negated) {
                    passed = true;
                }
            }
            reading = first.kif.clone();
        }
        let among = results.iter().any(|result| self.matches(&result.kif, &template.relation, tuple, printed, negated));
        let other = if results.is_empty() || passed { None } else { self.competitor(&results[0].kif, &template.relation, tuple, printed, negated) };
        let status = if passed {
            "PASS".to_string()
        } else if let Some(other) = other {
            format!("OTHER:{}", other)
        } else if among {
            "LOWER".to_string()
        } else if results.is_empty() {
            "NONE".to_string()
        } else {
            "WRONG".to_string()
        };
        (status, reading)
    }

    //=======================================
    /// Whether a reading has the relation with the samples as its printed arguments.
    fn matches(&self, kif: &str, rel: &str, tuple: &[Sample], printed: &BTreeSet<usize>, negated: bool) -> bool {
        let Ok(term) = kif_compare::parse(kif) else { return false };
        let mut collected = Collected::default();
        collect(&term, false, &mut collected);
        let last = *printed.iter().next_back().unwrap();
        let atoms = if negated { &collected.negated } else { &collected.atoms };
        atoms.iter().any(|args| !args.is_empty() && args[0].is(rel) && args.len() - 1 >= last && printed.iter().all(|&index| self.arg_matches(&args[index], &tuple[index - 1], &collected)))
    }

    //=======================================
    /// Another relation of a reading with the samples as its arguments.
    fn competitor(&self, kif: &str, rel: &str, tuple: &[Sample], printed: &BTreeSet<usize>, negated: bool) -> Option<String> {
        let term = kif_compare::parse(kif).ok()?;
        let mut collected = Collected::default();
        collect(&term, false, &mut collected);
        let last = *printed.iter().next_back().unwrap();
        let atoms = if negated { &collected.negated } else { &collected.atoms };
        for args in atoms {
            let Some(relation) = args.first().and_then(Kif::atom) else { continue };
            if relation == rel || relation == "instance" || relation == "names" || args.len() - 1 < last {
                continue;
            }
            if printed.iter().all(|&index| self.arg_matches(&args[index], &tuple[index - 1], &collected)) {
                return Some(relation.to_string());
            }
        }
        None
    }

    //=======================================
    /// Whether an argument of a reading is a sample.
    fn arg_matches(&self, arg: &Kif, sample: &Sample, collected: &Collected) -> bool {
        let tax = &self.g.taxonomy;
        let atom = arg.atom();
        let empty = HashSet::new();
        match sample.kind.as_str() {
            "formula" => matches!(arg, Kif::List(_)),
            "num" => atom == Some(sample.value.as_str()) || (matches!(arg, Kif::List(_)) && kif_compare::str(arg).contains(&format!(" {}", sample.value))),
            "measure" => matches!(arg, Kif::List(_)) && kif_compare::str(arg).contains(&sample.value) || atom.is_some_and(|a| a.starts_with('?')),
            "string" => atom.is_some_and(|a| a.replace('"', "") == sample.value),
            "name" => atom == Some(sample.value.as_str()) || atom.is_some_and(|a| collected.names.get(a).unwrap_or(&empty).contains(&sample.value)),
            "const" => atom == Some(sample.value.as_str()),
            "cls" => {
                let Some(atom) = atom else { return false };
                if atom == sample.value {
                    return true;
                }
                for cls in collected.inst.get(atom).unwrap_or(&empty) {
                    if *cls == sample.value || tax.is_subclass(cls, &sample.value) || tax.is_subclass(&sample.value, cls) {
                        return true;
                    }
                }
                !atom.starts_with('?') && tax.is_instance(atom, &sample.value)
            }
            _ => false,
        }
    }

    // ------------------------------------------------------------------ samples

    //=======================================
    /// Sample arguments for a relation's argument, by its domain.
    ///
    /// * `rel` - the relation
    /// * `arg` - the argument number
    ///
    /// Returns the samples.
    pub fn samples(&self, rel: &str, arg: usize) -> Vec<Sample> {
        let tax = &self.g.taxonomy;
        let domain_cls = tax.domain(rel, arg);
        let domain_sub = tax.domain_subclass(rel, arg);
        if domain_cls.is_none() {
            if let Some(sub) = domain_sub {
                return self.class_samples(&sub);
            }
        }
        let domain_cls = domain_cls.unwrap_or_else(|| "Entity".to_string());
        if let Some(hand) = hand(&domain_cls) {
            return hand;
        }
        if domain_cls == "Class" || domain_cls == "SetOrClass" {
            return self.class_samples("Object");
        }
        if tax.is_subclass(&domain_cls, "Attribute") || domain_cls == "Attribute" {
            let out = self.attribute_samples(&domain_cls);
            if !out.is_empty() {
                return out;
            }
        }
        if tax.is_subclass(&domain_cls, "Relation") || domain_cls == "Relation" {
            return self.relation_samples(&domain_cls);
        }
        let out = self.subclass_samples(&domain_cls);
        if !out.is_empty() {
            return out;
        }
        let own = grammar::default_phrase(&domain_cls);
        vec![sample(&format!("{}{}", if "aeiou".contains(jstr::first_char(&own)) { "an " } else { "a " }, own), "cls", &domain_cls)]
    }

    //=======================================
    /// The three best-named subclasses of a class (and the class), with "a"/"an".
    ///
    /// * `cls` - the class
    ///
    /// Returns the samples.
    fn subclass_samples(&self, cls: &str) -> Vec<Sample> {
        let tax = &self.g.taxonomy;
        let mut found: Vec<(String, String)> = Vec::new();
        if let Some(phrase) = self.phrase_of.get(cls) {
            found.push((cls.to_string(), phrase.clone()));
        }
        for text in tax.symbols().iter() {
            if text != cls && tax.is_class(text) && tax.is_subclass(text, cls) {
                if let Some(phrase) = self.phrase_of.get(text) {
                    found.push((text.clone(), phrase.clone()));
                }
            }
        }
        self.sort_found(&mut found);
        found
            .iter()
            .take(3)
            .map(|(sym, phrase)| sample(&format!("{}{}", if "aeiou".contains(jstr::first_char(phrase)) { "an " } else { "a " }, phrase), "cls", sym))
            .collect()
    }

    //=======================================
    /// Sort (symbol, phrase) pairs by quality, then by the phrase's length.
    ///
    /// * `found` - the pairs
    fn sort_found(&self, found: &mut [(String, String)]) {
        found.sort_by(|a, b| (-self.quality(&a.1, &a.0)).total_cmp(&(-self.quality(&b.1, &b.0))).then_with(|| a.1.chars().count().cmp(&b.1.chars().count())));
    }

    //=======================================
    /// Subclasses of a class as constants (for a domainSubclass argument).
    ///
    /// * `cls` - the class
    ///
    /// Returns the samples.
    fn class_samples(&self, cls: &str) -> Vec<Sample> {
        let out: Vec<Sample> = self.subclass_samples(cls).into_iter().map(|s| sample(&regex::replace_first(&s.phrase, "^an? ", ""), "const", &s.value)).collect();
        if out.is_empty() {
            vec![sample("thing", "const", cls)]
        } else {
            out
        }
    }

    //=======================================
    /// The three best-named attributes of an attribute class.
    ///
    /// * `cls` - the class
    ///
    /// Returns the samples.
    fn attribute_samples(&self, cls: &str) -> Vec<Sample> {
        let tax = &self.g.taxonomy;
        let mut found: Vec<(String, String)> = Vec::new();
        for text in tax.symbols().iter() {
            if !tax.is_class(text) && tax.is_instance(text, cls) {
                if let Some(phrase) = self.phrase_of.get(text) {
                    found.push((text.clone(), phrase.clone()));
                }
            }
        }
        self.sort_found(&mut found);
        found.iter().take(3).map(|(sym, phrase)| sample(phrase, "const", sym)).collect()
    }

    //=======================================
    /// Two named relations of a relation class.
    ///
    /// * `cls` - the class
    ///
    /// Returns the samples.
    fn relation_samples(&self, cls: &str) -> Vec<Sample> {
        let tax = &self.g.taxonomy;
        let mut out = Vec::new();
        for text in tax.symbols().iter() {
            if out.len() < 2 && jstr::is_lower(jstr::first_char(text)) && tax.is_instance(text, cls) {
                if let Some(phrase) = self.phrase_of.get(text) {
                    out.push(sample(phrase, "const", text));
                }
            }
        }
        if out.is_empty() {
            vec![sample("part", "const", "part")]
        } else {
            out
        }
    }
}

/// The atoms of a reading (and those under a negation), with each variable's classes and
/// names.
#[derive(Default)]
struct Collected {
    atoms: Vec<Vec<Kif>>,
    negated: Vec<Vec<Kif>>,
    inst: HashMap<String, HashSet<String>>,
    names: HashMap<String, HashSet<String>>,
}

//=======================================
/// Collect the atoms of a formula.
///
/// * `term` - the formula
/// * `under` - whether it is under a negation
/// * `out` - what is collected
fn collect(term: &Kif, under: bool, out: &mut Collected) {
    let Kif::List(list) = term else { return };
    if list.is_empty() {
        return;
    }
    let head = list[0].atom();
    if head == Some("not") {
        for item in &list[1..] {
            collect(item, !under, out);
        }
        return;
    }
    if matches!(head, Some("and" | "or" | "=>" | "<=>" | "holdsDuring")) {
        for item in &list[1..] {
            collect(item, under, out);
        }
        return;
    }
    if matches!(head, Some("exists" | "forall")) && list.len() == 3 {
        collect(&list[2], under, out);
        return;
    }
    if head == Some("instance") && list.len() == 3 {
        if let (Some(var), Some(cls)) = (list[1].atom(), list[2].atom()) {
            out.inst.entry(var.to_string()).or_default().insert(cls.to_string());
        }
    }
    if head == Some("names") && list.len() == 3 {
        if let (Some(var), Some(name)) = (list[2].atom(), list[1].atom()) {
            out.names.entry(var.to_string()).or_default().insert(name.replace('"', ""));
        }
    }
    if under {
        out.negated.push(list.clone());
    } else {
        out.atoms.push(list.clone());
    }
    for item in &list[1..] {
        collect(item, under, out);
    }
}

//=======================================
/// The hand-made samples of a common class.
///
/// * `cls` - the class
///
/// Returns them, or None.
fn hand(cls: &str) -> Option<Vec<Sample>> {
    let john = sample("John", "name", "John");
    let mary = sample("Mary", "name", "Mary");
    Some(match cls {
        "AutonomousAgent" | "CognitiveAgent" | "Human" | "Agent" => vec![john, mary, sample("a doctor", "cls", "Human")],
        "Organism" | "Animal" => vec![john, mary, sample("a dog", "cls", "DomesticDog")],
        "Process" => vec![sample("a walk", "cls", "Walking"), sample("the repair", "cls", "Repairing"), sample("a meeting", "cls", "Meeting")],
        "Object" | "Physical" | "SelfConnectedObject" | "CorpuscularObject" | "Entity" => vec![sample("a house", "cls", "House"), sample("the car", "cls", "Automobile"), sample("a chair", "cls", "Chair")],
        "Formula" | "Proposition" | "Sentence" => vec![sample("John walks", "formula", ""), sample("Mary sings", "formula", ""), sample("the dog barks", "formula", "")],
        "RealNumber" | "Number" | "Integer" | "PositiveInteger" | "NonnegativeInteger" | "PositiveRealNumber" => vec![sample("5", "num", "5"), sample("12", "num", "12"), sample("3", "num", "3")],
        "LengthMeasure" => vec![sample("5 meters", "measure", "5"), sample("2 miles", "measure", "2")],
        "TimeDuration" => vec![sample("3 hours", "measure", "3"), sample("2 days", "measure", "2")],
        "CurrencyMeasure" => vec![sample("10 dollars", "measure", "10"), sample("5 euros", "measure", "5")],
        "MassMeasure" => vec![sample("5 kilograms", "measure", "5")],
        "VolumeMeasure" => vec![sample("2 liters", "measure", "2")],
        "PhysicalQuantity" | "ConstantQuantity" => vec![sample("5 kilograms", "measure", "5"), sample("3 meters", "measure", "3")],
        "PlaneAngleMeasure" => vec![sample("30 degrees", "measure", "30")],
        "Language" | "HumanLanguage" => vec![sample("English", "const", "EnglishLanguage"), sample("French", "const", "FrenchLanguage")],
        "SymbolicString" => vec![sample("\"Bob\"", "string", "Bob"), sample("\"Rex\"", "string", "Rex")],
        "Nation" | "GeopoliticalArea" | "GeographicArea" => vec![sample("France", "const", "France"), sample("Scotland", "const", "Scotland")],
        "Organization" => vec![sample("the company", "cls", "Corporation"), sample("the army", "cls", "Army")],
        "Day" => vec![sample("Monday", "cls", "Monday")],
        _ => return None,
    })
}

//=======================================
/// A rendering tidied: no &% marks, one space, a capital and a period.
///
/// * `text` - the rendering
///
/// Returns the sentence.
fn tidy(text: &str) -> String {
    let item = jstr::strip(&regex::replace_all(&text.replace("&%", ""), "\\s+", " ")).to_string();
    if item.is_empty() {
        return item;
    }
    let ends = item.ends_with('.');
    format!("{}{}", jstr::capitalize(&item), if ends { "" } else { "." })
}

//=======================================
/// The SUMO atom a tuple stands for.
///
/// * `rel` - the relation
/// * `tuple` - the samples
///
/// Returns the atom.
fn sumo(rel: &str, tuple: &[Sample]) -> String {
    let mut out = format!("({}", rel);
    let mut var_num = 0;
    for s in tuple {
        out.push(' ');
        match s.kind.as_str() {
            "cls" => {
                var_num += 1;
                out.push_str(&format!("?X{}:{}", var_num, s.value));
            }
            "name" => out.push_str(&s.value),
            "formula" => out.push_str(&format!("({})", s.phrase.replace(' ', "_"))),
            "string" => out.push_str(&format!("\"{}\"", s.value)),
            _ => out.push_str(&s.value),
        }
    }
    out.push(')');
    out
}

//=======================================
/// The alt-formats command: check the candidate format statements of a file.
///
/// * `args` - alt-formats GRAMMAR CANDIDATES.kif REPORT.tsv
///
/// Returns the exit status, or an error message.
pub fn run(args: &[String]) -> Result<i32, String> {
    if args.len() < 4 {
        eprintln!("usage: alt-formats GRAMMAR CANDIDATES.kif REPORT.tsv");
        return Ok(2);
    }
    let grammar = Rc::new(crate::main_cmd::load_grammar(Path::new(&args[1]))?);
    let text = std::fs::read_to_string(&args[2]).map_err(|e| format!("{}: {}", args[2], e))?;
    let mut candidates: HashSet<String> = HashSet::new();
    let format = Regex::cached("^\\(format EnglishLanguage (\\S+) \"(.*)\"\\)$");
    for line in text.lines() {
        if let Some(m) = format.full_captures(jstr::strip(line)) {
            candidates.insert(format!("{}\t{}", m.group(1), m.group(2)));
        }
    }
    let mut checker = AltFormats::new(grammar.clone());
    let file = std::fs::File::create(&args[3]).map_err(|e| format!("{}: {}", args[3], e))?;
    let mut out = std::io::BufWriter::new(file);
    let _ = writeln!(out, "status\tkind\trelation\tformat\tpolarity\tsumo\tenglish\treading");
    let mut by_rel: Vec<(String, Vec<&Template>)> = Vec::new();
    for template in grammar.templates() {
        match by_rel.iter_mut().find(|(rel, _)| *rel == template.relation) {
            Some(entry) => entry.1.push(template),
            None => by_rel.push((template.relation.clone(), vec![template])),
        }
    }
    let mut count = 0;
    for (_, templates) in &by_rel {
        let key = |t: &Template| format!("{}\t{}", t.relation, t.source);
        if !templates.iter().any(|t| candidates.contains(&key(t))) {
            continue;
        }
        for template in templates {
            let is_candidate = candidates.contains(&key(template));
            if !is_candidate && template.language != "EnglishWrittenLanguage" {
                continue;
            }
            checker.check(template, if is_candidate { "candidate" } else { "original" }, &mut out);
            count += 1;
            if count % 50 == 0 {
                eprintln!("{} templates checked", count);
            }
        }
    }
    Ok(0)
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("AltFormats class: check candidate alternate wordings of SUMO format statements");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  c <grammar> <candidates.kif> <report.tsv> - render and parse back every candidate");
    println!("      (the grammar must have been built with the candidates file) and write the report");
    println!("  s <grammar> <relation> <n> - print the sample arguments made for argument n of a relation");
}

//=======================================
/// The command line: check candidates, or print samples.
///
/// * `args` - the arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 4 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    match args[0].as_str() {
        "-c" => run(&["alt-formats".to_string(), args[1].clone(), args[2].clone(), args[3].clone()]),
        "-s" => {
            let checker = AltFormats::new(Rc::new(crate::main_cmd::load_grammar(Path::new(&args[1]))?));
            let arg: usize = args[3].parse().map_err(|_| format!("For input string: \"{}\"", args[3]))?;
            for s in checker.samples(&args[2], arg) {
                println!("{}", s);
            }
            Ok(0)
        }
        _ => {
            show_help();
            Ok(0)
        }
    }
}

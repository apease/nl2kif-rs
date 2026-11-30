//! SUO-KIF formulas as trees, and their comparison up to the names of variables, the order
//! of conjuncts and disjuncts, and the order of quantified variables (the port of
//! KifCompare.java). [`canonical`] sorts commutative arguments by their shape and renames
//! variables in order of first use, repeating until nothing changes.
//!
//! Major items: [`Term`], [`parse`], [`str`], [`canonical`], [`equivalent`],
//! [`difference`]. Used by the parser, the test status page and question answering.

/// A SUO-KIF term: an atom (a symbol, variable, number or string literal) or a list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Term {
    Atom(String),
    List(Vec<Term>),
}

impl Term {
    //=======================================
    /// The term's atom.
    ///
    /// Returns the text, or None for a list.
    pub fn atom(&self) -> Option<&str> {
        match self {
            Term::Atom(text) => Some(text),
            Term::List(_) => None,
        }
    }

    //=======================================
    /// The term's items.
    ///
    /// Returns them, or None for an atom.
    pub fn list(&self) -> Option<&Vec<Term>> {
        match self {
            Term::List(items) => Some(items),
            Term::Atom(_) => None,
        }
    }

    //=======================================
    /// The head of a list: its first item if that is an atom.
    ///
    /// Returns the head, or None.
    pub fn head(&self) -> Option<&str> {
        match self {
            Term::List(items) => items.first().and_then(Term::atom),
            Term::Atom(_) => None,
        }
    }

    //=======================================
    /// Decide whether the term is a given atom.
    ///
    /// * `text` - the atom
    ///
    /// Returns true if it is.
    pub fn is(&self, text: &str) -> bool {
        self.atom() == Some(text)
    }
}

const COMMUTATIVE: [&str; 2] = ["and", "or"];
const QUANTIFIERS: [&str; 2] = ["exists", "forall"];
const CONNECTIVES: [&str; 7] = ["and", "or", "not", "=>", "<=>", "exists", "forall"];

//=======================================
/// Decide whether two formulas are the same up to renaming and reordering. A formula that
/// cannot be read is compared as text.
///
/// * `first` - one formula
/// * `second` - the other
///
/// Returns true if they are.
pub fn equivalent(first: &str, second: &str) -> bool {
    match (canonical(first), canonical(second)) {
        (Ok(a), Ok(b)) => a == b,
        _ => crate::jre::jstr::trim(first) == crate::jre::jstr::trim(second),
    }
}

//=======================================
/// The canonical form of a formula: commutative arguments sorted, variables renamed ?V01,
/// ?V02 ... in order of first use, quantified variables sorted.
///
/// * `kif` - the formula
///
/// Returns the canonical text, or an error if the formula cannot be read.
pub fn canonical(kif: &str) -> Result<String, String> {
    let mut term = parse(kif)?;
    let mut prev: Option<String> = None;
    for _ in 0..6 {
        term = rename(&sort_tree(&term));
        let text = str(&term);
        if prev.as_deref() == Some(text.as_str()) {
            break;
        }
        prev = Some(text);
    }
    Ok(str(&term))
}

//=======================================
/// The atomic formulas only one of two formulas has, with variables blanked.
///
/// * `expected` - the expected formula
/// * `actual` - the actual one
///
/// Returns (missing from the actual, extra in the actual), or an error.
pub fn difference(expected: &str, actual: &str) -> Result<(Vec<String>, Vec<String>), String> {
    let (expected_atoms, actual_atoms) = (atoms(&parse(expected)?), atoms(&parse(actual)?));
    let mut missing = expected_atoms.clone();
    let mut extra = actual_atoms.clone();
    for item in &actual_atoms {
        if let Some(pos) = missing.iter().position(|m| m == item) {
            missing.remove(pos);
        }
    }
    for item in &expected_atoms {
        if let Some(pos) = extra.iter().position(|m| m == item) {
            extra.remove(pos);
        }
    }
    Ok((missing, extra))
}

//=======================================
/// Read a formula.
///
/// * `text` - the formula
///
/// Returns the tree, or what is wrong.
pub fn parse(text: &str) -> Result<Term, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut pos = 0;
    let term = read(&chars, &mut pos)?;
    skip(&chars, &mut pos);
    if pos < chars.len() {
        return Err(format!("text after the formula: {}", chars[pos..].iter().collect::<String>()));
    }
    Ok(term)
}

//=======================================
/// Skip whitespace.
///
/// * `chars` - the text
/// * `pos` - the position (side effect: moved)
fn skip(chars: &[char], pos: &mut usize) {
    while *pos < chars.len() && crate::jre::jstr::is_whitespace(chars[*pos]) {
        *pos += 1;
    }
}

//=======================================
/// Read a term.
///
/// * `chars` - the text
/// * `pos` - the position (side effect: moved past the term)
///
/// Returns the term, or what is wrong.
fn read(chars: &[char], pos: &mut usize) -> Result<Term, String> {
    skip(chars, pos);
    let Some(&c) = chars.get(*pos) else { return Err("unexpected end of formula".into()) };
    if c == '(' {
        *pos += 1;
        let mut list = Vec::new();
        loop {
            skip(chars, pos);
            match chars.get(*pos) {
                None => return Err("missing )".into()),
                Some(')') => {
                    *pos += 1;
                    return Ok(Term::List(list));
                }
                Some(_) => list.push(read(chars, pos)?),
            }
        }
    }
    if c == ')' {
        return Err("unexpected )".into());
    }
    let start = *pos;
    if c == '"' {
        *pos += 1;
        while *pos < chars.len() && chars[*pos] != '"' {
            if chars[*pos] == '\\' {
                *pos += 1;
            }
            *pos += 1;
        }
        *pos += 1;
        return Ok(Term::Atom(chars[start..(*pos).min(chars.len())].iter().collect()));
    }
    while *pos < chars.len() && !crate::jre::jstr::is_whitespace(chars[*pos]) && chars[*pos] != '(' && chars[*pos] != ')' {
        *pos += 1;
    }
    Ok(Term::Atom(chars[start..*pos].iter().collect()))
}

//=======================================
/// Write a tree as SUO-KIF.
///
/// * `term` - the tree
///
/// Returns the text.
pub fn str(term: &Term) -> String {
    let mut out = String::new();
    write_term(term, &mut out);
    out
}

//=======================================
/// Write a tree as SUO-KIF. Side effect: appends to out.
///
/// * `term` - the tree
/// * `out` - the text
fn write_term(term: &Term, out: &mut String) {
    match term {
        Term::Atom(text) => out.push_str(text),
        Term::List(items) => {
            out.push('(');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(' ');
                }
                write_term(item, out);
            }
            out.push(')');
        }
    }
}

//=======================================
/// Decide whether an atom is a variable (?X or a row variable @X).
///
/// * `term` - the term
///
/// Returns true if it is.
fn is_var(term: &Term) -> bool {
    matches!(term, Term::Atom(name) if name.starts_with('?') || name.starts_with('@'))
}

//=======================================
/// The shape of a term: its text with every variable written "?".
///
/// * `term` - the term
///
/// Returns the shape.
fn shape(term: &Term) -> String {
    match term {
        Term::Atom(text) => if is_var(term) { "?".to_string() } else { text.clone() },
        Term::List(items) => {
            let mut out = String::from("(");
            for item in items {
                out.push_str(&shape(item));
                out.push(' ');
            }
            out.push(')');
            out
        }
    }
}

//=======================================
/// Sort the arguments of and and or, by shape and then by text.
///
/// * `term` - the tree
///
/// Returns the sorted tree.
fn sort_tree(term: &Term) -> Term {
    let Term::List(items) = term else { return term.clone() };
    let out: Vec<Term> = items.iter().map(sort_tree).collect();
    match term.head() {
        Some(head) if COMMUTATIVE.contains(&head) => {
            let mut args: Vec<(String, String, Term)> = out[1..].iter().map(|t| (shape(t), str(t), t.clone())).collect();
            args.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            let mut sorted = vec![Term::Atom(head.to_string())];
            sorted.extend(args.into_iter().map(|(_, _, t)| t));
            Term::List(sorted)
        }
        _ => Term::List(out),
    }
}

//=======================================
/// Rename variables ?V01, ?V02 ... in order of first use (a quantifier's list is not a
/// use; a variable only declared comes after the others in its scope), and sort each
/// quantifier's variables.
///
/// * `term` - the tree
///
/// Returns the renamed tree.
fn rename(term: &Term) -> Term {
    let mut names: Vec<(String, String)> = Vec::new();
    collect(term, &mut names);
    apply(term, &names)
}

//=======================================
/// Collect the variables in order of first use. Side effect: adds to names.
///
/// * `term` - the tree
/// * `names` - each variable's new name
fn collect(term: &Term, names: &mut Vec<(String, String)>) {
    match term {
        Term::Atom(text) => {
            if is_var(term) && !names.iter().any(|(old, _)| old == text) {
                let new = format!("?V{:02}", names.len() + 1);
                names.push((text.clone(), new));
            }
        }
        Term::List(items) => {
            let quant = term.head().map_or(false, |h| QUANTIFIERS.contains(&h));
            for (index, item) in items.iter().enumerate() {
                if quant && index == 1 {
                    continue;
                }
                collect(item, names);
            }
            if quant && items.len() > 1 {
                collect(&items[1], names);
            }
        }
    }
}

//=======================================
/// Apply the new names, and sort each quantifier's variables.
///
/// * `term` - the tree
/// * `names` - each variable's new name
///
/// Returns the new tree.
fn apply(term: &Term, names: &[(String, String)]) -> Term {
    match term {
        Term::Atom(text) => Term::Atom(names.iter().find(|(old, _)| old == text).map_or_else(|| text.clone(), |(_, new)| new.clone())),
        Term::List(items) => {
            let mut out: Vec<Term> = items.iter().map(|item| apply(item, names)).collect();
            if term.head().map_or(false, |h| QUANTIFIERS.contains(&h)) && out.len() > 1 {
                if let Term::List(vars) = &out[1] {
                    let mut sorted = vars.clone();
                    sorted.sort_by_key(str);
                    out[1] = Term::List(sorted);
                }
            }
            Term::List(out)
        }
    }
}

//=======================================
/// The atomic formulas of a formula, with variables blanked; (holdsDuring T F) counts
/// itself and F's atoms.
///
/// * `term` - the tree
///
/// Returns the atoms.
fn atoms(term: &Term) -> Vec<String> {
    let mut out = Vec::new();
    collect_atoms(term, &mut out);
    out
}

//=======================================
/// Collect the atomic formulas. Side effect: adds to out.
///
/// * `term` - the tree
/// * `out` - the atoms
fn collect_atoms(term: &Term, out: &mut Vec<String>) {
    let Term::List(items) = term else { return };
    if items.is_empty() {
        return;
    }
    let head = term.head();
    if let Some(head) = head.filter(|h| CONNECTIVES.contains(h)) {
        let first = if QUANTIFIERS.contains(&head) { 2 } else { 1 };
        for item in items.iter().skip(first) {
            collect_atoms(item, out);
        }
        return;
    }
    if head == Some("holdsDuring") && items.len() == 3 {
        out.push(format!("(holdsDuring {} ...)", blank(&items[1])));
        collect_atoms(&items[2], out);
        return;
    }
    out.push(blank(term));
}

//=======================================
/// Write a term with every variable written "?".
///
/// * `term` - the term
///
/// Returns the text.
fn blank(term: &Term) -> String {
    match term {
        Term::Atom(text) => if is_var(term) { "?".to_string() } else { text.clone() },
        Term::List(items) => format!("({})", items.iter().map(blank).collect::<Vec<_>>().join(" ")),
    }
}

//=======================================
/// Print the command line interface.
pub fn show_help() {
    println!("KifCompare class: compare SUO-KIF formulas up to renaming and reordering");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  c \"<formula>\" - print the canonical form of the formula");
    println!("  e \"<formula>\" \"<formula>\" - say whether the two formulas are equivalent");
    println!("  d \"<expected>\" \"<actual>\" - print the atomic formulas only one of them has");
}

//=======================================
/// Run the command line interface: see [`show_help`].
///
/// * `args` - the option and its arguments
///
/// Returns the exit status, or an error if a formula cannot be read.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    match args[0].as_str() {
        "-c" => println!("{}", canonical(&args[1])?),
        "-e" | "-d" => {
            if args.len() < 3 {
                show_help();
                return Ok(0);
            }
            if args[0] == "-e" {
                println!("{}", if equivalent(&args[1], &args[2]) { "equivalent" } else { "different" });
            } else {
                let (missing, extra) = difference(&args[1], &args[2])?;
                missing.iter().for_each(|atom| println!("missing: {}", atom));
                extra.iter().for_each(|atom| println!("extra:   {}", atom));
            }
        }
        _ => show_help(),
    }
    Ok(0)
}

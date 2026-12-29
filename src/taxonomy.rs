//! SUMO's hierarchies of classes, attributes and relations, and the argument types of
//! relations (the port of Taxonomy.java): instance, subclass, subAttribute and subrelation
//! links, domain, domainSubclass, range and rangeSubclass. It answers whether a symbol is a
//! class, its superclasses and the classes a term is an instance of (with caches), the
//! domain of an argument (inherited along subrelation), and how well a filler fits an
//! argument ([`Taxonomy::fit`]).
//!
//! Major methods: [`Taxonomy::superclasses`], [`Taxonomy::classes_of`],
//! [`Taxonomy::is_subclass`], [`Taxonomy::is_instance`], [`Taxonomy::domain`],
//! [`Taxonomy::fit`]. Used by `grammar` (which owns one), `parser`, `discourse` and others.

use crate::jre::jmap::{JMap, JSet};
use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use crate::jre::fxhash::HashMap;
use std::rc::Rc;

/// The hierarchies and argument types.
#[derive(Default)]
pub struct Taxonomy {
    pub(crate) instance_of: JMap<String, JSet<String>>,
    pub(crate) subclass_of: JMap<String, JSet<String>>,
    pub(crate) sub_attribute_of: JMap<String, JSet<String>>,
    pub(crate) subrelation_of: JMap<String, JSet<String>>,
    pub(crate) domain: JMap<String, String>,
    pub(crate) domain_subclass: JMap<String, String>,
    pub(crate) range: JMap<String, String>,
    pub(crate) range_subclass: JMap<String, String>,
    ancestor_cache: RefCell<HashMap<String, Rc<JSet<String>>>>,
    classes_cache: RefCell<HashMap<String, Rc<JSet<String>>>>,
}

impl Taxonomy {
    //=======================================
    /// An empty taxonomy.
    ///
    /// Returns it.
    pub fn new() -> Taxonomy {
        Taxonomy {
            instance_of: JMap::linked(),
            subclass_of: JMap::linked(),
            sub_attribute_of: JMap::linked(),
            subrelation_of: JMap::linked(),
            domain: JMap::linked(),
            domain_subclass: JMap::linked(),
            range: JMap::linked(),
            range_subclass: JMap::linked(),
            ancestor_cache: RefCell::new(HashMap::default()),
            classes_cache: RefCell::new(HashMap::default()),
        }
    }

    //=======================================
    /// Forget the cached closures, after a change. Side effect: clears the caches.
    fn changed(&self) {
        self.ancestor_cache.borrow_mut().clear();
        self.classes_cache.borrow_mut().clear();
    }

    //=======================================
    /// Add (instance term cls). Side effect: changes the taxonomy.
    ///
    /// * `term` - the term
    /// * `cls` - the class
    pub fn add_instance(&mut self, term: &str, cls: &str) {
        add(&mut self.instance_of, term, cls);
        self.changed();
    }

    //=======================================
    /// Add (subclass cls parent). Side effect: changes the taxonomy.
    ///
    /// * `cls` - the class
    /// * `parent` - its parent
    pub fn add_subclass(&mut self, cls: &str, parent: &str) {
        add(&mut self.subclass_of, cls, parent);
        self.changed();
    }

    //=======================================
    /// Add (subAttribute attr parent). Side effect: changes the taxonomy.
    ///
    /// * `attr` - the attribute
    /// * `parent` - its parent
    pub fn add_sub_attribute(&mut self, attr: &str, parent: &str) {
        add(&mut self.sub_attribute_of, attr, parent);
        self.changed();
    }

    //=======================================
    /// Add (subrelation rel parent). Side effect: changes the taxonomy.
    ///
    /// * `rel` - the relation
    /// * `parent` - its parent
    pub fn add_subrelation(&mut self, rel: &str, parent: &str) {
        add(&mut self.subrelation_of, rel, parent);
        self.changed();
    }

    //=======================================
    /// Add a domain or domainSubclass. Side effect: changes the taxonomy.
    ///
    /// * `rel` - the relation
    /// * `arg` - the argument
    /// * `cls` - the class
    /// * `subclass` - true for domainSubclass
    pub fn add_domain(&mut self, rel: &str, arg: usize, cls: &str, subclass: bool) {
        let map = if subclass { &mut self.domain_subclass } else { &mut self.domain };
        map.insert(format!("{}#{}", rel, arg), cls.to_string());
    }

    //=======================================
    /// Add a range or rangeSubclass. Side effect: changes the taxonomy.
    ///
    /// * `function` - the function
    /// * `cls` - the class
    /// * `subclass` - true for rangeSubclass
    pub fn add_range(&mut self, function: &str, cls: &str, subclass: bool) {
        let map = if subclass { &mut self.range_subclass } else { &mut self.range };
        map.insert(function.to_string(), cls.to_string());
    }

    //=======================================
    /// Decide whether a symbol has a place in the taxonomy (an instance, subclass or
    /// subAttribute link).
    ///
    /// * `sym` - the symbol
    ///
    /// Returns true if it does.
    pub fn is_known(&self, sym: &str) -> bool {
        self.instance_of.contains_key(sym) || self.subclass_of.contains_key(sym) || self.sub_attribute_of.contains_key(sym)
    }

    //=======================================
    /// Decide whether a symbol is a class: it has a superclass, is Entity, or is an
    /// instance of Class or SetOrClass.
    ///
    /// * `sym` - the symbol
    ///
    /// Returns true if it is.
    pub fn is_class(&self, sym: &str) -> bool {
        if self.subclass_of.contains_key(sym) || sym == "Entity" {
            return true;
        }
        let classes = self.classes_of(sym);
        classes.contains("Class") || classes.contains("SetOrClass")
    }

    //=======================================
    /// A class and all its superclasses, nearest first, and Entity.
    ///
    /// * `cls` - the class
    ///
    /// Returns the classes (cached).
    pub fn superclasses(&self, cls: &str) -> Rc<JSet<String>> {
        if let Some(cached) = self.ancestor_cache.borrow().get(cls) {
            return cached.clone();
        }
        let mut seen = closure(cls, &self.subclass_of);
        seen.insert("Entity".to_string());
        let seen = Rc::new(seen);
        self.ancestor_cache.borrow_mut().insert(cls.to_string(), seen.clone());
        seen
    }

    //=======================================
    /// The classes a term is an instance of: of the term and its superattributes, with all
    /// their superclasses.
    ///
    /// * `term` - the term
    ///
    /// Returns the classes (cached).
    pub fn classes_of(&self, term: &str) -> Rc<JSet<String>> {
        if let Some(cached) = self.classes_cache.borrow().get(term) {
            return cached.clone();
        }
        let mut out = JSet::linked();
        for attr in closure(term, &self.sub_attribute_of).iter() {
            if let Some(classes) = self.instance_of.get(attr.as_str()) {
                for cls in classes.iter() {
                    for ancestor in self.superclasses(cls).iter() {
                        out.insert(ancestor.clone());
                    }
                }
            }
        }
        let out = Rc::new(out);
        self.classes_cache.borrow_mut().insert(term.to_string(), out.clone());
        out
    }

    //=======================================
    /// Decide whether a class is a subclass of another (or the same).
    ///
    /// * `cls` - the class
    /// * `ancestor` - the other class
    ///
    /// Returns true if it is.
    pub fn is_subclass(&self, cls: &str, ancestor: &str) -> bool {
        self.superclasses(cls).contains(ancestor)
    }

    //=======================================
    /// Decide whether a term is an instance of a class.
    ///
    /// * `term` - the term
    /// * `cls` - the class
    ///
    /// Returns true if it is (everything is an Entity).
    pub fn is_instance(&self, term: &str, cls: &str) -> bool {
        cls == "Entity" || self.classes_of(term).contains(cls)
    }

    //=======================================
    /// The domain of an argument of a relation, inherited along subrelation.
    ///
    /// * `rel` - the relation
    /// * `arg` - the argument
    ///
    /// Returns the class, or None.
    pub fn domain(&self, rel: &str, arg: usize) -> Option<String> {
        self.inherited(&self.domain, rel, arg)
    }

    //=======================================
    /// The domainSubclass of an argument of a relation, inherited along subrelation.
    ///
    /// * `rel` - the relation
    /// * `arg` - the argument
    ///
    /// Returns the class, or None.
    pub fn domain_subclass(&self, rel: &str, arg: usize) -> Option<String> {
        self.inherited(&self.domain_subclass, rel, arg)
    }

    //=======================================
    /// The domain declared for the relation itself (not inherited).
    ///
    /// * `rel` - the relation
    /// * `arg` - the argument
    ///
    /// Returns the class, or None.
    pub fn own_domain(&self, rel: &str, arg: usize) -> Option<String> {
        self.domain.get(format!("{}#{}", rel, arg).as_str()).cloned()
    }

    //=======================================
    /// The relations below a relation in the subrelation hierarchy, in alphabetical order.
    ///
    /// * `rel` - the relation
    ///
    /// Returns them.
    pub fn subrelations_of(&self, rel: &str) -> BTreeSet<String> {
        self.subrelation_of
            .keys()
            .filter(|relation| relation.as_str() != rel && closure(relation, &self.subrelation_of).contains(rel))
            .cloned()
            .collect()
    }

    //=======================================
    /// The range of a function.
    ///
    /// * `function` - the function
    ///
    /// Returns the class, or None.
    pub fn range(&self, function: &str) -> Option<String> {
        self.range.get(function).cloned()
    }

    //=======================================
    /// The rangeSubclass of a function.
    ///
    /// * `function` - the function
    ///
    /// Returns the class, or None.
    pub fn range_subclass(&self, function: &str) -> Option<String> {
        self.range_subclass.get(function).cloned()
    }

    //=======================================
    /// Look up an argument type along the subrelation hierarchy, nearest first.
    ///
    /// * `map` - the domains
    /// * `rel` - the relation
    /// * `arg` - the argument
    ///
    /// Returns the class, or None.
    fn inherited(&self, map: &JMap<String, String>, rel: &str, arg: usize) -> Option<String> {
        for relation in closure(rel, &self.subrelation_of).iter() {
            if let Some(cls) = map.get(format!("{}#{}", relation, arg).as_str()) {
                return Some(cls.clone());
            }
        }
        None
    }

    //=======================================
    /// How well a filler fits an argument: 1 if it is known to fit, -1 if known not to, 0 if
    /// it cannot be told. A constant is checked as an instance of the domain (or a subclass
    /// of the domainSubclass); a variable of a known class as compatible with it.
    ///
    /// * `rel` - the relation
    /// * `arg` - the argument
    /// * `constant` - the filler, if it is a constant
    /// * `instance_of` - the class of a variable filler
    /// * `class_under` - for a class-valued filler, the class it is under
    ///
    /// Returns 1, 0 or -1.
    pub fn fit(&self, rel: &str, arg: usize, constant: Option<&str>, instance_of: Option<&str>, class_under: Option<&str>) -> i32 {
        if let Some(sub) = self.domain_subclass(rel, arg) {
            if let Some(constant) = constant {
                if !self.is_known(constant) {
                    return 0;
                }
                return if self.is_subclass(constant, &sub) { 1 } else { -1 };
            }
            if let Some(class_under) = class_under {
                return self.compatible(class_under, &sub);
            }
            return 0;
        }
        let Some(dom) = self.domain(rel, arg) else { return 0 };
        if let Some(constant) = constant {
            if !self.is_known(constant) {
                return 0;
            }
            return if self.is_instance(constant, &dom) { 1 } else { -1 };
        }
        if let Some(instance_of) = instance_of {
            return self.compatible(instance_of, &dom);
        }
        0
    }

    //=======================================
    /// Whether a symbol names a finding a body can have: an instance of BiologicalAttribute
    /// (Fever, Syncope, Confusion), stated with `attribute`, or a class of BiologicalProcess
    /// that is not intentional (Headache, Coughing, Tachycardia; not Walking), of which the
    /// bearer is the `experiencer`.
    ///
    /// * `sym` - the symbol
    ///
    /// Returns true if it is.
    pub fn is_finding(&self, sym: &str) -> bool {
        if self.is_class(sym) {
            self.is_subclass(sym, "BiologicalProcess") && !self.is_subclass(sym, "IntentionalProcess")
        } else {
            self.is_instance(sym, "BiologicalAttribute")
        }
    }

    //=======================================
    /// Whether a symbol is a relation or function: an instance of Relation, or (SUMO's
    /// convention) a known symbol whose name starts with a lower-case letter.
    ///
    /// * `sym` - the symbol
    ///
    /// Returns true if it is.
    pub fn is_relation(&self, sym: &str) -> bool {
        self.is_instance(sym, "Relation") || (self.is_known(sym) && sym.starts_with(|c: char| c.is_ascii_lowercase()))
    }

    //=======================================
    /// Whether an argument breaks the declared type of a relation's argument, so that a reading
    /// with it is ill-typed and is thrown out (not only scored lower, as [`Taxonomy::fit`] does):
    /// * a `domain`: a constant that is not an instance of it, or a variable whose class is
    ///   neither under it nor above it; except the two coercions the parser makes, a process
    ///   class where a Formula belongs (it becomes "some instance of it") and a class where a
    ///   class (Class, SetOrClass or a class above them) belongs;
    /// * a `domainSubclass`: a constant that is not a class at all (an instance or an attribute
    ///   where a class belongs), a class neither under nor above the required one
    ///   (`DiseaseOrSyndrome`, a class of attributes, where a Process class belongs), or a
    ///   variable of such a class (the parser makes an indefinite there its class);
    ///
    /// An argument of unknown type, or whose class is more general than the domain, does not
    /// break it.
    ///
    /// * `rel` - the relation
    /// * `arg` - the argument's number
    /// * `constant` - the argument, if it is a constant
    /// * `instance_of` - the class of the argument's variable, if it is a variable
    ///
    /// Returns true if the argument cannot be of the required type.
    pub fn breaks_domain(&self, rel: &str, arg: usize, constant: Option<&str>, instance_of: Option<&str>) -> bool {
        if let Some(sub) = self.domain_subclass(rel, arg) {
            if let Some(constant) = constant {
                return self.is_known(constant) && (!self.is_class(constant) || self.compatible(constant, &sub) < 0);
            }
            return instance_of.is_some_and(|cls| self.compatible(cls, &sub) < 0);
        }
        let Some(dom) = self.domain(rel, arg) else { return false };
        if let Some(constant) = constant {
            if !self.is_known(constant) || self.is_instance(constant, &dom) {
                return false;
            }
            if self.is_class(constant) {
                let formula = dom == "Formula" && self.is_subclass(constant, "Process");
                let class_domain = ["Class", "SetOrClass"].contains(&dom.as_str()) || self.is_subclass("Class", &dom);
                return !(formula || class_domain);
            }
            return true;
        }
        instance_of.is_some_and(|cls| self.compatible(cls, &dom) < 0)
    }

    //=======================================
    /// How compatible a class is with a required one: 1 if it is a subclass, 0 if it is more
    /// general (some of it may fit) or unknown, -1 otherwise.
    ///
    /// * `cls` - the class
    /// * `required` - the required class
    ///
    /// Returns 1, 0 or -1.
    fn compatible(&self, cls: &str, required: &str) -> i32 {
        if !self.is_known(cls) && cls != "Entity" {
            return 0;
        }
        if cls == required || self.is_subclass(cls, required) {
            return 1;
        }
        if self.is_subclass(required, cls) { 0 } else { -1 }
    }

    //=======================================
    /// All symbols that are first arguments of instance, subclass or subAttribute
    /// statements, as Java's HashSet of them iterates.
    ///
    /// Returns the set.
    pub fn symbols(&self) -> JSet<String> {
        let mut items = JSet::hashed_from(self.instance_of.keys().cloned());
        for key in self.subclass_of.keys().chain(self.sub_attribute_of.keys()) {
            items.insert(key.clone());
        }
        items
    }

    //=======================================
    /// The number of symbols with a place in the taxonomy.
    ///
    /// Returns it.
    pub fn size(&self) -> usize {
        let mut items: std::collections::HashSet<&String> = self.instance_of.keys().collect();
        items.extend(self.subclass_of.keys());
        items.extend(self.sub_attribute_of.keys());
        items.len()
    }

    //=======================================
    /// The (term, class) instance links, in the order they were added.
    ///
    /// Returns them.
    pub fn instance_rows(&self) -> Vec<(String, String)> {
        rows(&self.instance_of)
    }

    //=======================================
    /// The (class, parent) subclass links.
    ///
    /// Returns them.
    pub fn subclass_rows(&self) -> Vec<(String, String)> {
        rows(&self.subclass_of)
    }

    //=======================================
    /// The (attribute, parent) subAttribute links.
    ///
    /// Returns them.
    pub fn sub_attribute_rows(&self) -> Vec<(String, String)> {
        rows(&self.sub_attribute_of)
    }

    //=======================================
    /// The (relation, parent) subrelation links.
    ///
    /// Returns them.
    pub fn subrelation_rows(&self) -> Vec<(String, String)> {
        rows(&self.subrelation_of)
    }
}

//=======================================
/// Add a link to a map of parents. Side effect: changes the map.
///
/// * `map` - the map
/// * `child` - the child
/// * `parent` - the parent
fn add(map: &mut JMap<String, JSet<String>>, child: &str, parent: &str) {
    map.entry_or_insert_with(child.to_string(), JSet::linked).insert(parent.to_string());
}

//=======================================
/// A node and everything above it in a hierarchy, breadth first.
///
/// * `start` - the node
/// * `parents` - the parents of each node
///
/// Returns the nodes, in the order found.
fn closure(start: &str, parents: &JMap<String, JSet<String>>) -> JSet<String> {
    let mut seen = JSet::linked();
    let mut todo: VecDeque<String> = VecDeque::from([start.to_string()]);
    while let Some(node) = todo.pop_front() {
        if seen.insert(node.clone()) {
            if let Some(ups) = parents.get(node.as_str()) {
                todo.extend(ups.iter().cloned());
            }
        }
    }
    seen
}

//=======================================
/// The links of a map of parents, as rows.
///
/// * `map` - the map
///
/// Returns (child, parent) rows.
fn rows(map: &JMap<String, JSet<String>>) -> Vec<(String, String)> {
    map.iter().flat_map(|(key, values)| values.iter().map(move |value| (key.clone(), value.clone()))).collect()
}

//=======================================
/// Write a set of strings as Java prints a collection: [a, b].
///
/// * `items` - the strings
///
/// Returns the text.
pub fn list_text<'a>(items: impl IntoIterator<Item = &'a String>) -> String {
    format!("[{}]", items.into_iter().map(String::as_str).collect::<Vec<_>>().join(", "))
}

//=======================================
/// Print the command line interface.
pub fn show_help() {
    println!("Taxonomy class: SUMO's class, attribute and relation hierarchies and argument types");
    println!("  options (with a leading '-'), each after a grammar file, whose taxonomy is used:");
    println!("  h - show this help screen");
    println!("  s <grammar> <Class> - print the superclasses of a class");
    println!("  c <grammar> <term> - print the classes a term is an instance of");
    println!("  d <grammar> <relation> <n> - print the domain of argument n of a relation");
    println!("  f <grammar> <relation> <n> <constant> - print how well a constant fits argument n");
    println!("  b <grammar> <relation> <n> <constant> - print whether a constant breaks the domain of argument n");
    println!("  r <grammar> <relation> - print the subrelations of a relation");
}

//=======================================
/// Run the command line interface: see [`show_help`].
///
/// * `args` - the option and its arguments
///
/// Returns the exit status, or an error if the grammar cannot be read.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 3 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    let grammar = crate::main_cmd::load_grammar(std::path::Path::new(&args[1]))?;
    let tax = &grammar.taxonomy;
    let name = &args[2];
    let show = |value: Option<String>| value.unwrap_or_else(|| "null".to_string());
    match args[0].as_str() {
        "-s" => println!("{}", list_text(tax.superclasses(name).iter())),
        "-c" => println!("{}", list_text(tax.classes_of(name).iter())),
        "-d" | "-f" | "-b" => {
            if args.len() < if args[0] == "-d" { 4 } else { 5 } {
                show_help();
                return Ok(0);
            }
            let arg: usize = args[3].parse().map_err(|_| format!("not a number: {}", args[3]))?;
            if args[0] == "-d" {
                println!("domain {}, domainSubclass {}", show(tax.domain(name, arg)), show(tax.domain_subclass(name, arg)));
            } else if args[0] == "-f" {
                println!("{}", tax.fit(name, arg, Some(&args[4]), None, None));
            } else {
                println!("{}", tax.breaks_domain(name, arg, Some(&args[4]), None));
            }
        }
        "-r" => println!("{}", list_text(tax.subrelations_of(name).iter())),
        _ => show_help(),
    }
    Ok(0)
}

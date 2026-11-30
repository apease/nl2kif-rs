//! Rendering meanings as KIF: a template's atom, boxes with their quantifiers (a definite
//! description joins an earlier referent of its class), implications, disjunctions, "few",
//! and the naming of variables after the nouns they came from.

use super::clauses::{re, s};
use super::*;

/// The variables in scope while rendering, with their classes, in order.
pub(crate) type Scope = JMap<String, Option<String>>;

//=======================================
/// A template's atom: the relation and its arguments (?ARGn for a missing one).
///
/// * `accept` - the template's acceptance
/// * `args` - the arguments
///
/// Returns the atom.
pub(crate) fn build(accept: &Accept, args: &BTreeMap<usize, TermP>) -> String {
    let mut builder = format!("({}", accept.relation);
    let mut last = accept.arity;
    for &count in args.keys() {
        last = last.max(count);
    }
    for count in 1..=last {
        builder.push(' ');
        match args.get(&count) {
            Some(term) => builder.push_str(&term.kif),
            None => builder.push_str(&format!("?ARG{}", count)),
        }
    }
    builder.push(')');
    builder
}

//=======================================
/// Parts as a conjunction (one part alone).
///
/// * `parts` - the parts
///
/// Returns the KIF.
fn and(parts: &[String]) -> String {
    if parts.len() == 1 {
        parts[0].clone()
    } else {
        format!("(and {})", parts.join(" "))
    }
}

//=======================================
/// Whether a definite's conditions are among an antecedent's.
///
/// * `r` - the definite
/// * `antecedent` - the antecedent, if known
///
/// Returns true if they are.
fn same_conds(r: &Ref, antecedent: Option<&RefP>) -> bool {
    if r.conds.is_empty() {
        return true;
    }
    let Some(antecedent) = antecedent else { return false };
    let theirs: HashSet<String> = antecedent.conds.iter().map(|cond| cond.replace(&antecedent.var, "\u{0}")).collect();
    r.conds.iter().all(|cond| theirs.contains(&cond.replace(&r.var, "\u{0}")))
}

impl Parser {
    //=======================================
    /// Render a box: its new referents' instance atoms and conditions, then its
    /// conditions, under an existential for its variables (unless free).
    ///
    /// * `b` - the box
    /// * `bound` - the variables in scope; a free box adds its referents to them
    /// * `free` - true to leave the variables unquantified (an antecedent)
    /// * `outermost` - whether nothing quantifies above
    ///
    /// Returns the KIF.
    pub(crate) fn render(&mut self, b: &Bx, bound: &mut Scope, free: bool, outermost: bool) -> String {
        let mut fresh: Vec<RefP> = Vec::new();
        let mut scope = bound.copy();
        let tax_g = self.g.clone();
        let tax = &tax_g.taxonomy;
        for r in &b.refs {
            if scope.contains_key(&r.var) || self.aliases.contains_key(&r.var) {
                continue;
            }
            if r.definite {
                let mut antecedent = None;
                for (key, value) in scope.iter() {
                    if let (Some(value), Some(cls)) = (value, &r.cls) {
                        if (value == cls || tax.is_subclass(value, cls)) && same_conds(r, self.ref_by_var.get(key)) {
                            antecedent = Some(key.clone());
                        }
                    }
                }
                if let Some(antecedent) = antecedent {
                    self.aliases.insert(r.var.clone(), antecedent);
                    continue;
                }
            }
            scope.insert(r.var.clone(), r.cls.clone());
            self.ref_by_var.insert(r.var.clone(), r.clone());
            fresh.push(r.clone());
        }
        if free {
            for (key, value) in scope.iter() {
                bound.insert(key.clone(), value.clone());
            }
        }
        let vars: Vec<&RefP> = fresh.iter().filter(|r| r.var.starts_with('?')).collect();
        let child_outermost = outermost && !free && vars.is_empty();
        let mut parts = Vec::new();
        for r in &fresh {
            if let Some(cls) = &r.cls {
                parts.push(format!("(instance {} {})", r.var, cls));
            }
        }
        for r in &fresh {
            parts.extend(r.conds.iter().cloned());
        }
        for cond in &b.conds {
            let text = if free { self.render_cond(cond, &mut scope, child_outermost, Some(bound)) } else { self.render_cond(cond, &mut scope, child_outermost, None) };
            parts.push(text);
        }
        let body = and(&parts);
        if free || vars.is_empty() {
            return body;
        }
        let names: Vec<&str> = vars.iter().map(|r| r.var.as_str()).collect();
        format!("(exists ({}) {})", names.join(" "), body)
    }

    //=======================================
    /// Render a condition.
    ///
    /// * `cond` - the condition
    /// * `bound` - the variables in scope
    /// * `outermost` - whether nothing quantifies above
    /// * `export_to` - for a free box, where a holdsDuring formula's referents go
    ///
    /// Returns the KIF.
    fn render_cond(&mut self, cond: &Cond, bound: &mut Scope, outermost: bool, export_to: Option<&mut Scope>) -> String {
        match cond {
            Cond::Atom(kif) => kif.clone(),
            Cond::HoldsDuring(time, formula) => {
                let inner = match export_to {
                    Some(export) => self.render(formula, export, true, false),
                    None => self.render(formula, bound, false, false),
                };
                format!("(holdsDuring {} {})", time, inner)
            }
            Cond::Not(b) => format!("(not {})", self.render(b, bound, false, false)),
            Cond::Or(left, right) => {
                let mut parts = Vec::new();
                self.flatten_or(left, right, bound, &mut parts, outermost);
                format!("(or {})", parts.join(" "))
            }
            Cond::Few(member, scope) => self.render_few(member, scope, bound),
            Cond::Imp(antecedent, consequent) => {
                let mut inner = bound.copy();
                let ant = self.render(antecedent, &mut inner, true, false);
                let cons = self.render(consequent, &mut inner, false, outermost);
                let body = format!("(=> {} {})", ant, cons);
                if outermost {
                    return body;
                }
                let vars: Vec<String> = inner.keys().filter(|value| !bound.contains_key(*value)).cloned().collect();
                if vars.is_empty() {
                    body
                } else {
                    format!("(forall ({}) {})", vars.join(" "), body)
                }
            }
        }
    }

    //=======================================
    /// Render "few N": a collection of more than one, each member of the class in the
    /// scope.
    ///
    /// * `member` - the member's referent
    /// * `scope` - the scope
    /// * `bound` - the variables in scope
    ///
    /// Returns the KIF.
    fn render_few(&mut self, member: &RefP, scope: &Bx, bound: &mut Scope) -> String {
        let gloss = member.var.replace("?@n", "?@ng");
        self.var_class.insert(gloss.clone(), "Group".to_string());
        let mut inner = bound.copy();
        inner.insert(gloss.clone(), Some("Collection".to_string()));
        inner.insert(member.var.clone(), member.cls.clone());
        let text = self.render(scope, &mut inner, false, false);
        let mut member_parts = vec![format!("(instance {} {})", member.var, s(&member.cls))];
        if text.starts_with("(and ") {
            member_parts.push(text[5..text.len() - 1].to_string());
        } else {
            member_parts.push(text);
        }
        format!(
            "(exists ({}) (and (instance {} Collection) (greaterThan (CardinalityFn {}) 1) (forall ({}) (=> (member {} {}) {}))))",
            gloss,
            gloss,
            gloss,
            member.var,
            member.var,
            gloss,
            and(&member_parts)
        )
    }

    //=======================================
    /// Replace each definite's placeholder by the variable it refers to.
    ///
    /// * `kif` - the KIF
    ///
    /// Returns the KIF.
    pub(crate) fn resolve_aliases(&self, kif: &str) -> String {
        if self.aliases.is_empty() {
            return kif.to_string();
        }
        re(PLACEHOLDER).replace_with(kif, |m| {
            let mut value = m.group(0).to_string();
            while let Some(next) = self.aliases.get(&value) {
                value = next.clone();
            }
            value
        })
    }

    //=======================================
    /// The disjuncts of a disjunction, nested ones flattened.
    ///
    /// * `left` - the left side
    /// * `right` - the right side
    /// * `bound` - the variables in scope
    /// * `parts` - the disjuncts, added to
    /// * `outermost` - whether nothing quantifies above
    fn flatten_or(&mut self, left: &Bx, right: &Bx, bound: &mut Scope, parts: &mut Vec<String>, outermost: bool) {
        for side in [left, right] {
            if side.refs.is_empty() && side.conds.len() == 1 {
                if let Cond::Or(inner_left, inner_right) = &side.conds[0] {
                    self.flatten_or(inner_left, inner_right, bound, parts, outermost);
                    continue;
                }
            }
            parts.push(self.render(side, bound, false, outermost));
        }
    }

    //=======================================
    /// Name the placeholders of a reading: deictic ones after their word, the rest after
    /// the first letter of the noun they came from (?C, ?C2). Side effect: sets the head
    /// noun of each variable.
    ///
    /// * `kif` - the KIF with placeholders
    /// * `reserved` - names not to use
    ///
    /// Returns the KIF.
    pub(crate) fn name_variables(&mut self, kif: &str, reserved: &HashSet<String>) -> String {
        let placeholder = re(PLACEHOLDER);
        let mut names: JMap<String, String> = JMap::linked();
        let mut used: HashSet<String> = reserved.clone();
        let mut order: Vec<String> = Vec::new();
        for m in placeholder.find_all(kif) {
            let text = m.group(0).to_string();
            if !order.contains(&text) {
                order.push(text);
            }
        }
        for part in &order {
            if !part.starts_with("?@n") {
                let name = format!("?{}", &part[2..]);
                names.insert(part.clone(), name.clone());
                used.insert(name);
            }
        }
        for part in &order {
            if names.contains_key(part) {
                continue;
            }
            let cls = self.var_class.get(part).cloned().unwrap_or_else(|| "X".to_string());
            let base = match cls.strip_prefix('=') {
                Some(rest) => format!("?{}", rest),
                None => format!("?{}", jstr::upper(&jstr::first_char(&cls).to_string())),
            };
            let mut name = base.clone();
            let mut count = 2;
            while used.contains(&name) {
                name = format!("{}{}", base, count);
                count += 1;
            }
            used.insert(name.clone());
            names.insert(part.clone(), name);
        }
        let out = placeholder.replace_with(kif, |m| names.get(m.group(0)).cloned().unwrap_or_default());
        let mut heads = JMap::linked();
        let tax = &self.g.taxonomy;
        for (key, value) in names.iter() {
            if let Some(word) = self.var_class.get(key) {
                if !word.starts_with('=') && jstr::is_letter(jstr::first_char(word)) && !tax.is_known(word) {
                    heads.insert(value.clone(), jstr::lower(word));
                }
            }
        }
        self.last_heads = Rc::new(heads);
        out
    }

    //=======================================
    /// An invented symbol from the words of a span ("roaring creek" -> RoaringCreek), the
    /// last word singular if asked.
    ///
    /// * `index` - the start
    /// * `pos` - the end
    /// * `singular` - whether to make the last word singular
    ///
    /// Returns the symbol (empty if no word has a letter or digit).
    pub(crate) fn camel(&self, index: usize, pos: usize, singular: bool) -> String {
        let mut builder = String::new();
        for mark in index..pos {
            let mut word = self.toks[mark].clone();
            if singular && mark == pos - 1 {
                let value = self.singular_guess(&self.low[mark]);
                if value != self.low[mark] {
                    word = value;
                }
            }
            let clean = re("[^A-Za-z0-9-]").replace_all(&word, "");
            if clean.is_empty() {
                continue;
            }
            builder.push_str(&jstr::capitalize(&clean));
        }
        if !builder.is_empty() && !jstr::is_letter(jstr::first_char(&builder)) {
            builder.insert(0, 'T');
        }
        builder
    }
}

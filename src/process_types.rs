//! A ProcessTypes spreadsheet: for each process class, rows giving the class, attribute,
//! case role and preposition of the subject, the object and the indirect object (the port
//! of ProcessTypes.java). A process with no informative rows is governed by the nearest
//! superclass that has some. The parser uses the rows to restrict and assign the case roles
//! of event clauses.
//!
//! Major items: [`ProcessTypes::load`], [`ProcessTypes::governing`],
//! [`ProcessTypes::rows_of`], [`Row`], [`Slot`]. Used by `parser`, `main_cmd` and `chat`.

use crate::jre::jmap::JMap;
use crate::taxonomy::Taxonomy;
use std::collections::VecDeque;
use crate::jre::fxhash::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// One filler of a row: its class, attribute, case role and preposition (each may be empty).
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub cls: String,
    pub attr: String,
    pub role: String,
    pub prep: String,
}

impl Slot {
    //=======================================
    /// Decide whether the slot says nothing (no class and no role).
    ///
    /// Returns true if it does not.
    pub fn is_empty(&self) -> bool {
        self.cls.is_empty() && self.role.is_empty()
    }
}

impl std::fmt::Display for Slot {
    //=======================================
    /// Write the slot as "to Object destination", "Human@Male agent", or "-".
    ///
    /// * `out` - the formatter
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_empty() {
            return write!(out, "-");
        }
        write!(out, "{}{}{}{}", if self.prep.is_empty() { String::new() } else { format!("{} ", self.prep) }, self.cls,
               if self.attr.is_empty() { String::new() } else { format!("@{}", self.attr) },
               if self.role.is_empty() { String::new() } else { format!(" {}", self.role) })
    }
}

/// One row: its line, the process, the three slots, the helper word and the verb form.
#[derive(Clone, Debug)]
pub struct Row {
    pub line: usize,
    pub process: String,
    pub subject: Slot,
    pub object: Slot,
    pub indirect: Slot,
    pub helper: String,
    pub verb_form: String,
}

impl Row {
    //=======================================
    /// Decide whether the row says anything about the fillers.
    ///
    /// Returns true if a slot is not empty.
    pub fn informative(&self) -> bool {
        !self.subject.is_empty() || !self.object.is_empty() || !self.indirect.is_empty()
    }
}

impl std::fmt::Display for Row {
    //=======================================
    /// Write the row: "line 2405: Walking | subject Human agent | object - | indirect -".
    ///
    /// * `out` - the formatter
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "line {}: {} | subject {} | object {} | indirect {}", self.line, self.process, self.subject, self.object, self.indirect)
    }
}

/// The spreadsheet.
pub struct ProcessTypes {
    pub file: PathBuf,
    rows: JMap<String, Vec<Rc<Row>>>,
    row_count: usize,
}

impl ProcessTypes {
    //=======================================
    /// Read a spreadsheet (CSV with a header row).
    ///
    /// * `file` - the file
    ///
    /// Returns the sheet, or an error if it cannot be read or is empty.
    pub fn load(file: &Path) -> Result<ProcessTypes, String> {
        let text = std::fs::read_to_string(file).map_err(|error| format!("{}: {}", file.display(), error))?;
        let table = parse_csv(&text);
        if table.is_empty() {
            return Err(format!("{}: empty spreadsheet", file.display()));
        }
        let header = &table[0];
        let column = |name: &str| header.iter().position(|cell| cell == name).map_or(-1, |p| p as isize);
        let (subject_attr, object_attr, indirect_attr) = (column("subject attribute"), column("object attribute"), column("indir. obj. attribute"));
        let mut sheet = ProcessTypes { file: file.to_path_buf(), rows: JMap::linked(), row_count: 0 };
        for (row_index, cells) in table.iter().enumerate().skip(1) {
            let cell = |index: isize| -> String {
                if index >= 0 && (index as usize) < cells.len() { crate::jre::jstr::trim(&cells[index as usize]).to_string() } else { String::new() }
            };
            let verb = cell(0);
            if verb.is_empty() {
                continue;
            }
            let row = Row {
                line: row_index + 1,
                process: verb.clone(),
                subject: Slot { cls: cell(1), attr: cell(subject_attr), role: cell(2), prep: String::new() },
                object: Slot { cls: cell(3), attr: cell(object_attr), role: cell(4), prep: cell(5) },
                indirect: Slot { cls: cell(6), attr: cell(indirect_attr), role: cell(7), prep: cell(8) },
                helper: cell(9),
                verb_form: cell(10),
            };
            sheet.rows.entry_or_insert_with(verb, Vec::new).push(Rc::new(row));
            sheet.row_count += 1;
        }
        Ok(sheet)
    }

    //=======================================
    /// The number of rows.
    ///
    /// Returns it.
    pub fn row_count(&self) -> usize {
        self.row_count
    }

    //=======================================
    /// The number of process classes with rows.
    ///
    /// Returns it.
    pub fn process_count(&self) -> usize {
        self.rows.len()
    }

    //=======================================
    /// All the rows, by process.
    ///
    /// Returns them.
    pub fn all(&self) -> &JMap<String, Vec<Rc<Row>>> {
        &self.rows
    }

    //=======================================
    /// The class whose rows govern a process: the process itself, or the nearest superclass
    /// (breadth first) with informative rows.
    ///
    /// * `process` - the process class
    /// * `tax` - the class hierarchy
    ///
    /// Returns the class, or None.
    pub fn governing(&self, process: &str, tax: &Taxonomy) -> Option<String> {
        let mut todo: VecDeque<String> = VecDeque::from([process.to_string()]);
        let mut seen = HashSet::default();
        while let Some(cls) = todo.pop_front() {
            if !seen.insert(cls.clone()) {
                continue;
            }
            if let Some(rows) = self.rows.get(cls.as_str()) {
                if rows.iter().any(|row| row.informative()) {
                    return Some(cls);
                }
            }
            if let Some(parents) = tax.subclass_of.get(cls.as_str()) {
                todo.extend(parents.iter().cloned());
            }
        }
        None
    }

    //=======================================
    /// The informative rows of a process class.
    ///
    /// * `process` - the class
    ///
    /// Returns them.
    pub fn rows_of(&self, process: &str) -> Vec<Rc<Row>> {
        self.rows.get(process).map_or_else(Vec::new, |rows| rows.iter().filter(|row| row.informative()).cloned().collect())
    }
}

//=======================================
/// Read CSV text: quoted fields may hold commas, newlines and doubled quotes.
///
/// * `text` - the text
///
/// Returns the rows of cells.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut row = Vec::new();
    let mut builder = String::new();
    let mut quoted = false;
    let mut index = 0;
    while index < chars.len() {
        let c = chars[index];
        if quoted {
            if c == '"' && chars.get(index + 1) == Some(&'"') {
                builder.push('"');
                index += 1;
            } else if c == '"' {
                quoted = false;
            } else {
                builder.push(c);
            }
        } else if c == '"' {
            quoted = true;
        } else if c == ',' {
            row.push(std::mem::take(&mut builder));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.get(index + 1) == Some(&'\n') {
                index += 1;
            }
            row.push(std::mem::take(&mut builder));
            out.push(std::mem::take(&mut row));
        } else {
            builder.push(c);
        }
        index += 1;
    }
    if !builder.is_empty() || !row.is_empty() {
        row.push(builder);
        out.push(row);
    }
    out
}

//=======================================
/// Print the command line interface.
pub fn show_help() {
    println!("ProcessTypes class: read a ProcessTypes spreadsheet of the fillers of process classes");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  c <sheet.csv> - count the rows and the process classes of the sheet");
    println!("  r <sheet.csv> <Process> - print the informative rows of a process class");
    println!("  g <sheet.csv> <grammar> <Process> - print the class whose rows govern the process,");
    println!("      using the grammar's class hierarchy, and those rows");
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
    let sheet = ProcessTypes::load(Path::new(&args[1]))?;
    match args[0].as_str() {
        "-c" => println!("{} rows for {} process classes", sheet.row_count(), sheet.process_count()),
        "-r" => {
            if args.len() > 2 {
                sheet.rows_of(&args[2]).iter().for_each(|row| println!("{}", row));
            } else {
                show_help();
            }
        }
        "-g" => {
            if args.len() < 4 {
                show_help();
                return Ok(0);
            }
            let grammar = crate::main_cmd::load_grammar(Path::new(&args[2]))?;
            let governing = sheet.governing(&args[3], &grammar.taxonomy);
            match &governing {
                None => println!("no class above {} has rows", args[3]),
                Some(cls) => {
                    println!("governed by {}", cls);
                    sheet.rows_of(cls).iter().for_each(|row| println!("{}", row));
                }
            }
        }
        _ => show_help(),
    }
    Ok(0)
}

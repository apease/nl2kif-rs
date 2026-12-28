//! The .kif files of the knowledge base, with their checksums (the port of KbFiles.java):
//! SUMO's top-level files (and optionally its development/ files) and the project's own
//! data/*.kif files. A grammar records the files it was built from, so that it can say when
//! they have changed ([`staleness`]) and sigma-rs can be given the same files.
//!
//! Major items: [`Entry`], [`sumo`], [`project`], [`manifest`], [`staleness`]. Used by
//! `grammar`, `sigma_sync`, `sigma_rs` and `main_cmd`.

use crate::grammar::Grammar;
use std::path::{Component, Path, PathBuf};

/// One file: its role (sumo, development or project), its absolute path, and its CRC-32
/// checksum in hexadecimal.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub role: String,
    pub path: PathBuf,
    pub checksum: String,
}

impl Entry {
    //=======================================
    /// The entry's line in a manifest: role, short name and checksum.
    ///
    /// Returns the line, tab-separated.
    pub fn key(&self) -> String {
        format!("{}\t{}\t{}", self.role, self.short_name(), self.checksum)
    }

    //=======================================
    /// The file's name, with development/ before the development files.
    ///
    /// Returns the name.
    pub fn short_name(&self) -> String {
        let name = self.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if self.role == "development" { format!("development/{}", name) } else { name }
    }
}

/// The project's own files, in the order they are loaded.
pub const PROJECT: [&str; 4] = ["extra-formats.kif", "extra-terms.kif", "tense.kif", "example.kif"];

/// Files of a SUMO folder that are not part of the grammar unless named on their own: the
/// alternate wordings of english_format.kif and domainEnglishFormat.kif, which SUMO now
/// ships as top-level files (the README's "Not loaded by default").
pub const NOT_LOADED: [&str; 2] = ["english-alt.kif", "domain-alt.kif"];

//=======================================
/// Whether a file of a folder is loaded when the folder is: a .kif file, not tiny*, and not
/// one of [`NOT_LOADED`].
///
/// * `name` - the file's name
///
/// Returns true if it is loaded.
pub fn loaded_from_folder(name: &str) -> bool {
    name.ends_with(".kif") && !name.starts_with("tiny") && !NOT_LOADED.contains(&name)
}

//=======================================
/// SUMO's top-level .kif files, sorted by name, and optionally its development/ files.
///
/// * `dir` - the SUMO folder
/// * `development` - whether to add development/*.kif
///
/// Returns the entries, or an error if a folder cannot be read.
pub fn sumo(dir: &Path, development: bool) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    for path in list(dir)? {
        out.push(entry("sumo", &path)?);
    }
    if development {
        let dev = dir.join("development");
        if !dev.is_dir() {
            return Err(format!("{} has no development/ folder", dir.display()));
        }
        for path in list(&dev)? {
            out.push(entry("development", &path)?);
        }
    }
    Ok(out)
}

//=======================================
/// The project's own .kif files that exist in a data folder.
///
/// * `data_dir` - the folder
///
/// Returns the entries.
pub fn project(data_dir: &Path) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    for name in PROJECT {
        let path = data_dir.join(name);
        if path.is_file() {
            out.push(entry("project", &path)?);
        }
    }
    Ok(out)
}

//=======================================
/// The .kif files of a folder that are loaded with it ([`loaded_from_folder`]), sorted.
///
/// * `dir` - the folder
///
/// Returns their paths.
fn list(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|error| format!("{}: {}", dir.display(), error))?
        .filter_map(|item| item.ok().map(|item| item.path()))
        .filter(|path| {
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            loaded_from_folder(&name) && path.is_file()
        })
        .collect();
    out.sort();
    Ok(out)
}

//=======================================
/// Make an entry for a file, with its checksum.
///
/// * `role` - its role
/// * `path` - the file
///
/// Returns the entry.
pub fn entry(role: &str, path: &Path) -> Result<Entry, String> {
    Ok(Entry { role: role.to_string(), path: absolute(path), checksum: checksum(path)? })
}

//=======================================
/// A path made absolute and normalized (without . and ..), as Java's
/// `toAbsolutePath().normalize()`.
///
/// * `path` - the path
///
/// Returns the new path.
pub fn absolute(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map(|dir| dir.join(path)).unwrap_or_else(|_| path.to_path_buf())
    };
    normalize(&joined)
}

//=======================================
/// A path without . and .. components (lexically, as Java's `normalize`).
///
/// * `path` - the path
///
/// Returns the new path.
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

//=======================================
/// The CRC-32 of a file, in hexadecimal without leading zeros (as Java's
/// `Long.toHexString(crc32.getValue())`).
///
/// * `path` - the file
///
/// Returns the checksum, or an error if the file cannot be read.
pub fn checksum(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("{}: {}", path.display(), error))?;
    Ok(format!("{:x}", crc32(&bytes)))
}

//=======================================
/// The CRC-32 (IEEE) of some bytes.
///
/// * `bytes` - the bytes
///
/// Returns the checksum.
pub fn crc32(bytes: &[u8]) -> u32 {
    static TABLE: std::sync::LazyLock<[u32; 256]> = std::sync::LazyLock::new(|| {
        let mut table = [0u32; 256];
        for (index, entry) in table.iter_mut().enumerate() {
            let mut value = index as u32;
            for _ in 0..8 {
                value = if value & 1 != 0 { 0xEDB8_8320 ^ (value >> 1) } else { value >> 1 };
            }
            *entry = value;
        }
        table
    });
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in bytes {
        crc = TABLE[((crc ^ byte as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

//=======================================
/// The manifest of some entries: the line of each SUMO and development file.
///
/// * `entries` - the entries
///
/// Returns the manifest text.
pub fn manifest(entries: &[Entry]) -> String {
    entries.iter().filter(|entry| entry.role != "project").map(|entry| entry.key() + "\n").collect()
}

//=======================================
/// How the files a grammar was built from have changed: files gone or changed, and SUMO
/// files added since.
///
/// * `grammar` - the grammar
///
/// Returns the changes (empty if none).
pub fn staleness(grammar: &Grammar) -> Vec<String> {
    let mut out = Vec::new();
    let recorded = grammar.kb_files();
    if recorded.is_empty() {
        out.push("the grammar records no source files (it was built by an older nl2kif)".to_string());
        return out;
    }
    let mut dirs: Vec<PathBuf> = Vec::new();
    for entry in recorded {
        if !entry.path.is_file() {
            out.push(format!("{} is gone ({})", entry.short_name(), entry.path.display()));
            continue;
        }
        match checksum(&entry.path) {
            Ok(sum) if sum != entry.checksum => out.push(format!("{} has changed", entry.short_name())),
            Ok(_) => {}
            Err(error) => out.push(format!("{} cannot be read: {}", entry.short_name(), error)),
        }
        if entry.role == "sumo" {
            if let Some(parent) = entry.path.parent() {
                if !dirs.contains(&parent.to_path_buf()) {
                    dirs.push(parent.to_path_buf());
                }
            }
        }
    }
    let have: std::collections::HashSet<String> = recorded.iter().map(|entry| entry.path.to_string_lossy().to_string()).collect();
    for sumo_dir in &dirs {
        if let Ok(files) = list(sumo_dir) {
            for file in files {
                if !have.contains(&absolute(&file).to_string_lossy().to_string()) {
                    out.push(format!("{} is new in {}", file.file_name().unwrap().to_string_lossy(), sumo_dir.display()));
                }
            }
        }
        if grammar.development() {
            if let Ok(files) = list(&sumo_dir.join("development")) {
                for file in files {
                    if !have.contains(&absolute(&file).to_string_lossy().to_string()) {
                        out.push(format!("development/{} is new", file.file_name().unwrap().to_string_lossy()));
                    }
                }
            }
        }
    }
    out
}

//=======================================
/// Print the command line interface.
pub fn show_help() {
    println!("KbFiles class: the .kif files of the knowledge base, with their checksums");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  s <sumoDir> - list SUMO's top-level .kif files with their checksums");
    println!("  d <sumoDir> - the same, with SUMO's development/ files too");
    println!("  p <dataDir> - list the project's own .kif files with their checksums");
    println!("  g <grammar> - say how the files a grammar was built from have changed since");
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
    let dir = Path::new(&args[1]);
    match args[0].as_str() {
        "-s" | "-d" => print!("{}", manifest(&sumo(dir, args[0] == "-d")?)),
        "-p" => project(dir)?.iter().for_each(|entry| println!("{}", entry.key())),
        "-g" => {
            let changes = staleness(&crate::main_cmd::load_grammar(dir)?);
            if changes.is_empty() {
                println!("current: the files are as they were when the grammar was built");
            }
            changes.iter().for_each(|change| println!("stale: {}", change));
        }
        _ => show_help(),
    }
    Ok(0)
}

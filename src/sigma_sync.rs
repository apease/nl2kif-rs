//! Keep sigma-rs's knowledge base in step with the grammar (the port of SigmaSync.java):
//! sigma-rs must load the same SUMO .kif files the grammar was built from, so its database
//! is (re)loaded when its stamp file (DB.loaded-from) does not list the grammar's files;
//! and whether the grammar is current with the files on disk.
//!
//! Major items: [`ensure`], [`ensure_or_exit`], [`sync_command`], [`check_command`]. Used by
//! the translate, chat and status commands, and the sync-sigma and kb-check commands of
//! start.sh and build.sh.

use crate::grammar::Grammar;
use crate::kb_files::{self, Entry};
use crate::progress;
use crate::sigma_rs;
use std::path::{Path, PathBuf};

//=======================================
/// The stamp file of a database: the manifest of the files it was loaded from.
///
/// * `db` - the database
///
/// Returns the path.
pub fn stamp(db: &Path) -> PathBuf {
    let name = db.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    db.with_file_name(format!("{}.loaded-from", name))
}

//=======================================
/// Make sure sigma-rs's database holds the grammar's SUMO files: load them if its stamp
/// does not list them (and the grammar is current with the files on disk).
///
/// * `sigma_exe` - sigma-rs
/// * `db` - its database
/// * `grammar` - the grammar
///
/// Returns None if it does, else what is wrong.
pub fn ensure(sigma_exe: &str, db: &Path, grammar: &Grammar) -> Option<String> {
    let sumo: Vec<Entry> = grammar.kb_files().iter().filter(|entry| entry.role != "project").cloned().collect();
    if sumo.is_empty() {
        return Some("the grammar records no SUMO files, so sigma-rs cannot be checked against it: rebuild the grammar with ./build.sh --grammar".to_string());
    }
    let want = kb_files::manifest(&sumo);
    if db.is_dir() && stamp(db).is_file() && std::fs::read_to_string(stamp(db)).is_ok_and(|text| text == want) {
        progress::log(1, &format!("sigma-rs's knowledge base {} has the grammar's {} SUMO files", db.display(), sumo.len()));
        return None;
    }
    let stale = kb_files::staleness(grammar);
    if !stale.is_empty() {
        return Some(format!(
            "the grammar is out of date with the SUMO files on disk ({}{}): rebuild it with ./build.sh --grammar{}",
            stale[..stale.len().min(3)].join("; "),
            if stale.len() > 3 { "; ..." } else { "" },
            if grammar.development() { " --development" } else { "" }
        ));
    }
    load(sigma_exe, db, &sumo, &want, grammar.development())
}

//=======================================
/// Load SUMO files into sigma-rs's database. Side effect: writes the stamp file.
///
/// * `sigma_exe` - sigma-rs
/// * `db` - its database
/// * `sumo` - the files
/// * `manifest` - their manifest
/// * `development` - whether they include development/
///
/// Returns None if they were loaded, else what went wrong.
pub fn load(sigma_exe: &str, db: &Path, sumo: &[Entry], manifest: &str, development: bool) -> Option<String> {
    eprintln!(
        "loading the grammar's {} SUMO files{} into sigma-rs ({}) so that both have the same knowledge base; a few minutes...",
        sumo.len(),
        if development { " (with development/)" } else { "" },
        db.display()
    );
    let mut command = vec![sigma_exe.to_string(), "--ugly".to_string(), "--db".to_string(), db.to_string_lossy().to_string()];
    for entry in sumo {
        command.push("-f".to_string());
        command.push(entry.path.to_string_lossy().to_string());
    }
    command.push("load".to_string());
    command.push("--flush".to_string());
    if let Some(parent) = kb_files::absolute(db).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::remove_file(stamp(db));
    let log = std::env::temp_dir().join(format!("nl2kif-sigma-load-{}.log", std::process::id()));
    let run = {
        let _task = progress::start("loading SUMO into sigma-rs");
        let mut builder = std::process::Command::new(&command[0]);
        builder.args(&command[1..]).stdin(std::process::Stdio::null());
        if let Some(home) = sigma_rs::sigma_home() {
            builder.env("SIGMA_HOME", home);
        }
        let file = match std::fs::File::create(&log) {
            Ok(file) => file,
            Err(error) => return Some(format!("cannot run sigma-rs ({}): {}", sigma_exe, error)),
        };
        let file2 = file.try_clone().ok();
        builder.stdout(file);
        if let Some(file2) = file2 {
            builder.stderr(file2);
        }
        builder.status()
    };
    let status = match run {
        Ok(status) => status,
        Err(error) => return Some(format!("cannot run sigma-rs ({}): {}", sigma_exe, sigma_rs::java_io_message(sigma_exe, &error))),
    };
    if !status.success() {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        return Some(format!("sigma-rs could not load the files (exit {}): {} (full output: {})", status.code().unwrap_or(-1), lines[lines.len().saturating_sub(4)..].join(" / "), log.display()));
    }
    let _ = std::fs::remove_file(&log);
    if let Err(error) = std::fs::write(stamp(db), manifest) {
        return Some(format!("cannot run sigma-rs ({}): {}", sigma_exe, error));
    }
    eprintln!("sigma-rs now has the grammar's {} SUMO files", sumo.len());
    None
}

//=======================================
/// The database of sigma-rs's arguments (--db DB).
///
/// * `sigma_args` - the arguments
///
/// Returns the database, or None.
pub fn db_of(sigma_args: &[String]) -> Option<PathBuf> {
    let index = sigma_args.iter().position(|arg| arg == "--db")?;
    sigma_args.get(index + 1).map(PathBuf::from)
}

//=======================================
/// Make sure sigma-rs has the grammar's files, or exit. Side effect: may exit with
/// status 1.
///
/// * `sigma_exe` - sigma-rs
/// * `sigma_args` - its arguments
/// * `grammar` - the grammar
pub fn ensure_or_exit(sigma_exe: &str, sigma_args: &[String], grammar: &Grammar) {
    let Some(db) = db_of(sigma_args) else {
        eprintln!("warning: no --sigma-db given, so nl2kif cannot check that sigma-rs has loaded the same .kif files as the grammar");
        return;
    };
    if let Some(problem) = ensure(sigma_exe, &db, grammar) {
        eprintln!("error: sigma-rs and the grammar must load the same .kif files, but {}", problem);
        eprintln!("  -> fix that, or run without sigma-rs (no --validate / --sigma)");
        std::process::exit(1);
    }
}

// ------------------------------------------------------------------ commands for the scripts

//=======================================
/// The sync-sigma command: GRAMMAR --sigma BIN --sigma-db DB.
///
/// * `args` - the arguments (the first is the command's name)
///
/// Returns the exit status, or an error message.
pub fn sync_command(args: &[String]) -> Result<i32, String> {
    let mut exe = "sumo".to_string();
    let mut db = None;
    let mut index = 2;
    while index < args.len() {
        match args[index].as_str() {
            "--sigma" if index + 1 < args.len() => {
                index += 1;
                exe = args[index].clone();
            }
            "--sigma-db" if index + 1 < args.len() => {
                index += 1;
                db = Some(PathBuf::from(&args[index]));
            }
            _ => {
                eprintln!("sync-sigma: unknown option {}", args[index]);
                return Ok(2);
            }
        }
        index += 1;
    }
    let Some(db) = db else {
        eprintln!("usage: sync-sigma GRAMMAR --sigma BIN --sigma-db DB");
        return Ok(2);
    };
    if args.len() < 2 {
        eprintln!("usage: sync-sigma GRAMMAR --sigma BIN --sigma-db DB");
        return Ok(2);
    }
    let grammar = crate::main_cmd::load_grammar(Path::new(&args[1]))?;
    if let Some(problem) = ensure(&exe, &db, &grammar) {
        eprintln!("error: {}", problem);
        return Ok(1);
    }
    println!("sigma-rs ({}) and {} have the same {} .kif files{}", db.display(), args[1], grammar.kb_files().len(), if grammar.development() { " (with SUMO's development/)" } else { "" });
    Ok(0)
}

//=======================================
/// The kb-check command: GRAMMAR [--development]: whether the grammar is current.
///
/// * `args` - the arguments (the first is the command's name)
///
/// Returns 0 if current, 3 if stale, or an error message.
pub fn check_command(args: &[String]) -> Result<i32, String> {
    let want_dev = args.iter().skip(2).any(|arg| arg == "--development");
    let grammar = crate::main_cmd::load_grammar(Path::new(&args[1]))?;
    let mut stale = kb_files::staleness(&grammar);
    if grammar.development() != want_dev {
        stale.insert(0, format!("it was built {} SUMO's development/ files", if grammar.development() { "with" } else { "without" }));
    }
    if stale.is_empty() {
        println!("current: {} .kif files{}", grammar.kb_files().len(), if grammar.development() { " (with development/)" } else { "" });
        return Ok(0);
    }
    for text in &stale {
        println!("stale: {}", text);
    }
    Ok(3)
}

//=======================================
/// Print the options.
pub fn show_help() {
    println!("SigmaSync class: keep sigma-rs's knowledge base in step with the grammar");
    println!("  options (with a leading '-'):");
    println!("  h - show this help screen");
    println!("  c <grammar> - say whether the grammar is current with the SUMO files on disk");
    println!("  s <grammar> <sigmaExe> <db> - load the grammar's SUMO files into the sigma-rs");
    println!("      database if it does not hold them already");
    println!("  m <db> - print the list of files the database was loaded from");
}

//=======================================
/// The command line: check, sync, or print a stamp.
///
/// * `args` - the arguments
///
/// Returns the exit status, or an error message.
pub fn main(args: &[String]) -> Result<i32, String> {
    if args.len() < 2 || args[0] == "-h" {
        show_help();
        return Ok(0);
    }
    match args[0].as_str() {
        "-c" => check_command(&["kb-check".to_string(), args[1].clone()]),
        "-s" => {
            if args.len() < 4 {
                show_help();
                return Ok(0);
            }
            sync_command(&["sync-sigma".to_string(), args[1].clone(), "--sigma".to_string(), args[2].clone(), "--sigma-db".to_string(), args[3].clone()])
        }
        "-m" => {
            let file = stamp(Path::new(&args[1]));
            match std::fs::read_to_string(&file) {
                Ok(text) if file.is_file() => print!("{}", text),
                _ => print!("no stamp file {}\n", file.display()),
            }
            Ok(0)
        }
        _ => {
            show_help();
            Ok(0)
        }
    }
}

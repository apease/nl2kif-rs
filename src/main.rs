//! The nl2kif program: NL2KIF's commands (`nl2kif build ...`, `nl2kif translate ...`), and the
//! command line of each module, named as the Java classes were (`nl2kif Parser -p ...`,
//! `nl2kif Tokenizer -t ...`): `nl2kif CLASS -h` prints a module's options. The modules are
//! in the nl2kif library (src/lib.rs).

use nl2kif::*;
use std::io::Write;

/// A module's command line: its arguments, and the exit status or an error message.
type ModuleMain = fn(&[String]) -> Result<i32, String>;

//=======================================
/// The command line of each module, by the name of the Java class it replaces.
///
/// Returns (name, main) pairs.
fn modules() -> Vec<(&'static str, ModuleMain)> {
    vec![
        ("AltFormats", alt_formats::main),
        ("Answerer", answerer::main),
        ("Chat", chat::main),
        ("Discourse", discourse::main),
        ("Frontier", frontier::main),
        ("Grammar", grammar::main),
        ("Json", json::main),
        ("KbFiles", kb_files::main),
        ("KifCompare", kif_compare::main),
        ("KifOut", kif_out::main),
        ("KifReader", kif_reader::main),
        ("LlmClient", llm_client::main),
        ("Main", main_cmd::main),
        ("NamedEntities", named_entities::main),
        ("Parser", parser::main),
        ("ProcessTypes", process_types::main),
        ("Progress", progress::main),
        ("Questions", questions::main),
        ("SigmaRs", sigma_rs::main),
        ("SigmaSync", sigma_sync::main),
        ("Simplifier", simplifier::main),
        ("StatusPage", status_page::main),
        ("Taxonomy", taxonomy::main),
        ("Template", template::main),
        ("TestStatus", test_status::main),
        ("Tokenizer", tokenizer::main),
        ("Transcript", transcript::main),
        ("VampireQa", vampire_qa::main),
        ("WordNet", word_net::main),
    ]
}

//=======================================
/// Run the program: a module's command line if the first argument names one, else
/// NL2KIF's commands. Side effect: exits with the status.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let status = match args.first().and_then(|name| modules().into_iter().find(|(module, _)| module == name)) {
        Some((_, run)) => run(&args[1..]),
        None => main_cmd::main(&args),
    };
    let _ = std::io::stdout().flush();
    match status {
        Ok(code) => std::process::exit(code),
        Err(message) => {
            eprintln!("error: {}", message);
            std::process::exit(1);
        }
    }
}

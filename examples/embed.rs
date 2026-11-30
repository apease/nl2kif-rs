//! Using NL2KIF as a library: translate statements, then answer a question from them with
//! sigma-rs. Run from the project folder:
//!   cargo run --release --example embed -- sumo.grammar [SIGMA_EXE DB]
use nl2kif::answerer;
use nl2kif::grammar::Grammar;
use nl2kif::main_cmd::load_grammar;
use nl2kif::parser::{Parser, TenseMode};
use nl2kif::process_types::ProcessTypes;
use nl2kif::questions::{self, Kind};
use nl2kif::sigma_rs::SigmaRs;
use nl2kif::vampire_qa::VampireQa;
use std::path::Path;
use std::rc::Rc;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let grammar_file = Path::new(&args[0]);
    let grammar: Rc<Grammar> = Rc::new(load_grammar(grammar_file)?); // + data/word-preferences.csv
    let sheet = ProcessTypes::load(Path::new("data/ProcessTypes.csv"))?;
    let mut parser = Parser::new(grammar.clone());
    parser.max_results(3).tense_mode(TenseMode::Ignore).process_types(Some(Rc::new(sheet)));

    // translation
    let mut facts: Vec<(String, String)> = Vec::new();
    for sentence in ["John walks to a store.", "My wheel is a part of my car.", "The glorp flies."] {
        let results = parser.parse(sentence);
        match results.first() {
            None => println!("{} -> no reading; unknown words {:?}", sentence, parser.unknown_words()),
            Some(best) => {
                println!("{} -> {}  score {:.2} new terms {:?}", sentence, best.kif, best.score, best.unknown_terms);
                facts.push((sentence.to_string(), best.kif.clone()));
            }
        }
    }

    // a question, answered by the prover from SUMO and the statements
    if args.len() < 3 {
        return Ok(());
    }
    let mut global = vec!["--db".to_string(), args[2].clone()];
    global.extend(SigmaRs::project_files(&grammar, grammar_file));
    let mut sigma = SigmaRs::new(&args[1], &global, None, 30)?;
    VampireQa::configure(&mut sigma, None, None, false, None, parser.types()); // answer literals if Vampire runs
    let rewrite = questions::rewrite("What is a part of my car?");
    if matches!(rewrite.kind, Kind::Unsupported | Kind::NotAQuestion) {
        return Err(rewrite.message.unwrap_or_default());
    }
    let readings = questions::readings(&mut parser, &rewrite, 3);
    let asks = answerer::asks(&parser, &rewrite, &readings);
    let file = std::env::temp_dir().join("nl2kif-facts.kif");
    answerer::write_facts(&file, &facts)?;
    let answer = answerer::answer(&sigma, &rewrite, &asks, &facts, Some(&file), 30, None);
    println!("{:?}: {}", answer.kind, answer.text);
    Ok(())
}

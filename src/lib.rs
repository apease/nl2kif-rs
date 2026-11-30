//! NL2KIF in Rust: translates restricted English into SUO-KIF, the logic of the SUMO
//! ontology, and answers questions with a theorem prover. A port of the Java NL2KIF.
//!
//! As a library: load a grammar with [`main_cmd::load_grammar`] (or [`grammar::Grammar::load`]),
//! make a [`parser::Parser`] over it (an `Rc<Grammar>`), and call [`parser::Parser::parse`].
//! The modules are named after the Java classes they replace (`KifReader` is [`kif_reader`]);
//! the program `nl2kif` (src/main.rs) is the command line over them.
pub mod alt_formats;
pub mod answerer;
pub mod chat;
pub mod discourse;
pub mod frontier;
pub mod grammar;
pub mod http;
pub mod jre;
pub mod json;
pub mod kb_files;
pub mod kif_compare;
pub mod kif_out;
pub mod kif_reader;
pub mod llm_client;
pub mod main_cmd;
pub mod named_entities;
pub mod parser;
pub mod process_types;
pub mod progress;
pub mod questions;
pub mod sigma_rs;
pub mod sigma_sync;
pub mod simplifier;
pub mod status_page;
pub mod taxonomy;
pub mod template;
pub mod test_status;
pub mod tokenizer;
pub mod transcript;
pub mod translate;
pub mod vampire_qa;
pub mod word_net;


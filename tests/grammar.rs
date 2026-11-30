//! Tests of the Grammar module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Grammar", "-h"]);
    contains_all(&help.out, &["Grammar class", " s <grammar>", " t <grammar> \"<phrase>\"", " w <grammar> <v|a|r> <word>", " d <grammar>", " p <Symbol>"]);
    assert_eq!(help.out, run(&["Grammar"]).out);
}

#[test]
fn size() {
    let output = run(&["Grammar", "-s", sumo_grammar()]);
    let words: Vec<&str> = output.out.split(' ').collect();
    assert!(words.len() > 6 && words[0].parse::<u64>().is_ok() && words[1] == "states," && words[3] == "templates," && output.out.contains(" term phrases, "), "{}", output);
}

#[test]
fn terms() {
    let output = run(&["Grammar", "-t", sumo_grammar(), "car"]);
    assert!(output.out.starts_with("Automobile\t"), "{}", output);
}

#[test]
fn word_net_senses() {
    contains_all(&run(&["Grammar", "-w", sumo_grammar(), "v", "walk"]).out, &["Walking\t=\t"]);
}

#[test]
fn describe() {
    let output = run(&["Grammar", "-d", &tiny_grammar()]);
    assert!(output.out.starts_with("q0"), "{}", output);
    contains_all(&output.out, &["--%1--> q1"]);
}

#[test]
fn phrase_of_symbol() {
    assert_eq!("positional attribute\n", run(&["Grammar", "-p", "PositionalAttribute"]).out);
}

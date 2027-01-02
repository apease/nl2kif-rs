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

#[test]
fn term_formats_outrank_word_net() {
    // SUMO's termFormat "pallor" of Pallor comes before WordNet's ColorAttribute, with a higher prior
    let output = run(&["Grammar", "-t", sumo_grammar(), "pallor"]);
    assert!(output.out.starts_with("Pallor\t1.25\n") && output.out.contains("ColorAttribute\t1.0"), "{}", output);
    // a termFormat already first keeps its prior; a function's termFormat ("floor", FloorFn) is not outranked
    let output = run(&["Grammar", "-t", sumo_grammar(), "floor"]);
    contains_all(&output.out, &["Floor\t1.0\n", "FloorFn\t1.0\n"]);
    // a relation's termFormat is not raised: "length" names the relation, Length the attribute
    contains_all(&run(&["Grammar", "-t", sumo_grammar(), "length"]).out, &["Length\t1.0\n", "length\t1.0\n"]);
}

#[test]
fn word_preferences() {
    // data/word-preferences.csv makes a symbol a phrase's first reading...
    assert!(run(&["Grammar", "-t", sumo_grammar(), "television"]).out.starts_with("TelevisionSet\t1.5\n"));
    // ...and a prior of 0 takes a reading away: "pain" is not WordNet's bothersome person
    let pain = run(&["Grammar", "-t", sumo_grammar(), "pain"]);
    assert!(pain.out.contains("Pain\t") && !pain.out.contains("Human\t"), "{}", pain);
}

#[test]
fn findings_of_words() {
    let findings = |pos: &str, word: &str| run(&["Grammar", "-f", sumo_grammar(), pos, word]).out;
    // a pertainym or derivation link to a noun that names a finding
    assert_eq!("Fever\n", findings("a", "febrile"));
    assert!(findings("a", "pale").contains("Pallor\n"));
    assert_eq!("Syncope\n", findings("v", "faint"));
    // a noun names what its synonyms name: "cough", with "coughing"
    assert!(findings("n", "cough").contains("Coughing\n"));
    // a negated adjective names nothing, and rules out its stem's finding (x); nor does
    // another sense of the noun name one ("acerbic", bitterness)
    assert_eq!("", findings("a", "afebrile"));
    assert_eq!("Fever\n", findings("x", "afebrile"));
    assert_eq!("", findings("a", "acerbic"));
    // an intentional process is not a finding
    assert_eq!("", findings("v", "walk"));
}

//! Tests of the ProcessTypes module's command line.
mod common;
use common::*;

const SHEET: &str = "data/ProcessTypes.csv";

#[test]
fn help() {
    let help = run(&["ProcessTypes", "-h"]);
    contains_all(&help.out, &["ProcessTypes class", " c <sheet.csv>", " r <sheet.csv> <Process>", " g <sheet.csv> <grammar> <Process>"]);
    assert_eq!(help.out, run(&["ProcessTypes"]).out);
}

#[test]
fn count() {
    let output = run(&["ProcessTypes", "-c", SHEET]);
    let words: Vec<&str> = output.out.trim_end().split(' ').collect();
    assert!(output.out.ends_with(" process classes\n") && words[0].parse::<u64>().is_ok() && words[1] == "rows" && words[2] == "for" && words[3].parse::<u64>().is_ok(), "{}", output);
}

#[test]
fn rows() {
    contains_all(&run(&["ProcessTypes", "-r", SHEET, "Walking"]).out, &["Walking | subject Human agent"]);
}

#[test]
fn governing() {
    let output = run(&["ProcessTypes", "-g", SHEET, sumo_grammar(), "Running"]);
    assert!(output.out.starts_with("governed by Running"), "{}", output);
    contains_all(&output.out, &["Running | subject"]);
}

//! Tests of the KbFiles module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["KbFiles", "-h"]);
    contains_all(&help.out, &["KbFiles class", " s <sumoDir>", " d <sumoDir>", " p <dataDir>", " g <grammar>"]);
    assert_eq!(help.out, run(&["KbFiles"]).out);
}

//=======================================
/// A SUMO folder: Merge.kif, and development/Dev.kif.
fn sumo_folder(dir: &TempDir) -> String {
    let sumo = dir.folder("sumo");
    std::fs::copy("tests/data/tiny.kif", sumo.join("Merge.kif")).unwrap();
    std::fs::create_dir_all(sumo.join("development")).unwrap();
    std::fs::copy("tests/data/candidates.kif", sumo.join("development/Dev.kif")).unwrap();
    sumo.to_string_lossy().to_string()
}

#[test]
fn sumo_files() {
    let dir = TempDir::new("kbfiles");
    let output = run(&["KbFiles", "-s", &sumo_folder(&dir)]);
    let fields: Vec<&str> = output.out.trim_end_matches('\n').split('\t').collect();
    assert!(output.out.ends_with('\n') && output.out.lines().count() == 1 && fields.len() == 3 && fields[0] == "sumo" && fields[1] == "Merge.kif" && fields[2].chars().all(|c| c.is_ascii_hexdigit()), "{}", output);
}

#[test]
fn development_files() {
    let dir = TempDir::new("kbfiles");
    let output = run(&["KbFiles", "-d", &sumo_folder(&dir)]);
    contains_all(&output.out, &["sumo\tMerge.kif\t", "development\tdevelopment/Dev.kif\t"]);
}

#[test]
fn project_files() {
    contains_all(&run(&["KbFiles", "-p", "data"]).out, &["project\textra-formats.kif\t", "project\ttense.kif\t"]);
}

#[test]
fn grammar_files() {
    let output = run(&["KbFiles", "-g", &tiny_grammar()]);
    assert!(output.out.starts_with("current:"), "{}", output);
}

#[test]
fn alternate_wordings_are_not_listed() {
    // SUMO ships english-alt.kif and domain-alt.kif; a folder listing leaves them out
    let dir = TempDir::new("kbfiles");
    let sumo = sumo_folder(&dir);
    std::fs::copy("tests/data/tiny.kif", std::path::Path::new(&sumo).join("english-alt.kif")).unwrap();
    std::fs::copy("tests/data/tiny.kif", std::path::Path::new(&sumo).join("domain-alt.kif")).unwrap();
    let output = run(&["KbFiles", "-s", &sumo]);
    assert!(output.out.contains("sumo\tMerge.kif\t") && !output.out.contains("-alt.kif"), "{}", output);
}

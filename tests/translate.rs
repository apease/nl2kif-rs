//! Tests of the translate command (the translate module): its options, standard input and
//! the .kif output, sigma-rs validation and contradiction checks with the mock sigma-rs,
//! questions, and simplifying with a local model or Frontier model LLM (the mock servers of tools/).
mod common;
use common::*;

#[test]
fn translate() {
    let dir = TempDir::new("main");
    let log = dir.file("t.log");
    let output = run(&["translate", sumo_grammar(), "--no-transcript", "--log", &log, "-n", "2", "--tense", "now", "John walks."]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&output.out, &["  1 => ", "  2 => ", "(during Now (WhenFn ?W))"]);
    assert!(std::path::Path::new(&log).exists());
}

#[test]
fn translate_stdin_kif_out() {
    let dir = TempDir::new("main");
    let kif = dir.file("out.kif");
    let output = run_input("My wheel is a part of my car.\nThe glorp flies.\n", &["translate", sumo_grammar(), "--no-transcript", "--log", &dir.file("t.log"), "--kif-out", &kif, "--source", "a unit test", "--process-types", "none"]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&output.out, &["=> (part MyWheel MyCar)"]);
    contains_all(&std::fs::read_to_string(&kif).unwrap(), &["; source: a unit test", "(part MyWheel MyCar)", "glorp"]);
}

#[test]
fn translate_strict() {
    let dir = TempDir::new("main");
    let log = dir.file("t.log");
    let loose = run(&["translate", sumo_grammar(), "--no-transcript", "--log", &log, "Zorbania is a part of my car."]);
    let strict = run(&["translate", sumo_grammar(), "--no-transcript", "--log", &log, "--strict", "Zorbania is a part of my car."]);
    contains_all(&loose.out, &["Zorbania"]);
    assert!(!strict.out.contains("=> (part Zorbania"), "{}", strict);
}

#[test]
fn translate_options() {
    // the options not covered by the other tests: -t, --named-individuals, --tense clock and --now,
    // --process-types FILE, --llm-prompt, --llm-attempts, --llm-timeout, --transcript, --no-ask
    let dir = TempDir::new("main");
    let terms = dir.file("terms.kif");
    std::fs::write(&terms, "(termFormat EnglishLanguage Zorblet \"zorblet\")\n(subclass Zorblet Device)\n").unwrap();
    let transcript = dir.file("transcript.txt");
    let output = run(&["translate", sumo_grammar(), "--log", &dir.file("t.log"), "-t", &terms, "--named-individuals", "--tense", "clock", "--now", "2026-11-25T16:23", "--process-types", "data/ProcessTypes.csv", "--llm", "command:echo Kim walked to a store.", "--llm-prompt", "data/simplify-prompt.txt", "--llm-attempts", "1", "--llm-timeout", "30", "--transcript", &transcript, "--no-ask", "Kim walked yesterday.", "The zorblet is red."]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&output.out, &["Kim", "Zorblet"]);
    contains_all(&std::fs::read_to_string(&transcript).unwrap(), &["--tense clock --now 2026-11-25T16:23", "--named-individuals", "Kim walked yesterday."]);
}

#[test]
fn translate_unknown_option() {
    let output = run(&["translate", sumo_grammar(), "--no-transcript", "--bogus", "John walks."]);
    assert_eq!(2, output.exit, "{}", output);
    contains_all(&output.err, &["translate: unknown option --bogus"]);
}

#[test]
fn translate_validate() {
    let dir = TempDir::new("main");
    let output = run(&["translate", &tiny_grammar(), "--no-transcript", "--log", &dir.file("t.log"), "--process-types", "none", "--validate", "--sigma", mock_sigma(), "--sigma-db", &dir.file("db"), "My wheel is a part of my car."]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&output.out, &["(part MyWheel MyCar)", "{sigma-rs: 0 errors, 0 warnings}"]);
}

#[test]
fn translate_check_consistency() {
    // --check-consistency, --prover, --prover-timeout, --validate-candidates, --sigma-arg, --vampire,
    // --vampire-options, --no-vampire-qa; a question answered from the session's statements
    let dir = TempDir::new("main");
    let db = dir.file("db");
    let output = run(&["translate", &tiny_grammar(), "--no-transcript", "--log", &dir.file("t.log"), "--process-types", "none", "--validate", "--validate-candidates", "3", "--check-consistency", "--prover", "vampire", "--prover-timeout", "20", "--sigma", mock_sigma(), "--sigma-arg", "--db", "--sigma-arg", &db, "--vampire", mock_vampire(), "--vampire-options", "--question_answering answer_literal", "My wheel is a part of my car.", "What is a part of my car?"]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&output.out, &["consistency: no contradiction found", "answer: MyWheel"]);
    let without = run(&["translate", &tiny_grammar(), "--no-transcript", "--log", &dir.file("t.log"), "--process-types", "none", "--validate", "--sigma", mock_sigma(), "--sigma-db", &db, "--no-vampire-qa", "My wheel is a part of my car.", "Is my wheel a part of my car?"]);
    contains_all(&without.out, &["answer: yes"]);
}

#[test]
fn translate_llm() {
    let dir = TempDir::new("main");
    let output = run(&["translate", sumo_grammar(), "--no-transcript", "--log", &dir.file("t.log"), "--llm", "command:echo John walks to a store.", "--simplify", "always", "John, who is tall, strolls to the shop."]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&output.out, &["(instance ?W Walking)"]);
}

#[test]
fn translate_local_llm_server() {
    // --llm ollama:MODEL and openai:MODEL with --llm-url: the mock server's canned rewrites
    // (--simplify always: the grammar of SUMO master reads the sentence well enough by itself)
    let dir = TempDir::new("main");
    let mock = mock_llm();
    for kind in ["ollama", "openai"] {
        let output = run(&["translate", sumo_grammar(), "--no-frontier", "--no-transcript", "--log", &dir.file("t.log"), "--simplify", "always", "--llm", &format!("{}:test", kind), "--llm-url", &mock.url, "Narendra Modi, India's prime minister, quickly approved the controversial bill."]);
        assert_eq!(0, output.exit, "{}", output);
        contains_all(&output.out, &["simplified: Narendra Modi approved the bill quickly."]);
    }
}

#[test]
fn translate_frontier() {
    let dir = TempDir::new("main");
    let home = authorized_home(&dir.0.join("home"));
    let input = "John, who is tall, strolls to the shop.\nMary, who is short, strolls to the shop.\nBob, who is old, strolls to the shop.\nKim, who is young, strolls to the shop.\nAnn, who is happy, strolls to the shop.\n";
    let mock = mock_frontier("0.55,0.8,0.92,0.97", false, None);
    let output = run_at(&home, Some(&mock.url), input, &["translate", sumo_grammar(), "--no-transcript", "--log", &dir.file("t.log"), "--simplify", "always", "--llm", "command:echo Mary walks to a store."]);
    assert_eq!(0, output.exit, "{}", output);
    let all = format!("{}{}", output.out, output.err);
    contains_all(&all, &["simplifying with Frontier model LLM ", "notice: 50% of Frontier model LLM's token budget", "notice: 75% of Frontier model LLM's token budget", "notice: 90% of Frontier model LLM's token budget", "so the local model is used instead"]);
    contains_all(&output.out, &["simplified: John walks to a store.", "simplified: Mary walks to a store."]);
}

#[test]
fn translate_no_frontier() {
    let dir = TempDir::new("main");
    let home = authorized_home(&dir.0.join("home"));
    let log = dir.file("t.log");
    let args = ["translate", sumo_grammar(), "--no-transcript", "--log", &log, "--simplify", "always", "--llm", "command:echo Mary walks to a store.", "Bob, who is old, strolls to the shop."];
    let mut no_frontier = args.to_vec();
    no_frontier.push("--no-frontier");
    let local = run_at(&home, None, "", &no_frontier);
    contains_all(&local.out, &["simplified: Mary walks to a store."]);
    assert!(!local.err.contains("Frontier model LLM"), "{}", local);
    let unauthorized = run(&args);
    contains_all(&unauthorized.err, &["note: FrontierLlm is not used because it is not authorized"]);
    contains_all(&unauthorized.out, &["simplified: Mary walks to a store."]);
}

#[test]
fn frontier_options() {
    // --frontier, --frontier-model and --frontier-url
    let dir = TempDir::new("main");
    let home = authorized_home(&dir.0.join("home"));
    let mock = mock_frontier("0.1", false, None);
    let output = run_at(&home, None, "", &["translate", sumo_grammar(), "--no-transcript", "--log", &dir.file("t.log"), "--frontier", "--frontier-model", "other-test-model", "--frontier-url", &mock.url, "--simplify", "always", "Bob, who is old, strolls to the shop."]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&format!("{}{}", output.out, output.err), &["simplifying with Frontier model LLM other-test-model", "simplified: John walks to a store."]);
}

#[test]
fn translate_no_type_check() {
    // --no-type-check keeps the readings whose arguments break a declared domain
    let dir = TempDir::new("main");
    let log = dir.file("t.log");
    let base = ["translate", sumo_grammar(), "--no-frontier", "--no-transcript", "--no-ask", "--log", &log, "-n", "10"];
    let checked = run(&[&base[..], &["The patient has a fever."]].concat());
    assert!(!checked.out.contains("windRelativePosition"), "{}", checked);
    let unchecked = run(&[&base[..], &["--no-type-check", "The patient has a fever."]].concat());
    assert!(unchecked.out.contains("windRelativePosition"), "{}", unchecked);
}

#[test]
fn translate_drop_modifiers() {
    // --drop-modifiers: the sentence is read without the phrase around the unknown word, which
    // is noted; without the option the sentence has no reading
    let dir = TempDir::new("main");
    let log = dir.file("t.log");
    let sentence = "She had a fever throughout the zorbly night.";
    let base = ["translate", sumo_grammar(), "--no-frontier", "--no-transcript", "--no-ask", "--log", &log];
    let plain = run(&[&base[..], &[sentence]].concat());
    assert!(plain.out.contains("no matching template"), "{}", plain);
    let dropped = run(&[&base[..], &["--drop-modifiers", sentence]].concat());
    contains_all(&dropped.out, &["not translated (words the lexicon does not know): \"throughout the zorbly night\"", "(attribute ?SHE Fever)"]);
}

#[test]
fn translate_discourse_drop_modifiers() {
    // an examination with no owner is the patient's; with --drop-modifiers a list member or
    // a clause the lexicon cannot read is dropped, and the rest is read about the patient
    let dir = TempDir::new("main");
    let log = dir.file("t.log");
    let base = [
        "translate",
        sumo_grammar(),
        "--no-frontier",
        "--no-transcript",
        "--no-ask",
        "--log",
        &log,
        "--discourse",
        "--process-types",
        "none",
        "--drop-modifiers",
    ];
    let input = "--- Case_x\nThe patient is a 49-year-old woman.\nNeurological examination revealed flaccid paralysis.\nLaboratory investigations revealed leukopenia, glucose 67 mg/dL and anemia.\nShe had fever and the zorblet was negative.\nHer examination revealed no zorbs, rash and jaundice.\nComputed tomography confirmed the diagnosis.\n";
    let output = run_with(&[], input, &base);
    contains_all(
        &output.out,
        &[
            "read as: The woman's neurological examination revealed flaccid paralysis. ((the person examined) = the woman)",
            "(and (instance Case_x Woman) (attribute Case_x FlaccidParalysis))",
            "not translated (words the lexicon does not know): \", glucose 67 mg/dL\"",
            "(and (instance Case_x Woman) (attribute Case_x Leukopenia) (attribute Case_x Anemia))",
            "not translated (words the lexicon does not know): \"and the zorblet was negative\"",
            "(and (instance Case_x Woman) (attribute Case_x Fever))",
        ],
    );
    // a member with "no" is not dropped: the rest would state what was ruled out
    assert!(
        !output.out.contains("(attribute Case_x Rash)"),
        "{}",
        output
    );
    // a result that is no finding is not given to the patient
    assert!(
        !output.out.contains("The woman's computed tomography"),
        "{}",
        output
    );
}

#[test]
fn translate_discourse() {
    // --discourse: the sentences of a case are about its person, a constant; a blank line
    // starts a new case with a new person, and "--- ID" a case about a person seen before
    let dir = TempDir::new("main");
    let log = dir.file("t.log");
    let base = ["translate", sumo_grammar(), "--no-frontier", "--no-transcript", "--no-ask", "--log", &log, "--discourse"];
    let input = "A woman has a fever.\nThe patient had jaundice.\nThere was no lymphadenopathy.\nHer father had hypertension.\n\nShe has a cough.\nA man has a rash.\n--- Patient1\nA woman has a headache.\n";
    let output = run_with(&[], input, &base);
    contains_all(
        &output.out,
        &[
            "the case's patient: Patient1",
            "(and (instance Patient1 Woman) (attribute Patient1 Fever))",
            "read as: The woman had jaundice. (the patient = the woman)",
            "(and (instance Patient1 Woman) (attribute Patient1 Jaundice))",
            "(and (instance Patient1 Woman) (not (attribute Patient1 Lymphadenopathy)))",
            "(father Patient1 ?F) (attribute ?F HighBloodPressure)",
            "(instance ?C Coughing) (experiencer ?C Patient2)",
            "(experiencer ?H Patient1)",
        ],
    );
    // after the blank line the woman is forgotten: "she" is a new person, and "a man" is
    // another sentence of her case
    assert!(!output.out.contains("read as: The woman has a cough.") && !output.out.contains("Patient3"), "{}", output);
    // --first-patient numbers the patients from N
    let numbered = run_with(&[], "A man has a rash.\n", &[&base[..], &["--first-patient", "27"]].concat());
    assert!(numbered.out.contains("(and (instance Patient27 Man) (attribute Patient27 Rash))"), "{}", numbered);
}

#[test]
fn translate_discourse_keeps_the_patient() {
    // later sentences of a case stay about its patient: "Her" before a plural noun is
    // possessive, and "pain" (a WordNet sense names a person) is not the patient's head noun
    let dir = TempDir::new("main");
    let log = dir.file("t.log");
    let base = [
        "translate",
        sumo_grammar(),
        "--no-frontier",
        "--no-transcript",
        "--no-ask",
        "--log",
        &log,
        "--discourse",
        "--process-types",
        "none",
    ];
    let input = "--- Case_x\nThe patient is a 49-year-old female.\nShe has pain in the chest.\nShe has pain in her knee.\nHer symptoms are worse at night.\nShe has pain in the knee.\nHer pain is heavy.\nShe has diabetes.\n";
    let output = run_with(&[], input, &base);
    contains_all(
        &output.out,
        &[
            "read as: The patient has pain in her knee. (She = the patient)",
            "read as: Her symptoms are worse at night. (Her = the patient)",
            "(possesses Case_x ?G)",
            "read as: The patient has pain in the knee. (She = the patient, the knee = the knee)",
            "(part ?K Case_x) (experiencer ?P2 Case_x)",
            "(instance ?P Pain) (possesses Case_x ?P)",
            "(and (instance Case_x Human) (attribute Case_x Diabetes))",
        ],
    );
    // "heavy" and "pain" name persons in WordNet; neither is the patient or a new person
    assert!(!output.out.contains("= the pain") && !output.out.contains("= the heavy") && !output.out.contains("weight"), "{}", output);
}

#[test]
fn translate_adjective_named_finding() {
    // an attribute SUMO names with the adjective itself is a finding of "X is ADJ"
    let dir = TempDir::new("main");
    let log = dir.file("t.log");
    let names = dir.file("names.kif");
    std::fs::write(&names, "(termFormat EnglishWrittenLanguage Jaundice \"jaundiced\")\n").unwrap();
    let base = ["translate", sumo_grammar(), "-t", &names, "--no-frontier", "--no-transcript", "--no-ask", "--log", &log];
    let output = run(&[&base[..], &["He is jaundiced."]].concat());
    assert!(output.out.contains("(exists (?HE) (and (instance ?HE Human) (attribute ?HE Jaundice)))"), "{}", output);
    let negated = run(&[&base[..], &["He is not jaundiced."]].concat());
    assert!(negated.out.contains("(not (attribute ?HE Jaundice))"), "{}", negated);
}

#[test]
fn translate_finding_qualifiers_and_sites() {
    // a qualifier before a finding's name is dropped; a part's name before it is its site
    let dir = TempDir::new("main");
    let log = dir.file("t.log");
    let base = ["translate", sumo_grammar(), "--no-frontier", "--no-transcript", "--no-ask", "--log", &log, "--process-types", "none"];
    let high = run(&[&base[..], &["She has a high fever."]].concat());
    assert!(high.out.contains("(exists (?SHE) (and (instance ?SHE Human) (attribute ?SHE Fever)))"), "{}", high);
    let longest = run(&[&base[..], &["She has diffuse abdominal pain."]].concat());
    assert!(longest.out.contains("(attribute ?SHE AbdominalPain)"), "{}", longest);
    let site = run(&[&base[..], &["She has leg cramps."]].concat());
    assert!(site.out.contains("(instance ?L Leg) (part ?L ?SHE) (attribute ?SHE MuscleSpasm)"), "{}", site);
    // "abdominal" is a WordNet noun for a muscle, not a name SUMO gives a part
    let unnamed = run(&[&base[..], &["She has abdominal tenderness."]].concat());
    assert!(!unnamed.out.contains("Muscle"), "{}", unnamed);
}

#[test]
fn translate_substance_levels() {
    // "elevated" and "decreased" are levels, and a substance's level is the one in the blood
    let dir = TempDir::new("main");
    let log = dir.file("t.log");
    let base = ["translate", sumo_grammar(), "--no-frontier", "--no-transcript", "--no-ask", "--log", &log, "--process-types", "none"];
    let decreased = run(&[&base[..], &["Her platelet count was decreased."]].concat());
    assert!(decreased.out.contains("(attribute ?SHE Thrombocytopenia)"), "{}", decreased);
    let blood = run(&[&base[..], &["Her potassium was elevated."]].concat());
    assert!(blood.out.contains("(instance ?E Hyperkalemia) (experiencer ?E ?SHE)"), "{}", blood);
    let serum = run(&[&base[..], &["Her serum potassium was high."]].concat());
    assert!(serum.out.contains("Hyperkalemia"), "{}", serum);
}

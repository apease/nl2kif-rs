//! Tests of the Parser module's command line.
mod common;
use common::*;

#[test]
fn help() {
    let help = run(&["Parser", "-h"]);
    contains_all(&help.out, &["Parser class", " p <grammar> \"<sentence>\"", " t <grammar> <ProcessTypes.csv> \"<sentence>\"", " n <grammar> \"<sentence>\"", " u <grammar> \"<sentence>\"", " a <grammar> \"<sentence>\"", " b <grammar> <ProcessTypes.csv> <sentences.txt> <out.txt>"]);
    assert_eq!(help.out, run(&["Parser"]).out);
}

#[test]
fn readings() {
    let output = run(&["Parser", "-p", sumo_grammar(), "My wheel is a part of my car."]);
    assert!(output.out.starts_with("(part MyWheel MyCar)   [score "), "{}", output);
}

#[test]
fn no_reading() {
    let output = run(&["Parser", "-p", sumo_grammar(), "Glorp the florb wug."]);
    assert!(output.out.starts_with("(no reading)"), "{}", output);
}

#[test]
fn process_types() {
    contains_all(&run(&["Parser", "-t", sumo_grammar(), "data/ProcessTypes.csv", "John walks to a store."]).out, &["(destination ?W ?S)", "rejected: "]);
}

#[test]
fn purpose_instrument() {
    // the weapon is the instrument of the committing, not of the crime ("commit" has no ProcessTypes row)
    let output = run(&["Parser", "-p", sumo_grammar(), "A weapon is for committing a crime."]);
    contains_all(&output.out, &["(instance ?C2 Committing)", "(instrument ?C2 ?W)"]);
}

#[test]
fn tense_now() {
    contains_all(&run(&["Parser", "-n", sumo_grammar(), "John walked."]).out, &["(earlier (WhenFn ?W) Now)"]);
    assert!(!run(&["Parser", "-p", sumo_grammar(), "John walked."]).out.contains("Now"));
}

#[test]
fn unknown_words() {
    assert_eq!("[glorp]\n", run(&["Parser", "-u", sumo_grammar(), "The glorp flies."]).out);
}

#[test]
fn adverb() {
    assert_eq!("John throws the ball quickly\n", run(&["Parser", "-a", sumo_grammar(), "John quickly throws the ball."]).out);
    assert_eq!("(no adverb before a verb)\n", run(&["Parser", "-a", sumo_grammar(), "John throws the ball."]).out);
}

#[test]
fn batch() {
    let dir = TempDir::new("parser");
    let sentences = dir.file("sentences.txt");
    std::fs::write(&sentences, "My wheel is a part of my car.\nJohn walks to a store.\n").unwrap();
    let out = dir.file("out.txt");
    let output = run(&["Parser", "-b", sumo_grammar(), "data/ProcessTypes.csv", &sentences, &out]);
    assert_eq!(0, output.exit, "{}", output);
    contains_all(&std::fs::read_to_string(&out).unwrap(), &["== My wheel is a part of my car.", "(part MyWheel MyCar)", "== John walks to a store."]);
}

#[test]
fn ill_typed_readings_are_thrown_out() {
    // windRelativePosition takes a RelationalAttribute, possesses an Object: Fever is neither
    let output = run(&["Parser", "-p", sumo_grammar(), "The patient has a fever."]);
    assert!(!output.out.contains("windRelativePosition") && !output.out.contains("(possesses ?P Fever)"), "{}", output);
    // a reading a test expects is kept: prohibits takes a formula, made from the class Smoking
    contains_all(&run(&["Parser", "-p", sumo_grammar(), "The government prohibits smoking."]).out, &["(prohibits ?G (exists (?S) (instance ?S Smoking)))"]);
}

#[test]
fn multiword_term_format_is_not_split() {
    // "stiff neck" is NeckStiffness, not a Neck with an adjective's attribute
    let output = run(&["Parser", "-p", sumo_grammar(), "She has a stiff neck."]);
    assert!(output.out.contains("NeckStiffness") && !output.out.contains("(instance ?N Neck)"), "{}", output);
    // a shorter phrase that is no termFormat is still read as an adjective and a noun
    contains_all(&run(&["Parser", "-p", sumo_grammar(), "She has a big dog."]).out, &["(instance ?D DomesticDog)", "(attribute ?D ?A)"]);
}

#[test]
fn no_relation_name_as_a_plain_argument() {
    // "describes" is a relation, not a place: no (destination ?S describes)
    let output = run(&["Parser", "-p", sumo_grammar(), "Mary sings describes a chair."]);
    assert!(!output.out.contains("describes)"), "{}", output);
}

#[test]
fn having_a_finding() {
    let best = |sentence: &str| run(&["Parser", "-p", sumo_grammar(), sentence]).out.lines().next().unwrap_or("").to_string();
    // an attribute SUMO defines as a finding, and a class of process the bearer experiences
    assert!(best("She has diabetes.").starts_with("(exists (?SHE) (and (instance ?SHE Human) (attribute ?SHE Diabetes)))"), "{}", best("She has diabetes."));
    let headache = best("She has a headache.");
    assert!(headache.contains("(instance ?H Headache)") && headache.contains("(experiencer ?H ?SHE)"), "{}", headache);
    // a thing that is no finding is still possessed
    assert!(best("I have a book.").contains("(possesses ?I ?B)"));
    // "it", an Object, bears no finding
    assert!(!best("It is red.").contains("Inflammation"));
}

#[test]
fn findings_of_adjectives_and_verbs() {
    let best = |sentence: &str| run(&["Parser", "-p", sumo_grammar(), sentence]).out.lines().next().unwrap_or("").to_string();
    assert!(best("She is febrile.").contains("(attribute ?SHE Fever)"));
    assert!(best("She felt tired.").contains("(attribute ?SHE Fatigue)"));
    assert!(best("He fainted.").contains("(attribute ?HE Syncope)"));
    assert!(best("She lost weight.").contains("(attribute ?SHE WeightLoss)"));
    // "afebrile" is not febrile
    assert!(best("She is afebrile.").contains("(not (attribute ?SHE Fever))"));
    // "died" keeps its event reading
    assert!(best("He died.").contains("(instance ?D Death)"));
}

#[test]
fn taking_a_drug() {
    let output = run(&["Parser", "-p", sumo_grammar(), "She takes aspirin."]);
    let best = output.out.lines().next().unwrap_or("");
    assert!(best.contains("Ingesting") && best.contains("(instance ?A Aspirin)"), "{}", output);
}

#[test]
fn findings_ruled_out() {
    let best = |sentence: &str| run(&["Parser", "-p", sumo_grammar(), sentence]).out.lines().next().unwrap_or("").to_string();
    let fever_ruled_out = "(exists (?SHE) (and (instance ?SHE Human) (not (attribute ?SHE Fever))))";
    for sentence in ["She had no fever.", "She does not have a fever.", "She didn't have a fever.", "She denied fever.", "She is not febrile.", "She is afebrile."] {
        assert!(best(sentence).starts_with(fever_ruled_out), "{}: {}", sentence, best(sentence));
    }
    // a process ruled out: its instance inside the negation, the bearer outside
    let pain = best("She denies chest pain.");
    assert!(pain.contains("(not (exists (?P) (and (instance ?P ChestPain) (experiencer ?P ?SHE))))"), "{}", pain);
    // one finding stated, one ruled out
    let both = best("She has a fever without a rash.");
    assert!(both.contains("(attribute ?SHE Fever) (not (attribute ?SHE Rash))"), "{}", both);
    assert!(best("She was negative for malaria.").contains("(not (attribute ?SHE Malaria))"));
    // a negated sentence about something that is no finding keeps its reading
    contains_all(&run(&["Parser", "-p", sumo_grammar(), "I don't want a book."]).out, &["(not (exists (?B) (and (instance ?B Book) (wants ?I ?B))))"]);
}

#[test]
fn lists_of_findings() {
    let best = |sentence: &str| run(&["Parser", "-p", sumo_grammar(), sentence]).out.lines().next().unwrap_or("").to_string();
    // every member stated, with a serial comma or without
    let three = best("She has jaundice, hepatomegaly and splenomegaly.");
    assert!(three.contains("(attribute ?SHE Jaundice) (attribute ?SHE Hepatomegaly) (attribute ?SHE Splenomegaly)"), "{}", three);
    let serial = best("She had fever, chills, myalgia, and a headache.");
    assert!(serial.contains("(instance ?C Chills)") && serial.contains("(instance ?H Headache)") && serial.contains("(attribute ?SHE Myalgia)"), "{}", serial);
    // a negation rules out every member
    let none = best("She had no fever, cough or rash.");
    assert!(none.contains("(not (attribute ?SHE Fever))") && none.contains("(not (attribute ?SHE Rash))") && none.contains("(not (exists (?C) (and (instance ?C Coughing)"), "{}", none);
    // "or" with no negation: one of them
    assert!(best("She has a fever or a rash.").contains("(or (attribute ?SHE Fever) (attribute ?SHE Rash))"));
}

#[test]
fn findings_with_modifiers() {
    let best = |sentence: &str| run(&["Parser", "-p", sumo_grammar(), sentence]).out.lines().next().unwrap_or("").to_string();
    // verbs with a preposition, and a sentence adverb
    assert!(best("She presented with fever.").starts_with("(exists (?SHE) (and (instance ?SHE Human) (attribute ?SHE Fever)))"));
    assert!(best("She complained of a headache.").contains("(instance ?H Headache)"));
    assert!(best("She also has a fever.").starts_with("(exists (?SHE) (and (instance ?SHE Human) (attribute ?SHE Fever)))"));
    // a finding of the subject's noun phrase
    assert!(best("A woman with diabetes has a fever.").contains("(attribute ?W Diabetes) (attribute ?W Fever)"));
    // further findings stated or ruled out
    assert!(best("She has a fever but no rash.").contains("(attribute ?SHE Fever) (not (attribute ?SHE Rash))"));
    let chills = best("She has a fever with chills.");
    assert!(chills.contains("(instance ?C Chills)") && chills.contains("(attribute ?SHE Fever)"), "{}", chills);
    // a body site, a part of the bearer
    let edema = best("She has edema in her legs.");
    assert!(edema.contains("(instance ?L Leg)") && edema.contains("(part ?L ?SHE)") && edema.contains("(eventLocated ?E ?L)"), "{}", edema);
    // a duration
    let fever = best("She had a fever for three days.");
    assert!(fever.contains("(duration ?T (MeasureFn 3 DayDuration))") && fever.contains("(holdsDuring ?T (attribute ?SHE Fever))"), "{}", fever);
}

#[test]
fn ages_of_case_openings() {
    let best = |sentence: &str| run(&["Parser", "-p", sumo_grammar(), sentence]).out.lines().next().unwrap_or("").to_string();
    // an attributive age, in digits or words, with its unit
    let man = best("A 45-year-old man has a fever.");
    assert!(man.contains("(instance ?M Man)") && man.contains("(age ?M (MeasureFn 45 YearDuration))") && man.contains("(attribute ?M Fever)"), "{}", man);
    assert!(best("A seventy-one-year-old man has a cough.").contains("(age ?M (MeasureFn 71 YearDuration))"));
    assert!(best("A 15-day-old girl has a fever.").contains("(MeasureFn 15 DayDuration)"));
    // an age alone names a person
    let child = best("An eight-year-old has a cough.");
    assert!(child.contains("(instance ?E Human)") && child.contains("(age ?E (MeasureFn 8 YearDuration))"), "{}", child);
    // "male" and "female" name organisms with the attribute, which can have findings
    let female = best("A 30-year-old female has a cough.");
    assert!(female.contains("(instance ?F Organism)") && female.contains("(attribute ?F Female)") && female.contains("(instance ?C Coughing)"), "{}", female);
    // "is a N" narrows the subject's class instead of stating both
    assert!(best("She is a 30-year-old woman.").starts_with("(exists (?SHE) (and (instance ?SHE Woman) (age ?SHE (MeasureFn 30 YearDuration))))"));
}

#[test]
fn kin_after_a_possessive() {
    let best = |sentence: &str| run(&["Parser", "-p", sumo_grammar(), sentence]).out.lines().next().unwrap_or("").to_string();
    // SUMO's kinship relations, the owner first for a parent, the relative first for a sibling
    let father = best("Her father had hypertension.");
    assert!(father.contains("(father ?SHE ?F)") && father.contains("(attribute ?F HighBloodPressure)"), "{}", father);
    assert!(best("His sister had a fever.").contains("(sister ?S ?HE)"));
}

#[test]
fn genitives() {
    let best = |sentence: &str| run(&["Parser", "-p", sumo_grammar(), sentence]).out.lines().next().unwrap_or("").to_string();
    // "OWNER's N": possession, or the relation of a relational noun
    let dog = best("John's dog barks.");
    assert!(dog.contains("(possesses ?JOHN ?D)") && dog.contains("(agent ?B ?D)"), "{}", dog);
    assert!(best("The patient's mother had diabetes.").contains("(mother ?P ?M) (attribute ?M Diabetes)"));
}

#[test]
fn exams_measurements_and_modifiers() {
    let best = |sentence: &str| run(&["Parser", "-p", sumo_grammar(), sentence]).out.lines().next().unwrap_or("").to_string();
    // a part of the patient with an adjective: the finding "ADJ N" names
    assert!(best("The patient's neck was stiff.").starts_with("(exists (?P) (and (instance ?P Human) (attribute ?P NeckStiffness)))"));
    assert!(best("Her neck was not stiff.").contains("(not (attribute ?SHE NeckStiffness))"));
    // an examination's result, a culture's organism
    assert!(best("Her examination revealed hepatomegaly.").starts_with("(exists (?SHE) (and (instance ?SHE Human) (attribute ?SHE Hepatomegaly)))"));
    assert!(best("His examination showed no rash.").contains("(not (attribute ?HE Rash))"));
    // an examination of a part, and other nouns of tests
    assert!(best("Her CT of the chest showed pulmonary edema.")
        .contains("(attribute ?SHE PulmonaryEdema)"));
    assert!(
        best("Her laboratory investigations revealed anemia.").contains("(attribute ?SHE Anemia)")
    );
    let culture = best("Her blood culture grew Salmonella.");
    assert!(culture.contains("(instance ?S Salmonella)") && culture.contains("(located ?S ?SHE)"), "{}", culture);
    // measurements, with the unit's spellings
    assert!(best("Her temperature was 39 degrees Celsius.").contains("(measure ?SHE (MeasureFn 39 CelsiusDegree))"));
    assert!(best("She has a temperature of 39 C.").contains("(measure ?SHE (MeasureFn 39 CelsiusDegree))"));
    assert!(best("Her weight was 50 kg.").contains("(weight ?SHE (MeasureFn 50 Kilogram))"));
    // modifiers of a finding: dropped, or adding the finding their noun names
    assert!(best("She has inguinal lymphadenopathy.").contains("(attribute ?SHE Lymphadenopathy)"));
    assert!(best("She has an erythematous rash.").contains("(attribute ?SHE Rash) (attribute ?SHE Erythema)"));
}

#[test]
fn leading_when_is_a_condition() {
    let best = |sentence: &str| run(&["Parser", "-p", sumo_grammar(), sentence]).out.lines().next().unwrap_or("").to_string();
    assert!(best("If John walks, Mary runs.").starts_with("(=> (and (instance ?JOHN Human)"));
    assert!(best("When she arrived, she had a fever.").starts_with("(=> (and (instance ?SHE Human) (instance ?A Arriving)"));
}

#[test]
fn parts_of_days() {
    let best = |sentence: &str| run(&["Parser", "-p", sumo_grammar(), sentence]).out.lines().next().unwrap_or("").to_string();
    // "in" (and "at night"): a part of any day; "early" and "late" stay within it
    for sentence in ["John will work in the morning.", "John walked in the early morning."] {
        let reading = best(sentence);
        assert!(reading.contains("(instance ?T Day)") && reading.contains("(MorningFn ?T))"), "{}", reading);
    }
    assert!(best("John walked at night.").contains("(during (WhenFn ?W) (EveningFn ?T))"));
    // "on": a part of the day a date names, with or without its year or month
    assert!(best("John woke on the morning of January 3, 2027.").contains("(instance ?T (DayFn 3 (MonthFn January (YearFn 2027))))"));
    assert!(best("John woke on the morning of June 8.").contains("(instance ?T (DayFn 8 June))"));
    assert!(best("John woke on the morning of the 8th.").contains("(instance ?T (DayFn 8 Month))"));
    // "on": a part of a day a description picks out, the attribute on that part
    let cold = best("On a cold morning, John was grumpy.");
    assert!(cold.contains("(attribute (MorningFn ?T) ColdTemperature)") && cold.contains("(holdsDuring (MorningFn ?T)"), "{}", cold);
    // the preposition of the other kind of time gives no part of a day
    assert!(!best("John woke in the morning of the 8th.").contains("MorningFn"));
    assert!(!best("John worked on the morning.").contains("MorningFn"));
    // a weekday's part of the day is read as before
    assert!(best("John worked on Monday morning.").contains("(instance ?T Monday)"));
}

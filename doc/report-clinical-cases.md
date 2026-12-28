# nl2kif-rs on clinical case reports: what fails to translate, and what to fix first

> This report measures how well nl2kif-rs translates clinical English, the
> language of published case reports, into SUO-KIF over SUMO's medical
> terms. It is not medical advice. The case sentences quoted come from
> open-access PubMed Central case reports (CC BY, CC BY-SA, CC BY-NC,
> CC BY-NC-SA, per article; the PMC id is given with each), the DDXPlus
> questionnaire data set (CC BY 4.0), and a few synthetic cases written for
> testing (CC BY 4.0).

Date: 2026-12-28.

## Bottom line

A corpus of clinical case presentations was run through nl2kif-rs:
- 783 cases;
- 10,887 sentences, 6,670 of them unique.

| | Unique sentences | Share |
|---|---:|---:|
| Translated | 132 | 2.0% |
| No translation | 6,538 | 98.0% |
| Sentences that name a SUMO finding | 1,858 | 28% |
| ...of those, translated | 13 | 0.7% |
| ...of those, translated correctly (the finding stated of the patient) | 0 | 0% |
| First sentence of a case translated | 2 of 783 | 0.3% |

None of the translations states a finding of the patient correctly. Two kinds of problem add up to this:

- **Most sentences fail outright.** 85% of failures name an unknown word. The unknown word is usually an ordinary preposition ("with", "to", "in", "for"), not a medical term.
- **The sentences that do translate are wrong where it matters.** Short sentences such as "She has a fever." parse, but "has" becomes `possesses`, `propertyAmenity` or `windRelativePosition`, the first and last against the relation's own `domain`. Worse, "She denies chest pain." asserts that there is chest pain.

A new test file, `tests/clinical-tests.txt`, holds 97 tests in 14 categories. The categories follow the order of the issues below. Each test gives a clinical sentence and its intended SUO-KIF.

Results today:
- 6 pass: medical and family history, a stated age, a mosquito bite, travel, and smoking.
- 59 give a wrong translation.
- 32 give no translation.

The issues are ranked by how much of the meaning of case text they lose, using four measures:
1. the number of sentences naming a finding that they affect;
2. whether they turn a statement into its opposite;
3. whether they block the case's opening sentence, which carries the most information;
4. whether one fix covers many sentence shapes.

| # | Issue | Failing finding sentences | Cases | Tests (category) |
|---|---|---:|---:|---|
| 1 | "has/had FINDING": wrong relation and wrong sense | every one that parses; 314 that fail | 443 | 1 (19 tests) |
| 2 | Coordinated findings ("fever, cough and dyspnea") | 1,258 | 479 | 2 |
| 3 | One unknown function word loses the whole sentence | 1,343 | 699 | 3 |
| 4 | Negated findings are lost or inverted | 412 | 236 | 4 |
| 5 | The case-opening sentence ("A 45-year-old man presented with ...") | 351 | 308 | 5 |
| 6 | One patient across the sentences of a case | all | all | 6 |
| 7 | Findings as adjectives and verbs ("febrile", "fainted") | 143 | 210 | 7 |
| 8 | Findings at a body site | 476 | 382 | 8 |
| 9 | "Examination revealed X", "culture grew Y" | 338 | 205 | 9 |
| 10 | Duration and onset ("for three days") | 181 | 150 | 10 |
| 11 | Medical and family history (mostly works) | 235 | 192 | 11 |
| 12 | Measurements and lab values | 163 | 115 | 12 |
| 13 | Tokens: possessives, typographic apostrophes, units | 188 | 146 | 13 |
| 14 | Exposures and drugs (mostly works) | - | - | 14 |

How to read the counts:
- A "failing finding sentence" is a unique sentence that names one of SUMO's condition or finding terms (by its English name), has no translation, and shows the issue's surface pattern.
- The counts overlap, because most sentences show several issues.
- "Cases" is the number of cases with at least one such sentence.

The per-sentence detail is in `doc/report-clinical-cases-sentences.tsv`. It has one row per unique sentence, with:
- whether it translated;
- the finding terms it names;
- its issue tags (I1 to I13);
- nl2kif's reason;
- the cases it occurs in, and the licences of their sources (see `LICENSE.md`).

## What was run

| | |
|---|---|
| Translator | nl2kif 2026-12-08.1 (`9cb2267`), `target/release/nl2kif` |
| Grammar | built for this run from SUMO master `abefb5e1` (2026-12-27): 86 files plus the project's four data files. The project's `sumo.grammar` (SUMO of 2026-11-25) predates `MedicalConditions.kif` and lacks most clinical terms |
| Input | the presentation paragraphs of 783 cases, split into sentences: 498 PMC cases (6,299 sentences), 279 DDXPlus cases (4,556), 6 synthetic cases (32) |

The command:

```
nl2kif build med.grammar SUMO data/extra-formats.kif data/extra-terms.kif \
  data/tense.kif data/example.kif
nl2kif translate med.grammar --no-frontier --process-types none \
  --no-transcript --no-ask --log /dev/null --kif-out OUT.kif < sentences
nl2kif status med.grammar tests/clinical-tests.txt --process-types none
```

- **Settings:** the same as the earlier OMCS run, for the same reasons:
  - The ProcessTypes sheet only removes readings.
  - The LLM simplifier is off.
  - `--tense ignore` is the default.
- **Run time:** the 6,670 sentences took about 2 minutes on 8 workers.

### Why sentences fail

| Reason | Unique sentences |
|---|---:|
| A word not in the lexicon, in that position | 5,633 |
| Every word known, but no construction covers the sentence | 830 |
| A question (the DDXPlus questionnaire text) with no reading | 22 |
| A leading "When" taken for an unsupported question | 22 |

The most frequent unknown words are almost all function words, as in the OMCS run:

| Word | Failing sentences with it | ...that name a finding |
|---|---:|---:|
| with | 1,798 | 713 |
| to | 1,538 | 550 |
| in | 1,245 | 357 |
| for | 933 | 316 |
| at | 543 | 156 |
| after | 303 | 110 |
| by, from, but, any, also, due, without | 156-296 each | 65-89 each |
| two, three, one, four, five | 41-156 each | 20-59 each |
| mmHg, mg/dL, g/dL, mmol/L | 47-102 each | 10-19 each |

- 1,180 failing sentences have exactly one unknown word.
- 276 of them name a finding.

## The issues, most important first

### 1. "has/had FINDING": the wrong relation and the wrong sense

This is the frame every finding statement uses. It is first because it is wrong even when a sentence parses. Every other fix in this report produces formulas through it.

What nl2kif gives today:

| Sentence | Translation today | What is wrong |
|---|---|---|
| The patient has a fever. | `(windRelativePosition ?P Fever)` | arg 2 must be a `RelationalAttribute` |
| The patient has fever. | `(possesses ?P Fever)` | arg 2 must be an `Object`; `Fever` is an attribute |
| She has a headache. | `(propertyAmenity ?SHE Headache)` | type-correct, but the relation is about the amenities of a property |
| She has high blood pressure. | `(vegetationTypePattern ?SHE FunctionQuantity Elation)` | arg 1 must be a `GeographicArea`; the multiword term `HighBloodPressure` was not used |
| She has syncope. | `(propertyAmenity ?SHE LinguisticExpression)` | a WordNet sense outranks SUMO's own `Syncope` ("syncope") |
| She has pallor. | `(possesses ?SHE ColorAttribute)` | the same, for `Pallor` |
| She has hemoptysis. / She has jaundice. | `(propertyAmenity ?SHE PathologicProcess)` | the same, for `Hemoptysis` and `Jaundice` |
| She has a stiff neck. | a `Neck` with some `SubjectiveWeakNegativeAttribute` | `NeckStiffness` has the name "stiff neck" |
| She has a sore throat. | a `Throat` with some `StateOfMind` | `Pharyngitis` has the name "sore throat" |

Three separate faults are mixed here.

**(a) No type check of a relation's arguments.** `possesses`, `windRelativePosition`, `vegetationTypePattern` and `equipmentCount` win with arguments their `domain` statements forbid. The grammar already loads 4,339 `domain`/`domainSubclass` statements.
- Suggestion: reject, or at least rank last, a reading that puts a term in an argument its domain excludes.
- In 8 of the 19 category 1 tests the winning reading breaks a domain this way. The same check would also remove `guiElementUncovered`, `displayedUpon` and `equipmentCount` in categories 9 and 12, so it helps across the whole suite.
- The `propertyAmenity` readings (8 tests) are type-correct but meaningless for a person, so (a) is not enough without (c).

**(b) SUMO's own names should outrank WordNet senses.**
- When a phrase is a `termFormat` of a SUMO term, that term should win over a WordNet-derived sense of the same word. Examples: "syncope" for `Syncope`, "pallor" for `Pallor`, "hemoptysis" for `Hemoptysis`.
- The same holds for multiword names against a compositional reading of their parts: "stiff neck", "sore throat", "high blood pressure", "loss of appetite".
- Today the WordNet sense or the compositional reading usually scores higher.

**(c) A type-directed reading of "X has F" for a condition or finding F.** This is the reading the sentence means:
- If F is an instance of `DiseaseOrSyndrome` (so also a `ClinicalFinding`) or another attribute: `(attribute X F)`.
- If F is a subclass of a process (`PathologicProcess`, `OrganismProcess`): `(exists (?F) (and (instance ?F F) (experiencer ?F X)))`.

`priorCondition` already gets this right for "a history of", so the mechanism exists.

Desired, for example:

```
She has a fever.
  => (exists (?SHE) (and (instance ?SHE Human) (attribute ?SHE Fever)))
She has a headache.
  => (exists (?SHE ?H) (and (instance ?SHE Human) (instance ?H Headache)
       (experiencer ?H ?SHE)))
She has a stiff neck.
  => (exists (?SHE) (and (instance ?SHE Human) (attribute ?SHE NeckStiffness)))
```

The 19 tests are in category 1 of `tests/clinical-tests.txt`.

### 2. Coordinated findings

Case reports list findings. Of the 1,858 sentences that name a finding, 1,258 contain a coordinated list, and none of them translate. The words are all known, yet nl2kif reports that no construction covers a coordinated object of "have":

- "She has a cough and a fever." (constructed; no matching template)
- "She had no headache, syncope, seizures, or any respiratory and genitourinary issues." (PMC10676268)
- "The patient denied fevers, chest pain, extremity weakness, abnormal gait, recent travel or insect bites." (PMC10257861; every word known, no construction)
- "A previously healthy 27-year-old female presented fever, nausea, vomiting, and diarrhea on February, 2017." (PMC12285773; every word known)

Nothing parses yet, so the fix needs no new semantics. A coordinated noun phrase in object position, of the form "A, B(,) and/or C", should distribute over the clause, and negation should cover every member (issue 4). Distributing "and" into a conjunction of the same clause is enough for these sentences. "or" can stay a disjunction.

The tests are in category 2. Category 4 covers lists under negation, and category 5 lists in the opening sentence.

### 3. One unknown function word loses the whole sentence

1,343 failing finding sentences contain an unknown preposition or connective, and 276 have only one unknown word. An adjunct nl2kif does not cover ("with chills", "for three days", "in the emergency department", "also", "but") throws away the findings the rest of the sentence states:

- "In April 2021, anorexia and weight loss were reported." (PMC10024955; unknown: "In")
- "The patient is a 60-year-old man presenting with gross hematuria." (PMC10601872; unknown: "with")
- "She had a lump in her breast for six months." (PMC11123475; unknown: in, for, six)
- "She also reported left-sided facial pain, nausea, dysphagia, paresthesia and blurry vision in her left eye." (PMC10257861)

Two suggestions:
- **Cover the clinical uses of the commonest prepositions** directly:
  - "with" for accompaniment and presentation ("presented with", "a woman with diabetes", "fever with chills");
  - "in" and "on" for a body site (issue 8);
  - "for", "since" and "after" for duration and onset (issue 10);
  - "but" and "also" as connectives.
- **Robust partial parsing.** When the sentence fails, drop the smallest unparsed adjunct (a prepositional phrase, a sentence adverb or a leading time phrase), parse the rest, and report what was dropped. "She has a fever with chills." would then give at least the fever. This is the largest single lever on coverage.
  - Sentences with one unknown word would be the first to gain.
  - The dropped adjunct should be listed in a comment in `--kif-out`, so a reader can see what was not translated.

The tests are in category 3.

### 4. Negated findings are lost or inverted

412 failing finding sentences contain a negation, and the negations that do parse are wrong:

| Sentence | Translation today |
|---|---|
| She denies chest pain. | `(instance ?C ChestPain)` and a `Stating` of it: **asserts the chest pain** |
| She denied fever. | a `Stating` whose patient is `Fever` |
| She had no fever. | an `Object` with the attribute `Fever` that she does not possess |
| There was no fever. | `(not (exists ... (color ?THERE ?F)))` |
| She is not febrile. | "not an instance of some `DiseaseOrSyndrome`": the finding is lost |

Corpus sentences that fail:

- "Physical examination revealed a pale average-built male, with no jaundice, no palpable cervical lymph nodes, nor any stigmata of nutritional deficiencies." (PMC10286678)
- "However, there was no recent history of palpitations, rash, hemoptysis, lability, or abnormal movement." (PMC10151002)
- "No edema in the legs or jugular vein distention." (PMC10309396)

Negation is ranked above the larger counts that follow because a wrong negation is worse than no translation. Case reports state absent findings deliberately, and reading "denies chest pain" as chest pain both loses that statement and asserts its opposite.

Suggestion: the clinical negation cues should all give the negation of the issue 1 formula:
- "no X", "without X", "denied/denies X", "negative for X", "absence of X";
- "there was no X";
- "not ADJ", "afebrile";
- "nor".

A list under one negation is negated member by member.

```
She denies chest pain.
  => (exists (?SHE) (and (instance ?SHE Human)
       (not (exists (?C) (and (instance ?C ChestPain) (experiencer ?C ?SHE))))))
She had no fever, cough or rash.
  => (exists (?SHE) (and (instance ?SHE Human) (not (attribute ?SHE Fever))
       (not (exists (?C) (and (instance ?C Coughing) (experiencer ?C ?SHE))))
       (not (attribute ?SHE Rash))))
```

"Denied" is a report of absence, not a fact. Keeping the `Stating` with the negated content inside is a faithful alternative. Either is acceptable, as long as the finding is not asserted.

The tests are in category 4.

### 5. The case-opening sentence

The opening sentence names the patient and the chief complaint, and most later sentences refer back to it. 388 of the 498 PMC cases open with "A N-year-old ...", and only 2 of 783 opening sentences translate today. Three parts of it fail:
- **Hyphenated attributive ages.** "A 45-year-old man" gives no reading, though "Mary is 45 years old." passes as `(age ?MARY (MeasureFn 45 YearDuration))`. Spelled-out ages ("an eight-year-old female") and units other than years ("a 15-day-old neonate") follow the same pattern.
- **"presented with X".** It is read as a `Demonstrating` whose instrument is the finding. For a patient, it states the finding (issue 1). "presented to the ED with X" is the commonest variant.
- **"complained of X" and "complaints of X".** These give no reading.

Corpus sentences that fail:
- "A 13-year-old girl presented with complaints of dyspnea, subcutaneous nodules, and joint pain for the last three months." (PMC10151002)
- "An 18-year-old female presented with pain and a mass in the axilla for 10 days." (PMC10331102)
- "A 31-year-old woman was admitted with high grade intermittent fever, jaundice, and watery diarrhea of one month." (PMC6634284)

Desired:

```
A 61-year-old woman presented with fever, cough and dyspnea.
  => (exists (?W ?C) (and (instance ?W Woman) (age ?W (MeasureFn 61 YearDuration))
       (attribute ?W Fever) (instance ?C Coughing) (experiencer ?C ?W)
       (attribute ?W Dyspnea)))
```

The tests are in category 5. Most of the work is in issues 1 to 3. The new pieces are the attributive age and the presentation verbs.

### 6. One patient across the sentences of a case

In `translate` mode every sentence quantifies its own `?SHE`, so the facts of a case are about as many people as it has sentences. Chat mode's discourse structure resolves "she" in the category 6 tests: "She has a cough." after "A woman has a fever." is read as "the woman has a cough". Three gaps remain:
- **"The patient" does not corefer** with the case's person. Case reports refer to the patient that way more than by pronoun.
- **A finding with no stated bearer is not tied to anyone.** "There was no lymphadenopathy." and "Examination revealed hepatomegaly." state the patient's findings in a case.
- **"Her" in "Her father had hypertension." is not resolved.** A relative's condition must also not become the patient's. The test accepts either `(father ?W ?F) (attribute ?F HighBloodPressure)` or `(familyHistory ?W HighBloodPressure)`.

Suggestion: a document mode for `translate` (for example `--discourse` or `--subject NAME`). It would keep chat mode's discourse across the lines of one input and resolve "the patient", "he/she" and bearer-less findings to one referent. A blank line or a marker could separate cases. Assuming instead that every person in a case is the patient is exactly the error the family-history test guards against.

The tests are in category 6. They use `&` lines, as the existing discourse tests do.

### 7. Findings stated as adjectives and verbs

Clinicians and patients say "febrile", "dizzy", "fainted", "vomited". nl2kif reads these words, but almost never as the finding:

| Sentence | Translation today | Wanted |
|---|---|---|
| She is febrile. | some `DiseaseOrSyndrome` | `Fever` |
| She was dizzy. | some `PsychologicalDysfunction` | `Dizziness` |
| She felt tired. | a `Combining` whose patient is `Tired` | `Fatigue` |
| She is pale. | `(color ?SHE White)` | `Pallor` |
| He fainted. | some `BiologicalProcess` | `Syncope` |
| He coughed. | `Exhaling` | `Coughing` |
| She lost weight. | `(loss ?SHE weight)`, an undefined lower-case symbol | `WeightLoss` |
| Her ankles were swollen. | an `Increasing` of the ankles | `Edema` at the ankles |
| Her heart was racing. | a `Racing` of the heart | `Palpitation` or `Tachycardia` |
| He coughed up blood. / She vomited twice. | no reading | `Hemoptysis` / `Vomiting` |

`(loss ?SHE weight)` is a defect in its own right: a translation should never contain a symbol that is not a SUMO term.

Suggestions:
1. Map derived adjectives and verbs to the noun's finding through WordNet's derivational links: febrile to fever, nauseated to nausea, jaundiced to jaundice, tachycardic to tachycardia.
2. Accept SUMO `termFormat`s for adjectival and verbal names where SUMO provides them.
3. Read "be ADJ" and "feel ADJ" of a person, when ADJ names a finding, as issue 1's "has F".

Several mappings (tired to `Fatigue`, racing heart to `Palpitation`) need SUMO names that are not there yet. They are listed for SUMO at the end. The synthetic cases use exactly this everyday wording ("fainted", "swollen", "coughed up blood", "racing heart", "vomited", "confused", "lost her appetite").

The tests are in category 7.

### 8. Findings at a body site

476 failing finding sentences place a finding "in", "on" or "over" a part. When the sentence parses, the site garbles it:
- "She has pain in her abdomen." gives `(propertyAmenity ?SHE (SpeedFn Pain ?A))`.
- "She has edema in her leg." gives `(EdemaFn ?L)` and introduces a second, unrelated `?SHE` for "her".
- "She has a rash on her chest." gives `vegetationTypePattern` with an `On` attribute.

Suggestions:
- Read "F in/on/over PART" as issue 1's formula, with the part as `(part ?PART PATIENT)`:
  - a process F takes `(eventLocated ?F ?PART)`;
  - an attribute F is also stated of the part.
- Prefer a single SUMO term where one exists: "pain in her abdomen" is `AbdominalPain`; "swollen lymph nodes" is `Lymphadenopathy`; "an enlarged liver" is `Hepatomegaly`.
- Resolve "her" in "her leg" to the subject.

The tests are in category 8. Category 1's notes cover the multiword names.

### 9. "Examination revealed X", "culture grew Y"

Examination and test results are where many findings are stated, and the frames parse into nonsense:
- "Examination revealed hepatomegaly." gives `(guiElementUncovered Pursuing Hepatomegaly)`.
- "The examination showed a rash." gives `displayedUpon`, a relation of images and displays.
- "A culture grew Salmonella." makes a `SubjectiveAssessmentAttribute` the agent of a `Growth`.

Corpus sentences that fail:
- "A peripheral smear revealed marked anemia, neutropenia, and thrombocytopenia, without remarkable changes in morphology." (PMC10042545)
- "Physical examination and review of systems showed nothing remarkable, and there was no lymphadenopathy." (PMC10220981)

Suggestions:
- "EXAM/TEST revealed/showed/demonstrated F" should state F of the patient, with the examination optionally kept as a `DiagnosticProcess` whose patient is the patient.
- "a culture of SITE grew ORGANISM" should state that the organism is located in the patient: `(located ?S PATIENT)`.

The tests are in category 9.

### 10. Duration and onset

"for N days", "since", "ago" and "after" are unknown in these positions, so the finding is lost with the time. The first need is that the clause survives (issue 3); the time can follow. The full reading, for later, is:

```
She had a fever for three days.
  => (exists (?SHE ?T) (and (instance ?SHE Human) (instance ?T TimeInterval)
       (duration ?T (MeasureFn 3 DayDuration))
       (holdsDuring ?T (attribute ?SHE Fever))))
```

Corpus: "She had a lump in her breast for six months." (PMC11123475); "A 68-year-old woman presented to the clinic with complaints of right shoulder pain for one month." (PMC11130563).

Number words also need covering: "two", "three", "one", "four", "five", "six", "eight", "ten" are each unknown in 13 to 156 sentences, and so are hyphenated durations ("seven-day", "three-week").

The tests are in category 10.

### 11. Medical and family history: mostly works

- "She has a history of diabetes." already gives `(priorCondition ?SHE Diabetes)`.
- "She has a family history of diabetes." gives `(familyHistory ?SHE Diabetes)`.

Both pass and should be kept passing. What fails is the surrounding wording:
- "past medical history of hypertension" gives the wrong sense of "past";
- "known for hypertension" and "with a history of" fail;
- lists of past conditions fail (issue 2);
- "history" under negation fails ("denied a history of anemia", PMC10108895).

The tests are in category 11.

### 12. Measurements and lab values

This is ranked low because the clause around a value usually states the finding in words as well. Values do carry findings, for example a temperature of 39 C is a fever, and a low platelet count is thrombocytopenia:
- "Her temperature was 39 degrees." gives the `shape` of a `Perception` in `AngularDegree`.
- "She has a temperature of 39 C." gives `equipmentCount`.
- "Her platelet count was low." gives no reading.
- Units are unknown: "mmHg" (102 sentences), "mg/dL" (102), "g/dL" (58), "mmol/L" (47), "mg/L", "ng/mL", "U/L", "IU/L".
- So are the common abbreviations "CRP", "CSF", "PCR" and "BP".

Suggestions:
- Read "temperature of N C/F" and "N degrees Celsius" as `(measure PATIENT (MeasureFn N CelsiusDegree))`.
- Add the clinical units as `UnitOfMeasure` names.
- Let a parenthesized value "(505 umol/L)" be dropped as an adjunct (issue 3) until values are wanted.

Turning "low platelet count" into `Thrombocytopenia` is a job for SUMO, as a name or a rule, not for the parser.

The tests are in category 12.

### 13. Tokens: possessives, typographic apostrophes, units

- "patient's" is unknown in 41 sentences.
- "patient's" written with the typographic apostrophe (U+2019) is unknown in 68 sentences.
- 637 unique sentences contain some non-ASCII character: the typographic apostrophe, the degree sign, the multiplication sign in "11.4 x 10^9/L", the micro sign, and non-ASCII hyphens in "28-year-old".

Suggestions:
1. The tokenizer should fold the typographic apostrophe, quotes and dashes to ASCII before lookup.
2. It should read "N's" as a possessive of N.
3. It should split a number from a glued unit ("37C", "2cm").

Medical words unknown in 15 or more sentences:
- descriptive adjectives: erythematous (42), epigastric (22), inguinal (23), left-sided (20), intraocular (20), antinuclear (15), systolic (14), non-tender (12), macular (11), right-sided (10);
- names and terms: c-reactive (65), mellitus (31), hepatosplenomegaly (14), procalcitonin (13), meropenem (12), clindamycin (11), SARS-CoV-2 (12).

Most of these words belong in SUMO (below). Two can be fixed in the parser:
- "diabetes mellitus" should be one name of `Diabetes`.
- "left-sided" and "right-sided" should be read as laterality and dropped if not covered.

The tests are in category 13. They are written in ASCII; the typographic apostrophe case is described in a note rather than included.

### 14. Exposures and drugs: mostly works

These pass and should be kept passing:
- "She was bitten by a mosquito." gives a `Biting` whose agent is the mosquito.
- "She returned from Thailand." gives `Returning` with origin `Thailand`.
- "She smokes." gives `Smoking`.

One gap: "She takes aspirin." gives some `IntentionalProcess` with aspirin as its patient. The wanted reading is an `Ingesting`, or a `DrugAdministration`.

The tests are in category 14.

### Also: the DDXPlus questionnaire text

The DDXPlus cases are questionnaire answers written as "question? answer.", for example:
- "Do you feel pain somewhere? lower chest."
- "Characterize your pain: heavy."

nl2kif reads some of these questions and gives the proposition, for example "read as 'you have a cough'". For a "yes" answer that proposition is the statement intended. This is better fixed where the data set is converted to text, by writing the answers as statements ("She has a cough."), than in nl2kif. It is listed only so its 22 "question with no reading" failures are not mistaken for parser gaps.

## For SUMO: names the translations need

These are SUMO content issues that the tests above depend on. They are not nl2kif bugs:
- **`Fever`'s English name is "a fever", with the article.** That is why "has a fever" and "has fever" take different routes. It should be "fever".
- **Missing adjectival and verbal names:**
  - "febrile" (`Fever`), "tired" (`Fatigue`; today `Tired` is a separate attribute);
  - "faint/fainted" (`Syncope`), "cough up blood" (`Hemoptysis`), "racing heart" (`Palpitation`);
  - "swollen" for `Edema`, "enlarged liver" (`Hepatomegaly`), "swollen lymph nodes" (`Lymphadenopathy`);
  - "diabetes mellitus" (`Diabetes`), "low platelet count" (`Thrombocytopenia`).
- **Three palpitation terms.** `Palpitation` (a `ClinicalFinding` instance), `HeartPalpitation` and `HeartPalpitations` (both `PathologicProcess` subclasses) all have the name "palpitations". They should be one term, or the others should be related to it.
- **No class for a physical or medical examination.** `Electrocardiogram` is a `FactualText`, so "the electrocardiogram showed" has nothing to be a `DiagnosticProcess`.
- **Descriptive adjectives** (erythematous, epigastric, inguinal, macular, pruritic, nuchal) need termFormats, or a term where none exists: there is no `Epigastrium`.

## Files

| File | What it is |
|---|---|
| `doc/report-clinical-cases.md` | this report |
| `tests/clinical-tests.txt` | 97 tests in 14 categories, in the order of the issues above, in the format of `tests/nl2kif-tests.txt` |
| `doc/report-clinical-cases-sentences.tsv` | every unique corpus sentence with its result, finding terms, issue tags, reason, case ids and source licences; its text is under the sources' licences (`LICENSE.md`) |

Written with the help of a Frontier model LLM.

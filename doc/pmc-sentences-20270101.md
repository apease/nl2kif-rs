# PMC case-report sentences, 2027-01-01

sumo-ddx reads 364 PMC case reports through `translate --discourse` (4,667 sentences).
Before these changes nl2kif-rs translated 54 of them (184 with `--drop-modifiers`). Most
are long sentences of clinical prose: 4,006 of the 4,613 without a translation have a word
the lexicon does not know, most often a preposition the sentence's pattern does not cover
("with" in 1,586, "to" in 1,336, "in" in 973), a unit (mg/dL, mmHg) or an abbreviation.
Three changes, all in the reading of findings:

## An examination with no owner (`src/discourse.rs`)

"Neurological examination revealed flaccid paralysis." had no reading: an examination's
result was read as a finding only with an owner ("Her examination revealed ..."). With
`--discourse`, such a sentence is now read as about the case's person, as "There was no
X." already was: "The woman's neurological examination revealed flaccid paralysis.". The
subject, before a verb of `REVEALS` (reveal, show, demonstrate, confirm, disclose,
detect, find), must name an examination: its last word, or its word before "of" ("CT of
the chest"), is one of `EXAMS` (`src/parser/findings.rs`), which now also has tomography,
investigation(s), study, studies, results, findings, panel, puncture, assessment, labs,
work-up and exams. The rewrite is used only if its best reading is a finding of the
person, not the examination the person has: "Computed tomography confirmed the
diagnosis." is left as it was.

When the case has no person yet, as in most PMC cases, whose opening sentence has no
reading, both rewrites use "the patient", who then becomes the case's person.

## List members and clauses (`--drop-modifiers`, `src/parser/mod.rs`)

With `--drop-modifiers`, when the word the lexicon does not know is in no modifier, the
member of a list or the clause that holds it is dropped (`Parser::member_around`): the
words from the comma, semicolon or "and" before it, or from the verb or preposition that
opens the list (has, had, with, without, including, or a verb of `REVEALS`), to the next
one. The "and" before a last member moves to the comma before it:

| Sentence | Read as | Not translated |
|---|---|---|
| Laboratory investigations revealed leukopenia, glucose 67 mg/dL and anemia. | `(attribute Case_x Leukopenia)`, `(attribute Case_x Anemia)` | ", glucose 67 mg/dL" |
| She had fever and the zorblet was negative. | `(attribute Case_x Fever)` | "and the zorblet was negative" |
| Urinalysis showed proteinuria (150 mg per day) and haematuria. | `Proteinuria`, `Hematuria` | "( 150 mg per day )" |

A member is not dropped from a list with "or", nor when it has a negation word: dropping
"no zorbs" from "revealed no zorbs, rash and jaundice" would state the rash. A sentence is
now tried up to six times, not three.

## The readings after dropping are about the patient (`src/translate.rs`)

With `--discourse --drop-modifiers`, the reading made after dropping was of the sentence
without its references resolved, and was not added to the case: "She had fever throughout
the zorbly night." gave `(attribute ?SHE Fever)`, not the case's constant. Now each
shortened sentence is read as any other sentence of the case (`read_resolved`), so its
pronouns and its examination's owner resolve, and its reading is added to the case.

## sumo-ddx's PMC sentences

| | Before | Now |
|---|---|---|
| translated | 54 | 63 |
| translated with `--drop-modifiers` | 184 | 289 |
| of those, about the case's constant | 25 | 193 |
| of those, stating a finding of the patient | 13 | 78 |

Without `--drop-modifiers`, the 9 sentences gained are all right: five "There was no X."
sentences of cases with no person before them ("There was no pallor, icterus, cyanosis,
or edema.", each ruled out), three examinations with no owner ("Electrocardiogram
revealed sinus tachycardia.") and one "CT of her brain" ("cerebral edema"). One reading
changed, "Polymorphs and red blood cells were absent in CSF.", wrong before and after.

With it, no sentence loses its translation; 105 are gained and 95 change, 70 of them only
by now using the case's constant and 20 by now stating a finding of the patient. Of the 105
gained, 43 state a finding of the patient, most of them right and incomplete, the findings
the dropped words named being lost ("Physical examination revealed an anxious-looking
white Hispanic male with mild diaphoresis, tachycardia, tachypnea, and tremulousness." is
`Tachycardia` only). Wrong among them: "tenderness" read twice as `CompanionateLove`, the
only reading the lexicon has for it (SUMO has no term for tenderness as a finding). Most of the other 62 say little or are wrong, as phase 5 found of
`--drop-modifiers` in general (`doc/phase5-20261228.md`): "There was bilateral painless
and firm inguinal lymphadenopathy." loses its noun with "and firm inguinal
lymphadenopathy", and what is left describes some object.

sumo-ddx's DDXPlus sentences translate as before.

## sumo-ddx's ranking

sumo-ddx's evaluation (corpus of its commit `cd7273f`, 498 PMC cases of which 364 are
read from text, and 279 DDXPlus cases), top 5 of all rows:

| Reader | PMC before | PMC now | DDXPlus before | DDXPlus now |
|---|---|---|---|---|
| nl2kif-rs alone | 44 | 44 | 14 | 14 |
| nl2kif-rs, lexical on the rest | 89 | 89 | 89 | 89 |
| both on every sentence | 90 | 90 | 100 | 100 |
| with `--drop-modifiers`: nl2kif-rs alone | 44 | 45 | 14 | 14 |
| with `--drop-modifiers`: lexical on the rest | 87 | 88 | 89 | 89 |
| with `--drop-modifiers`: both | 90 | 90 | 100 | 100 |

Without `--drop-modifiers` the facts of two cases change, both for the better: "There was
no pallor, icterus, cyanosis, or edema." now rules out cyanosis and jaundice, which the
lexical reader had read as present. With it, nl2kif-rs alone now gives a present finding to 59 PMC
cases it gave none (11 of them now rank the diagnosis, tularemia 5th), but with the lexical reader
on the rest they also lose findings: a sentence shortened by dropping replaces its lexical
reading, which named more ("he complained of fever, chills, malaise, headaches, ..." keeps
only fever and chills, and Lassa fever falls from 8th to 93rd), and "tenderness" gives
`CompanionateLove`. So the ranking does not yet improve: as phase 5 found, a shortened
sentence's reading should be added to the lexical reading, not replace it.

sumo-ddx's fallback reader now does this (its `docs/report.md`, "Shortened sentences read
lexically too"): with `--drop-modifiers` and these changes, its PMC top 5 is 89, as
without `--drop-modifiers`, and DDXPlus's is 89.

## Tests

| | Before | Now |
|---|---|---|
| reference translations (6,491) | | all unchanged |
| clinical tests (`tests/clinical-tests.txt`, 118) | 99 | 99 |
| `tests/nl2kif-tests.txt` (toy provers) | 226 of 249 | 226 of 249 |
| `selftest` round trips | 2,876 passed, 75 read better as another template, 62 failed | the same |
| `./run-tests.sh` | 191 | 192 (1 new test; 2 new cases in a parser test) |

`cargo clippy` gives the same 47 warnings as before.

Written with the help of a Frontier model LLM.

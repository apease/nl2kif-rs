# Keeping a case about its patient, 2027-01-01

With `translate --discourse`, every formula about a case's patient uses the case's
constant. Three defects could start a second person in a case, and every later "she" or
"her" could then refer to that person, so the later findings were no longer the patient's.
They showed when sumo-ddx's DDXPlus cases were written as statements ("She has a cough.",
"Her pain is burning."; sumo-ddx `tools/ddxplus-statements.tsv`).

| Sentence | Before | Now |
|---|---|---|
| "Her symptoms are worse at night." | "Her" before a plural noun was not read as possessive, and became a new person | possessive: the noun counts by its singular (`src/discourse.rs`) |
| "She has pain in her knee." | the patient's head noun was looked for in the sentence as written, and WordNet's sense of "pain" as a bothersome person gave "pain"; "she" later meant "the pain" | the head is looked for in the sentence with its references resolved, "The patient has pain in her knee." (`src/translate.rs`) |
| "Her pain is heavy." | the best reading took "pain" as that person and "heavy" as its weight | "pain" no longer names a person (below) |
| "Her pain is sharp." | "sharp", "heavy" and other words have person senses too; a head guessed from such a word kept the term from being the resolved patient | a head only guessed from the words, not given by the parse, does not keep a term from being a referent resolved in the sentence |

`data/word-preferences.csv` can now take a reading away: a line with a prior of 0
(`pain,Human,0`) removes the symbol from the phrase's readings (`Grammar::prefer_term`).

Over the 280 distinct DDXPlus statements read as one case, 92 translate; with only the first
two changes, 64 of them were about a person other than the patient, now 4 are ("Her pain feels
like a cramp." and three others with poor readings).

## Tests

| | Before | Now |
|---|---|---|
| reference translations (6,491) | | all unchanged |
| clinical tests (`tests/clinical-tests.txt`, 118) | 99 | 99 |
| `selftest` round trips | 2,876 passed, 75 read better as another template, 62 failed | the same |
| `./run-tests.sh` | 189 | 191 (2 new tests) |

## sumo-ddx

In sumo-ddx's 643 cases read from text (9,195 sentences), nl2kif-rs translates 1,650
sentences (1,940 with `--drop-modifiers`), against 61 (204) with the DDXPlus questions and
without these changes. The DDXPlus sentences give all of the gain, 7 to 1,596 of them;
the 54 PMC sentences translated are translated as before. sumo-ddx `docs/report.md` has
the rankings.

Written with the help of a Frontier model LLM.

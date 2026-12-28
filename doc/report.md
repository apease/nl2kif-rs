# OMCS (omcsraw.txt) through nl2kif-rs, plus SUMO contradiction checks (2026-12-07)

The input was `/home/apease/ontology/OpenMind/omcsraw.txt`. The request said `omcsray.txt`, which does not exist.
The file has 574,014 non-blank lines (569,528 unique).
The translator was nl2kif 2026-12-06.1 with `sumo.grammar`, which `kb-check` reports is current.
The prover was sigma-rs `sumo` 2.4.1 (beaf651) with embedded Vampire.

## Bottom line

| | Sentences | Share |
|---|---:|---:|
| Translated (got a SUO-KIF formula) | 69,999 | 12.2% |
| No translation | 504,016 | 87.8% |

"Translated" means the grammar produced a reading. It does not mean the reading is right. In a hand
review of 60 random translations, **15 were correct, 13 partly right, and 32 wrong**.
That puts correct translations at roughly 3% of the corpus (see "Accuracy" below).

Files:
- Translations only (69,999 sentence/formula pairs, 12 MB): `omcsraw-translated.kif` in this folder.
- Every sentence, with the reason for each failure (131 MB):
  `/tmp/claude-1000/-home-apease-workspace-sigma-rs/ab291dc5-51f4-4a45-bf98-45288ac6c415/scratchpad/omcs/omcsraw-all.kif`.
- The 60 reviewed translations: `review_sample.txt` in this folder.

## Options chosen, and why

```
nl2kif translate sumo.grammar --no-frontier --process-types none --no-transcript --no-ask \
  --log /dev/null --kif-out OUT.kif < sentences
```

| Option | Effect on coverage | Decision |
|---|---|---|
| `--process-types none` | 462 vs 450 translated on the first 2,000 sentences (+2.7%). The spreadsheet only removes readings. | used |
| LLM simplifier, default Claude (`--frontier`) | The Anthropic API key has no credits. Every failed sentence made a failing API call (~0.25 s each), with no gain | turned off (`--no-frontier`) |
| LLM simplifier, local Ollama `llama3.1:8b` | 15 → 24 of 53 sampled sentences (+60%), but ~28 s per sentence: ~6 months for the corpus | not used for the full run; measured on a sample only |
| `--strict` | only removes readings | not used |
| `--validate` (sigma-rs) | reorders or removes readings, never adds any; one `sumo` call per reading | not used |
| `--named-individuals` | no change on the 2,000-sentence pilot | not used |
| `--tense` | the default, `ignore`, adds nothing that could fail | default |

The run took about 75 minutes on 6 parallel workers, about 6 ms per short sentence. Long
sentences take much longer.

## Why sentences fail

nl2kif states a reason for every failure. Tallied over the whole corpus:

| Reason | Sentences | % of corpus |
|---|---:|---:|
| A word the grammar has no entry for, in that position | 431,646 | 75.2% |
| Every word known, but no construction covers the sentence | 68,677 | 12.0% |
| "When A, B" statement taken for an unsupported "When" question | 3,453 | 0.6% |
| Question with no reading | 145 | <0.1% |
| No reason given (fragments such as "is a short message", "can cover a body") | 95 | <0.1% |

### 1. Unknown words are mostly function words

The words reported as "not in the lexicon" are almost all closed-class words. They are not rare nouns.

| Word | Failing sentences that contain it |
|---|---:|
| to | 307,304 |
| in | 97,752 |
| for | 65,253 |
| something | 64,678 |
| because | 31,791 |
| might | 30,098 |
| at | 25,216 |
| with | 22,236 |
| would | 22,132 |
| should | 19,204 |
| another, one, often, while, as, from, someone, together, by, sometimes | 11k-18k each |

The README lists prepositions such as "to", "in", "for" and "with" as supported. Each is covered
only in particular constructions, and anywhere else nl2kif reports it as unknown. The constructions
OMCS uses most that fall outside that coverage:
- **Infinitive "to":** "X is used to Y", "devices used to make music", "want to be near",
  "grow up to be". "to" alone is the only unknown word in 20,085 sentences, and appears in 307k.
- **Purpose "for":** "A flag is for displaying ...", "X is for Y-ing". "for" alone: 24,119 sentences.
- **Relative and reduced clauses:** "a garment worn to bed", "a spread made from fruit juice".
- **Modals other than can/may/must:** might, would, should, could.
- **Indefinite pronouns:** something, someone, somewhere, one, another.
- **Frequency adverbs and degree words:** often, sometimes, together, very, too, much.

119,608 failing sentences (21% of the corpus) have exactly one unknown word, and 137,227 have exactly two.
Supporting infinitival "to", purpose "for", and "something/someone" as noun phrases would affect
the most sentences.

### 2. OMCS template sentences: 0 translated out of 126,000

Much of OMCS is collected through fill-in templates. None of the template frames are covered:

| Frame | Sentences | Translated |
|---|---:|---:|
| To understand the event "...", it is important to know that ... | 54,781 | 0 |
| Something you might do while ... | 24,998 | 0 |
| The statement "..." is true because ... | 23,347 | 35 |
| Another way to say "..." is "..." | 14,836 | 0 |
| picture description: ... | 8,068 | 0 |
| Other sentences containing quotation marks | 19,910 | 440 |
| Plain sentences | 428,075 | 69,524 (16.2%) |

Stripping the frame text before translating would turn many of these into plain sentences.
For example, "To understand the event 'Rain fell.', it is important to know that rain can end
droughts" would become "Rain can end droughts".

### 3. Sentence length

| Words | Sentences | Translated |
|---|---:|---:|
| 1-4 | 48,243 | 25,479 (52.8%) |
| 5-9 | 222,965 | 43,578 (19.5%) |
| 10-14 | 152,374 | 910 (0.6%) |
| 15-19 | 67,019 | 30 |
| 20+ | 83,414 | 2 |

Above about 10 words, at least one of the constructions in section 1 almost always appears.

### 4. "No construction covers the sentence" (68,677)

Every word is known, but no template, copula, event clause or connective fits. These are mostly:
- Relative clauses: "A goldfish is a type of carp that makes a nice pet", "a place outside where grass grows".
- Ordinals and superlatives: "the first president of the united states".
- Coordinated adjectives: "an intelligent and even-tempered dog".
- Adverbial clauses: "... when you touch metal objects during dry weather".

In another 1,672 sentences, the only readings needed a term SUMO lacks (Water, Hole, Dessert,
Entity as a new symbol) and were rejected.

### 5. "When" statements misread as questions (3,453)

Sentences such as "When you are asleep you are not awake" are rejected with "a question that is
not supported: Ask 'When did/does/is ...?'". They are conditionals, not questions. The question
detector fires on a leading "When" even without a question mark. This is an nl2kif bug, and these
sentences should be read as "if A then B".

## Accuracy of the translations (hand review of 60 random translations)

The sample is in `review_sample.txt`. My verdicts: **15 correct, 13 partly right, 32 wrong**.
The errors repeat in recognizable ways:
- **Wrong word sense (the most common error):**
  - chair → Professor ("some chairs are made of metal")
  - cookies → Position, object → Cooking, charge → Attack
  - fin → ArtWork, pen → Bird, brown → Frying
  - plane → Plan, Python → ConstrictorSnake, roach → Hair, dust → Cleaning, friend → an attribute
- **"X is part of Y" for places** becomes `(inString Odessa Texas)`, a string relation. This happened
  in all 3 such sentences in the sample.
- **Part-whole direction and class/instance confusion:** `(physicalInclusion ?H ?F)` says the human
  is in the foot. `(physicalInclusion ?B SpinalColumn)` uses a class as an individual.
- **"Situation:" prefix** (an OMCS frame) becomes a person named "Situation I": 4 of the 60.
- **Possessive pronouns** ("their", "her") create a new unrelated Human instead of referring back.
- **Generic statements become facts about one individual or about a class symbol:**
  - "Milk is a liquid" → `(attribute Milk Liquid)`
  - "Lettuce is a leafy vegetable" → `(instance Lettuce Vegetable)`
  - "Penguins are birds" → `(instance ?P Bird) (instance ?P Bird)`
- **Negation scope:** "a person doesn't want negativity" → "no person wants any psychological attribute".

## Contradiction check against SUMO

### Method

- **Sentences:** 36 randomly chosen translated sentences from the first 2,000 lines of the corpus.
- **KB:** full SUMO from `~/workspace/sumo` at db997019 (57 files), plus nl2kif's
  `data/extra-*.kif`, `tense.kif` and `example.kif`, all loaded into a fresh sigma-rs database.
- **Check:** each formula was checked with `sumo audit BUNDLE --backend embedded --timeout 60`,
  using a SInE budget of 20,000. That selects about 18,400 of the 148,614 axioms.
- **Time:** about 15 minutes of wall time, running 3 at a time.

### Result: no contradiction found for any of the 36 sentences within 60 s

All 36 ran the full 60 s without a proof. This is weak evidence. At least two of the 36 translations
are clearly contradictory:
- `(instance SocialRole Pasta)` makes a class into food, and SUMO's Physical and Abstract are disjoint.
- `(instance ConstrictorSnake ComputerLanguage)` makes a class into a language.

The prover did not find these in 60 s. A deliberately contradictory control,
`(and (instance Foo123 Human) (instance Foo123 FloweringPlant))`, took about 55-63 s to refute.
With full SUMO, 60 s is at the edge of what this setup can find. The default SInE budget of 2,000
missed even the control within 60 s. A budget of 200,000 (78k axioms) spends the 60 s on preprocessing.

| Sentence | Translation | Result |
|---|---|---|
| Your neck is between your head and your shoulders | possesses + between | no contradiction in 60 s |
| A youngster is a young person | (subclass HumanChild HumanYouth) | no contradiction in 60 s |
| A fish does not have a foot | not exists Fish possesses Foot | no contradiction in 60 s |
| Whales breathe air / Whales are mammals / Bacteria are organisms | correct | no contradiction in 60 s |
| Macaroni is a tube-shaped noodle | (instance SocialRole Pasta) ... | no contradiction in 60 s (should contradict) |
| Python is a programming language | (instance ConstrictorSnake ComputerLanguage) | no contradiction in 60 s (should contradict) |
| A dollar is a unit of currency | (subclass CurrencyMeasure UnitOfCurrency) | no contradiction in 60 s |
| ... 29 more | | no contradiction in 60 s |

### Problems found while setting up the check

1. **SUMO db997019 is inconsistent (Mixture/piece). Fix recommended, not applied.**
   With the 20k budget, every audit at first found the same KB-level contradiction, unrelated to the sentence:
   - Merge.kif:969: `(piece ?S1 ?S2)` implies `?S2` is in every class `?S1` is in.
   - Merge.kif:1276: every Mixture has two PureSubstance `piece`s.

   So every Mixture is also a PureSubstance, which Merge.kif:1116 `(disjoint PureSubstance Mixture)`
   forbids. Mixtures are easy to reach (PreparedFood, WaterSolution).

   **Fix:** use `part` instead of `piece` at Merge.kif:1284, 1285 and 1290. A pure component of a
   mixture is a part, not a "piece" (a chunk of the same stuff). The checks above used a scratch copy
   with this edit. The 2-hour runs did not find this because they used a 78k-axiom selection.
2. **nl2kif's `--check-consistency` checks against an almost empty KB.** `~/.nl2kif/sigma/SUMO.lmdb`
   holds 30 axioms, nl2kif's own data files and no SUMO. A first pass of the 36 sentences through
   `nl2kif --check-consistency --prover embedded --prover-timeout 60` finished in 85 s.
   Every sentence returned "no contradiction found", because each audit saturated against those 30
   axioms. Those results were discarded. `nl2kif sync-sigma` or `./start.sh` should rebuild that database.
3. **sigma-rs: concurrent audits exhaust LMDB reader slots.** Three parallel `sumo audit` runs on
   one database began failing with `MDB_READERS_FULL` after 13 runs. Each worker then got its own
   copy of the database.

## Bugs and limitations found (follow-ups)

- **nl2kif stops reading at the first line that is not valid UTF-8, with no error.** The summary
  reports the partial count as if it were complete. omcsraw.txt has 263 Windows-1252 lines, so the
  first full run translated only 48k of 574k. I re-decoded those lines as cp1252 to get the counts above.
- **nl2kif keeps calling the Anthropic API after a "credit balance too low" error.** It should stop after the first one.
- **nl2kif treats a leading "When" as a question,** even without a question mark (section 5 above).
- **Merge.kif Mixture/piece contradiction:** see "Problems found while setting up the check", item 1.


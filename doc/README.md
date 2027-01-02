# NL2KIF-rs Developer's Manual (LaTeX)

Build with `make`, or `pdflatex main && pdflatex main`. Needs a TeX Live (or MiKTeX) with
`tikz`, `fvextra`, `longtable`, `booktabs`, `newunicodechar`, `framed` and `xurl`.
`main.pdf` is the built manual.

| Path | Contents |
|---|---|
| `main.tex` | The document: title, contents, list of figures, the sections, Appendix A |
| `preamble.tex` | Packages, code-highlighting colours, Unicode characters |
| `sections/01-overview.tex` ... `10-extending.tex` | Sections 1-10 |
| `sections/11-appendix-java.tex` | Appendix A: differences from the Java implementation |
| `figures/*.mmd`, `figures/*.pdf` | UML class and state diagrams: Mermaid sources and their PDFs |
| `figures/timing-*.tex`, `figures/timing-lanes.tex` | UML timing diagrams in TikZ, and their macros |
| `render-figures.sh` | Re-renders the Mermaid PDFs (`make figures`; needs `mmdc` from @mermaid-js/mermaid-cli) |
| `design-decisions.md` | The design decisions behind nl2kif and nl2kif-rs, from the 2026-11-23 to 2026-12-06 development conversation |
| `problems20261207.txt` | 26 SUMO axioms (file:line) whose variables a validator flagged, with the variables and a verdict on each: intended universal, or a validator false positive (2026-12-07) |
| `report.md` | Evaluation on the OMCS (Open Mind Common Sense) sentences: coverage, why sentences fail, and SUMO contradiction checks (2026-12-07) |
| `report-clinical-cases.md` | Evaluation on clinical case-report sentences: what fails to translate, ranked, with fixes; its tests are `tests/clinical-tests.txt` |
| `baseline-20261228.md` | The baseline for the clinical-text fixes: the grammar from SUMO master of 2026-12-28, what the new SUMO changes by itself, the test numbers, and the reference set `tests/reference/reference.tsv` with `tools/reference.sh` |
| `phase1-20261228.md` | Phase 1 of the clinical-text fixes: readings with wrong argument types thrown out, SUMO's own names before WordNet's, multiword names read whole, no relation name as a plain argument; the regression tests and the reviewed reference-set changes |
| `phase2-20261228.md` | Phase 2 of the clinical-text fixes: "has F", "is ADJ", finding verbs, "lost N" and "takes DRUG" read as findings of a person, with the findings WordNet's links name; the regression results and the clinical tests |
| `phase3-20261228.md` | Phase 3 of the clinical-text fixes: findings ruled out ("no fever", "does not have", "denies", "not febrile", "afebrile", "negative for", "without") as the negation of the finding's formula |
| `phase4-20261228.md` | Phase 4 of the clinical-text fixes: lists of findings ("fever, cough and dyspnea"), stated, ruled out member by member, or joined with "or" |
| `phase5-20261228.md` | Phase 5 of the clinical-text fixes: modifiers read with findings ("presented with", "with", "but no", body sites, durations), and `translate --drop-modifiers`, which drops a modifier the lexicon lacks; its effect on the corpus |
| `phase6-20261229.md` | Phase 6 of the clinical-text fixes: attributive ages ("A 45-year-old man", "an eight-year-old", "a 15-day-old") as `age`, "male" and "female" as organisms with the attribute, and "She is a woman." narrowing the subject's class |
| `phase7-20261229.md` | Phase 7 of the clinical-text fixes: `translate --discourse`, which keeps one case's referents across its sentences ("the patient", "she", "her father", "There was no rash."), and kinship relations after a possessive |
| `phase8-20261229.md` | Phase 8 of the clinical-text fixes: typography folded to ASCII, numbers split from units, genitives ("the patient's neck"), findings stated through an examination, a culture, a part or a measurement of the patient, modifiers of findings, and a leading "When" as a condition |
| `phase9-20261229.md` | Phase 9 of the clinical-text fixes: the SUMO pull request of English names, merged duplicates, `PhysicalExamination` and `Epigastrium`, and its effect on the clinical tests; adjectives SUMO names as findings ("jaundiced") |
| `phase10-20261230.md` | Phase 10 of the clinical-text fixes: sumo-ddx reads case text through `translate --discourse`, and what it gained (nothing yet: under 3% of case sentences translate) |
| `grammar-20261230.md` | `sumo.grammar` rebuilt from SUMO master of 2026-12-30 (`00710765`, then `d46bc76b`), with SUMO PR 809's clinical names and PR 812's format strings: the clinical tests and the changed round trips |
| `phase11-20261231.md` | Phase 11 of the clinical-text fixes: why case sentences fail (long sentences; short rewritten ones read well), the findings case reports name that SUMO lacked (SUMO branch `feat/clinical-case-findings`), qualifiers and parts before a finding, and levels of a substance |
| `discourse-20270101.md` | `translate --discourse` keeps a case about its patient: possessives before plural nouns, head nouns WordNet also gives to persons, and a prior of 0 in `data/word-preferences.csv` to take a reading away |
| `pmc-sentences-20270101.md` | PMC case-report sentences: examinations with no owner given to the patient, list members and clauses dropped with `--drop-modifiers`, and the sentences read after dropping kept about the case's patient |
| `report-clinical-cases-sentences.tsv` | Every sentence of that evaluation with its result, issue tags and reason |

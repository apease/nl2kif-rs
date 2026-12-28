# nl2kif-rs design decisions

The design decisions behind nl2kif and nl2kif-rs, collected from the
development conversation of 2026-11-23 to 2026-12-06. nl2kif-rs is a
straight port of the Java nl2kif, so nearly all of its design was decided
while the Java version was being built.

## 1. Grammar: SUMO's English templates, run in reverse

- Each SUMO `format` template becomes a path through a word graph, compiled
  from templates such as `"%1 is %n a part of %2"`. Templates with the same
  opening words share their first steps. Each path ends at a state that
  records the relation, whether it is negated, and how many arguments it
  takes.
- `%n`, `%n{...}` and `%p{...}` give the negated and positive forms, and
  `%*{range}[delim]` handles lists. The grammar is saved as a tab-separated
  file that loads back byte for byte.
- The grammar is a weighted, word-driven, context-free "semantic grammar",
  parsed by a memoized top-down search over word spans: a chart parser that
  keeps up to 8 scored readings per span.
  - It is not LR, because it keeps ambiguity on purpose and ranks the
    readings.
  - It is not HPSG: there are no feature structures and no unification.
  - Appositions, kinship wording and modal frames are rewritten by regular
    expressions before parsing.
  - Each reading builds a discourse representation structure (DRS), which
    is turned into SUO-KIF only at the end.
- Its closest relative is Attempto Controlled English. The difference is
  that nl2kif's rules are not hand-written; they come from SUMO's own
  English generation.

## 2. Vocabulary and the knowledge base

- **Sources:** all `format` and `termFormat` statements from SUMO's
  top-level `.kif` files, except the `tiny*` test subsets. Argument types
  come from the type statements: `instance`, `subclass`, `subAttribute`,
  `domain`/`range` and their subclass forms, and `subrelation`.
- **WordNet:** the WordNet-to-SUMO mappings add about 123,000 noun phrases,
  plus verbs, adjectives and adverbs. A word's sense is chosen by WordNet
  frequency, but SUMO's type constraints win whenever they apply.
- **Project files:** extra wordings and terms go in
  `data/extra-formats.kif`, `extra-terms.kif`, `tense.kif` and
  `example.kif`, rather than changing SUMO.
- **No invented terms:** at first, unknown words became new CamelCase
  names. That was then ruled out: nl2kif must not invent terms from noun
  phrases, so any reading that uses a symbol SUMO does not define is
  dropped. Proper names are the exception, with `(names "..." X)`; so are
  terms declared in the project's own files.
- **Same files everywhere:** one function decides the list of `.kif` files.
  The grammar records those files with checksums, and sigma-rs's database
  is reloaded at startup whenever the two lists differ. `--development`
  switches to a separate grammar and database built from SUMO's
  `development/` files.

## 3. What the translations look like

- **Indefinites** become existentials: "a table" is
  `(exists (?T) (and (instance ?T Table) ...))`.
- **every/each/all** become an implication, with the variables left free at
  the top level and `forall` written out when the universal is nested.
  "no" becomes a negated existential, and "a few" a `Collection` with a
  cardinality.
- **Pronouns:** "I", "my", "you", "here" and "there" are treated as words
  that point at the speaker, listener or place.
- **Tense:** off by default (`--tense ignore`); `now` is relative to the
  constant `Now`, and `clock` to the current minute.
- **ProcessTypes sheet:** it restricts which case roles an event may take.
  Readings it does not allow are dropped, and the reason is logged.
- **Modals:**
  - "can" with no object gives `capability`; otherwise
    `(modalAttribute F Possibility)`.
  - "must" and "should" give `holdsObligation` for an agent, and
    `Obligation` otherwise.
  - "usually" and "often" give `Likely`; "rarely" and "infrequently" give
    `Unlikely`.
  - "want" gives `wants` before a noun and `desires` before a clause.
- **Adverbs** give `manner`. A device's state uses `DeviceOn`, not the
  position `On`.
- **SUMO's argument order wins over the wording.** For example,
  `(mother ?CHILD ?MOTHER)`. The child's `(instance ?JOHN Human)` is always
  included.
- **Named people** get `(instance X Human)` with `(names "..." X)`. Unknown
  capitalized words are read as names, and the program guesses what kind of
  thing each is.

## 4. Questions and reasoning

- Questions are kept as questions rather than simplified away. A
  preposition left at the end ("Where did John fly to?") takes the answer
  variable directly.
- Answers come from Vampire with `--question_answering answer_literal`, run
  by nl2kif on the TPTP that sigma-rs writes. An answer that is an unnamed
  object is described by its type.
- **Chat mode:**
  - A statement is asserted only if it passes sigma-rs's syntax and type
    checks.
  - It is then checked for contradictions in the background.
  - Pronouns are resolved against the discourse, using SUMO's types.

## 5. LLM fallback

- The grammar's answer is always the one that counts. An LLM is used only
  to rewrite a sentence the grammar cannot read into the restricted
  English, and the parser then checks every rewrite.
- The default model is a frontier model, used only once the user authorizes
  it at the first `start.sh` run; a local Ollama model is the fallback.
- With `--validate`, a translation that sigma-rs rejects also goes back to
  the LLM.

## 6. Tools and workflow

- **Scripts:**
  - `start.sh` sets up whatever is missing and starts the translator.
  - `build.sh` rebuilds only when the sources' checksums change.
  - `update.sh` applies the newest downloaded zip, builds it, and commits
    only after a successful build, with "(nl2kif-rs VERSION)" at the end of
    the commit message.
  - `wiki2kif.sh` turns a Simple English Wikipedia page into a `.kif` file.
    It reuses `start.sh`'s setup, with sigma-rs and the LLM on by default.
- **Records and progress:** there is a permanent transcript in
  `~/.nl2kif/transcript.txt`, saved in the test-file format so it doubles
  as a growing test suite, and a spinner with `--verbosity` 0 to 3.
- **Tests:** the test file has categories, alternative expected answers
  (`=>`), known-wrong answers (`!>`) and question-answer tests (`+` and
  `?>`). Translations are compared without regard to variable names or the
  order of conjuncts.
- **SigmaKEE settings:** sigma-rs runs with its own empty home folder, so
  it never reads a SigmaKEE `config.xml`.

## 7. The Rust port (2026-11-29 to 2026-11-30)

- **Goal:** output identical to the Java version, verified by comparing the
  two:
  - a byte-identical grammar file;
  - the same 220-problem status page (204 pass; an earlier count of 205 was
    corrected on 2026-12-06);
  - the same 2,340 template round trips;
  - identical readings, scores and rejections on 2,932 sentences.
- **`src/jre`** copies Java's behaviour to make that possible: hash maps
  that keep Java's ordering, Java's number formatting, a regular-expression
  engine and time handling.
- **No external crates:** only Rust's standard library, so it builds
  offline.
- **Speed:** a first port that was slower than Java on long runs was tuned
  using profiling (faster hashing, less copying) without changing the
  output.
- **Measured results:** start-up 2 ms against 60 ms, translation about 3.5
  times faster, about a fifth of the memory (see `PERFORMANCE.md`).
- **Deliberate differences:**
  - output is always UTF-8;
  - `Parser` has a new `-b` (batch) option;
  - a bad option value gets a one-line error instead of a Java exception.
- **Tests:** 160, ported one for one from the JUnit tests.
- **Manual (2026-12-06):** a LaTeX manual in `doc/`, mirroring the Java
  one. It adds a section on `src/jre`, an appendix mapping each Java class
  to its Rust module, and notes on which types can be shared between
  threads.

## Decisions that later evaluations put under strain

`doc/report-clinical-cases.md` found that a few of these decisions cost the
most on clinical text:

- WordNet senses can outrank SUMO's own names, so a SUMO `termFormat` does
  not always win.
- Argument types are mostly used for scoring, not to reject readings.
- "has" is not read by the type of its object (`attribute` for a condition,
  `experiencer` for a process).
- Noun-phrase coordination is not handled, as the README already notes.

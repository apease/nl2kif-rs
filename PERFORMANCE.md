# Performance: NL2KIF in Rust compared with the Java NL2KIF

The Rust NL2KIF gives the same output as the Java NL2KIF, byte for byte, on every
comparison below; this page is about how fast it gets there and how much memory it needs.
In short:

- **It starts at once.** A command that does no work takes 2 ms instead of the JVM's 60 ms,
  and a one-sentence translation (which loads the 12 MB grammar) takes 0.52 s instead of 1.22 s.
- **It is faster on every workload measured,** from 3.5 times as fast for a typical
  translate session of a few hundred sentences to 1.3 times as fast on the longest parsing
  run, where the Java JIT compiler has had half a minute to optimize the parser.
- **It uses a fifth of the memory when translating, with the JVM's default settings:**
  141 MB against about 750 MB for the same sentences, and a third of it to load or build the
  grammar. The JVM can be held to about 285 MB with a 200 MB heap, at the same speed; below
  160 MB of heap it spends most of its time collecting garbage.
- **It does the same work with half to a seventh of the CPU time,** because it runs on one
  thread, where the JVM also keeps a second core busy compiling and collecting.

## The measurements

Wall-clock time is the median of 5 runs (the parser batch: 2 runs); CPU time is user plus
system time over all threads; memory is the peak resident set (VmHWM). Each command is the
same for both programs, run from the program's own folder with the same `sumo.grammar`
(1,828 templates, 11,470 states, 162,285 term phrases, 58,115 typed terms), output thrown
away, and no language model or prover except where the mocks of `tools/` are named.

| Command | Java wall | Java CPU | Rust wall | Rust CPU | Speed-up (wall) | Speed-up (CPU) |
|---|---:|---:|---:|---:|---:|---:|
| Start and print the version (`--version`) | 0.06 s | 0.08 s | 0.002 s | 0.002 s | 35× | 47× |
| Load the grammar (`Grammar -s`) | 1.10 s | 2.03 s | 0.50 s | 0.49 s | 2.2× | 4.2× |
| `translate`, 1 sentence | 1.22 s | 2.24 s | 0.52 s | 0.50 s | 2.3× | 4.5× |
| `translate`, the 232 sentences of the test problems | 3.87 s | 7.29 s | 1.09 s | 1.10 s | 3.5× | 6.6× |
| `translate`, 1,160 sentences (the 232, five times) | 7.90 s | 14.95 s | 3.63 s | 3.73 s | 2.2× | 4.0× |
| `status`: the 220 test problems and the HTML page | 3.88 s | 7.49 s | 1.30 s | 1.29 s | 3.0× | 5.8× |
| `status` with the mock sigma-rs and Vampire (Python) | 5.69 s | 10.74 s | 3.07 s | 2.91 s | 1.9× | 3.7× |
| `selftest`: 2,340 template round trips | 10.61 s | 17.56 s | 6.10 s | 6.06 s | 1.7× | 2.9× |
| Parser batch: 2,932 sentences, each with two parsers | 28.44 s | 45.24 s | 21.42 s | 21.33 s | 1.3× | 2.1× |
| `build`: the grammar from SUMO's 73 files and WordNet | 3.89 s | 7.52 s | 2.26 s | 2.25 s | 1.7× | 3.3× |

| Command | Java peak memory | Rust peak memory | Rust / Java |
|---|---:|---:|---:|
| A process doing nothing for half a second (`Progress -s 0.5`) | 41 MB | 3.3 MB | 8% |
| Load the grammar | 384 MB | 133 MB | 35% |
| `translate`, 1 sentence | 389 MB | 136 MB | 35% |
| `translate`, 232 sentences | 744 MB | 141 MB | 19% |
| `translate`, 1,160 sentences | 769 MB | 143 MB | 19% |
| `status`, 220 test problems | 744 MB | 142 MB | 19% |
| `selftest`, 2,340 round trips | 755 MB | 137 MB | 18% |
| Parser batch, 5,864 parses | 783 MB | 164 MB | 21% |
| `build` from SUMO | 1,082 MB | 329 MB | 30% |

### Time per sentence, and the JIT compiler

Subtracting the time to start and load the grammar gives the cost of the sentences
themselves:

| Workload | Java | Rust |
|---|---:|---:|
| The first 231 sentences after the first (translate) | 11.5 ms each | 2.5 ms each |
| The next 928 sentences (translate, 1,160 run minus 232 run) | 4.3 ms each | 2.7 ms each |
| Template round trips (`selftest`) | 4.1 ms each | 2.4 ms each |
| Parser batch (5,864 parses, up to 10 readings each) | 4.7 ms each | 3.6 ms each |

The Rust program's cost per sentence is the same from the first sentence on. The Java
program's falls by a factor of almost three as the JIT compiler compiles the parser's hot
methods: its first few hundred sentences run at a quarter of the Rust program's speed, and
after that at about 60 to 75% of it. That is why the speed-up is largest for the sessions NL2KIF is
mostly used for (`start.sh`, `wiki2kif.sh` on one page, `status`, `chat`: a few to a few
hundred sentences) and smallest on long batch runs.

### Memory

The Rust program's memory is what the grammar and the parses need: 133 MB once the grammar
is loaded, and a few MB more while parsing. The JVM's default heap is a quarter of the
machine's memory, and its collector lets the heap grow towards that before it works hard,
so the Java program's footprint is mostly heap it could do without. Limiting the heap shows
how much it needs:

| Java heap limit (`-Xmx`, serial collector) | Peak memory | 232 sentences | 1,160 sentences |
|---|---:|---:|---:|
| default (1.9 GB on this machine) | 744 MB | 3.87 s | 7.90 s |
| 200 MB | 285 MB | 3.81 s | 8.20 s |
| 160 MB | 276 MB | 12.04 s | 43.90 s |
| 128 MB | 226 MB | 22.92 s | 104.57 s |

So a tuned JVM needs about twice the Rust program's memory, and the default one five times
as much.

### Building and distributing

| | Java | Rust |
|---|---|---|
| Compile from nothing | 3.3 s (`javac`) | 44 s (`cargo build --release`, with link-time optimization); 7.6 s for a debug build |
| What is run | 1.2 MB of classes, and a Java runtime (JDK 17 or later) | one 3.2 MB executable, no runtime |
| Sources (lines of code, without comments and blank lines) | 11,934 in 30 files | 19,903 in 44 files, of which 1,673 reproduce Java library behaviour (`src/jre/`) |

The release build is slower to compile because it optimizes the whole program at once;
`build.sh` and `start.sh` compile only when a source changed, and the first time.

## How the speed was found and kept

The first complete port was already faster than the Java program on short runs, but 15%
slower on the parser batch (32.3 s). A profile (Valgrind's callgrind) showed where the time
went: a quarter in the memory allocator, a seventh hashing strings with the standard
library's SipHash, and much of the rest in work that Java does once and the port repeated.
Four changes, each checked against the Java output, brought the batch to 21.4 s:

1. Lookup tables use the Fx hash (`src/jre/fxhash.rs`) instead of SipHash. Their
   iteration order is never output: the orders that are output come from the maps that
   reproduce Java's `HashMap` and `LinkedHashMap` orders (`src/jre/jmap.rs`).
2. Those Java-order maps keep each key's Java hash and cache their iteration order until
   an entry is added or removed, instead of hashing and sorting the keys on every pass.
3. Splitting on whitespace, which the tokenizer does for every phrase of the grammar and
   every sentence, no longer goes through the regular-expression engine.
4. The parser's token list is shared rather than copied for every template word it matches.

The port reproduces the Java program's behaviour where its results depend on it, and that
costs some speed: `HashMap` iteration order (by Java's `String.hashCode`), `String.format`'s
rounding of the shortest decimal digits, and `java.util.regex` matching (with a backtracking
matcher, as Java's). A port free to change the order of equal-scoring readings could be
faster still, but would no longer give the same output.

## Checking that the output is the same

`tools/compare.sh PATH/TO/JAVA/nl2kif` runs these comparisons (`tools/benchmark.py` the
measurements above):

| Comparison | Result |
|---|---|
| `build`: the grammar file from SUMO and the project's `.kif` files | byte-for-byte the same (12.5 MB) |
| `status` on the 220 test problems, with the mock sigma-rs and Vampire | the same page (204 pass), apart from the timings |
| `selftest`: 2,340 template round trips | the same 2,341 lines (2,287 pass) |
| Parser batch: 2,932 sentences, plain and with the ProcessTypes sheet and `--tense now` | the same 5,864 sets of readings, scores to 3 decimals, rejections and unknown words |
| `translate` of the 232 test sentences, with `-n 3 --tense now`, `--validate --check-consistency` (mock sigma-rs), `--kif-out`, and `--tense clock --named-individuals --strict` | the same standard output, standard error, log and `.kif` file |
| `translate` with the mock local LLM server (Ollama and OpenAI APIs) | the same rewrites, readings and log |
| `chat`: statements, questions, pronouns, `/facts`, `/drs`, `/retract`, `/timeout`, a contradiction found in the background | the same conversation and proof files, apart from the times in file names |
| The command line of every module (`nl2kif CLASS -h` and each option) | the same, except `Parser -h`, which lists the added `-b` (batch) option |

One difference is visible in a terminal: the Rust program writes UTF-8 whatever the
locale, where Java writes `?` for characters its default encoding lacks (a test sentence
with "203°F" comes out as "203?F" from Java without `-Dstdout.encoding=UTF-8`).

## The machine and settings

- 2 virtual CPUs (Intel Xeon, 2.30 GHz), 7.7 GB of memory, Linux.
- Java: OpenJDK 21.0.13, default settings (G1 collector, default heap), started with
  `java -cp build englishtokif.Main ...`; `JAVA_TOOL_OPTIONS` and `_JAVA_OPTIONS` cleared.
- Rust: rustc 1.97.0, `cargo build --release` (`opt-level = 3`, `lto = true`,
  `codegen-units = 1`), no dependencies.
- To repeat the measurements: `tools/benchmark.py --java PATH/TO/JAVA/nl2kif`, after
  `./build.sh` here and in the Java folder. The Java side of the parser batch is
  `tools/ParserBatch.java`, which writes the same format as `nl2kif Parser -b`.

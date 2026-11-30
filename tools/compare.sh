#!/usr/bin/env bash
# compare.sh: check that this Rust NL2KIF gives the same output as the Java NL2KIF.
#
# Usage: tools/compare.sh JAVA_DIR
#   JAVA_DIR   a Java NL2KIF folder, compiled (JAVA_DIR/build) and with its sumo.grammar
#
# Both programs run from the Java folder, on its sumo.grammar and data/, and the outputs are
# compared: the status page of the test problems (with the mock sigma-rs), the template round
# trips, translate with several sets of options (standard output, standard error, the log,
# the .kif output), chat with the mock sigma-rs, the simplifier with the mock LLM server,
# and the parser on the 2,932 sentences of tests/data/batch-sentences.txt. Each line says
# how many lines differ: 0 everywhere means the same output. Needs python3 for the mocks.
set -u
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
[ $# -ge 1 ] && [ -f "$1/build/englishtokif/Main.class" ] || { sed -n '2,12p' "$0" | sed 's/^# \{0,1\}//'; exit 2; }
cd "$1" || exit 2
R="$HERE/target/release/nl2kif"
[ -x "$R" ] || { echo "build the Rust program first: ./build.sh" >&2; exit 2; }
O="$(mktemp -d "${TMPDIR:-/tmp}/nl2kif-compare.XXXXXX")"
trap 'rm -rf "$O"' EXIT
unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS
export NL2KIF_HOME="$O/home"; mkdir -p "$NL2KIF_HOME" 
norm() { python3 -c '
import re,sys
t=open(sys.argv[1]).read()
t=re.sub(r"data-time=\"[^\"]*\"","",t); t=re.sub(r"width:\d+%","",t)
t=re.sub(r"\d+(\.\d+)? ?(ms|s)\b","T",t); t=re.sub(r"\d+ \w+ 2026, \d\d:\d\d","DATE",t)
print(t)' $1; }
java -cp build englishtokif.Main status sumo.grammar --sigma tools/mock_sigma.py -o $O/j.html >/dev/null 2>&1
"$R" status sumo.grammar --sigma tools/mock_sigma.py -o $O/r.html >/dev/null 2>&1
echo "status (mock sigma): $(grep -o 'data-status="PASS"' $O/r.html | wc -l) pass; differences: $(diff <(norm $O/j.html) <(norm $O/r.html) | wc -l)"
java -cp build englishtokif.Main selftest sumo.grammar > $O/j.self 2>/dev/null
"$R" selftest sumo.grammar > $O/r.self 2>/dev/null
echo "selftest: $(tail -n1 $O/r.self | cut -d, -f1); differences: $(diff $O/j.self $O/r.self | wc -l)"
grep -v '^\(#\|=>\|!>\|?>\|+ \)' tests/nl2kif-tests.txt | grep -v '^\s*$' > $O/sent.txt
run() { tag=$1; shift
  java -Dfile.encoding=UTF-8 -Dstdout.encoding=UTF-8 -cp build englishtokif.Main translate sumo.grammar --no-frontier --no-transcript --log $O/j$tag.log "${@//KIFOUT/$O/j.kif}" < $O/sent.txt > $O/j$tag.out 2>$O/j$tag.err
  "$R" translate sumo.grammar --no-frontier --no-transcript --log $O/r$tag.log "${@//KIFOUT/$O/r.kif}" < $O/sent.txt > $O/r$tag.out 2>$O/r$tag.err
  echo "translate $*: stdout $(diff $O/j$tag.out $O/r$tag.out | wc -l), log $(diff <(tail -n +2 $O/j$tag.log) <(tail -n +2 $O/r$tag.log) | wc -l), stderr $(diff <(grep -v 'loading grammar\|^Picked up' $O/j$tag.err | sed "s/j$tag/X/;s/j.kif/X/") <(sed "s/r$tag/X/;s/r.kif/X/" $O/r$tag.err) | wc -l) differing lines"; }
run A
run B -n 3 --tense now
run C -n 2 --validate --check-consistency --sigma tools/mock_sigma.py
run D --kif-out KIFOUT --source tests
echo "  .kif output: $(diff <(tail -n +2 $O/j.kif) <(tail -n +2 $O/r.kif) | wc -l) differing lines"
run E --tense clock --now 2026-11-25T16:23 --named-individuals --strict
# chat, with the mock sigma-rs: statements, questions, commands, pronouns, a contradiction
printf 'John owns a car.\nDoes John own a car?\nWho owns a car?\nHe is a man.\n/facts\n/drs\n/retract 1\n/facts\n/timeout 5\n/timeout\n/bogus\nDoes Mary own a car?\nKim is a man.\nKim is a woman.\n/quit\n' > $O/chat.in
for t in j r; do
  if [ $t = j ]; then P=(java -cp build englishtokif.Main); else P=("$R"); fi
  "${P[@]}" chat sumo.grammar --no-frontier --named-individuals --sigma tools/mock_sigma.py --sigma-db $O/chat$t/db --chat-dir $O/chat$t < $O/chat.in > $O/chat$t.out 2>$O/chat$t.err
done
echo "chat: stdout $(diff <(sed 's/chatj/X/g;s/-2026[0-9]*-[0-9]*/-T/g' $O/chatj.out) <(sed 's/chatr/X/g;s/-2026[0-9]*-[0-9]*/-T/g' $O/chatr.out) | wc -l) differing lines"
# the simplifier, with the mock local LLM server (Ollama's and OpenAI's APIs)
PORT=18$((RANDOM % 900 + 100)); python3 tools/mock_llm_server.py $PORT 2>/dev/null & MOCK=$!; sleep 1
grep -o '^  "[^"]*"' tools/mock_llm_server.py | sed 's/^  "//;s/"$//' > $O/llm.in
for kind in ollama openai; do
  java -cp build englishtokif.Main translate sumo.grammar --no-frontier --no-transcript --llm $kind:test --llm-url http://127.0.0.1:$PORT --log $O/lj.log < $O/llm.in > $O/lj.out 2>/dev/null
  "$R" translate sumo.grammar --no-frontier --no-transcript --llm $kind:test --llm-url http://127.0.0.1:$PORT --log $O/lr.log < $O/llm.in > $O/lr.out 2>/dev/null
  echo "simplifier ($kind): stdout $(diff $O/lj.out $O/lr.out | wc -l), log $(diff <(tail -n +2 $O/lj.log) <(tail -n +2 $O/lr.log) | wc -l) differing lines"
done
kill $MOCK
# the parser on 2,932 sentences, with and without the ProcessTypes sheet
mkdir -p $O/classes
javac -cp build -d $O/classes "$HERE/tools/ParserBatch.java"
java -cp build:$O/classes ParserBatch sumo.grammar data/ProcessTypes.csv "$HERE/tests/data/batch-sentences.txt" $O/pt-j.txt >/dev/null 2>&1
"$R" Parser -b sumo.grammar data/ProcessTypes.csv "$HERE/tests/data/batch-sentences.txt" $O/pt-r.txt >/dev/null 2>&1
echo "parser batch (2,932 sentences): $(diff $O/pt-j.txt $O/pt-r.txt | wc -l) differing lines"

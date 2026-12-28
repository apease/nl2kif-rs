#!/usr/bin/env bash
# tally.sh: translate a file of sentences and count what happened to them.
#
# Usage: tools/tally.sh [--grammar G] [--kif-out OUT.kif] [--tsv OUT.tsv] [--tests | --column N]
#                       FILE [TRANSLATE OPTION...]
#   FILE          one sentence per line (or "ORIGINAL<TAB>TEXT", as translate --kif-out reads)
#   --tests       FILE is a test file (tests/*-tests.txt): translate its test sentences
#   --column N    FILE is a TSV with a header line: translate column N of each row (e.g. 7 for
#                 doc/report-clinical-cases-sentences.tsv)
#   --grammar G   the grammar (default: sumo.grammar beside this folder)
#   --kif-out F   keep the translations (default: a temporary file)
#   --tsv F       also write one line per sentence: number, sentence, result (see below)
#   other options are passed to nl2kif translate (e.g. --tense now)
#
# The sentences are translated with nl2kif translate --kif-out, offline: --no-frontier,
# --no-transcript and --no-ask are always given, so no sentence leaves this computer.
# Printed: the number of sentences, how many translated, how many were questions, and
# the reasons the others failed, most frequent first ("not in the lexicon: WORD" is
# counted under "not in the lexicon", with the most frequent missing words listed).
#
# The TSV result is the translation, "QUESTION<TAB>formula" for a question, or
# "NONE<TAB>reason" for no translation. tools/reference.sh uses the same form.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GRAMMAR="$HERE/sumo.grammar"
KIF="" TSV="" FILE="" TESTS=0 COLUMN=""
EXTRA=()
while [ $# -gt 0 ]; do
  case "$1" in
    --grammar) GRAMMAR="$2"; shift ;;
    --kif-out) KIF="$2"; shift ;;
    --tsv) TSV="$2"; shift ;;
    --tests) TESTS=1 ;;
    --column) COLUMN="$2"; shift ;;
    -h|--help) sed -n '2,23p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) if [ -z "$FILE" ] && [ "${1#-}" = "$1" ]; then FILE="$1"; else EXTRA+=("$1"); fi ;;
  esac
  shift
done
[ -n "$FILE" ] && [ -f "$FILE" ] || { echo "tally.sh: give a file of sentences (see --help)" >&2; exit 2; }
NL2KIF="${NL2KIF:-$HERE/target/release/nl2kif}"
[ -x "$NL2KIF" ] || { echo "tally.sh: $NL2KIF not found: run ./build.sh" >&2; exit 2; }
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
[ -n "$KIF" ] || KIF="$WORK/out.kif"

if [ "$TESTS" = 1 ]; then      # the test sentences (and "& " context), not comments or expectations
  { grep -v '^#\|^=>\|^!>\|^?>\|^+ \|^[[:space:]]*$' "$FILE" || true; } | sed 's/^& //' > "$WORK/in.txt"
elif [ -n "$COLUMN" ]; then
  awk -F'\t' -v c="$COLUMN" 'NR > 1 && $c != "" { print $c }' "$FILE" > "$WORK/in.txt"
else
  cp "$FILE" "$WORK/in.txt"
fi
"$NL2KIF" translate "$GRAMMAR" --no-frontier --no-transcript --no-ask --log "$WORK/translation.log" \
  --kif-out "$KIF" ${EXTRA[@]+"${EXTRA[@]}"} < "$WORK/in.txt" > /dev/null 2> "$WORK/stderr" || {
  tail -n 5 "$WORK/stderr" >&2; echo "tally.sh: nl2kif translate failed" >&2; exit 1; }

"$HERE/tools/kif-out-tsv.sh" "$KIF" > "$WORK/out.tsv"
[ -z "$TSV" ] || cp "$WORK/out.tsv" "$TSV"

awk -F'\t' '
  { n++ }
  $3 == "QUESTION" { q++; next }
  $3 == "NONE" {
    reason = $4
    if (reason ~ /^not in the lexicon: /) {
      words = substr(reason, 21); reason = "not in the lexicon"
      m = split(words, ws, /, /); for (i = 1; i <= m; i++) missing[ws[i]]++
    }
    else if (reason ~ /^every word is in the lexicon, but/) reason = "every word known, but no pattern covers the sentence"
    else sub(/[:;].*/, "", reason)
    why[reason]++; none++; next
  }
  { ok++ }
  END {
    printf "sentences    %6d\n", n
    printf "translated   %6d  (%.1f%%)\n", ok, n ? 100 * ok / n : 0
    printf "questions    %6d\n", q
    printf "untranslated %6d\n", none
    for (r in why) printf "  %6d  %s\n", why[r], r | "sort -rn"
    close("sort -rn")
    if (length(missing) > 0) {
      print "most frequent words not in the lexicon:"
      for (w in missing) printf "  %6d  %s\n", missing[w], w | "sort -rn | head -n 15"
      close("sort -rn | head -n 15")
    }
  }' "$WORK/out.tsv"

#!/usr/bin/env bash
# reference.sh: record today's best translations, or list how a later build changes them.
#
# Usage: tools/reference.sh record|diff|make [--grammar G] [--dir DIR] [--out FILE]
#   record        write the reference set to DIR/reference.tsv
#   diff          translate the same sentences with this build and list every sentence whose
#                 best translation differs from the reference; exit status 1 if any does
#   make          write this build's translations to FILE (--out) without comparing
#   --grammar G   the grammar (default: sumo.grammar beside this folder)
#   --dir DIR     where the reference set is (default: tests/reference)
#   --out FILE    for diff, also keep this build's set in FILE
#
# The reference set is every sentence of tests/nl2kif-tests.txt and tests/temporal-tests.txt,
# the template round trips of selftest (with their own options, as nl2kif status runs them),
# and the sentences of tests/data/batch-sentences.txt (nl2kif translate, offline), each with
# its best reading. One line per sentence:
#   SET<TAB>GROUP<TAB>SENTENCE<TAB>RESULT
# SET is tests (the status baseline) or batch; GROUP is the test category, or the sentence's
# number in the batch file; RESULT is the formula, "(none)" or "(none) REASON", or
# "QUESTION formula". A sentence is matched by SET, GROUP, SENTENCE and how many times the
# same three came before it, so a set with repeated sentences is still compared one to one.
set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GRAMMAR="$HERE/sumo.grammar"
DIR="$HERE/tests/reference"
OUT=""
MODE="${1:-}"
case "$MODE" in record|diff|make) shift ;; -h|--help|"") sed -n '2,22p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
  *) echo "reference.sh: the first argument is record, diff or make (see --help)" >&2; exit 2 ;; esac
while [ $# -gt 0 ]; do
  case "$1" in
    --grammar) GRAMMAR="$2"; shift ;;
    --dir) DIR="$2"; shift ;;
    --out) OUT="$2"; shift ;;
    *) echo "reference.sh: unknown option $1" >&2; exit 2 ;;
  esac
  shift
done
NL2KIF="${NL2KIF:-$HERE/target/release/nl2kif}"
[ -x "$NL2KIF" ] || { echo "reference.sh: $NL2KIF not found: run ./build.sh" >&2; exit 2; }
[ "$MODE" != make ] || [ -n "$OUT" ] || { echo "reference.sh: make needs --out FILE" >&2; exit 2; }
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

# ---------------------------------------------------------------- this build's set
build_set() {   # out.tsv
  (cd "$HERE" && "$NL2KIF" status "$GRAMMAR" tests/nl2kif-tests.txt tests/temporal-tests.txt --selftest \
     -o "$WORK/status.html" --baseline "$WORK/tests.baseline") > "$WORK/status.log" 2>&1 || {
    tail -n 5 "$WORK/status.log" >&2; echo "reference.sh: nl2kif status failed" >&2; exit 1; }
  # a test is the sentence line before its "=>" line (the baseline gives one, the best reading)
  awk '
    /^## category: / { group = substr($0, 14); sentence = ""; next }
    /^#/ || /^$/ || /^\+ / || /^\?> / || /^!> / { next }
    /^=> / { if (sentence != "") { r = substr($0, 4); print "tests\t" group "\t" sentence "\t" r; sentence = "" } next }
    { sentence = $0 }' "$WORK/tests.baseline" > "$1"
  (cd "$HERE" && "$NL2KIF" translate "$GRAMMAR" --no-frontier --no-transcript --no-ask --log "$WORK/batch.log" \
     --kif-out "$WORK/batch.kif" < tests/data/batch-sentences.txt) > /dev/null 2> "$WORK/batch.err" || {
    tail -n 5 "$WORK/batch.err" >&2; echo "reference.sh: nl2kif translate failed" >&2; exit 1; }
  "$HERE/tools/kif-out-tsv.sh" "$WORK/batch.kif" | awk -F'\t' '
    $3 == "NONE" { print "batch\t" $1 "\t" $2 "\t(none) " $4; next }
    $3 == "QUESTION" { print "batch\t" $1 "\t" $2 "\tQUESTION " $4; next }
    { print "batch\t" $1 "\t" $2 "\t" $3 }' >> "$1"
}

build_set "$WORK/now.tsv"
case "$MODE" in
  record)
    mkdir -p "$DIR"
    cp "$WORK/now.tsv" "$DIR/reference.tsv"
    echo "reference set written to $DIR/reference.tsv ($(wc -l < "$DIR/reference.tsv" | tr -d ' ') sentences)"
    exit 0 ;;
  make)
    cp "$WORK/now.tsv" "$OUT"
    echo "translations written to $OUT ($(wc -l < "$OUT" | tr -d ' ') sentences)"
    exit 0 ;;
esac

[ -f "$DIR/reference.tsv" ] || { echo "reference.sh: no reference set at $DIR/reference.tsv (run record first)" >&2; exit 2; }
[ -z "$OUT" ] || cp "$WORK/now.tsv" "$OUT"
awk -F'\t' '
  function key(  k) { k = $1 "\t" $2 "\t" $3; return k "\t" (++seen[FILENAME, k]) }
  FNR == NR { k = key(); old[k] = $4; order[++n] = k; next }
  { k = key(); new[k] = $4; if (!(k in old)) added[++a] = k }
  END {
    for (i = 1; i <= n; i++) {
      k = order[i]; split(k, f, "\t")
      if (!(k in new)) { removed++; printf "REMOVED  [%s %s] %s\n  - %s\n", f[1], f[2], f[3], old[k]; continue }
      if (old[k] == new[k]) { same++; continue }
      o = old[k]; w = new[k]
      kind = (o ~ /^\(none\)/ && w !~ /^\(none\)/) ? "GAINED" : (o !~ /^\(none\)/ && w ~ /^\(none\)/) ? "LOST" : "CHANGED"
      if (kind == "CHANGED" && o ~ /^\(none\)/ && w ~ /^\(none\)/) kind = "REASON"
      count[kind]++
      printf "%-8s [%s %s] %s\n  - %s\n  + %s\n", kind, f[1], f[2], f[3], o, w
    }
    for (i = 1; i <= a; i++) { split(added[i], f, "\t"); printf "ADDED    [%s %s] %s\n  + %s\n", f[1], f[2], f[3], new[added[i]] }
    printf "\n%d sentences: %d unchanged, %d changed translations, %d gained, %d lost, %d other failure reasons, %d removed, %d added\n",
      n, same, count["CHANGED"], count["GAINED"], count["LOST"], count["REASON"], removed, a
    exit (count["CHANGED"] + count["GAINED"] + count["LOST"] + removed + a > 0)
  }' "$DIR/reference.tsv" "$WORK/now.tsv"

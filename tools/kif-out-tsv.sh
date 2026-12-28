#!/usr/bin/env bash
# kif-out-tsv.sh: one line per sentence of a translate --kif-out file.
#
# Usage: tools/kif-out-tsv.sh FILE.kif
#
# Each line is NUMBER<TAB>SENTENCE<TAB>RESULT, where RESULT is
#   the translation (several formulas are joined by a space),
#   QUESTION<TAB>formula   for a question (its reading, which is not asserted), or
#   NONE<TAB>reason        for a sentence with no translation.
set -euo pipefail
[ $# -eq 1 ] && [ -f "$1" ] || { echo "usage: tools/kif-out-tsv.sh FILE.kif" >&2; exit 2; }
awk '
  function flush() {
    if (num == "") return
    if (formula != "") result = formula
    else if (question != "") result = "QUESTION\t" question
    else result = "NONE\t" (reason == "" ? "(no reason given)" : reason)
    print num "\t" sentence "\t" result
    num = ""
  }
  /^; sentence [0-9]+: / {
    flush()
    line = substr($0, 12); i = index(line, ": ")
    num = substr(line, 1, i - 1); sentence = substr(line, i + 2)
    formula = question = reason = ""; in_question = 0
    next
  }
  num == "" { next }
  /^; no translation: / { if (reason == "") reason = substr($0, 19); next }
  /^; a question, not a statement/ { in_question = 1; next }
  in_question && /^; \(/ { question = question (question == "" ? "" : " ") substr($0, 3); next }
  /^;/ || /^$/ { next }
  { formula = formula (formula == "" ? "" : " ") $0 }
  END { flush() }' "$1"

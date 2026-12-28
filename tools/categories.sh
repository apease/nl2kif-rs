#!/usr/bin/env bash
# categories.sh: the "By category" table of an nl2kif status page, as text.
#
# Usage: tools/categories.sh STATUS.html
# Prints a line per category: tests, passing, ranked lower, wrong or none, and the name.
set -euo pipefail
[ $# -eq 1 ] && [ -f "$1" ] || { echo "usage: tools/categories.sh STATUS.html" >&2; exit 2; }
grep -o '<table class="cats">.*</table>' "$1" | sed 's#</tr>#\n#g' | sed -n 's#.*data-cat-link="\([^"]*\)".*</a></td><td class="num">\([0-9]*\)</td><td class="num">\([0-9]*\)</td><td class="num">\(<span class="muted">\)\{0,1\}\([0-9]*\)\(</span>\)\{0,1\}</td><td class="num">\(<span class="muted">\)\{0,1\}\([0-9]*\).*#\2\t\3\t\5\t\8\t\1#p' |
  awk -F'\t' 'BEGIN { printf "%5s %5s %6s %6s  %s\n", "tests", "pass", "lower", "wrong", "category" }
    { printf "%5d %5d %6d %6d  %s\n", $1, $2, $3, $4, $5; t += $1; p += $2; l += $3; w += $4 }
    END { printf "%5d %5d %6d %6d  %s\n", t, p, l, w, "total" }'

#!/usr/bin/env bash
# run-tests.sh: build NL2KIF and its tests, run every test, and report the results.
#
#   ./run-tests.sh                 run all the tests (a test file tests/MODULE.rs for each module
#                                  of src/, and the unit tests inside the sources)
#   ./run-tests.sh parser main_cmd run the tests of the named modules only
#   ./run-tests.sh -h              this help
#
# The tests are Rust tests (cargo test) that run the nl2kif program with each module's
# command-line options and check what it prints; they use the project's sumo.grammar, and the
# mock programs in tools/ (which need python3) in place of sigma-rs, Vampire and a language
# model. A line is printed for each test as it ends, then a table for each test file and the
# totals. The report is also written to target/test-report.txt. The exit status is 0 if every
# test passed, else 1.
set -u
export RUST_BACKTRACE=0
cd "$(dirname "$0")"

if [ "${1:-}" = "-h" ] || [ "${1:-}" = "--help" ]; then
  sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//'
  exit 0
fi

die() { echo "run-tests.sh: $*" >&2; exit 2; }

command -v cargo >/dev/null 2>&1 || die "no Rust toolchain (cargo) found: install it from https://rustup.rs"
command -v python3 >/dev/null 2>&1 || echo "warning: python3 not found: the tests that use the mock sigma-rs, Vampire and LLM servers will fail" >&2
[ -f sumo.grammar ] || die "sumo.grammar not found: build it first (./build.sh)"

# the modules of src/ (a folder module counts once), and the ones tested inside their own source
modules() {
  for f in src/*.rs src/*/mod.rs; do
    [ -f "$f" ] || continue
    m="${f#src/}"; m="${m%/mod.rs}"; m="${m%.rs}"
    [ "$m" = main ] || [ "$m" = lib ] || echo "$m"
  done | sort -u
}
in_source() { grep -rqs '#\[cfg(test)\]' "src/$1.rs" "src/$1/"; }

mkdir -p target
REPORT=target/test-report.txt
RAW=target/test-output.txt
ARGS=()
if [ $# -gt 0 ]; then
  for m in "$@"; do
    if [ -f "tests/$m.rs" ]; then ARGS+=(--test "$m")
    elif [ "$m" = unit ] || in_source "$m"; then ARGS+=(--bin nl2kif)
    else die "no tests for '$m' (the test files are tests/MODULE.rs)"; fi
  done
else
  ARGS=(--tests)
fi

echo "building nl2kif and its tests (cargo test --release) ..."
if ! cargo test --release --no-run "${ARGS[@]}" > target/test-build.log 2>&1; then
  tail -n 30 target/test-build.log
  die "the program or its tests do not compile (full output in target/test-build.log)"
fi

# run them: a line for each test as it ends
cargo test --release --no-fail-fast "${ARGS[@]}" -- --test-threads 4 2>&1 | tee "$RAW" | awk -v modules="$(modules | tr '\n' ' ')" -v selected="$*" '
  function flush() { if (suite != "") { order[++n] = suite } }
  /^ *Running / {
    flush()
    suite = $2; if (suite == "unittests") suite = "unit tests (" $3 ")"
    sub(/^tests\//, "", suite); sub(/\.rs$/, "", suite)
    next
  }
  /^test .* \.\.\. (ok|FAILED|ignored)/ {
    name = $2; result = $NF
    if (result == "ok") { pass[suite]++; printf "PASS  %-14s %s\n", suite, name }
    else if (result == "FAILED") { fail[suite]++; printf "FAIL  %-14s %s\n", suite, name; failed[++nf] = suite ": " name }
    else { ign[suite]++ }
    next
  }
  /^test result:/ { match($0, /finished in [0-9.]+s/); t = substr($0, RSTART + 12, RLENGTH - 13); secs[suite] = t; next }
  /^---- .* stdout ----$/ { capture = 1; detail = detail "\n" $0 "\n"; next }
  capture && /^(failures:|---- )/ { capture = ($0 ~ /^---- /); if (capture) detail = detail "\n" $0 "\n"; next }
  capture { detail = detail $0 "\n"; next }
  END {
    flush()
    print ""
    printf "%-30s %6s %6s %8s %9s\n", "Tests", "passed", "failed", "ignored", "seconds"
    tp = tf = ti = 0
    for (i = 1; i <= n; i++) {
      s = order[i]
      if (seen[s]++) continue
      printf "%-30s %6d %6d %8d %9s\n", s, pass[s], fail[s], ign[s], secs[s]
      tp += pass[s]; tf += fail[s]; ti += ign[s]; have[s] = 1
    }
    missing = 0
    if (selected == "") {
      split(modules, ms, " ")
      for (k in ms) if (!(ms[k] in have) && ms[k] != "") {
        cmd = "grep -rqs \"#\\[cfg(test)\\]\" src/" ms[k] ".rs src/" ms[k] "/"
        if (system(cmd) != 0) { printf "%-30s %6s %6s %8s %9s\n", ms[k], "-", "MISSING", "-", "-"; missing++ }
      }
    }
    printf "%-30s %6d %6d %8d\n", "TOTAL", tp, tf + missing, ti
    if (nf > 0) {
      print "\nFailures:"
      for (i = 1; i <= nf; i++) print "  " failed[i]
      print detail
    }
    if (missing > 0) print "\n" missing " module(s) of src/ have no tests (tests/MODULE.rs, or #[cfg(test)] unit tests in the source)"
    exit (tf + missing > 0)
  }' | tee "$REPORT"
CODES=("${PIPESTATUS[@]}")
STATUS=0
[ "${CODES[0]}" = 0 ] && [ "${CODES[2]}" = 0 ] || STATUS=1
echo "report written to $REPORT (cargo's full output: $RAW)"
exit "$STATUS"

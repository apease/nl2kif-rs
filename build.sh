#!/usr/bin/env bash
# build.sh: build NL2KIF (the Rust version).
#
# Usage: ./build.sh [OPTIONS]
#   (no options)     compile the Rust sources into target/release/nl2kif, if they changed since
#                    the last build
#   --force          compile even if nothing changed
#   --clean          remove target/ first
#   --grammar        also (re)build sumo.grammar from SUMO
#   --sumo DIR       the SUMO checkout to build the grammar from
#                    (default: $SUMO_DIR, else ~/.nl2kif/sumo, else ../sumo)
#   --development    include SUMO's development/ .kif files: builds sumo-dev.grammar (start.sh
#                    --development uses it, with a sigma-rs database of the same files)
#   --install DIR    also copy the nl2kif program to DIR (e.g. ~/.local/bin), to run it from anywhere
#   --test           also run the regression tests (tests/nl2kif-tests.txt -> status.html); the
#                    question-answer tests use the toy provers in tools/, so no sigma-rs is needed
#   --selftest       also run the template round trips (slower)
#   -h, --help       this help
# Environment: CARGO (default: cargo), CARGO_BUILD_JOBS, SUMO_DIR, NL2KIF_HOME.
#
# The grammar records the .kif files it was built from; it is rebuilt when they
# changed (a git pull in SUMO) or --development was switched, so NL2KIF and sigma-rs
# (which nl2kif loads from the same record) always have the same files.
# The build is current when target/.compiled holds the checksum of the sources
# (not their times: unzip keeps an archive's old file times). start.sh and
# wiki2kif.sh use the same stamp, so they skip compiling after ./build.sh.

set -euo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TARGET="$HERE/target"
NL2KIF="$TARGET/release/nl2kif"
GRAMMAR="$HERE/sumo.grammar"
NL2KIF_HOME="${NL2KIF_HOME:-$HOME/.nl2kif}"
CARGO="${CARGO:-cargo}"
RUST_MIN=82          # the oldest Rust (1.82) that compiles NL2KIF

if [ -t 1 ]; then B=$'\e[1m' G=$'\e[32m' R=$'\e[31m' Y=$'\e[33m' N=$'\e[0m'; else B="" G="" R="" Y="" N=""; fi
step() { echo "${B}==> $*${N}"; }
ok()   { echo "    ${G}✓${N} $*"; }
warn() { echo "    ${Y}warning:${N} $*" >&2; }
die()  { echo "${R}error:${N} $1" >&2; shift; for h in "$@"; do echo "  -> $h" >&2; done; exit 1; }
usage() { sed -n '2,22p' "$0" | sed 's/^# \{0,1\}//'; }

FORCE=0 CLEAN=0 DO_GRAMMAR=0 DO_TEST=0 DO_SELFTEST=0 SUMO_ARG="" DEVELOPMENT=0 INSTALL=""
while [ $# -gt 0 ]; do
  case "$1" in
    --force) FORCE=1 ;;
    --clean) CLEAN=1 ;;
    --grammar) DO_GRAMMAR=1 ;;
    --sumo) [ $# -ge 2 ] || die "--sumo needs a directory"; SUMO_ARG="$2"; DO_GRAMMAR=1; shift ;;
    --install) [ $# -ge 2 ] || die "--install needs a directory"; INSTALL="$2"; shift ;;
    --development) DEVELOPMENT=1 ;;
    --test) DO_TEST=1 ;;
    --selftest) DO_SELFTEST=1 ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown option $1" "see ./build.sh --help" ;;
  esac
  shift
done

# ---------------------------------------------------------------- the Rust toolchain
[ -x "$HOME/.cargo/bin/cargo" ] && case ":$PATH:" in *":$HOME/.cargo/bin:"*) ;; *) PATH="$HOME/.cargo/bin:$PATH" ;; esac
command -v "$CARGO" >/dev/null 2>&1 || die "no Rust toolchain (cargo) found: NL2KIF needs Rust 1.$RUST_MIN or later" \
  "install it with rustup: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   (no sudo needed)" \
  "or run ./start.sh, which offers to"
RV="$(rustc --version 2>/dev/null | sed -n 's/^rustc 1\.\([0-9]*\).*/\1/p' | head -n1)"
[ -n "$RV" ] && [ "$RV" -ge "$RUST_MIN" ] 2>/dev/null || die "rustc 1.${RV:-?} is too old: NL2KIF needs Rust 1.$RUST_MIN or later" \
  "update it: rustup update stable"
[ -f "$HERE/Cargo.toml" ] && [ -f "$HERE/src/main.rs" ] || die "no sources at $HERE/src" "run build.sh from the nl2kif-rs folder it is in"

# ---------------------------------------------------------------- compile
if [ "$CLEAN" = 1 ]; then
  step "Cleaning"
  rm -rf "$TARGET"
  ok "removed target/"
fi

step "Compiling NL2KIF"
sources_sum() { (cd "$HERE" && find src -name '*.rs' -o -name '*.txt' | LC_ALL=C sort | xargs cat Cargo.toml) | cksum | cut -d' ' -f1; }
SUM="$(sources_sum)"
COUNT="$(find "$HERE/src" -name '*.rs' | wc -l | tr -d ' ')"
if [ "$FORCE" = 0 ] && [ -x "$NL2KIF" ] && [ "$(cat "$TARGET/.compiled" 2>/dev/null)" = "$SUM" ]; then
  ok "up to date ($COUNT sources)"
else
  mkdir -p "$TARGET"
  rm -f "$TARGET/.compiled"
  if ! (cd "$HERE" && "$CARGO" build --release --offline) > "$TARGET/compile.log" 2>&1; then
    grep -v '^ *Compiling\|^ *Finished' "$TARGET/compile.log" | head -n 40 >&2
    die "compiling failed (full output in $TARGET/compile.log)"
  fi
  echo "$SUM" > "$TARGET/.compiled"
  ok "compiled $COUNT sources into target/release/nl2kif ($(du -h "$NL2KIF" | cut -f1))"
fi

# ---------------------------------------------------------------- grammar
DEV_ARG=()
if [ "$DEVELOPMENT" = 1 ]; then GRAMMAR="$HERE/sumo-dev.grammar"; DEV_ARG=(--development); fi
STALE=""
if [ "$DO_GRAMMAR" = 0 ] && [ -s "$GRAMMAR" ]; then
  STALE="$("$NL2KIF" kb-check "$GRAMMAR" ${DEV_ARG[@]+"${DEV_ARG[@]}"} 2>/dev/null | grep '^stale' || true)"
fi
if [ "$DO_GRAMMAR" = 1 ] || [ ! -s "$GRAMMAR" ] || [ -n "$STALE" ]; then
  step "Building the SUMO grammar$([ "$DEVELOPMENT" = 1 ] && echo " (with SUMO's development/ files)")"
  [ -n "$STALE" ] && { echo "    it is out of date:"; echo "$STALE" | head -n 5 | sed 's/^stale: /      /'; }
  SUMO_DIR="${SUMO_ARG:-${SUMO_DIR:-}}"
  for gr in "$GRAMMAR" "$HERE/sumo.grammar" "$HERE/sumo-dev.grammar"; do    # the checkout a grammar was built from
    [ -z "$SUMO_DIR" ] && [ -s "$gr" ] || continue
    dir="$(awk -F'\t' '$1=="KBOPTION" && $2=="sumodir" {print $3; exit}' "$gr" 2>/dev/null || true)"
    [ -n "$dir" ] && [ -f "$dir/Merge.kif" ] && SUMO_DIR="$dir"
  done
  if [ -z "$SUMO_DIR" ]; then
    for d in "$NL2KIF_HOME/sumo" "$HERE/../sumo" "$HOME/workspace/sumo"; do
      [ -f "$d/Merge.kif" ] && { SUMO_DIR="$d"; break; }
    done
  fi
  if [ -z "$SUMO_DIR" ] || [ ! -f "$SUMO_DIR/Merge.kif" ]; then
    msg="no SUMO checkout found${SUMO_DIR:+ at $SUMO_DIR}"
    if [ "$DO_GRAMMAR" = 1 ]; then
      die "$msg" "give one with --sumo DIR (git clone https://github.com/ontologyportal/sumo)" \
          "or run ./start.sh --setup-only, which clones it into ~/.nl2kif/sumo"
    fi
    warn "$msg, so $GRAMMAR (missing) was not built: use --sumo DIR, or ./start.sh --setup-only"
  else
    [ -d "$SUMO_DIR/WordNetMappings" ] || warn "$SUMO_DIR has no WordNetMappings directory: the grammar will lack WordNet's words"
    echo "    from $SUMO_DIR..."
    if "$NL2KIF" build "$GRAMMAR.tmp" "$SUMO_DIR" "$HERE/data/extra-formats.kif" \
         "$HERE/data/extra-terms.kif" "$HERE/data/tense.kif" "$HERE/data/example.kif" ${DEV_ARG[@]+"${DEV_ARG[@]}"} > "$TARGET/grammar.log" 2>&1; then
      mv "$GRAMMAR.tmp" "$GRAMMAR"
      ok "built $(basename "$GRAMMAR") ($(du -h "$GRAMMAR" | cut -f1))"
    else
      rm -f "$GRAMMAR.tmp"
      tail -n 12 "$TARGET/grammar.log" >&2
      die "building the grammar failed (full output in $TARGET/grammar.log)" \
          "if a .kif file failed to parse, update SUMO: git -C $SUMO_DIR pull"
    fi
  fi
fi

# ---------------------------------------------------------------- is the grammar older than SUMO?
# The checksums above catch .kif files changed on disk; these catch a grammar built before the
# checkout's last commit, and a checkout behind its upstream branch (as of its last fetch).
sumo_age_warnings() {
  local dir head_time grammar_time behind upstream
  [ -s "$GRAMMAR" ] || return 0
  dir="$(awk -F'\t' '$1=="KBOPTION" && $2=="sumodir" {print $3; exit}' "$GRAMMAR" 2>/dev/null || true)"
  [ -n "$dir" ] && git -C "$dir" rev-parse --git-dir >/dev/null 2>&1 || return 0
  head_time="$(git -C "$dir" log -1 --format=%ct 2>/dev/null || echo 0)"
  grammar_time="$(stat -c %Y "$GRAMMAR" 2>/dev/null || stat -f %m "$GRAMMAR" 2>/dev/null || echo 0)"
  if [ "$head_time" -gt "$grammar_time" ]; then
    warn "$(basename "$GRAMMAR") predates the last commit of its SUMO checkout $dir ($(git -C "$dir" log -1 --format='%h, %cd' --date=short)): rebuild it with ./build.sh --grammar"
  fi
  upstream="$(git -C "$dir" rev-parse --abbrev-ref --symbolic-full-name '@{u}' 2>/dev/null || true)"
  [ -n "$upstream" ] || upstream="$(git -C "$dir" rev-parse --verify -q origin/master >/dev/null && echo origin/master || true)"
  if [ -n "$upstream" ]; then
    behind="$(git -C "$dir" rev-list --count "HEAD..$upstream" 2>/dev/null || echo 0)"
    if [ "$behind" -gt 0 ]; then
      warn "the SUMO checkout $dir is $behind commits behind $upstream ($(git -C "$dir" log -1 --format='%cd' --date=short "$upstream")), so $(basename "$GRAMMAR") lacks them: update the checkout, then ./build.sh --grammar"
    fi
  fi
}
sumo_age_warnings

# ---------------------------------------------------------------- install
if [ -n "$INSTALL" ]; then
  step "Installing nl2kif into $INSTALL"
  mkdir -p "$INSTALL"
  cp "$NL2KIF" "$INSTALL/nl2kif.tmp" && mv -f "$INSTALL/nl2kif.tmp" "$INSTALL/nl2kif"
  ok "$INSTALL/nl2kif (give it the grammar's path: nl2kif translate $GRAMMAR ...)"
  case ":$PATH:" in *":$INSTALL:"*) ;; *) warn "$INSTALL is not on your PATH" ;; esac
fi

# ---------------------------------------------------------------- tests
run_status() {   # label, output page, arguments...
  local label="$1" page="$2"; shift 2
  [ -s "$GRAMMAR" ] || die "the tests need $GRAMMAR" "build it with ./build.sh --grammar"
  step "$label"
  local out="$TARGET/status.log"
  if ! (cd "$HERE" && "$NL2KIF" status "$GRAMMAR" "$@" -o "$page") > "$out" 2>&1; then
    tail -n 12 "$out" >&2
    die "the test run failed (full output in $out)"
  fi
  sed -n '/^status page written/,$p' "$out" | sed 's/^/    /'
}
if [ "$DO_TEST" = 1 ]; then
  TOYS=(--sigma "$HERE/tools/mock_sigma.py" --sigma-db "$TARGET/toy-sigma.lmdb" --vampire "$HERE/tools/mock_vampire.py" --prover-timeout 60)
  command -v python3 >/dev/null 2>&1 || { warn "no python3: the question-answer tests' answers are not checked"; TOYS=(); }
  rm -rf "$TARGET/toy-sigma.lmdb"
  run_status "Running the regression tests" "$HERE/status.html" "$HERE/tests/nl2kif-tests.txt" ${TOYS[@]+"${TOYS[@]}"}
fi
if [ "$DO_SELFTEST" = 1 ]; then
  run_status "Running the template round trips" "$HERE/selftest.html" --selftest
fi
echo "${B}done:${N} $("$NL2KIF" --version 2>/dev/null | grep '^nl2kif')"

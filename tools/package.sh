#!/usr/bin/env bash
# package.sh: make the release archive that install.sh downloads.
#
# Usage: tools/package.sh VERSION LABEL BINARY OUTDIR
#
# Writes OUTDIR/nl2kif-VERSION-LABEL.tar.gz (+ .sha256), holding the nl2kif
# BINARY, sumo.grammar and the data/ files beside it (where nl2kif looks for
# them), LICENSE, LICENSE.md and README.md. LABEL is darwin-arm64, darwin-x64
# or linux-x64-gnu. Run from the root of the repository; the release workflow
# runs it for each platform.
set -euo pipefail

die() { printf 'package.sh: %s\n' "$*" >&2; exit 1; }

[ $# -eq 4 ] || die "usage: package.sh VERSION LABEL BINARY OUTDIR"
version="$1" label="$2" binary="$3" out="$4"
[ -x "$binary" ] || die "no nl2kif binary at $binary"
[ -f sumo.grammar ] || die "no sumo.grammar: run from the root of the repository"

staging="nl2kif-${version}-${label}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/$staging" "$out"
cp "$binary" "$work/$staging/nl2kif"
chmod +x "$work/$staging/nl2kif"
cp sumo.grammar LICENSE LICENSE.md README.md "$work/$staging/"
cp -R data "$work/$staging/data"
tar -czf "$out/$staging.tar.gz" -C "$work" "$staging"
(
  cd "$out"
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$staging.tar.gz"; else shasum -a 256 "$staging.tar.gz"; fi
) > "$out/$staging.tar.gz.sha256"
printf '%s\n' "$out/$staging.tar.gz"

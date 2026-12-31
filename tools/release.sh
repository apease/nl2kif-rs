#!/usr/bin/env bash
# release.sh: publish an nl2kif-rs release that install.sh can install.
#
# Usage: tools/release.sh vYYYY.MM.DD
#
# Publishes the GitHub release (and its tag) at the current commit. Publishing
# starts .github/workflows/release.yml, which builds nl2kif for each platform,
# installs it with install.sh to check it, and attaches the archives. The
# grammar shipped is the committed sumo.grammar, so rebuild and commit it first
# if SUMO has changed (`nl2kif kb-check sumo.grammar` says whether it is current).
#
# Run from the root of the repository, on main, with nothing uncommitted and
# main pushed.
set -euo pipefail

die() { printf 'release.sh: %s\n' "$*" >&2; exit 1; }

tag="${1:-}"
[[ "$tag" =~ ^v[0-9]{4}\.[0-9]{2}\.[0-9]{2}(\.[0-9]+)?$ ]] || die "usage: release.sh vYYYY.MM.DD[.N]"
[ "$(git rev-parse --abbrev-ref HEAD)" = main ] || die "not on main"
[ -z "$(git status --porcelain --untracked-files=no)" ] || die "there are uncommitted changes"
git fetch -q origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || die "main is not the same as origin/main: push or pull first"
git ls-remote --exit-code --tags origin "refs/tags/$tag" >/dev/null && die "tag $tag exists"

grammar="$(git log -1 --format=%s -- sumo.grammar)"
gh release create "$tag" --target "$(git rev-parse HEAD)" --title "nl2kif $tag" --notes "Install on macOS or Linux:

    curl -fsSL https://raw.githubusercontent.com/apease/nl2kif-rs/main/install.sh | bash

Then:

    nl2kif translate GRAMMAR \"John walks to a store.\"

where GRAMMAR is the sumo.grammar the installer names. The grammar is the one committed at this release: ${grammar}."
git fetch -q --tags origin
printf 'released %s; the archives follow from .github/workflows/release.yml\n' "$tag"

#!/usr/bin/env bash
# install.sh: one-command installer for nl2kif, the English to SUO-KIF translator.
#
#   curl -fsSL https://raw.githubusercontent.com/apease/nl2kif-rs/main/install.sh | bash
#
# 1. Downloads the latest nl2kif-rs GitHub release for this computer (the nl2kif
#    program, the SUMO grammar sumo.grammar and the data/ files beside it) and
#    checks its SHA-256 sum.
# 2. Installs it in one folder (macOS: ~/Library/Application Support/nl2kif;
#    Linux: ~/.local/share/nl2kif). No administrator password is needed.
# 3. Puts the command `nl2kif` in ~/.local/bin, and adds that folder to PATH in
#    ~/.zshrc, ~/.bashrc and ~/.profile if it is not there yet. On macOS it signs
#    the program ad hoc for this Mac, which Apple Silicon requires.
#
# Running it again updates the installation. To remove it:
#   curl -fsSL https://raw.githubusercontent.com/apease/nl2kif-rs/main/install.sh | bash -s -- --uninstall
#
# Translating needs nothing else. Checking translations with sigma-rs, chat mode
# and the LLM simplifier need more; start.sh in a clone of the repository sets
# them up (see README.md).
#
# Env overrides:
#   NL2KIF_VERSION   a release tag to install, e.g. v2026.12.31 (default: the latest)
#   NL2KIF_PREFIX    the install folder
#   NL2KIF_BASE_URL  where the release files are (default: the GitHub release);
#                    for testing a release before it is published
#
# macOS (Apple Silicon and Intel) and Linux (x86_64, glibc) only.
set -euo pipefail

REPO="apease/nl2kif-rs"
BIN_DIR="$HOME/.local/bin"
MARKER="# Added by the nl2kif installer"

info() { printf '==> %s\n' "$*"; }
die()  { printf 'error: %s\n' "$*" >&2; exit 1; }

detect_label() {
  case "$(uname -s)/$(uname -m)" in
    Darwin/arm64|Darwin/aarch64) echo darwin-arm64 ;;
    Darwin/x86_64)               echo darwin-x64 ;;
    Linux/x86_64)                echo linux-x64-gnu ;;
    *) die "this installer supports macOS and Linux x86_64, not $(uname -s) $(uname -m); build from source instead (see README.md)" ;;
  esac
}

default_prefix() {
  if [ "$(uname -s)" = Darwin ]; then
    echo "$HOME/Library/Application Support/nl2kif"
  else
    echo "${XDG_DATA_HOME:-$HOME/.local/share}/nl2kif"
  fi
}

resolve_tag() {
  if [ -n "${NL2KIF_VERSION:-}" ]; then
    printf '%s\n' "$NL2KIF_VERSION"
    return
  fi
  local tag
  tag="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" \
    | grep -o '"tag_name": *"[^"]*"' | head -n1 | sed -E 's/.*"([^"]+)"$/\1/')" \
    || die "could not reach GitHub to find the latest release"
  [ -n "$tag" ] || die "no release found at https://github.com/$REPO/releases"
  printf '%s\n' "$tag"
}

# Point a shell startup file at ~/.local/bin, once.
add_path_line() {
  local rc="$1"
  [ -f "$rc" ] || [ "$rc" = "$HOME/.zshrc" ] || return 0
  grep -qF "$MARKER" "$rc" 2>/dev/null && return 0
  printf '\n%s\ncase ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) export PATH="$HOME/.local/bin:$PATH" ;; esac\n' "$MARKER" >> "$rc"
  info "Added ~/.local/bin to PATH in $rc"
}

uninstall() {
  local dest="${NL2KIF_PREFIX:-$(default_prefix)}"
  case "$dest" in */nl2kif) ;; *) die "NL2KIF_PREFIX must end in /nl2kif" ;; esac
  rm -f "$BIN_DIR/nl2kif"
  rm -rf "$dest"
  info "Removed $dest and $BIN_DIR/nl2kif (the PATH line in your shell files is harmless; delete it if you like)"
}

install() {
  local label tag version dest base archive stage
  label="$(detect_label)"
  tag="$(resolve_tag)"
  version="${tag#v}"
  dest="${NL2KIF_PREFIX:-$(default_prefix)}"
  case "$dest" in */nl2kif) ;; *) die "NL2KIF_PREFIX must end in /nl2kif" ;; esac
  base="${NL2KIF_BASE_URL:-https://github.com/$REPO/releases/download/$tag}"
  archive="nl2kif-${version}-${label}.tar.gz"

  TMP="$(mktemp -d)"
  trap 'rm -rf "$TMP"' EXIT
  info "Downloading $archive"
  curl -fsSL -o "$TMP/$archive" "$base/$archive" || die "download failed: $base/$archive"
  curl -fsSL -o "$TMP/$archive.sha256" "$base/$archive.sha256" || die "download failed: $base/$archive.sha256"
  (
    cd "$TMP"
    if command -v shasum >/dev/null 2>&1; then
      shasum -a 256 -c "$archive.sha256" >/dev/null
    else
      sha256sum -c "$archive.sha256" >/dev/null
    fi
  ) || die "$archive does not match its checksum: the download may be damaged; try again"

  tar -xzf "$TMP/$archive" -C "$TMP"
  stage="$TMP/nl2kif-${version}-${label}"
  [ -x "$stage/nl2kif" ] && [ -f "$stage/sumo.grammar" ] || die "$archive does not contain nl2kif and sumo.grammar"

  info "Installing in $dest"
  rm -rf "$dest"
  mkdir -p "$(dirname "$dest")"
  cp -R "$stage" "$dest"
  printf '%s\n' "$tag" > "$dest/VERSION"
  if [ "$(uname -s)" = Darwin ]; then
    xattr -dr com.apple.quarantine "$dest" 2>/dev/null || true
    codesign --force --sign - "$dest/nl2kif" >/dev/null 2>&1 \
      || die "could not sign nl2kif for this Mac (codesign failed)"
  fi
  mkdir -p "$BIN_DIR"
  ln -sf "$dest/nl2kif" "$BIN_DIR/nl2kif"
  case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *)
      add_path_line "$HOME/.zshrc"
      add_path_line "$HOME/.bashrc"
      add_path_line "$HOME/.profile"
      info "Open a new Terminal window for the nl2kif command to be found"
      ;;
  esac

  info "Installed nl2kif $version. Try:"
  printf '\n    nl2kif translate "%s" "John walks to a store."\n\n' "$dest/sumo.grammar"
}

# The whole download runs only once this script has arrived in full.
main() {
  case "${1:-}" in
    --uninstall) uninstall ;;
    "") install ;;
    *) die "unknown option $1 (the only option is --uninstall)" ;;
  esac
}

main "$@"

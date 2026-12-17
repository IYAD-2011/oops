#!/bin/sh
# Install oops from GitHub releases:
#   curl -fsSL https://raw.githubusercontent.com/IYAD-2011/oops/main/install.sh | sh
#
# Environment:
#   OOPS_VERSION      e.g. 0.1.0 (default: latest)
#   OOPS_INSTALL_DIR  where to put the binary (default: ~/.local/bin)
#   OOPS_REPO         GitHub repo, default IYAD-2011/oops
#   OOPS_BASE_URL     directory containing the release files (mirrors, testing)
set -eu

REPO="${OOPS_REPO:-IYAD-2011/oops}"
VERSION="${OOPS_VERSION:-latest}"
DEST="${OOPS_INSTALL_DIR:-$HOME/.local/bin}"

die() { printf 'oops-install: %s\n' "$*" >&2; exit 1; }

case "$(uname -s)" in
  Linux) os=linux ;;
  Darwin) os=darwin ;;
  *) die "unsupported OS: $(uname -s) (Linux and macOS only; try: cargo install oops-cli)" ;;
esac
case "$(uname -m)" in
  x86_64 | amd64) arch=x64 ;;
  aarch64 | arm64) arch=arm64 ;;
  *) die "unsupported CPU: $(uname -m)" ;;
esac

if [ -n "${OOPS_BASE_URL:-}" ]; then
  url="$OOPS_BASE_URL"
elif [ "$VERSION" = latest ]; then
  url="https://github.com/$REPO/releases/latest/download"
else
  url="https://github.com/$REPO/releases/download/v${VERSION#v}"
fi

fetch() { # fetch URL OUTFILE
  if command -v curl >/dev/null 2>&1; then curl -fsSL "$1" -o "$2"
  elif command -v wget >/dev/null 2>&1; then wget -q "$1" -O "$2"
  else die "need curl or wget"; fi
}

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d ' ' -f 1
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | cut -d ' ' -f 1
  else die "need sha256sum or shasum to verify the download"; fi
}

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT INT TERM
file="oops-$os-$arch.tar.gz"

printf 'Downloading %s ...\n' "$file"
fetch "$url/$file" "$tmp/$file" || die "download failed: $url/$file"
fetch "$url/$file.sha256" "$tmp/$file.sha256" || die "checksum download failed"

expected="$(cut -d ' ' -f 1 < "$tmp/$file.sha256")"
actual="$(sha256 "$tmp/$file")"
[ -n "$expected" ] && [ "$expected" = "$actual" ] || die "checksum mismatch (expected $expected, got $actual)"

tar -xzf "$tmp/$file" -C "$tmp"
mkdir -p "$DEST"
install -m 755 "$tmp/oops" "$DEST/oops"
printf 'Installed %s\n' "$DEST/oops"

case ":$PATH:" in
  *":$DEST:"*) ;;
  *) printf 'Note: %s is not on your PATH. Add this to your shell profile:\n  export PATH="%s:$PATH"\n' "$DEST" "$DEST" ;;
esac

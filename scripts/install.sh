#!/bin/sh
# Installs Skill Difference on macOS and Linux. Never uses sudo.
#
#   VERSION=v0.1.0      installs this version instead of the latest one
#   INSTALL_DIR=/path   installs here instead of ~/.local/bin
#   BASE_URL=...        downloads from here instead of GitHub, for testing
set -eu

REPOSITORY="https://github.com/MallankG/skill-difference"
BASE_URL="${BASE_URL:-$REPOSITORY/releases}"
VERSION="${VERSION:-latest}"
NAME="skill-difference"
FOLDER=""

fail() {
  echo "Error: $1" >&2
  exit 1
}

has() {
  command -v "$1" >/dev/null 2>&1
}

clean_up() {
  if [ -n "$FOLDER" ]; then
    rm -rf "$FOLDER"
  fi
}

# Prints the name GitHub gives to builds for this computer.
find_target() {
  system="$(uname -s)"
  processor="$(uname -m)"
  case "$system" in
    Darwin)
      # A terminal that runs under Rosetta says x86_64 on Apple chips.
      if [ "$processor" = "x86_64" ] && [ "$(sysctl -n hw.optional.arm64 2>/dev/null || true)" = "1" ]; then
        processor="arm64"
      fi
      ending="apple-darwin"
      ;;
    Linux) ending="unknown-linux-musl" ;;
    *) fail "There is no build for $system. On Windows, use scripts/install.ps1." ;;
  esac
  case "$processor" in
    x86_64 | amd64) echo "x86_64-$ending" ;;
    arm64 | aarch64) echo "aarch64-$ending" ;;
    *) fail "There is no build for the processor $processor. Build it with cargo instead: $REPOSITORY#install" ;;
  esac
}

download() {
  if has curl; then
    curl --fail --silent --show-error --location --retry 2 --output "$2" "$1"
  else
    wget --quiet --output-document="$2" "$1"
  fi || fail "Could not download $1"
}

fingerprint() {
  if has sha256sum; then
    sha256sum "$1" | cut -d ' ' -f 1
  else
    shasum -a 256 "$1" | cut -d ' ' -f 1
  fi
}

# Everything is in a function, so a download of this script that stops halfway
# runs nothing.
main() {
  has curl || has wget || fail "This needs curl or wget."
  has sha256sum || has shasum || fail "This needs sha256sum or shasum to check the download."
  has tar || fail "This needs tar."
  if [ -z "${INSTALL_DIR:-}" ]; then
    [ -n "${HOME:-}" ] || fail "HOME is not set. Choose a folder with INSTALL_DIR."
    INSTALL_DIR="$HOME/.local/bin"
  fi

  target="$(find_target)"
  archive="$NAME-$target.tar.gz"
  case "$VERSION" in
    latest) from="$BASE_URL/latest/download" ;;
    v*) from="$BASE_URL/download/$VERSION" ;;
    *) from="$BASE_URL/download/v$VERSION" ;;
  esac

  trap clean_up EXIT
  trap 'exit 1' HUP INT TERM
  FOLDER="$(mktemp -d)"

  echo "Downloading $archive ($VERSION)"
  download "$from/$archive" "$FOLDER/$archive"
  download "$from/SHA256SUMS" "$FOLDER/SHA256SUMS"

  expected="$(awk -v name="$archive" '$2 == name || $2 == "*" name { print $1; exit }' "$FOLDER/SHA256SUMS")"
  [ -n "$expected" ] || fail "SHA256SUMS does not name $archive. Nothing was installed."
  found="$(fingerprint "$FOLDER/$archive")"
  [ "$expected" = "$found" ] || fail "The download does not match its SHA-256 sum. Nothing was installed."

  tar -xzf "$FOLDER/$archive" -C "$FOLDER"
  program="$FOLDER/$NAME-$target/$NAME"
  [ -f "$program" ] || fail "The archive does not hold the program. Nothing was installed."
  chmod 755 "$program"
  "$program" --version >/dev/null || fail "The program does not run on this computer. Nothing was installed."

  # Copy first, then rename. The old program is replaced in one step, also
  # while it is running.
  mkdir -p "$INSTALL_DIR" || fail "Could not make the folder $INSTALL_DIR."
  new="$INSTALL_DIR/.$NAME.new.$$"
  if ! cp "$program" "$new" || ! mv -f "$new" "$INSTALL_DIR/$NAME"; then
    rm -f "$new"
    fail "Could not write to $INSTALL_DIR. Choose another folder with INSTALL_DIR."
  fi

  echo "Installed $("$INSTALL_DIR/$NAME" --version) in $INSTALL_DIR"
  case ":${PATH:-}:" in
    *":$INSTALL_DIR:"*) echo "Start it with: $NAME" ;;
    *)
      echo
      echo "$INSTALL_DIR is not in your PATH, the list of folders your terminal searches for programs."
      echo "Add this line to your shell's settings, such as ~/.zshrc or ~/.bashrc, then open a new terminal:"
      echo
      echo "  export PATH=\"$INSTALL_DIR:\$PATH\""
      ;;
  esac
}

main

#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROFILE="${1:-release}"

if [[ "$PROFILE" == "release" ]]; then
  CARGO_ARGS=(--release)
  OUT_DIR="$ROOT_DIR/target/release"
elif [[ "$PROFILE" == "debug" ]]; then
  CARGO_ARGS=()
  OUT_DIR="$ROOT_DIR/target/debug"
else
  echo "Usage: $0 [release|debug]" >&2
  exit 1
fi

cd "$ROOT_DIR"
cargo build -p nvim_core "${CARGO_ARGS[@]}"

OS="$(uname -s)"
case "$OS" in
  Darwin)
    SRC="$OUT_DIR/libnvim_core.dylib"
    ;;
  Linux)
    SRC="$OUT_DIR/libnvim_core.so"
    ;;
  *)
    echo "Unsupported OS for build.sh: $OS (use scripts/build.bat on Windows)" >&2
    exit 1
    ;;
esac

if [[ ! -f "$SRC" ]]; then
  echo "Build artifact not found: $SRC" >&2
  exit 1
fi

mkdir -p "$ROOT_DIR/lua"
# Remove before copying to avoid macOS arm64 code-signature cache SIGKILL (137)
# when overwriting a previously dlopen'd .so in place.
DEST="$ROOT_DIR/lua/nvim_core.so"
TMP_DEST="$DEST.tmp.$$"
cp "$SRC" "$TMP_DEST"
mv -f "$TMP_DEST" "$DEST"
echo "Installed $DEST"

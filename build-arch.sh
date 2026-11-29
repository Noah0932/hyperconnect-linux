#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ARCH_DIR="$DIR/packaging/arch"
RAW_ARCH="${TARGET_ARCH:-$(uname -m)}"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch)
      RAW_ARCH="$2"
      shift 2
      ;;
    --arch=*)
      RAW_ARCH="${1#*=}"
      shift
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

case "$RAW_ARCH" in
  x86_64|amd64|x64)
    ARCH_PKG="x86_64"
    ELF_EXPECT="x86-64"
    APP_SRC="${APP_SRC:-$DIR/HyperConnect_AI}"
    ;;
  aarch64|arm64)
    ARCH_PKG="aarch64"
    ELF_EXPECT="ARM aarch64"
    APP_SRC="${APP_SRC:-$DIR/HyperConnect_AI-arm64}"
    ;;
  *)
    echo "Unsupported architecture: $RAW_ARCH" >&2
    exit 1
    ;;
esac

PKG_NAME="hyperconnect-ai-2.0.5.610-1-${ARCH_PKG}.pkg.tar.zst"

if [[ ! -d "$APP_SRC" || ! -x "$APP_SRC/hyperConnect" ]]; then
  echo "Error: $APP_SRC/hyperConnect not found." >&2
  if [[ "$ARCH_PKG" == "aarch64" ]]; then
    echo "Hint: run ./prepare-arm64.sh first to generate $DIR/HyperConnect_AI-arm64." >&2
  fi
  exit 1
fi

if ! file "$APP_SRC/hyperConnect" | grep -q "$ELF_EXPECT"; then
  echo "Error: $APP_SRC/hyperConnect does not match target arch ($ELF_EXPECT):" >&2
  file "$APP_SRC/hyperConnect" >&2
  exit 1
fi

if ! command -v makepkg >/dev/null 2>&1; then
  echo "Error: makepkg not found. Install 'makepkg' or build directly on Arch Linux." >&2
  exit 1
fi

STAGE="$(mktemp -d /tmp/hyperconnect-arch.XXXXXX)"
trap 'rm -rf "$STAGE"' EXIT

cp -f "$ARCH_DIR/PKGBUILD" "$STAGE/PKGBUILD"

echo "[1/2] Building Arch Linux package (${PKG_NAME})..."
(
  cd "$STAGE"
  CARCH="$ARCH_PKG" \
  HYPERCONNECT_LOCAL_DIR="$DIR" \
  HYPERCONNECT_APP_SRC="$APP_SRC" \
  PKGDEST="$DIR" \
  PKGEXT=".pkg.tar.zst" \
  makepkg -f --nodeps --skipinteg --noconfirm
)

echo "[2/2] Arch package created:"
ls -lh "$DIR/$PKG_NAME"

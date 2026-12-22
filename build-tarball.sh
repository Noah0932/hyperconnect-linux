#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# Include the Linux rebuild number so previous release assets stay immutable.
PKG_VER="2.0.5.610-2"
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
    TAR_ARCH="linux-x64"
    ELF_EXPECT="x86-64"
    APP_SRC="${APP_SRC:-$DIR/HyperConnect_AI}"
    ;;
  aarch64|arm64)
    TAR_ARCH="linux-arm64"
    ELF_EXPECT="ARM aarch64"
    APP_SRC="${APP_SRC:-$DIR/HyperConnect_AI-arm64}"
    ;;
  *)
    echo "Unsupported architecture: $RAW_ARCH" >&2
    exit 1
    ;;
esac

BUNDLE_DIR="hyperconnect-ai-${PKG_VER}-${TAR_ARCH}"
TAR_NAME="${BUNDLE_DIR}.tar.gz"

if [[ ! -d "$APP_SRC" || ! -x "$APP_SRC/hyperConnect" ]]; then
  echo "Error: $APP_SRC/hyperConnect not found." >&2
  if [[ "$TAR_ARCH" == "linux-arm64" ]]; then
    echo "Hint: run ./prepare-arm64.sh first to generate $DIR/HyperConnect_AI-arm64." >&2
  fi
  exit 1
fi

if ! file "$APP_SRC/hyperConnect" | grep -q "$ELF_EXPECT"; then
  echo "Error: $APP_SRC/hyperConnect does not match target arch ($ELF_EXPECT):" >&2
  file "$APP_SRC/hyperConnect" >&2
  exit 1
fi

STAGE="$(mktemp -d /tmp/hyperconnect-tar.XXXXXX)"
trap 'rm -rf "$STAGE"' EXIT

echo "[1/2] Staging portable tarball (${TAR_ARCH})..."
mkdir -p "$STAGE/$BUNDLE_DIR"
cp -a "$APP_SRC" "$STAGE/$BUNDLE_DIR/HyperConnect_AI"
python3 "$DIR/tools/patch-linux-tray.py" "$STAGE/$BUNDLE_DIR/HyperConnect_AI/resources/app.asar"
cp -f "$DIR/launch.sh" "$DIR/install-desktop.sh" "$STAGE/$BUNDLE_DIR/"
for doc in README.md USAGE.md LICENSE; do
  if [[ -f "$DIR/$doc" ]]; then
    cp -f "$DIR/$doc" "$STAGE/$BUNDLE_DIR/"
  fi
done
chmod +x "$STAGE/$BUNDLE_DIR/launch.sh" "$STAGE/$BUNDLE_DIR/install-desktop.sh"

echo "[2/2] Compressing ${TAR_NAME}..."
# Keep the AUR source checksum stable when the same inputs are repacked.
tar --sort=name --mtime="@${SOURCE_DATE_EPOCH:-0}" --mode='u+rwX,go+rX,go-w' \
    --owner=0 --group=0 --numeric-owner \
    -C "$STAGE" -cf - "$BUNDLE_DIR" | gzip -n > "$DIR/$TAR_NAME"

ls -lh "$DIR/$TAR_NAME"

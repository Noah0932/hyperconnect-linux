#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
SRC_X64="$DIR/HyperConnect_AI"
OUT_ARM64="${APP_SRC_ARM64:-$DIR/HyperConnect_AI-arm64}"
CACHE="$DIR/.build-cache/arm64"
ELECTRON_VER="40.2.1"
BSQLITE_VER="12.11.1"
KEYTAR_VER="7.9.0"
SHARP_VER="0.34.5"
SHARP_VIPS_VER="1.2.4"
PPTX_SHARP_VER="0.34.5"
PPTX_SHARP_VIPS_VER="1.2.4"
RG_VER="16.0.0"

if [[ ! -d "$SRC_X64/resources" ]]; then
  echo "Error: $SRC_X64/resources not found (x86_64 base app resources required)." >&2
  exit 1
fi

for cmd in curl tar unzip npx node python3; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "Error: required tool '$cmd' not found." >&2
    exit 1
  fi
done

mkdir -p "$CACHE"

fetch() {
  local dest="$1"
  shift
  if [[ -f "$dest" ]]; then
    return 0
  fi
  for url in "$@"; do
    echo "[fetch] $url"
    if curl -fL --connect-timeout 15 --speed-time 15 --speed-limit 1024 --retry 3 --retry-delay 2 --retry-all-errors -o "${dest}.part" "$url"; then
      mv -f "${dest}.part" "$dest"
      return 0
    fi
    rm -f "${dest}.part"
  done
  echo "Error: failed to download $(basename "$dest") from all mirrors" >&2
  return 1
}

COMPAT_ROOT="${COMPAT_OUT_ROOT:-$DIR/.build-cache/compat}"
COMPAT_DAEMON_ARM64="${COMPAT_DAEMON_ARM64:-$COMPAT_ROOT/arm64/mi-continuity-linux}"
COMPAT_BSQLITE_ARM64="${COMPAT_BSQLITE_ARM64:-$COMPAT_ROOT/arm64/better_sqlite3.node}"

echo "[1/6] Building mi-continuity-linux for aarch64..."
if [[ -f "$COMPAT_DAEMON_ARM64" ]]; then
  echo "Using prebuilt glibc-compat ARM64 daemon: $COMPAT_DAEMON_ARM64"
  ARM64_DAEMON="$COMPAT_DAEMON_ARM64"
else
  (
    cd "$DIR/continuity-runtime-linux"
    if [[ "$(uname -m)" == "aarch64" || "$(uname -m)" == "arm64" ]]; then
      CARGO_HTTP_PROXY="" cargo build --release
      ARM64_BIN="$DIR/continuity-runtime-linux/target/release/mi-continuity-linux"
    else
      if ! command -v aarch64-linux-gnu-gcc >/dev/null 2>&1; then
        echo "Error: aarch64-linux-gnu-gcc not found. Install gcc-aarch64-linux-gnu libc6-dev-arm64-cross." >&2
        exit 1
      fi
      rustup target add aarch64-unknown-linux-gnu >/dev/null 2>&1 || true
      env -u CFLAGS -u CXXFLAGS -u CPPFLAGS -u LDFLAGS \
      CARGO_HTTP_PROXY="" \
      CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
      CXX_aarch64_unknown_linux_gnu=aarch64-linux-gnu-g++ \
      AR_aarch64_unknown_linux_gnu=aarch64-linux-gnu-ar \
      CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
      cargo build --release --target aarch64-unknown-linux-gnu
      ARM64_BIN="$DIR/continuity-runtime-linux/target/aarch64-unknown-linux-gnu/release/mi-continuity-linux"
    fi
    test -f "$ARM64_BIN"
  )

  if [[ "$(uname -m)" == "aarch64" || "$(uname -m)" == "arm64" ]]; then
    ARM64_DAEMON="$DIR/continuity-runtime-linux/target/release/mi-continuity-linux"
  else
    ARM64_DAEMON="$DIR/continuity-runtime-linux/target/aarch64-unknown-linux-gnu/release/mi-continuity-linux"
  fi
fi

echo "[2/6] Downloading ARM64 Electron & native addons..."
ELECTRON_ZIP="$CACHE/electron-v${ELECTRON_VER}-linux-arm64.zip"
BSQLITE_TGZ="$CACHE/better-sqlite3-v${BSQLITE_VER}-electron-v143-linux-arm64.tar.gz"
KEYTAR_TGZ="$CACHE/keytar-v${KEYTAR_VER}-napi-v3-linux-arm64.tar.gz"
SHARP_TGZ="$CACHE/sharp-linux-arm64-${SHARP_VER}.tgz"
SHARP_VIPS_TGZ="$CACHE/sharp-libvips-linux-arm64-${SHARP_VIPS_VER}.tgz"
PPTX_SHARP_TGZ="$CACHE/sharp-linux-arm64-${PPTX_SHARP_VER}.tgz"
PPTX_SHARP_VIPS_TGZ="$CACHE/sharp-libvips-linux-arm64-${PPTX_SHARP_VIPS_VER}.tgz"
RG_TGZ="$CACHE/ripgrep-linux-arm64-1.18.0.tgz"

fetch "$ELECTRON_ZIP" \
  "https://cdn.npmmirror.com/binaries/electron/${ELECTRON_VER}/electron-v${ELECTRON_VER}-linux-arm64.zip" \
  "https://github.com/electron/electron/releases/download/v${ELECTRON_VER}/electron-v${ELECTRON_VER}-linux-arm64.zip"
if [[ ! -f "$COMPAT_BSQLITE_ARM64" ]]; then
  fetch "$BSQLITE_TGZ" \
    "https://cdn.npmmirror.com/binaries/better-sqlite3/v${BSQLITE_VER}/better-sqlite3-v${BSQLITE_VER}-electron-v143-linux-arm64.tar.gz" \
    "https://github.com/WiseLibs/better-sqlite3/releases/download/v${BSQLITE_VER}/better-sqlite3-v${BSQLITE_VER}-electron-v143-linux-arm64.tar.gz"
fi
fetch "$KEYTAR_TGZ" \
  "https://cdn.npmmirror.com/binaries/keytar/v${KEYTAR_VER}/keytar-v${KEYTAR_VER}-napi-v3-linux-arm64.tar.gz" \
  "https://github.com/atom/node-keytar/releases/download/v${KEYTAR_VER}/keytar-v${KEYTAR_VER}-napi-v3-linux-arm64.tar.gz"
fetch "$SHARP_TGZ" \
  "https://registry.npmmirror.com/@img/sharp-linux-arm64/-/sharp-linux-arm64-${SHARP_VER}.tgz" \
  "https://registry.npmjs.org/@img/sharp-linux-arm64/-/sharp-linux-arm64-${SHARP_VER}.tgz"
fetch "$SHARP_VIPS_TGZ" \
  "https://registry.npmmirror.com/@img/sharp-libvips-linux-arm64/-/sharp-libvips-linux-arm64-${SHARP_VIPS_VER}.tgz" \
  "https://registry.npmjs.org/@img/sharp-libvips-linux-arm64/-/sharp-libvips-linux-arm64-${SHARP_VIPS_VER}.tgz"
fetch "$PPTX_SHARP_TGZ" \
  "https://registry.npmmirror.com/@img/sharp-linux-arm64/-/sharp-linux-arm64-${PPTX_SHARP_VER}.tgz" \
  "https://registry.npmjs.org/@img/sharp-linux-arm64/-/sharp-linux-arm64-${PPTX_SHARP_VER}.tgz"
fetch "$PPTX_SHARP_VIPS_TGZ" \
  "https://registry.npmmirror.com/@img/sharp-libvips-linux-arm64/-/sharp-libvips-linux-arm64-${PPTX_SHARP_VIPS_VER}.tgz" \
  "https://registry.npmjs.org/@img/sharp-libvips-linux-arm64/-/sharp-libvips-linux-arm64-${PPTX_SHARP_VIPS_VER}.tgz"
fetch "$RG_TGZ" \
  "https://registry.npmmirror.com/@vscode/ripgrep-linux-arm64/-/ripgrep-linux-arm64-1.18.0.tgz" \
  "https://registry.npmjs.org/@vscode/ripgrep-linux-arm64/-/ripgrep-linux-arm64-1.18.0.tgz"

echo "[3/6] Assembling Electron ARM64 runtime in $OUT_ARM64..."
STAGE="$(mktemp -d /tmp/hyperconnect-arm64-stage.XXXXXX)"
trap 'rm -rf "$STAGE"' EXIT

rm -rf "$OUT_ARM64"
mkdir -p "$OUT_ARM64"
unzip -q "$ELECTRON_ZIP" -d "$OUT_ARM64"
mv -f "$OUT_ARM64/electron" "$OUT_ARM64/hyperConnect"
chmod 0755 "$OUT_ARM64/hyperConnect"

rm -rf "$OUT_ARM64/resources/default_app.asar"
cp -a "$SRC_X64/resources/." "$OUT_ARM64/resources/"
cp -f "$SRC_X64/Channel.ini" "$OUT_ARM64/Channel.ini" 2>/dev/null || true

echo "[4/6] Updating app.asar & native Node addons for ARM64..."
ASAR_WORK="$STAGE/app"
npx --yes asar extract "$OUT_ARM64/resources/app.asar" "$ASAR_WORK"

mkdir -p "$STAGE/bsqlite" "$STAGE/keytar" "$STAGE/rg" \
         "$STAGE/sharp_main" "$STAGE/vips_main" \
         "$STAGE/sharp_pptx" "$STAGE/vips_pptx"

tar -xzf "$KEYTAR_TGZ" -C "$STAGE/keytar"
tar -xzf "$RG_TGZ" -C "$STAGE/rg"
tar -xzf "$SHARP_TGZ" -C "$STAGE/sharp_main"
tar -xzf "$SHARP_VIPS_TGZ" -C "$STAGE/vips_main"
tar -xzf "$PPTX_SHARP_TGZ" -C "$STAGE/sharp_pptx"
tar -xzf "$PPTX_SHARP_VIPS_TGZ" -C "$STAGE/vips_pptx"

if [[ -f "$COMPAT_BSQLITE_ARM64" ]]; then
  echo "Using prebuilt glibc-compat ARM64 better_sqlite3.node: $COMPAT_BSQLITE_ARM64"
  BSQLITE_NODE="$COMPAT_BSQLITE_ARM64"
else
  tar -xzf "$BSQLITE_TGZ" -C "$STAGE/bsqlite"
  BSQLITE_NODE="$(find "$STAGE/bsqlite" -name "better_sqlite3.node" | head -n1)"
fi
KEYTAR_NODE="$(find "$STAGE/keytar" -name "keytar.node" | head -n1)"
RG_BIN="$(find "$STAGE/rg" -type f -name "rg" | head -n1)"

cp -f "$BSQLITE_NODE" "$ASAR_WORK/node_modules/better-sqlite3/build/Release/better_sqlite3.node"
cp -f "$KEYTAR_NODE" "$ASAR_WORK/node_modules/keytar/build/Release/keytar.node"

rm -rf "$ASAR_WORK/node_modules/@img/sharp-linux-x64" \
       "$ASAR_WORK/node_modules/@img/sharp-libvips-linux-x64"
cp -a "$STAGE/sharp_main/package" "$ASAR_WORK/node_modules/@img/sharp-linux-arm64"
cp -a "$STAGE/vips_main/package" "$ASAR_WORK/node_modules/@img/sharp-libvips-linux-arm64"

rm -rf "$ASAR_WORK/dist-electron/vendor/ripgrep/x64-linux"
mkdir -p "$ASAR_WORK/dist-electron/vendor/ripgrep/arm64-linux"
cp -f "$RG_BIN" "$ASAR_WORK/dist-electron/vendor/ripgrep/arm64-linux/rg"
chmod 0755 "$ASAR_WORK/dist-electron/vendor/ripgrep/arm64-linux/rg"

rm -rf "$OUT_ARM64/resources/app.asar" "$OUT_ARM64/resources/app.asar.unpacked"
npx --yes asar pack "$ASAR_WORK" "$OUT_ARM64/resources/app.asar" \
  --unpack-dir "{dist-electron/vendor,node_modules/better-sqlite3,node_modules/@img,node_modules/keytar}"
python3 "$DIR/tools/patch-linux-tray.py" "$OUT_ARM64/resources/app.asar"

echo "[5/6] Replacing ripgrep, sharp (pptx), mi-continuity-linux & scrcpy layout..."
rm -rf "$OUT_ARM64/resources/ripgrep/x64-linux"
mkdir -p "$OUT_ARM64/resources/ripgrep/arm64-linux"
cp -f "$RG_BIN" "$OUT_ARM64/resources/ripgrep/arm64-linux/rg"
chmod 0755 "$OUT_ARM64/resources/ripgrep/arm64-linux/rg"

PPTX_IMG="$OUT_ARM64/resources/SKILLs/pptx/node_modules/@img"
if [[ -d "$PPTX_IMG" ]]; then
  rm -rf "$PPTX_IMG/sharp-linux-x64" "$PPTX_IMG/sharp-libvips-linux-x64"
  cp -a "$STAGE/sharp_pptx/package" "$PPTX_IMG/sharp-linux-arm64"
  cp -a "$STAGE/vips_pptx/package" "$PPTX_IMG/sharp-libvips-linux-arm64"
fi

cp -f "$ARM64_DAEMON" "$OUT_ARM64/resources/native-interconnect/linux/mi-continuity-linux"
chmod 0755 "$OUT_ARM64/resources/native-interconnect/linux/mi-continuity-linux"

# Remove x86_64 adb/scrcpy binaries; ARM64 runtime falls back to system scrcpy & adb
# (or user-provided ARM64 binaries dropped into this folder).
rm -f "$OUT_ARM64/resources/native-interconnect/linux/scrcpy/adb" \
      "$OUT_ARM64/resources/native-interconnect/linux/scrcpy/scrcpy"

echo "[6/6] Verifying no x86_64 ELF binaries remain in $OUT_ARM64..."
X64_LEFTOVERS="$(find "$OUT_ARM64" -type f -exec file {} + | grep -i 'x86-64' || true)"
if [[ -n "$X64_LEFTOVERS" ]]; then
  echo "Warning: remaining x86-64 binaries found:" >&2
  echo "$X64_LEFTOVERS" >&2
  exit 1
fi

GLIBC_FLAGS=(--arch arm64 --max-glibc "${MAX_GLIBC:-2.31}" --max-glibcxx "${MAX_GLIBCXX:-3.4.28}")
if [[ "${ENFORCE_GLIBC_MAX:-0}" != "1" ]]; then
  GLIBC_FLAGS+=(--warn-only)
fi
python3 "$DIR/tools/check-glibc-compat.py" "${GLIBC_FLAGS[@]}" \
  "$OUT_ARM64/hyperConnect" \
  "$OUT_ARM64/resources/native-interconnect/linux/mi-continuity-linux" \
  "$OUT_ARM64/resources/app.asar.unpacked/node_modules/better-sqlite3/build/Release/better_sqlite3.node"

echo "ARM64 payload ready at $OUT_ARM64:"
file "$OUT_ARM64/hyperConnect" \
     "$OUT_ARM64/resources/native-interconnect/linux/mi-continuity-linux" \
     "$OUT_ARM64/resources/app.asar.unpacked/node_modules/better-sqlite3/build/Release/better_sqlite3.node" \
     "$OUT_ARM64/resources/app.asar.unpacked/node_modules/keytar/build/Release/keytar.node" \
     "$OUT_ARM64/resources/ripgrep/arm64-linux/rg"

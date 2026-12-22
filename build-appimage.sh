#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
PKG_VER="2.0.5.610"
RAW_ARCH="${TARGET_ARCH:-$(uname -m)}"
CACHE_DIR="$DIR/.build-cache"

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
    APP_ARCH="x86_64"
    ELF_EXPECT="x86-64"
    APP_SRC="${APP_SRC:-$DIR/HyperConnect_AI}"
    ;;
  aarch64|arm64)
    APP_ARCH="aarch64"
    ELF_EXPECT="ARM aarch64"
    APP_SRC="${APP_SRC:-$DIR/HyperConnect_AI-arm64}"
    ;;
  *)
    echo "Unsupported architecture: $RAW_ARCH" >&2
    exit 1
    ;;
esac

HOST_ARCH="$(uname -m)"
case "$HOST_ARCH" in
  x86_64|amd64) TOOL_ARCH="x86_64" ;;
  aarch64|arm64) TOOL_ARCH="aarch64" ;;
  *) echo "Unsupported host arch: $HOST_ARCH" >&2; exit 1 ;;
esac

OUT_NAME="HyperConnect_AI-${PKG_VER}-${APP_ARCH}.AppImage"
APPIMAGETOOL="${APPIMAGETOOL:-$CACHE_DIR/appimagetool-${TOOL_ARCH}.AppImage}"
RUNTIME_FILE="$CACHE_DIR/runtime-${APP_ARCH}"

if [[ ! -d "$APP_SRC" || ! -x "$APP_SRC/hyperConnect" ]]; then
  echo "Error: $APP_SRC/hyperConnect not found." >&2
  if [[ "$APP_ARCH" == "aarch64" ]]; then
    echo "Hint: run ./prepare-arm64.sh first to generate $DIR/HyperConnect_AI-arm64." >&2
  fi
  exit 1
fi

if ! file "$APP_SRC/hyperConnect" | grep -q "$ELF_EXPECT"; then
  echo "Error: $APP_SRC/hyperConnect does not match target arch ($ELF_EXPECT):" >&2
  file "$APP_SRC/hyperConnect" >&2
  exit 1
fi

mkdir -p "$CACHE_DIR"

if [[ ! -x "$APPIMAGETOOL" ]]; then
  if command -v appimagetool >/dev/null 2>&1; then
    APPIMAGETOOL="$(command -v appimagetool)"
  else
    echo "[0/3] Downloading appimagetool-${TOOL_ARCH}.AppImage to $CACHE_DIR..."
    curl -fL --retry 2 -o "$APPIMAGETOOL" \
      "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${TOOL_ARCH}.AppImage"
    chmod +x "$APPIMAGETOOL"
  fi
fi

if [[ ! -f "$RUNTIME_FILE" ]]; then
  echo "[0/3] Downloading AppImage type2 runtime-${APP_ARCH}..."
  curl -fL --connect-timeout 15 --speed-time 15 --speed-limit 1024 --retry 5 --retry-delay 2 --retry-all-errors -o "$RUNTIME_FILE" \
    "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-${APP_ARCH}"
  chmod +x "$RUNTIME_FILE"
fi

STAGE="$(mktemp -d /tmp/hyperconnect-appimage.XXXXXX)"
trap 'rm -rf "$STAGE"' EXIT

APPDIR="$STAGE/HyperConnect_AI.AppDir"
echo "[1/3] Staging AppDir payload (${APP_ARCH})..."
mkdir -p "$APPDIR/usr/lib/hyperconnect-ai" \
         "$APPDIR/usr/share/applications" \
         "$APPDIR/usr/share/icons/hicolor/256x256/apps"

cp -a "$APP_SRC/." "$APPDIR/usr/lib/hyperconnect-ai/"
python3 "$DIR/tools/patch-linux-tray.py" "$APPDIR/usr/lib/hyperconnect-ai/resources/app.asar"

cat > "$APPDIR/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
APP_DIR="$HERE/usr/lib/hyperconnect-ai"
export CHROME_DESKTOP="${CHROME_DESKTOP:-hyperconnect-ai.desktop}"
export ELECTRON_OZONE_PLATFORM_HINT="${ELECTRON_OZONE_PLATFORM_HINT:-auto}"
if [[ -z "${MICLAW_INTERCONNECT_HOST:-}" && -x "$APP_DIR/resources/native-interconnect/linux/mi-continuity-linux" ]]; then
  export MICLAW_INTERCONNECT_HOST="$APP_DIR/resources/native-interconnect/linux/mi-continuity-linux"
fi
SANDBOX_FLAGS=()
if [[ ! -u "$APP_DIR/chrome-sandbox" ]]; then
  SANDBOX_FLAGS+=(--no-sandbox)
fi
exec "$APP_DIR/hyperConnect" "${SANDBOX_FLAGS[@]}" "$@"
EOF
chmod 0755 "$APPDIR/AppRun"

cp -f "$APP_SRC/resources/icons/png/256x256.png" "$APPDIR/hyperconnect-ai.png"
cp -f "$APP_SRC/resources/icons/png/256x256.png" \
      "$APPDIR/usr/share/icons/hicolor/256x256/apps/hyperconnect-ai.png"
ln -s hyperconnect-ai.png "$APPDIR/.DirIcon"

cat > "$APPDIR/hyperconnect-ai.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=小米互联服务 (HyperConnect AI)
Name[zh_CN]=小米互联服务
GenericName=HyperConnect AI
Comment=Xiaomi HyperConnect & Super XiaoAi AI Assistant (Linux Port)
Exec=hyperconnect-ai %U
Icon=hyperconnect-ai
Terminal=false
Categories=Utility;Network;
StartupWMClass=小米互联服务
EOF
cp -f "$APPDIR/hyperconnect-ai.desktop" "$APPDIR/usr/share/applications/hyperconnect-ai.desktop"

echo "[2/3] Building ${OUT_NAME}..."
BUILD_OK=0
if [[ "$APPIMAGETOOL" == *.AppImage ]]; then
  if ARCH="$APP_ARCH" "$APPIMAGETOOL" --appimage-extract-and-run --no-appstream "$APPDIR" "$DIR/$OUT_NAME"; then
    BUILD_OK=1
  fi
else
  if ARCH="$APP_ARCH" "$APPIMAGETOOL" --no-appstream "$APPDIR" "$DIR/$OUT_NAME"; then
    BUILD_OK=1
  fi
fi

if [[ "$BUILD_OK" -ne 1 ]]; then
  echo "[2/3] appimagetool runtime fetch failed; assembling Type 2 AppImage via mksquashfs + runtime-${APP_ARCH}..."
  if ! command -v mksquashfs >/dev/null 2>&1; then
    echo "Error: mksquashfs not found." >&2
    exit 1
  fi
  mksquashfs "$APPDIR" "$STAGE/app.sqfs" -root-owned -noappend -comp zstd -b 131072
  cat "$RUNTIME_FILE" "$STAGE/app.sqfs" > "$DIR/$OUT_NAME"
fi
chmod +x "$DIR/$OUT_NAME"

echo "[3/3] AppImage created:"
ls -lh "$DIR/$OUT_NAME"

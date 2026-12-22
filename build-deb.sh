#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
PKG_NAME="hyperconnect-ai"
PKG_VER="2.0.5.610"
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
    ARCH="amd64"
    ELF_EXPECT="x86-64"
    APP_SRC="${APP_SRC:-$DIR/HyperConnect_AI}"
    RECOMMENDS="ripgrep, git, python3, libnotify-bin"
    ;;
  aarch64|arm64)
    ARCH="arm64"
    ELF_EXPECT="ARM aarch64"
    APP_SRC="${APP_SRC:-$DIR/HyperConnect_AI-arm64}"
    RECOMMENDS="ripgrep, git, python3, libnotify-bin, scrcpy, adb"
    ;;
  *)
    echo "Unsupported architecture: $RAW_ARCH" >&2
    exit 1
    ;;
esac

DEB_NAME="${PKG_NAME}_${PKG_VER}_${ARCH}.deb"
STAGE="$(mktemp -d /tmp/hyperconnect-deb.XXXXXX)"
trap 'rm -rf "$STAGE"' EXIT

if [[ ! -d "$APP_SRC" || ! -x "$APP_SRC/hyperConnect" ]]; then
  echo "Error: $APP_SRC/hyperConnect not found." >&2
  if [[ "$ARCH" == "arm64" ]]; then
    echo "Hint: run ./prepare-arm64.sh first to generate $DIR/HyperConnect_AI-arm64." >&2
  fi
  exit 1
fi

if ! file "$APP_SRC/hyperConnect" | grep -q "$ELF_EXPECT"; then
  echo "Error: $APP_SRC/hyperConnect does not match target arch ($ELF_EXPECT):" >&2
  file "$APP_SRC/hyperConnect" >&2
  exit 1
fi

echo "[1/4] Staging package payload (${ARCH})..."
mkdir -p "$STAGE/DEBIAN" \
         "$STAGE/opt/hyperconnect-ai" \
         "$STAGE/usr/bin" \
         "$STAGE/usr/share/applications" \
         "$STAGE/usr/share/icons/hicolor/256x256/apps"

cp -a "$APP_SRC/." "$STAGE/opt/hyperconnect-ai/"
python3 "$DIR/tools/patch-linux-tray.py" "$STAGE/opt/hyperconnect-ai/resources/app.asar"

cat > "$STAGE/opt/hyperconnect-ai/hyperconnect-ai" <<'EOF'
#!/usr/bin/env bash
export CHROME_DESKTOP="${CHROME_DESKTOP:-hyperconnect-ai.desktop}"
export ELECTRON_OZONE_PLATFORM_HINT="${ELECTRON_OZONE_PLATFORM_HINT:-auto}"
if [[ -z "${MICLAW_INTERCONNECT_HOST:-}" && -x /opt/hyperconnect-ai/resources/native-interconnect/linux/mi-continuity-linux ]]; then
  export MICLAW_INTERCONNECT_HOST="/opt/hyperconnect-ai/resources/native-interconnect/linux/mi-continuity-linux"
fi
exec /opt/hyperconnect-ai/hyperConnect "$@"
EOF
chmod 0755 "$STAGE/opt/hyperconnect-ai/hyperconnect-ai"
ln -s /opt/hyperconnect-ai/hyperconnect-ai "$STAGE/usr/bin/hyperconnect-ai"

cp -f "$APP_SRC/resources/icons/png/256x256.png" \
      "$STAGE/usr/share/icons/hicolor/256x256/apps/hyperconnect-ai.png"

cat > "$STAGE/usr/share/applications/hyperconnect-ai.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=小米互联服务 (HyperConnect AI)
Name[zh_CN]=小米互联服务
GenericName=HyperConnect AI
Comment=Xiaomi HyperConnect & Super XiaoAi AI Assistant (Linux Port)
Exec=/usr/bin/hyperconnect-ai %U
Icon=hyperconnect-ai
Terminal=false
Categories=Utility;Network;
StartupWMClass=小米互联服务
EOF
chmod 0644 "$STAGE/usr/share/applications/hyperconnect-ai.desktop"

echo "[2/4] Generating DEBIAN control and maintainer scripts..."
INSTALLED_SIZE=$(du -sk "$STAGE/opt" "$STAGE/usr" | awk '{s+=$1} END{print s}')

cat > "$STAGE/DEBIAN/control" <<EOF
Package: $PKG_NAME
Version: $PKG_VER
Architecture: $ARCH
Section: utils
Priority: optional
Maintainer: Local Port <noreply@localhost>
Installed-Size: $INSTALLED_SIZE
Depends: libgtk-3-0, libnotify4, libnss3, libxss1, libxtst6, xdg-utils, libatspi2.0-0, libdrm2, libgbm1, libasound2 | libasound2t64, libsecret-1-0, libsqlite3-0
Recommends: $RECOMMENDS
Description: Xiaomi HyperConnect AI (小米互联服务) Linux port
 Unofficial Linux ($ARCH) port of Xiaomi HyperConnect AI (miclaw / Super XiaoAi)
 packaged with Electron 40.2.1 and Linux native Node addons.
EOF

cat > "$STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if [ -f /opt/hyperconnect-ai/chrome-sandbox ]; then
  chown root:root /opt/hyperconnect-ai/chrome-sandbox || true
  chmod 4755 /opt/hyperconnect-ai/chrome-sandbox || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
EOF

cat > "$STAGE/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
exit 0
EOF

chmod 0755 "$STAGE/DEBIAN/postinst" "$STAGE/DEBIAN/postrm"
chmod 0644 "$STAGE/DEBIAN/control"

echo "[3/4] Normalizing permissions and building $DEB_NAME..."
dpkg-deb --root-owner-group --build -Zxz "$STAGE" "$DIR/$DEB_NAME"

echo "[4/4] Package created:"
ls -lh "$DIR/$DEB_NAME"
dpkg-deb --info "$DIR/$DEB_NAME"

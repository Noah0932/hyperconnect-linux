#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
APP_SRC="$DIR/HyperConnect_AI"
PKG_NAME="hyperconnect-ai"
PKG_VER="2.0.5.610"
ARCH="amd64"
DEB_NAME="${PKG_NAME}_${PKG_VER}_${ARCH}.deb"
STAGE="$(mktemp -d /tmp/hyperconnect-deb.XXXXXX)"
trap 'rm -rf "$STAGE"' EXIT

if [[ ! -d "$APP_SRC" || ! -x "$APP_SRC/hyperConnect" ]]; then
  echo "Error: $APP_SRC/hyperConnect not found." >&2
  exit 1
fi

echo "[1/4] Staging package payload..."
mkdir -p "$STAGE/DEBIAN" \
         "$STAGE/opt/hyperconnect-ai" \
         "$STAGE/usr/bin" \
         "$STAGE/usr/share/applications" \
         "$STAGE/usr/share/icons/hicolor/256x256/apps"

cp -a "$APP_SRC/." "$STAGE/opt/hyperconnect-ai/"

cat > "$STAGE/opt/hyperconnect-ai/hyperconnect-ai" <<'EOF'
#!/usr/bin/env bash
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
Maintainer: Noah0932 <dongnoah@hotmail.com>
Installed-Size: $INSTALLED_SIZE
Depends: libgtk-3-0, libnotify4, libnss3, libxss1, libxtst6, xdg-utils, libatspi2.0-0, libdrm2, libgbm1, libasound2 | libasound2t64, libsecret-1-0, libsqlite3-0
Recommends: ripgrep, git, python3, libnotify-bin
Description: Xiaomi HyperConnect AI (小米互联服务) Linux port
 Unofficial Linux x64 port of Xiaomi HyperConnect AI (miclaw / Super XiaoAi)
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
# Ensure root:root ownership inside archive using --root-owner-group
dpkg-deb --root-owner-group --build -Zxz "$STAGE" "$DIR/$DEB_NAME"

echo "[4/4] Package created:"
ls -lh "$DIR/$DEB_NAME"
dpkg-deb --info "$DIR/$DEB_NAME"

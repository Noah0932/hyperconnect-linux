#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ARCH="$(uname -m)"
if [[ ( "$ARCH" == "aarch64" || "$ARCH" == "arm64" ) && -x "$DIR/HyperConnect_AI-arm64/hyperConnect" ]]; then
  APP_DIR="$DIR/HyperConnect_AI-arm64"
else
  APP_DIR="$DIR/HyperConnect_AI"
fi
ICON_SRC="$APP_DIR/resources/icons/png/256x256.png"
DESKTOP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICON_THEME_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor"
ICON_DIR="$ICON_THEME_DIR/256x256/apps"

mkdir -p "$DESKTOP_DIR" "$ICON_DIR"
cp -f "$ICON_SRC" "$ICON_DIR/hyperconnect-ai.png"

cat > "$DESKTOP_DIR/hyperconnect-ai.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=小米互联服务 (HyperConnect AI)
Name[zh_CN]=小米互联服务
GenericName=HyperConnect AI
Comment=Xiaomi HyperConnect & Super XiaoAi AI Assistant (Linux Port)
Exec="$DIR/launch.sh" %U
Icon=hyperconnect-ai
Terminal=false
Categories=Utility;Network;
StartupWMClass=小米互联服务
EOF

chmod +x "$DESKTOP_DIR/hyperconnect-ai.desktop"
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$DESKTOP_DIR" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f "$ICON_THEME_DIR" || true
fi

echo "Installed desktop entry: $DESKTOP_DIR/hyperconnect-ai.desktop"

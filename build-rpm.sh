#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
PKG_NAME="hyperconnect-ai"
PKG_VER="2.0.5.610"
PKG_REL="1"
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
    RPM_ARCH="x86_64"
    ELF_EXPECT="x86-64"
    APP_SRC="${APP_SRC:-$DIR/HyperConnect_AI}"
    ;;
  aarch64|arm64)
    RPM_ARCH="aarch64"
    ELF_EXPECT="ARM aarch64"
    APP_SRC="${APP_SRC:-$DIR/HyperConnect_AI-arm64}"
    ;;
  *)
    echo "Unsupported architecture: $RAW_ARCH" >&2
    exit 1
    ;;
esac

RPM_NAME="${PKG_NAME}-${PKG_VER}-${PKG_REL}.${RPM_ARCH}.rpm"

if [[ ! -d "$APP_SRC" || ! -x "$APP_SRC/hyperConnect" ]]; then
  echo "Error: $APP_SRC/hyperConnect not found." >&2
  if [[ "$RPM_ARCH" == "aarch64" ]]; then
    echo "Hint: run ./prepare-arm64.sh first to generate $DIR/HyperConnect_AI-arm64." >&2
  fi
  exit 1
fi

if ! file "$APP_SRC/hyperConnect" | grep -q "$ELF_EXPECT"; then
  echo "Error: $APP_SRC/hyperConnect does not match target arch ($ELF_EXPECT):" >&2
  file "$APP_SRC/hyperConnect" >&2
  exit 1
fi

if ! command -v rpmbuild >/dev/null 2>&1; then
  echo "Error: rpmbuild not found. Install the 'rpm' package first." >&2
  exit 1
fi

STAGE="$(mktemp -d /tmp/hyperconnect-rpm.XXXXXX)"
trap 'rm -rf "$STAGE"' EXIT

echo "[1/3] Preparing RPM build tree (${RPM_ARCH})..."
mkdir -p "$STAGE"/{BUILD,BUILDROOT,RPMS,SOURCES,SPECS,SRPMS}

SPEC_FILE="$STAGE/SPECS/${PKG_NAME}.spec"
cat > "$SPEC_FILE" <<EOF
%global debug_package %{nil}
%global __os_install_post %{nil}
%global _build_id_links none

Name:           ${PKG_NAME}
Version:        ${PKG_VER}
Release:        ${PKG_REL}
Summary:        Xiaomi HyperConnect AI (小米互联服务) Linux port
License:        PolyForm-Strict-1.0.0
URL:            https://github.com/
AutoReqProv:    no
Requires:       gtk3, libnotify, nss, libXScrnSaver, libXtst, xdg-utils, at-spi2-core, libdrm, mesa-libgbm, alsa-lib, libsecret, sqlite-libs
Recommends:     scrcpy, android-tools

%description
Unofficial Linux (${RPM_ARCH}) port of Xiaomi HyperConnect AI (miclaw / Super XiaoAi)
with native Rust Continuity runtime (mi-continuity-linux) and scrcpy integration.

%install
mkdir -p %{buildroot}/opt/hyperconnect-ai \
         %{buildroot}/usr/bin \
         %{buildroot}/usr/share/applications \
         %{buildroot}/usr/share/icons/hicolor/256x256/apps

cp -a "${APP_SRC}/." %{buildroot}/opt/hyperconnect-ai/
python3 "${DIR}/tools/patch-linux-tray.py" "%{buildroot}/opt/hyperconnect-ai/resources/app.asar"

cat > %{buildroot}/opt/hyperconnect-ai/hyperconnect-ai <<'WRAPPER'
#!/usr/bin/env bash
export CHROME_DESKTOP="\${CHROME_DESKTOP:-hyperconnect-ai.desktop}"
export ELECTRON_OZONE_PLATFORM_HINT="\${ELECTRON_OZONE_PLATFORM_HINT:-auto}"
if [[ -z "\${MICLAW_INTERCONNECT_HOST:-}" && -x /opt/hyperconnect-ai/resources/native-interconnect/linux/mi-continuity-linux ]]; then
  export MICLAW_INTERCONNECT_HOST="/opt/hyperconnect-ai/resources/native-interconnect/linux/mi-continuity-linux"
fi
exec /opt/hyperconnect-ai/hyperConnect "\$@"
WRAPPER
chmod 0755 %{buildroot}/opt/hyperconnect-ai/hyperconnect-ai
ln -s /opt/hyperconnect-ai/hyperconnect-ai %{buildroot}/usr/bin/hyperconnect-ai

cp -f "${APP_SRC}/resources/icons/png/256x256.png" \
      %{buildroot}/usr/share/icons/hicolor/256x256/apps/hyperconnect-ai.png

cat > %{buildroot}/usr/share/applications/hyperconnect-ai.desktop <<'DESKTOP'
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
DESKTOP
chmod 0644 %{buildroot}/usr/share/applications/hyperconnect-ai.desktop

%post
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

%postun
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi

%files
%defattr(-,root,root,-)
/opt/hyperconnect-ai
/usr/bin/hyperconnect-ai
/usr/share/applications/hyperconnect-ai.desktop
/usr/share/icons/hicolor/256x256/apps/hyperconnect-ai.png
EOF

echo "[2/3] Building ${RPM_NAME}..."
rpmbuild --define "_topdir $STAGE" \
         --define "_binary_payload w6T0.xzdio" \
         --target "$RPM_ARCH" \
         -bb "$SPEC_FILE"

cp -f "$STAGE/RPMS/${RPM_ARCH}/${RPM_NAME}" "$DIR/${RPM_NAME}"

echo "[3/3] RPM package created:"
ls -lh "$DIR/${RPM_NAME}"
rpm -qip "$DIR/${RPM_NAME}"

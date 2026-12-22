#!/usr/bin/env bash
set -euo pipefail

# Patch the Electron client's Linux tray menu in a prebuilt app.asar.
#
# The Electron client source is not part of this repository. If you build the
# client from its own source, apply the same two changes there instead:
#   - on Linux, call Tray.setContextMenu(menu) and let left-click focus the
#     main window;
#   - refresh Tray.setContextMenu(menu) when the menu is rebuilt.
#
# Usage:
#   ./patch-app-tray.sh [HyperConnect_AI | HyperConnect_AI/resources/app.asar]
#
# The target directory/file must be writable. Close the running client first.

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
TARGET="${1:-$DIR/HyperConnect_AI}"

if [[ -d "$TARGET" ]]; then
  if [[ -f "$TARGET/resources/app.asar" ]]; then
    ASAR="$TARGET/resources/app.asar"
  elif [[ -f "$TARGET/app.asar" ]]; then
    ASAR="$TARGET/app.asar"
  else
    echo "Error: $TARGET/resources/app.asar not found" >&2
    exit 1
  fi
elif [[ -f "$TARGET" ]]; then
  ASAR="$TARGET"
else
  echo "Error: $TARGET is neither an app directory nor an app.asar file" >&2
  exit 1
fi

UNPACKED="$ASAR.unpacked"
if [[ ! -d "$UNPACKED" ]]; then
  echo "Error: $UNPACKED not found; refusing to repack without the native modules" >&2
  exit 1
fi

for tool in node npx python3; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "Error: required tool '$tool' not found" >&2
    exit 1
  fi
done

ASAR_CLI=(npx --yes @electron/asar@3.4.1)
UNPACK_DIRS="{dist-electron/vendor,node_modules/better-sqlite3,node_modules/@img,node_modules/keytar}"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# Keep npx's cache inside the temporary directory so the patch also works when
# the user's home directory is read-only (immutable desktop images).
export npm_config_cache="$TMP/npm-cache"
mkdir -p "$npm_config_cache"

echo "[1/3] Extracting $ASAR ..."
"${ASAR_CLI[@]}" extract "$ASAR" "$TMP/app" >/dev/null

MAIN="$TMP/app/dist-electron/main.js"
if [[ ! -f "$MAIN" ]]; then
  echo "Error: dist-electron/main.js not found inside $ASAR" >&2
  exit 1
fi

if grep -qF 's==="linux"?(Cu.setContextMenu(ew),' "$MAIN"; then
  echo "Already patched: $ASAR"
  exit 0
fi

echo "[2/3] Patching dist-electron/main.js ..."
python3 - "$MAIN" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
source = path.read_text()

old_branch = (
    's==="win32"?(tw=()=>{if(rw.flavor==="xiaomi-notebook"){JY(e());return}'
    'wv(e())},Cu.on("click",tw),Cu.on("right-click",Q1)):'
    '(tw=Q1,Cu.on("click",tw))'
)
new_branch = (
    's==="win32"?(tw=()=>{if(rw.flavor==="xiaomi-notebook"){JY(e());return}'
    'wv(e())},Cu.on("click",tw),Cu.on("right-click",Q1)):'
    's==="linux"?(Cu.setContextMenu(ew),'
    'tw=()=>{if(rw.flavor==="xiaomi-notebook"){JY(e());return}wv(e())},'
    'Cu.on("click",tw)):(tw=Q1,Cu.on("click",tw))'
)
old_edn = (
    'function Edn(e,t,r=()=>J1.quit(),i,n={}){Cu&&(rw=n,'
    'Cu.setToolTip(krr(t,rw)),ew=Nrr(e,t,r,i,rw))}'
)
new_edn = (
    'function Edn(e,t,r=()=>J1.quit(),i,n={}){Cu&&(rw=n,'
    'Cu.setToolTip(krr(t,rw)),ew=Nrr(e,t,r,i,rw),'
    '(n.platform??process.platform)==="linux"&&Cu.setContextMenu(ew))}'
)

for label, old, new in (("tray platform branch", old_branch, new_branch), ("tray menu refresh", old_edn, new_edn)):
    count = source.count(old)
    if count != 1:
        print(f"Error: unexpected {label} match count ({count}) in dist-electron/main.js", file=sys.stderr)
        raise SystemExit(1)
    source = source.replace(old, new)

if 's==="linux"?(Cu.setContextMenu(ew),' not in source or 'Cu.setContextMenu(ew))' not in source:
    print("Error: tray patch verification failed", file=sys.stderr)
    raise SystemExit(1)

path.write_text(source)
PY

echo "[3/3] Repacking $ASAR ..."
mkdir -p "$TMP/out"
"${ASAR_CLI[@]}" pack "$TMP/app" "$TMP/out/app.asar" --unpack-dir "$UNPACK_DIRS" >/dev/null

cp -f "$TMP/out/app.asar" "$ASAR"
rm -rf "$UNPACKED"
cp -a "$TMP/out/app.asar.unpacked" "$UNPACKED"

echo "Patched: $ASAR"
echo "Restart the client to apply the Linux tray menu fix."

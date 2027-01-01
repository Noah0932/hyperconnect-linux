#!/usr/bin/env bash
# Run on the private packaging copy, including when the source payload already exists.
set -euo pipefail
tools="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
app="$1"
case "$2" in
  x64|x86_64|amd64) arch=x64 ;;
  arm64|aarch64) arch=arm64 ;;
  *) echo "Unsupported target: $2" >&2; exit 1 ;;
esac
cache="${COMPAT_OUT_ROOT:-$tools/../.build-cache/compat}/$arch"
daemon="$app/resources/native-interconnect/linux/mi-continuity-linux"
sqlite="$app/resources/app.asar.unpacked/node_modules/better-sqlite3/build/Release/better_sqlite3.node"
patch_args=()
strict=0
if [[ "$arch" == arm64 ]]; then
  strict=1
fi
if [[ -f "$cache/mi-continuity-linux" || -f "$cache/better_sqlite3.node" ]]; then
  # A partial or invalid build must never be mixed with the original payload.
  install -m755 "$cache/mi-continuity-linux" "$daemon"
  install -m644 "$cache/better_sqlite3.node" "$sqlite"
  patch_args+=(--update-sqlite)
  strict=1
fi
flags=(--arch "$arch" --max-glibc "${MAX_GLIBC:-2.31}" --max-glibcxx "${MAX_GLIBCXX:-3.4.28}")
if [[ "${ENFORCE_GLIBC_MAX:-$strict}" != 1 ]]; then
  flags+=(--warn-only)
fi
if ! python3 "$tools/check-glibc-compat.py" "${flags[@]}" "$app/hyperConnect" "$daemon" "$sqlite"; then
  echo "Check the payload or run tools/build-compat-natives.sh --arch $arch before packaging." >&2
  exit 1
fi
python3 "$tools/patch-linux-tray.py" "${patch_args[@]}" "$app/resources/app.asar"

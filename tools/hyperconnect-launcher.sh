#!/usr/bin/env bash
set -euo pipefail

resolve_script_path() {
  local src="${BASH_SOURCE[0]}"
  if command -v readlink >/dev/null 2>&1; then
    local resolved
    if resolved="$(readlink -f -- "$src" 2>/dev/null)"; then
      printf '%s\n' "$resolved"
      return
    fi
  fi
  while [[ -L "$src" ]]; do
    local dir target
    dir="$(cd -- "$(dirname -- "$src")" && pwd)"
    target="$(readlink "$src")"
    if [[ "$target" != /* ]]; then
      src="$dir/$target"
    else
      src="$target"
    fi
  done
  printf '%s/%s\n' "$(cd -- "$(dirname -- "$src")" && pwd)" "$(basename -- "$src")"
}

SCRIPT_PATH="$(resolve_script_path)"
APP_DIR="${HYPERCONNECT_APP_DIR:-$(cd -- "$(dirname -- "$SCRIPT_PATH")" && pwd)}"
APP_BIN="$APP_DIR/hyperConnect"

if [[ ! -x "$APP_BIN" ]]; then
  echo "Error: hyperConnect binary not found at $APP_BIN" >&2
  exit 1
fi

notify_error() {
  local msg="$1"
  echo "$msg" >&2
  if [[ ! -t 2 ]]; then
    if command -v zenity >/dev/null 2>&1; then
      zenity --error --no-wrap --title="HyperConnect AI 启动失败" --text="$msg" 2>/dev/null || true
    elif command -v kdialog >/dev/null 2>&1; then
      kdialog --error "$msg" --title "HyperConnect AI 启动失败" 2>/dev/null || true
    elif command -v notify-send >/dev/null 2>&1; then
      notify-send -u critical "HyperConnect AI 启动失败" "$msg" 2>/dev/null || true
    fi
  fi
}

preflight_check() {
  if [[ "${HYPERCONNECT_SKIP_PREFLIGHT:-0}" == "1" ]] || ! command -v ldd >/dev/null 2>&1; then
    return 0
  fi
  local targets=(
    "$APP_DIR/resources/app.asar.unpacked/node_modules/better-sqlite3/build/Release/better_sqlite3.node"
    "${MICLAW_INTERCONNECT_HOST:-$APP_DIR/resources/native-interconnect/linux/mi-continuity-linux}"
  )
  local issues=""
  local t out bad
  for t in "${targets[@]}"; do
    [[ -e "$t" ]] || continue
    out="$(LC_ALL=C ldd "$t" 2>&1 || true)"
    bad="$(printf '%s\n' "$out" | grep -E 'version .*not found|=> not found' || true)"
    if [[ -n "$bad" ]]; then
      issues+="${t}:"$'\n'"${bad}"$'\n'
    fi
  done
  if [[ -n "$issues" ]]; then
    local glibc_ver
    glibc_ver="$(LC_ALL=C ldd --version 2>&1 | head -n 1 || echo "unknown")"
    notify_error "检测到系统动态库或 GLIBC 版本不兼容，无法正常启动：
当前系统: ${glibc_ver}
缺失项:
${issues}
提示: 请安装兼容当前系统的版本，或从源码运行 tools/build-compat-natives.sh 并重新打包。跳过预检无法补齐缺失的库。"
    exit 1
  fi
}

has_dri_device() {
  local dri_dir="${HYPERCONNECT_DRI_DIR:-/dev/dri}"
  [[ -d "$dri_dir" ]] || return 1
  local node
  shopt -s nullglob
  for node in "$dri_dir"/card* "$dri_dir"/renderD*; do
    shopt -u nullglob
    return 0
  done
  shopt -u nullglob
  return 1
}

preflight_check

export CHROME_DESKTOP="${CHROME_DESKTOP:-hyperconnect-ai.desktop}"
if [[ -z "${MICLAW_INTERCONNECT_HOST:-}" && -x "$APP_DIR/resources/native-interconnect/linux/mi-continuity-linux" ]]; then
  export MICLAW_INTERCONNECT_HOST="$APP_DIR/resources/native-interconnect/linux/mi-continuity-linux"
fi

HAS_OZONE_ARG=0
HAS_SANDBOX_ARG=0
for arg in "$@"; do
  case "$arg" in
    --ozone-platform|--ozone-platform=*)
      HAS_OZONE_ARG=1
      ;;
    --no-sandbox|--disable-setuid-sandbox)
      HAS_SANDBOX_ARG=1
      ;;
  esac
done

EXTRA_FLAGS=()
export ELECTRON_OZONE_PLATFORM_HINT="${ELECTRON_OZONE_PLATFORM_HINT:-auto}"
if [[ "$HAS_OZONE_ARG" -eq 0 ]]; then
  if [[ "$ELECTRON_OZONE_PLATFORM_HINT" == auto && -n "${DISPLAY:-}" ]] && ! has_dri_device; then
    export ELECTRON_OZONE_PLATFORM_HINT=x11
  fi
  case "$ELECTRON_OZONE_PLATFORM_HINT" in
    x11|wayland) EXTRA_FLAGS+=("--ozone-platform=$ELECTRON_OZONE_PLATFORM_HINT") ;;
  esac
fi

# A user-extracted helper is not setuid root. Keep Chromium's namespace sandbox enabled.
if [[ -f "$APP_DIR/chrome-sandbox" && "$HAS_SANDBOX_ARG" -eq 0 ]] &&
   [[ "$(stat -Lc '%u:%a' -- "$APP_DIR/chrome-sandbox")" != 0:4755 ]]; then
  EXTRA_FLAGS+=(--disable-setuid-sandbox)
fi

exec "$APP_BIN" "${EXTRA_FLAGS[@]}" "$@"

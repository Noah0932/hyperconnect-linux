#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ARCH="$(uname -m)"
if [[ ( "$ARCH" == "aarch64" || "$ARCH" == "arm64" ) && -x "$DIR/HyperConnect_AI-arm64/hyperConnect" ]]; then
  APP_DIR="$DIR/HyperConnect_AI-arm64"
else
  APP_DIR="$DIR/HyperConnect_AI"
fi
APP_BIN="$APP_DIR/hyperConnect"

if [[ ! -x "$APP_BIN" ]]; then
  echo "Error: hyperConnect binary not found at $APP_BIN" >&2
  exit 1
fi

export CHROME_DESKTOP="${CHROME_DESKTOP:-hyperconnect-ai.desktop}"
export ELECTRON_OZONE_PLATFORM_HINT="${ELECTRON_OZONE_PLATFORM_HINT:-auto}"
if [[ -z "${MICLAW_INTERCONNECT_HOST:-}" && -x "$APP_DIR/resources/native-interconnect/linux/mi-continuity-linux" ]]; then
  export MICLAW_INTERCONNECT_HOST="$APP_DIR/resources/native-interconnect/linux/mi-continuity-linux"
fi
exec "$APP_BIN" "$@"

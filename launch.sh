#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
APP_BIN="$DIR/HyperConnect_AI/hyperConnect"

if [[ ! -x "$APP_BIN" ]]; then
  echo "Error: hyperConnect binary not found at $APP_BIN" >&2
  exit 1
fi

export ELECTRON_OZONE_PLATFORM_HINT="${ELECTRON_OZONE_PLATFORM_HINT:-auto}"
if [[ -z "${MICLAW_INTERCONNECT_HOST:-}" && -x "$DIR/HyperConnect_AI/resources/native-interconnect/linux/mi-continuity-linux" ]]; then
  export MICLAW_INTERCONNECT_HOST="$DIR/HyperConnect_AI/resources/native-interconnect/linux/mi-continuity-linux"
fi
exec "$APP_BIN" "$@"

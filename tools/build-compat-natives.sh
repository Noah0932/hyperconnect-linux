#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
ARCH_MODE="arm64"
RUNTIME="auto"
BASE_IMAGE="${COMPAT_BASE_IMAGE:-node:22-bookworm}"
ELECTRON_VER="${ELECTRON_VER:-40.2.1}"
BSQLITE_VER="${BSQLITE_VER:-12.11.1}"
RUST_VER="${COMPAT_RUST_VER:-stable}"
MAX_GLIBC="${MAX_GLIBC:-2.31}"
OUT_ROOT="${COMPAT_OUT_ROOT:-$DIR/.build-cache/compat}"

usage() {
  cat <<'EOF'
Usage: tools/build-compat-natives.sh [options]

Build glibc <= 2.31 compatible mi-continuity-linux and better_sqlite3.node
using an isolated Debian 11 sysroot (no changes to the system libc).

Options:
  --arch amd64|arm64|all   Target architecture (default: arm64)
  --runtime local|docker|podman|auto  Build environment (default: auto)
  --image <image>          Base container image (default: node:22-bookworm)
  --max-glibc <version>    Verification threshold (default: 2.31)
  -h, --help               Show this help
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch)
      ARCH_MODE="$2"
      shift 2
      ;;
    --arch=*)
      ARCH_MODE="${1#*=}"
      shift
      ;;
    --runtime)
      RUNTIME="$2"
      shift 2
      ;;
    --runtime=*)
      RUNTIME="${1#*=}"
      shift
      ;;
    --image)
      BASE_IMAGE="$2"
      shift 2
      ;;
    --image=*)
      BASE_IMAGE="${1#*=}"
      shift
      ;;
    --max-glibc)
      MAX_GLIBC="$2"
      shift 2
      ;;
    --max-glibc=*)
      MAX_GLIBC="${1#*=}"
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

case "$ARCH_MODE" in
  all) targets=(arm64 amd64) ;;
  amd64|x64|x86_64) targets=(amd64) ;;
  arm64|aarch64) targets=(arm64) ;;
  *) echo "Unsupported architecture: $ARCH_MODE" >&2; exit 1 ;;
esac

case "$RUNTIME" in
  auto)
    if command -v docker >/dev/null; then RUNTIME=docker
    elif command -v podman >/dev/null; then RUNTIME=podman
    else RUNTIME=local
    fi ;;
  local|docker|podman) ;;
  *) echo "Unsupported runtime: $RUNTIME" >&2; exit 1 ;;
esac

mkdir -p "$OUT_ROOT"
OUT_ROOT="$(cd "$OUT_ROOT" && pwd)"
if [[ "$RUNTIME" != local ]]; then
  # Use the same verified sysroot in the container and on the host. Electron 40
  # needs C++20 headers which the Ubuntu 20.04 default compiler lacks.
  exec "$RUNTIME" run --rm -v "$DIR:/src:ro" -v "$OUT_ROOT:/out" \
    -e COMPAT_OUT_ROOT=/out -e CARGO_TARGET_DIR=/tmp/cargo-target \
    -e RUST_VER="$RUST_VER" -e ELECTRON_VER="$ELECTRON_VER" -e BSQLITE_VER="$BSQLITE_VER" \
    -e MAX_GLIBC="$MAX_GLIBC" -e ARCH_MODE="$ARCH_MODE" -e COMPAT_DEBIAN_MIRROR \
    "$BASE_IMAGE" bash -euo pipefail -c '
      case "$(dpkg --print-architecture)" in
        amd64) cross=(gcc-aarch64-linux-gnu libc6-dev-arm64-cross) ;;
        arm64) cross=(gcc-x86-64-linux-gnu libc6-dev-amd64-cross) ;;
      esac
      apt-get update
      apt-get install -y --no-install-recommends ca-certificates curl clang build-essential python3 "${cross[@]}"
      curl -fsSL https://sh.rustup.rs | sh -s -- -y --default-toolchain "$RUST_VER" --profile minimal
      export PATH="/root/.cargo/bin:$PATH"
      rustup target add aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu
      bash /src/tools/build-compat-natives.sh --runtime local --arch "$ARCH_MODE"
    '
fi

cache="$OUT_ROOT/downloads"
mkdir -p "$cache"
work="$(mktemp -d /tmp/hyperconnect-compat.XXXXXX)"
trap 'rm -rf "$work"' EXIT

fetch_verified() {
  local url="$1" hash="$2" dest="$3"
  if [[ -f "$dest" ]] && echo "$hash  $dest" | sha256sum -c --status; then return; fi
  curl -fsSL --retry 3 --connect-timeout 15 "$url" -o "$work/download"
  echo "$hash  $work/download" | sha256sum -c --status || {
    echo "Checksum mismatch: $url" >&2; exit 1;
  }
  mv -f "$work/download" "$dest"
}

build_target() (
  local arch="$1" npm_arch triplet rust_target
  if [[ "$arch" == arm64 ]]; then
    npm_arch=arm64; triplet=aarch64-linux-gnu; rust_target=aarch64-unknown-linux-gnu
  else
    npm_arch=x64; triplet=x86_64-linux-gnu; rust_target=x86_64-unknown-linux-gnu
  fi
  local sys="$work/$arch" lib="$work/$arch/usr/lib/$triplet" out="$OUT_ROOT/$npm_arch"
  local mirror="${COMPAT_DEBIAN_MIRROR:-https://deb.debian.org/debian}"
  local hash rel pkg link
  for cmd in "$triplet-gcc" "$triplet-ar" clang++ cargo dpkg-deb npm python3 make; do
    command -v "$cmd" >/dev/null || { echo "Missing build tool: $cmd" >&2; exit 1; }
  done
  echo "[compat] Preparing glibc 2.31 sysroot for $arch"
  while read -r hash rel; do
    [[ "$rel" == *"_$arch.deb" ]] || continue
    pkg="$cache/${rel##*/}"
    fetch_verified "${mirror%/}/$rel" "$hash" "$pkg"
    dpkg-deb -x "$pkg" "$sys"
  done < "$DIR/tools/compat-sysroot.sha256"
  # Debian development symlinks must resolve inside the extracted sysroot.
  while IFS= read -r -d '' link; do
    ln -sfn "$sys$(readlink "$link")" "$link"
  done < <(find "$sys" -type l -lname '/*' -print0)

  local target_dir="${CARGO_TARGET_DIR:-$DIR/continuity-runtime-linux/target}"
  local key="${rust_target//-/_}"
  local daemon="$target_dir/$rust_target/release/mi-continuity-linux"
  env -u CFLAGS -u CXXFLAGS -u CPPFLAGS -u LDFLAGS \
    "CC_$key=$triplet-gcc" "AR_$key=$triplet-ar" \
    "CARGO_TARGET_${key^^}_LINKER=$triplet-gcc" \
    cargo rustc --manifest-path "$DIR/continuity-runtime-linux/Cargo.toml" \
      --locked --release --target "$rust_target" --target-dir "$target_dir" --bin mi-continuity-linux -- \
      -Clink-arg="--sysroot=$sys" -Clink-arg="-B$lib/" -Clink-arg="-L$lib" -Clink-arg="-L$sys/lib/$triplet"

  cd "$sys"
  npm install --ignore-scripts --no-audit --no-fund --prefix "$sys" \
    "better-sqlite3@$BSQLITE_VER" node-gyp@11.5.0
  cd node_modules/better-sqlite3
  local gyp=(--arch="$npm_arch" --target="$ELECTRON_VER" --dist-url=https://electronjs.org/headers)
  if [[ "$ELECTRON_VER" == 40.2.1 ]]; then
    local headers="node-v$ELECTRON_VER-headers.tar.gz"
    fetch_verified "https://electronjs.org/headers/v$ELECTRON_VER/$headers" \
      35476b9cfe8a71494e64bbad221d42f7ed1cc8c3dee7a39a1db0bd4cbac27afe "$cache/$headers"
    tar -xzf "$cache/$headers" -C "$sys"
    gyp+=(--nodedir="$sys/node_headers")
  fi
  ../.bin/node-gyp configure "${gyp[@]}"
  # Use the baseline C++ library and headers. V8 also needs the header-only
  # std::source_location from GCC 12. Using all GCC 12 headers imports newer ABI symbols.
  local includes="-isystem $sys/usr/include/$triplet -isystem $sys/usr/include"
  make -C build -j2 BUILDTYPE=Release better_sqlite3 \
    "CC.target=$triplet-gcc" "AR.target=$triplet-ar" "CXX.target=clang++ --target=$triplet" \
    "LINK.target=$triplet-gcc" "LIBS=-l:libstdc++.so.6 -lm -ldl" \
    "CFLAGS.target=$includes" \
    "CXXFLAGS.target=-nostdinc++ -isystem $sys/usr/include/c++/10 -isystem $sys/usr/include/$triplet/c++/10 $includes -idirafter $sys/usr/include/c++/12" \
    "LDFLAGS.target=--sysroot=$sys -B$lib/ -L$lib -L$sys/lib/$triplet"

  local addon=build/Release/better_sqlite3.node
  python3 "$DIR/tools/check-glibc-compat.py" --arch "$npm_arch" --max-glibc "$MAX_GLIBC" "$daemon" "$addon"
  mkdir -p "$out"
  install -m755 "$daemon" "$out/mi-continuity-linux"
  install -m644 "$addon" "$out/better_sqlite3.node"
)

for target in "${targets[@]}"; do build_target "$target"; done

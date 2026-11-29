#!/usr/bin/env bash
set -euo pipefail

DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
cd "$DIR"

ARCH_MODE="${TARGET_ARCH:-$(uname -m)}"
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
    *)
      echo "Unknown option: $1" >&2
      exit 1
      ;;
  esac
done

chmod +x build-deb.sh build-rpm.sh build-arch.sh build-appimage.sh build-tarball.sh prepare-arm64.sh

build_for_arch() {
  local arch="$1"
  echo "=============================================="
  echo " Building packages for target arch: $arch"
  echo "=============================================="

  if [[ "$arch" == "arm64" && ! -d "$DIR/HyperConnect_AI-arm64" ]]; then
    ./prepare-arm64.sh
  fi

  echo "=== [1/5] Building .deb ($arch) ==="
  ./build-deb.sh --arch "$arch"

  echo "=== [2/5] Building .rpm ($arch) ==="
  if command -v rpmbuild >/dev/null 2>&1; then
    ./build-rpm.sh --arch "$arch"
  else
    echo "Skipped .rpm (rpmbuild not found)"
  fi

  echo "=== [3/5] Building Arch .pkg.tar.zst ($arch) ==="
  if command -v makepkg >/dev/null 2>&1; then
    ./build-arch.sh --arch "$arch"
  else
    echo "Skipped .pkg.tar.zst (makepkg not found)"
  fi

  echo "=== [4/5] Building .tar.gz ($arch) ==="
  ./build-tarball.sh --arch "$arch"

  echo "=== [5/5] Building .AppImage ($arch) ==="
  ./build-appimage.sh --arch "$arch"
}

case "$ARCH_MODE" in
  all)
    build_for_arch amd64
    build_for_arch arm64
    ;;
  x86_64|amd64|x64)
    build_for_arch amd64
    ;;
  aarch64|arm64)
    build_for_arch arm64
    ;;
  *)
    echo "Unsupported --arch value: $ARCH_MODE (expected amd64, arm64, or all)" >&2
    exit 1
    ;;
esac

echo "=== Build outputs ==="
ls -lh hyperconnect-ai_*.deb hyperconnect-ai-*.rpm hyperconnect-ai-*.pkg.tar.zst hyperconnect-ai-*.tar.gz HyperConnect_AI-*.AppImage 2>/dev/null || true

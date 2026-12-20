#!/usr/bin/env bash
# Build and package a Linux release of KubeSpark using Docker.
#
# Usage:
#   scripts/build-release-linux.sh [x86_64|arm64]
#
# Produces dist/releases/KubeSpark-<version>-linux-<arch>.tar.gz with the
# binary, desktop entry, icons, README and LICENSE.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

ARCH="${1:-}"
if [[ -z "$ARCH" ]]; then
  case "$(uname -m)" in
    arm64|aarch64) ARCH=arm64 ;;
    x86_64|amd64) ARCH=x86_64 ;;
    *) echo "Unsupported host architecture: $(uname -m)" >&2; exit 1 ;;
  esac
fi
if [[ "$ARCH" != "x86_64" && "$ARCH" != "arm64" ]]; then
  echo "Usage: $0 [x86_64|arm64]" >&2
  exit 2
fi

if [[ "$ARCH" == "x86_64" ]]; then
  PLATFORM=linux/amd64
else
  PLATFORM=linux/arm64
fi

VERSION="$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"
IMAGE="kubespark-builder:linux-$ARCH"
NAME="KubeSpark-$VERSION-linux-$ARCH"
STAGE="$ROOT/dist/linux/release/$NAME"

docker build --platform "$PLATFORM" -t "$IMAGE" -f packaging/linux/Dockerfile.build packaging/linux

# Thin LTO with multiple codegen units keeps release links within modest
# container memory limits while retaining optimised code.
docker run --rm --platform "$PLATFORM" \
  -v "$ROOT":/src -w /src \
  -e CARGO_TARGET_DIR="/src/target/linux-$ARCH" \
  -e CARGO_PROFILE_RELEASE_LTO=thin \
  -e CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 \
  "$IMAGE" cargo build --release --locked

rm -rf "$STAGE"
mkdir -p "$STAGE/bin" "$STAGE/share/applications" "$STAGE/share/icons/hicolor"
cp "target/linux-$ARCH/release/kubespark" "$STAGE/bin/kubespark"
chmod 755 "$STAGE/bin/kubespark"
cp packaging/linux/com.kubespark.KubeSpark.desktop "$STAGE/share/applications/"
for size in 16 24 32 48 64 128 256 512; do
  install_dir="$STAGE/share/icons/hicolor/${size}x${size}/apps"
  mkdir -p "$install_dir"
  cp "assets/app-icon/png/kubespark-$size.png" "$install_dir/kubespark.png"
done
svg_dir="$STAGE/share/icons/hicolor/scalable/apps"
mkdir -p "$svg_dir"
cp assets/app-icon/kubespark.svg "$svg_dir/kubespark.svg"
cp README.md LICENSE "$STAGE/"

mkdir -p dist/releases
TARBALL="dist/releases/$NAME.tar.gz"
tar -czf "$TARBALL" -C "$ROOT/dist/linux/release" "$NAME"
echo "Built $TARBALL"

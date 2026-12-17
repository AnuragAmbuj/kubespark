#!/usr/bin/env bash
# Build and run KubeSpark as a staged Linux application directory.
#
# Usage:
#   ./run-app-linux.sh [debug|release] [--no-run]
#
#   debug       cargo build + stage (default)
#   release     cargo build --release + stage
#   --no-run    build and stage, but do not launch
#
# The staged app lives in dist/linux/<mode>/KubeSpark and includes the binary,
# a .desktop entry and hicolor icons. XDG_DATA_DIRS is pointed at the staged
# share/ directory so desktop environments can resolve the app icon.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

MODE=debug
RUN=1
usage() {
  sed -n '2,12p' "$0" | sed 's/^# {0,1}//'
}
for arg in "$@"; do
  case "$arg" in
    debug|--debug) MODE=debug ;;
    release|--release) MODE=release ;;
    --no-run) RUN=0 ;;
    -h|--help) usage; exit 0 ;;
    *)
      echo "Unknown argument: $arg" >&2
      usage >&2
      exit 2
      ;;
  esac
done

[[ "$(uname -s)" == Linux ]] || {
  echo "run-app-linux.sh must run on Linux." >&2
  exit 1
}

APP_NAME=KubeSpark
BIN_NAME=kubespark
DIST="$ROOT/dist/linux/$MODE"
APPDIR="$DIST/$APP_NAME"

if [[ "$MODE" == release ]]; then
  cargo build --release --locked
  TARGET="$ROOT/target/release/$BIN_NAME"
else
  cargo build --locked
  TARGET="$ROOT/target/debug/$BIN_NAME"
fi

rm -rf "$APPDIR"
install -Dm755 "$TARGET" "$APPDIR/bin/$BIN_NAME"
install -Dm644 "$ROOT/packaging/linux/com.kubespark.KubeSpark.desktop" \
  "$APPDIR/share/applications/com.kubespark.KubeSpark.desktop"

for size in 16 24 32 48 64 128 256 512; do
  install -Dm644 "$ROOT/assets/app-icon/png/kubespark-$size.png" \
    "$APPDIR/share/icons/hicolor/${size}x${size}/apps/kubespark.png"
done
install -Dm644 "$ROOT/assets/app-icon/kubespark.svg" \
  "$APPDIR/share/icons/hicolor/scalable/apps/kubespark.svg"

echo "Built $APPDIR ($MODE)"
echo "  binary:  $APPDIR/bin/$BIN_NAME"
echo "  desktop: $APPDIR/share/applications/com.kubespark.KubeSpark.desktop"

if (( RUN )); then
  export XDG_DATA_DIRS="$APPDIR/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
  echo "Launching $APPDIR/bin/$BIN_NAME"
  exec "$APPDIR/bin/$BIN_NAME"
fi

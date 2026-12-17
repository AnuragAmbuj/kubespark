#!/usr/bin/env bash
# Build and run KubeSpark as a complete macOS .app bundle.
#
# Usage:
#   ./run-app-mac.sh [debug|release] [--no-run] [--open]
#
#   debug       cargo build + bundle (default)
#   release     cargo build --release + bundle
#   --no-run    build and package, but do not launch
#   --open      launch through LaunchServices instead of running the binary
#
# The bundle is written to dist/macos/<mode>/KubeSpark.app.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

MODE=debug
RUN=1
OPEN=0
usage() {
  sed -n '2,12p' "$0" | sed 's/^# {0,1}//'
}
for arg in "$@"; do
  case "$arg" in
    debug|--debug) MODE=debug ;;
    release|--release) MODE=release ;;
    --no-run) RUN=0 ;;
    --open) OPEN=1 ;;
    -h|--help) usage; exit 0 ;;
    *)
      echo "Unknown argument: $arg" >&2
      usage >&2
      exit 2
      ;;
  esac
done

[[ "$(uname -s)" == Darwin ]] || {
  echo "run-app-mac.sh must run on macOS." >&2
  exit 1
}

APP_NAME=KubeSpark
BIN_NAME=kubespark
BUNDLE_ID=com.kubespark.KubeSpark
DIST="$ROOT/dist/macos/$MODE"
APP="$DIST/$APP_NAME.app"
VERSION="$(awk -F'"' '/^version = / { print $2; exit }' Cargo.toml)"

if [[ "$MODE" == release ]]; then
  cargo build --release --locked
  TARGET="$ROOT/target/release/$BIN_NAME"
else
  cargo build --locked
  TARGET="$ROOT/target/debug/$BIN_NAME"
fi

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$TARGET" "$APP/Contents/MacOS/$BIN_NAME"
chmod 755 "$APP/Contents/MacOS/$BIN_NAME"
cp "$ROOT/assets/app-icon/AppIcon.icns" "$APP/Contents/Resources/AppIcon.icns"
printf 'APPL????' > "$APP/Contents/PkgInfo"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>$APP_NAME</string>
    <key>CFBundleExecutable</key>
    <string>$BIN_NAME</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>$BUNDLE_ID</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>$APP_NAME</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$VERSION</string>
    <key>CFBundleSignature</key>
    <string>????</string>
    <key>CFBundleVersion</key>
    <string>$VERSION</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.developer-tools</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSPrincipalClass</key>
    <string>NSApplication</string>
    <key>NSSupportsAutomaticGraphicsSwitching</key>
    <true/>
</dict>
</plist>
PLIST

# Ad-hoc signing keeps the local bundle coherent for macOS services and
# permissions without requiring a developer certificate.
if command -v codesign >/dev/null 2>&1; then
  codesign --force --sign - --timestamp=none "$APP" >/dev/null
fi

echo "Built $APP ($MODE)"

if (( RUN )); then
  if (( OPEN )); then
    echo "Opening $APP"
    open -n "$APP"
  else
    echo "Launching $APP/Contents/MacOS/$BIN_NAME"
    exec "$APP/Contents/MacOS/$BIN_NAME"
  fi
fi

#!/usr/bin/env bash
# Regenerate the committed KubeSpark app icons from the SVG sources.
# Requires: rsvg-convert, iconutil (macOS), python3.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ICON_DIR="$ROOT/assets/app-icon"
PNG_DIR="$ICON_DIR/png"
ICONSET="$ICON_DIR/AppIcon.iconset"

command -v rsvg-convert >/dev/null || {
  echo "rsvg-convert is required (brew install librsvg)" >&2
  exit 1
}
command -v iconutil >/dev/null || {
  echo "iconutil is required (run this on macOS)" >&2
  exit 1
}
command -v python3 >/dev/null || {
  echo "python3 is required to assemble the Windows .ico" >&2
  exit 1
}

mkdir -p "$PNG_DIR"
rm -rf "$ICONSET"
mkdir -p "$ICONSET"

# Linux/Windows: square, full-bleed icon.
for size in 16 24 32 48 64 128 256 512 1024; do
  rsvg-convert -w "$size" -h "$size" "$ICON_DIR/kubespark.svg" \
    -o "$PNG_DIR/kubespark-$size.png"
done

# macOS: Apple HIG 1024 canvas with an 824 rounded-square body.
for spec in "16 icon_16x16.png" "32 icon_16x16@2x.png" \
            "32 icon_32x32.png" "64 icon_32x32@2x.png" \
            "128 icon_128x128.png" "256 icon_128x128@2x.png" \
            "256 icon_256x256.png" "512 icon_256x256@2x.png" \
            "512 icon_512x512.png" "1024 icon_512x512@2x.png"; do
  size="${spec%% *}"
  name="${spec#* }"
  rsvg-convert -w "$size" -h "$size" "$ICON_DIR/kubespark-macos.svg" \
    -o "$ICONSET/$name"
done
iconutil -c icns "$ICONSET" -o "$ICON_DIR/AppIcon.icns"
rm -rf "$ICONSET"

# Windows .ico: embed PNG-compressed entries (Vista+).
python3 - "$PNG_DIR" "$ICON_DIR/kubespark.ico" <<'PY'
import struct
import sys
from pathlib import Path

png_dir = Path(sys.argv[1])
out_path = Path(sys.argv[2])
sizes = [16, 24, 32, 48, 64, 128, 256]
images = [(size, (png_dir / f"kubespark-{size}.png").read_bytes()) for size in sizes]

header = struct.pack("<HHH", 0, 1, len(images))
offset = 6 + 16 * len(images)
entries = bytearray()
payload = bytearray()
for size, data in images:
    dimension = 0 if size == 256 else size
    entries += struct.pack(
        "<BBBBHHII", dimension, dimension, 0, 0, 1, 32, len(data), offset
    )
    payload += data
    offset += len(data)
out_path.write_bytes(header + entries + payload)
PY

echo "Wrote:"
echo "  $ICON_DIR/AppIcon.icns"
echo "  $ICON_DIR/kubespark.ico"
echo "  $PNG_DIR/kubespark-{16,24,32,48,64,128,256,512,1024}.png"

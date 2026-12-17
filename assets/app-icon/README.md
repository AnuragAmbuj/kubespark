# KubeSpark app icon

- `kubespark-logo.svg` — the supplied KubeSpark lockup (mark, wordmark and subtitle).
- `kubespark-macos.svg` — macOS app icon source following Apple's HIG icon grid
  (824 × 824 rounded square on a 1024 × 1024 canvas, with a baked-in soft shadow).
- `kubespark.svg` — square, full-bleed mark used for Linux and Windows icons.
- `AppIcon.icns` — macOS app bundle icon.
- `kubespark.ico` — Windows executable icon (16–256 px).
- `png/kubespark-*.png` — Linux hicolor icon theme sizes.

The app icons use the mark only. Wordmarks and subtitles disappear at Dock,
taskbar and launcher sizes, so they are intentionally kept out of the icon grid.

Regenerate after editing the SVG sources with `scripts/generate-app-icons.sh`
(macOS with `rsvg-convert`, `iconutil` and Python 3).

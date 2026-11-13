# Build WP app icon

The word **build** in white over **wp** in a white tag, on a rounded indigo tile (`#6366f1` to
`#4338ca`, the app's accent, `theme::BRAND` `#4f46e5`, in between). The lettering is DM Sans Bold,
the app's own font, converted to outlines so the icon looks the same everywhere.

## Geometry

A 512-unit tile with 110-unit corners. The macOS icons pad the tile onto Apple's 824/1024 icon
grid; every other render uses the full tile.

## Files

- `build-wp-source.svg`: the icon with its lettering as text, to edit.
- `build-wp.svg`: the master SVG with the lettering as outlines (also the hicolor scalable icon).
- `build-wp-1024.png`: 1024 px render of the tile.
- `build-wp.icns`: macOS bundle icon.
- `build-wp.ico`: Windows icon (16, 20, 24, 32, 40, 48, 64, 128, 256).
- `hicolor/<size>/apps/ai.storyteller.build-wp.png` (16–512) and
  `hicolor/scalable/apps/ai.storyteller.build-wp.svg`: Linux icon theme.
- `packaging/icons.sh`: makes every other file above from the SVG. The app draws the SVG itself
  at the exact pixel size (title bar, welcome screen); the window icon is the 256 px PNG.

## Regenerate

```sh
# Lettering to outlines (needs usvg: cargo install usvg), then add viewBox="0 0 512 512" to the
# <svg> element it writes:
usvg --skip-system-fonts --use-font-file assets/fonts/DMSans-Bold.ttf \
  assets/app-icon/build-wp-source.svg assets/app-icon/build-wp.svg
# Every render (needs resvg on PATH: cargo install resvg; the .icns needs macOS's iconutil):
packaging/icons.sh
```

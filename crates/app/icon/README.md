# oyez app icon: the flag

A crier's flag on its pole, folded once, `OYEZ.` on it (decisions.md §2): a night flag on a bone
body in the light appearance, a bone flag on night in the dark. The box stays the brand; its
master and rules are in [`brand/oyez/`](../../../brand/oyez/README.md). This folder is what the
app ships.

## Files

- `AppIcon.icns`: the light icon, the bundle's (`CFBundleIconFile`), and compiled into the binary
  for the Dock (`src/dock_icon.rs`).
- `AppIcon-dark.icns`: the dark icon, compiled into the binary: while oyez runs, the Dock shows
  the one for the Mac's appearance and follows it when it changes. Before it runs (Finder, the
  DMG), the light one is the default: macOS takes a dark appearance there only from an asset
  catalog compiled by Xcode, and oyez builds without Xcode (decisions.md §2).
- `AppIcon.iconset/`, `AppIcon-dark.iconset/`: the same icons as Apple's 10 standard PNGs, to
  rebuild each `.icns` on a Mac:
  `iconutil -c icns AppIcon.iconset -o AppIcon.icns`, and the same for `AppIcon-dark`.

## Grid

- 1024 × 1024 canvas, body 824 × 824, corner radius 185 (Apple's macOS icon grid). Vector masters:
  `brand/oyez/assets/Logos/oyez-app-icon-1024.svg` and `oyez-app-icon-dark-1024.svg`.
- The 16, 32 and 64 px sizes have masters of their own, drawn on their pixel grids
  (`oyez-app-icon-16.svg`, `-32`, `-64`, and their `-dark-`): at 16 and 32 the flag alone, its
  letters gone. The 16 @2x is the 32, the 32 @2x the 64.
- Only bone `#ECE8DF` and night `#0E0F13`, never lime: the icon never changes with agents' state
  (decisions.md §2).

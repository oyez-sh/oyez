# Flag

The app icon's flag, waving: `OYEZ.` on a flag on its pole, for the website (David, 30 December
2026). The app icon itself is in `../Logos/` (`oyez-app-icon-*`); this is the same flag, set loose.

## Files

| file                         | what it is                                                                   |
| ---------------------------- | ---------------------------------------------------------------------------- |
| `oyez-flag-bone.svg`         | the bone flag, waving, for night grounds: SVG `<animate>`, a 1.6 s loop      |
| `oyez-flag-night.svg`        | the night flag, waving, for bone grounds; the same drawing, colours swapped  |
| `oyez-flag-bone-still.svg`   | the bone flag, still: for `prefers-reduced-motion`, and wherever it must not move |
| `oyez-flag-night-still.svg`  | the night flag, still                                                        |
| `oyez-flag-on-night.mp4`     | the bone flag on a night ground, 1080 × 1080, H.264, 9.6 s: social posts     |
| `oyez-flag-on-bone.mp4`      | the night flag on a bone ground, the same                                    |
| `oyez-flag-on-night.gif`     | the bone flag on night, 720 × 560: where neither SVG nor video plays (a README, an email) |
| `oyez-flag-on-bone.gif`      | the night flag on bone, the same                                             |
| `embed.html`                 | how a page shows it: a `<picture>` giving the still to people who turned motion off |

## Rules

- **On the web, the SVG:** about 96 KB, sharp at every size, no script. Its colour is the SVG's
  `color` (`currentColor`), bone or night, nothing else; never lime, never a meaning colour.
- **Motion is optional.** Every place that shows it waving shows the still under
  `prefers-reduced-motion: reduce`, as `embed.html` does.
- The videos and GIFs are for where an SVG cannot go. Never scale a GIF up.
- Copy the files; never redraw or retime the flag.
- The repo's own `README.md` shows the SVGs from here, as `embed.html` does, bone or night with
  GitHub's theme: moving or renaming them breaks it.

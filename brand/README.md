# brand: what oyez looks like outside the app

Start here to find any mark, file or rule of oyez's identity. What oyez says, and the brand's
decisions, are [`positioning.md`](../positioning.md) §8 and [`decisions.md`](../decisions.md) §2:
they win over anything in this folder. The app's own look (its screens, theme and tokens) is not
here: it is `mockups/` and `crates/app/src/theme.rs` (decisions.md §16).

## Where things are

| Looking for                                  | Where                                     | Notes |
| -------------------------------------------- | ----------------------------------------- | ----- |
| the brand's rules: colours, type, the marks  | `oyez/README.md`, `oyez/volume.md`, `oyez/voice.md` | where they differ from the docs: `oyez/boards/README.md` |
| the brand's colour and type tokens           | `oyez/tokens.css`, `oyez/tokens.json`     | |
| the box, the wordmark, `O.`                  | `oyez/assets/Logos/` (`oyez-box-*`, `oyez-wordmark-*`, `oyez-monogram-*`) | SVG masters, 2400 px PNGs |
| **the app icon**, the flag                   | `oyez/assets/Logos/oyez-app-icon-*`       | the masters: light unsuffixed, dark `-dark-`; 1024, and 64, 32, 16 each drawn on its own grid |
| the app icon as the app ships it             | `../crates/app/icon/`                     | iconsets and `.icns`, built from the masters (its README) |
| **the waving flag**, for the website         | `oyez/assets/Flag/`                       | animated SVG, stills, video and GIF (its README); the repo's `README.md` shows it: never move it |
| the terminal banner (`oyez --help`)          | `oyez/assets/Terminal/`                   | read by `crates/core/src/banner.rs`: never move it |
| the display face, Oyez Display               | `oyez/font/`                              | built by its own script (its README) |
| boards: the identity on one page each        | `oyez/boards/`                            | made before the flag: they show the box as the app icon |
| the HTML the boards were drawn in            | `oyez/creative-work/`                     | design references, not code |
| **art**: posters, stickers, tape             | `art/`                                    | not used anywhere yet; what each piece is and says (its README) |
| the brief to a design studio                 | `studio-brief.md`                         | |

## Where they came from

- `oyez/`: the design system, direction B, "the box" (David, 11 December 2026), saved from two
  exports of the design tool (`oyez/boards/README.md`). Its generated files (`manifest.json`,
  `api/`) still list only the box's era: they are not the index, this file is.
- The app icon, the flag and the art: David, 30 December 2026. The icon's final drawing came as
  `~/oyez/oyez-icon-final`, where `bone-alternate` is the light icon and `default` the dark one;
  an earlier, miscentred drawing (`~/oyez-icon-windy-closer`) is superseded, never used.

## Adding to it

- A new mark goes under `oyez/assets/<Group>/`, a new piece of art under `art/`: masters as
  outlined SVG, renders beside them, and a line in that folder's README and in the table above.
- Bone `#ECE8DF` and night `#0E0F13` only. Lime, blue and coral are the product's meanings,
  never the brand's.
- Copy a master wherever it is used (the site, the app); never redraw it.

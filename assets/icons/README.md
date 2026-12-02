# Vector button icons

Real SVG icons for buttons, tinted at runtime through iced's `svg` widget
(`art::svg_icon`), so one file serves every state colour.

Source: [Feather Icons](https://feathericons.com/) v4.29.2, distributed under
the MIT license (same as this project). Copyright (c) 2013-2023 Cole Bemis.

| File                 | Feather icon   | Used for                      |
| -------------------- | -------------- | ----------------------------- |
| `play.svg`           | `play`         | Launch: PLAY (filled polygon) |
| `download.svg`       | `download`     | Launch: DOWNLOAD              |
| `loading.svg`        | `loader`       | Launch: LOADING               |
| `installing.svg`     | `arrow-down`   | Launch: INSTALLING            |
| `starting.svg`       | `clock`        | Launch: STARTING              |
| `running.svg`        | `disc`         | Launch: RUNNING               |
| `repair.svg`         | `tool`         | Launch: REPAIR                |
| `update.svg`         | `refresh-cw`   | Launch: UPDATE                |
| `chevron-right.svg`  | `chevron-right`| Card header: "View All"       |
| `window-minimize.svg`| `minus`        | Title bar: minimize           |
| `window-maximize.svg`| `square`       | Title bar: maximize           |
| `window-restore.svg` | `copy`         | Title bar: restore            |
| `window-close.svg`   | `x`            | Title bar: close              |

The icons keep Feather's `stroke="currentColor"` markup; the launcher always
applies an explicit tint, so the intrinsic colour is never rendered as-is.
`play.svg` deviates from upstream by filling the polygon, which reads better as
the primary action.

`navigation.svg` predates this set: it is the source of the raster
`navigation.rgba` sidebar strip, baked offline with ImageMagick (see
`docs/DESIGN-RESEARCH.md`), and does not go through the runtime SVG path.

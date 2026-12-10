# Phase 03 · Design system

**Design target and delivery notes.** Phase 03 implements the central palette, system sans-serif, outline glyphs, single version preview, button states and keyboard focus. The profile links directly to Accounts. The compact menu expands inline. The disabled Launch uses a blue outline and subdued fill. The active card has a continuous cyan focus frame, blue rim at rest, a white pixel-font version ID over the artwork. Paired navigation symbols are drawn from Averion’s original glyph strip. Popovers, live status components and backend-dependent actions in the design contract below remain prospective. The visual anchor is a wide terrain scene framed by a single selected-version preview. Blue means “act”, cyan marks the current choice or keyboard focus. Reserve saturated fills for Launch. The current behavior is documented in [UI design](UI-DESIGN.md). Dimensions below are logical pixels at application scale 1.

## Palette and surfaces

| Semantic role | HEX | Use |
|---|---|---|
| Window background | #0D1522 | Base behind artwork and page canvas |
| Sidebar / header | #121D2C / #0E1725 | Fixed navigation rail and top bar |
| Card / elevated surface | #182336 | Content panels, dashboard cards and pressed nav pills |
| Secondary card | #1B293D | Nested panels and list rows |
| Border / divider | #26364B | Subtle one-pixel rules and card rims |
| Selected navigation | #1D2D46 | Active sidebar pill fill |
| Primary blue | #2678F5 | Action fill, indicator, links, focus |
| Text / secondary / muted | #F1F4F9 / #9AA8BC / #738198 | Titles, body copy, metadata respectively |
| Success / warning / error | #82DEA9 / #F2C475 / #FF9B9B | Status symbol and short text on dark surface |
| Window close hover / press | #D83B3B / #B02E30 | Title-bar close button fill while hovered or pressed; the only saturated non-blue fill |

**Contrast check.** Calculated from linearized sRGB relative luminance, using (lighter + 0.05) / (darker + 0.05). On the lightest neutral surface #243447, primary, secondary and muted text measure **11.65, 7.88 and 6.10** to 1. Success, warning and error measure **7.83, 7.80 and 6.28**. Dark label against default, hover and pressed blue measures **6.47, 8.18 and 4.99**. Disabled label on disabled fill is **6.42**. Cyan on selected fill is **8.07**. Strong boundary on elevated is **4.07**. Divider is decorative. A cyan ring needs a dark spacer around a bright blue button. For navigation tint, cap the brightest possible composite or use an opaque underlay and measure the actual result. Recheck native renders at smallest text size and worst crop. These calculations cover solid pairs only. [WCAG contrast rationale](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html)

## Type, geometry and icons

Use the platform sans-serif resolved by Iced's system font stack. Segoe UI on Windows and a locally installed Noto Sans on Linux are candidate faces if explicit selection becomes necessary. Fall back to generic sans-serif, then the system's glyph fallback. Use monospace sparingly for diagnostic identifiers. No font download. Test long localized names, glyph coverage, weight substitution and enlarged text on each OS.

| Role | Size / line height | Weight |
|---|---|---|
| Hero release number | 80 / 86 tall, 46 / 52 compact | Bold (700), Minecraft font |
| Page heading | 32 / 38 | Bold (700) |
| Card heading | 18 / 22 | Bold (700) |
| Info-bar value | 17 / 22 | Bold (700) |
| Hero description / launch label | 23 / 28 tall, 18 / 24 compact | Medium (500), Minecraft font |
| Family card identity | 32 cover, 20 title (26 / 16 compact) | Medium (500), Minecraft font |
| Body / secondary button | 15 / 22 | Regular (400) |
| Metadata, source, type and session labels | 13 / 18 | Regular or medium |
| Uppercase labels and section tags | 11 / 14 | Medium (500) |

Use sentence case. Preserve the exact casing of version IDs and usernames. Space scale **4, 8, 12, 16, 20, 24, 32**. Use 4 for icon/indicator detail, 8 between related labels, 12 between cards, 16 inside panels, 20 between related sections and 32 at wide window edges. Radii **8** for controls and cards, **12** for the Versions family card, where the cover art, the identity fade and the button frame share one radius so the corners read as a single shape, **6** for artwork tiles and **3** for thin rails. The tiny-skia renderer ignores `Image::border_radius`, so the Versions cover carries that 12 px arc in its own pixels while the fade and the frame use the style radius. Keep the selected card's two short cyan corner marks square, an Averion cue derived from the scene's stepped horizon. Reserve the stronger outline for state or focus.

Use one 24-unit outline icon family with approximately 2-unit strokes. Render navigation symbols at 18–20 logical pixels beside text. Suggested Lucide names in navigation order: House, Layers, Puzzle, CircleUserRound, Settings, Newspaper, UsersRound. Triangle Play accompanies Launch. Icons communicate function through paired text or an explicit action name. Check final subset and notices before use. Keep the generic avatar square with rounded corners so it reads as a portrait at small sizes. [Icon rights](DESIGN-RESEARCH.md#asset-provenance-and-release-decision)

## Components and interaction contract

| Component | Geometry, state and behavior |
|---|---|
| Window chrome | Undecorated Iced window; header is a draggable 80 px strip, sidebar is a fixed 212 px rail. Header carries the three window glyphs and, on Accounts and Versions, the page title (Profile and Versions) at the left. |
| Sidebar | 212 px rail: 80 px brand block, then 44 px nav pills (36 px in compact mode) inset 12 px and grouped by a divider under a `MORE` tag. Selected pill is `#1D2D46` with a 3 px blue rail on its left edge; brand, nav icons and footer text share one 27 px column. Footer carries the logo and `Averion Launcher v0.1.0` inside a bordered `#182336` card. |
| Hero | Full-bleed cover upscaled to the card plane, a bottom-up dark scrim, and a content column pinned to the bottom. Height is derived from the window so the whole dashboard fits: `clamp(window − header − lower, 260, 560)`. Tall mode (≥ 400 px) uses 80/23 px type; compact uses 46/18 px. |
| Launch | Split control: a Minecraft-font `PLAY`/`DOWNLOAD`/`INSTALLING`/`RUNNING`/`LOADING`/`REPAIR` button plus a 52 px chevron that opens the version preview. Below it, a status line, a progress bar, `CANCEL`/`RETRY` and the F1 disclosure. |
| Info bar | 100 px, three equal sections split by 1 px rules: Account, Java Runtime, Latest News. Icon, uppercase label, value and kind. |
| Dashboard | Two cards, 62 / 38 width share, 20 px gap, 212 px tall: Latest Versions (5 family tiles, selected gets a blue border and a Fabric badge) and Announcements (grass glyph, source, body). |
| Profile | No outer card: the title lives in the header and one Create account button opens a popup menu for Microsoft sign-in, device-code sign-in and an offline profile; each entry then opens its detail form as a 440 px centred dialog on a dimmed backdrop (the offline dialog's backdrop press closes it, sign-in dialogs rely on explicit cancel controls). Saved accounts appear as a row of equal 176 px skin tiles carrying bust, name, type and a cyan Active tag, plus a corner remove control. Disabled sign-in keeps its written reason. |
| Versions | No outer card: the title lives in the header and the family gallery runs directly on the window background at full page width. Each family card is its cover art with the release number and name printed over a bottom-up dark fade in the Minecraft font, 12 px rounded corners shared by the art, the fade and the button frame, a cyan Selected badge at the top corner of the current family, and the standard button press and focus states. Cards hold a stable ~256 px shape and the gallery gains a column as the window widens, so cards never stretch. Activating a card still opens the centred release picker. |
| Empty state | In the affected region, one sentence identifying what is absent. Add one available recovery action only if meaningful. Maintain the slot for the version stage or announcement row. |

**Input rules.** Use logical reading order, Tab and Shift+Tab in both directions, Enter/Space on actionable controls and Escape for transient UI. A pointer press cancels when released outside. Prevent double activation while work is pending. Keep labels visible in compact layouts or expose them in the keyboard-operable More list. Disabled controls do not dispatch actions or take a tab stop. Show the reason in normal reading order. Selected, pressed and focused are independent states, and the cyan focus ring is a keyboard cue: Tab and Enter show it on the control the keyboard is on, while a pointer press clears it, so clicking a button, nav pill or card never leaves an outline behind. Errors do not steal focus on background completion. After explicit navigation, focus the new page heading or first relevant control. Preserve F1 on Home.

**Review conditions.** Test focus visibility over the brightest scene, traversal with More, the Create account menu and the detail dialogs open, long labels, 125-200% scale, distinct text cues with color removed, and zero-motion operation. Verify actual assistive technology behavior on Linux and Windows. Stock button focus and the missing semantic tree are explicit risks in the [feasibility record](ICED-DESIGN-FEASIBILITY.md).

The version label uses the user-supplied Minecraft Medium TrueType face by Craftron Gaming. The supplied archive contains no separate license text. [Font listing](https://www.dafont.com/minecraft.font)

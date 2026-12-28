# Design

Shunno takes its principles from Apple's design: calm surfaces, one accent, the page before the interface.
It does not copy Apple: no Apple fonts, icons, colour values, images or wording. What is not Shunno's own
comes from open source with a licence that allows it.

## Principles

1. The page comes first. The toolbar, menus and panels stay quiet: no shadows, no gradients.
2. One accent. Blue means "on", "selected" or "press me", and nothing else. Red means an error or deleting.
3. Layers are told apart by a change of surface and a hairline.
4. Motion explains where something came from. It is short, and off when Windows asks for less motion.
5. Plain words, for people who are not technical.

## Sources

| Part | Source | Licence |
|---|---|---|
| Accent `#0062eb`, logo | Shunno | own |
| Greys, reds, purple, group colours | Radix Colors 3.0.0 | MIT |
| Icons | Lucide 1.96.0 | ISC, some MIT (Feather) |
| Typeface | Inter, latin subset 6.0.0 | SIL OFL 1.1 |

The logos of search engines belong to their owners and only name the engine.

## Tokens

Defined in `:root`, `body` and `body.dark` of `src/ui_chrome.rs`; components use the names, never the values.

| Token | Light | Dark | For |
|---|---|---|---|
| `--primary` | `#0062eb` | `#0062eb` | accent fills |
| `--link`, `--focus` | `#0062eb` | `#70b8ff` | accent as text, glyph or outline |
| `--ink` | `#1c2024` | `#edeef0` | text |
| `--ink-2` | `#60646c` | `#b0b4ba` | helper text |
| `--canvas` | `#ffffff` | `#212225` | toolbar, cards |
| `--ground` | `#f0f0f3` | `#18191b` | behind cards, panels |
| `--hairline` | `#d9d9e0` | `#363a3f` | lines and borders |
| `--red` | `#ce2c31` | `#ff9592` | errors, deleting |

- **Corners:** 16 px for every surface, the browser window included; 8 px for compact controls; pills for search and the main action.
- **Type:** 10, 12, 14, 17 and 21 px, in weights 400 and 600.
- **Press:** every button shrinks to 95 percent.
- **Contrast:** interface text has at least 4.5 to 1; letter tiles that stand in for site icons are the exception.

Native colours that must match: `set_frame_theme` and `page_background` (main.rs), `RADIUS` (window_shape.rs).
`the_interface_follows_the_design_tokens` in `tests/core_tests.rs` checks sizes, weights, shadows, gradients
and that no Apple font or colour value is used.

## Adding something

Take an icon from Lucide, a colour from the tokens, and note any new source with its licence in the table
above and in THIRD_PARTY_NOTICES.md.

# puta-app

Desktop shell of Puta (ಪುಟ), a PageMaker 7 style typesetting application, built on
egui/eframe. It uses `puta-core` for the document model and `puta-text` to shape and
flow story text, so Kannada, Devanagari, Tamil and Telugu show correct conjuncts.

Run: `cargo run -p puta-app` (Linux needs libxkbcommon-x11 and a GL/Vulkan driver).

## Layout

| file | role |
|---|---|
| `app.rs` | menus (9 PageMaker menus), tabs, start screen ("Namaste"), command dispatch, palettes |
| `commands.rs` | `Cmd` enum, menu definitions, keyboard shortcuts |
| `canvas.rs` | publication window: pasteboard, pages, guides, rulers, scrollbars, tools, text caret |
| `render.rs` | `PageRenderer` trait + egui implementation (swap in `puta-render` here) |
| `engine.rs` | story flow through threaded text blocks (cached per revision) and glyph rasteriser |
| `panels.rs` | toolbox, control palette (object / character / paragraph), page icons, Colors/Styles/Layers/Master Pages |
| `dialogs.rs` | Document Setup, Preferences, Define Styles, Character, Paragraph, Indents/Tabs, Hyphenation, … |
| `story_editor.rs` | Story Editor window with style names in a left column |
| `ops.rs`, `state.rs` | document operations, per-publication state and snapshot undo/redo |
| `hooks.rs` | stubs for Export PDF/HTML/IDML, Place, Acquire, PageMaker/IDML open ("not yet wired" toast) |
| `shot.rs` | headless screenshot tour |

## Screenshots under Xvfb

```sh
PUTA_SCREENSHOT_DIR=/tmp/shots xvfb-run -a -s "-screen 0 1440x900x24" target/debug/puta-app
```

Builds a Letter demo publication (rectangle, ellipse, line and a two-block threaded Kannada
story), walks through the main screens, writes PNGs and exits.

## Shortcuts

Tools: Shift+F2 pointer, F3 rotate, F4 line, F5 constrained line, F6 rectangle, F7 ellipse,
F8 text, F9 crop, F10 polygon, F11 zoom, F12 hand. Ctrl+Tab / Ctrl+Shift+Tab switch
publications, Ctrl+Shift+T reopens a closed one. See Help ▸ Keyboard Shortcuts for the rest.

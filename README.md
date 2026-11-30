# Puta (ಪುಟ — Kannada for "page")

A standalone desktop typesetting application in Rust: PageMaker-style layout
(9 menus, 14-tool toolbox, control palette, master pages, text blocks, story editor),
opens PageMaker 5/6/6.5/7 publications, InDesign IDML/INDD, Word/RTF/text; exports PDF,
IDML and HTML; converts legacy ASCII Indic fonts (Praja, Nudi, Baraha, Chanakya,
Nalanda, Anu, Shree-Tel, Eenadu, Vaartha …) to Unicode and back; ships every
publisher page size (catalogue referenced from print.wiki).

## Workspace

| crate | purpose |
|---|---|
| `puta-core` | document model, units, page-size catalogue |
| `puta-text` | shaping (rustybuzz), fonts, line breaking, composition |
| `puta-render` | page rasterising (tiny-skia), PDF export (pdf-writer) |
| `puta-pagemaker` | PM5 / PM6 / P65 / PMD / PMT importer |
| `puta-indesign` | IDML import/export, INDD/INX best-effort import |
| `puta-legacy-fonts` | ASCII ↔ Unicode font conversion, transliteration |
| `puta-office` | DOCX / RTF / TXT import |
| `puta-cli` | command-line converter |
| `puta-app` | the desktop application (egui/eframe) |

Build: `cargo build --release`; run: `cargo run -p puta-app`.

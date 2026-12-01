# puta-indesign

Pure-Rust support for Adobe InDesign files. InDesign does not need to be installed.

| Format | Read | Write | Notes |
|---|---|---|---|
| IDML | Yes, lossless | Yes | Typed model; unmodelled attributes and elements are kept, so reading and writing back loses nothing |
| INDD / INDT 3.0–20.x | Yes | No | Header, XMP metadata, fonts, swatches, thumbnail; the whole document through `indd-utils` → IDML |
| INDD 1.x/1.5 | Detected only | No | Different container (`FileKind::LegacyIndd`) |
| INX (CS2/CS3) | Best effort | No | Detects the format, parses the element tree, decodes typed values, extracts story text; no public samples to test against |

API: `probe`, `read_idml`, `write_idml`, `read_indd` / `read_indd_with`, `read_inx`.
For new documents, `IdmlDocument::new_blank`, `Story::from_paragraphs` and
`IdmlDocument::add_text_story` build content. New paragraphs that contain
Indic text default to the World-Ready Paragraph Composer (`HL Composer Optyca`).

Feature `indd-convert` (on by default) enables full INDD conversion.
See `THIRD_PARTY.md` for licences.

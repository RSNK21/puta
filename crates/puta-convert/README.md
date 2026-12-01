# puta-convert

Conversions between external publishing formats and the Puta `Publication`
model, plus layout to display lists and export.

```rust
let (publication, report) = puta_convert::open_any("brochure.pmd")?;
for f in &report.fonts {
    println!("{} ({}) -> {} at {:.0}%", f.legacy_name, f.encoding, f.suggested_font,
             f.suggested_size_ratio * 100.0);
}
puta_convert::export::export_to_path(&publication, "brochure.pdf",
                                     &puta_convert::open::default_fonts())?;
# Ok::<(), puta_convert::ConvertError>(())
```

## Support matrix

| Format | Import | Export | Notes |
|---|---|---|---|
| `.puta` | ✅ | ✅ | native file (`puta-core`) |
| PageMaker 4–7 (`.pmd .pm7 .p65 .t65 .pmt .pm6 .pt6 .pm5 .pm4`) | ✅ | – | page setup + catalogue size, pages, masters (by name; left/right guessed), rect/ellipse/polygon/line with stroke/fill, rotation/skew, groups, embedded images, text blocks with threading, char/para runs, style names, colours, fonts. PM3/unknown: recovered text autoflowed |
| IDML | ✅ | ✅ | spreads/pages, masters, frames + threading, shapes, images (links), groups, layers, guides, swatches/tints, para/char styles, stories; export sets World-Ready composer on Indic paragraphs |
| INDD / INDT | ✅ | – | via `indd-utils` → IDML; skeleton (size, pages, swatches) when conversion fails |
| INX | best effort | – | story text only |
| DOCX / RTF / Tagged Text / TXT | ✅ | Tagged Text, TXT | one story autoflowed into column blocks; styles; tables as tab-separated rows; footnotes appended as text; images kept unplaced |
| PDF | – | ✅ | `layout` → `puta-render::write_pdf` (CID fonts, subsetting) |
| HTML | – | ✅ | semantic `<article>/<p>/<span>`, styles as CSS classes, `lang` on converted Indic text |

## Smart open

`smart_open` finds runs whose font is a legacy 8-bit Indic layout
(`puta_legacy_fonts::detect_encoding`), decodes them to Unicode, sets a
replacement family per script (Noto Sans Kannada/Telugu/Devanagari by
default, overridable), keeps the original name in `CharFormat::legacy_font`
and resizes using measured widths (`puta_text::measure_text`) when both fonts
are installed, else per-layout average advances. `export_legacy` converts
Unicode runs back to legacy codes for PageMaker workflows.

## Known gaps

* PageMaker: Mac Roman legacy-font runs are re-coded through Windows-1252;
  ruler guides, text wrap and master assignment are not in the reader yet.
* IDML: embedded image bytes, paragraph rules, tabs, text wrap and footnotes
  are not mapped; double-sided setups export as single pages.
* Layout: hatch fill patterns are drawn as a light tint; text wrap is ignored.

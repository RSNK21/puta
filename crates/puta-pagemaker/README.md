# puta-pagemaker

Pure-Rust reader for Aldus/Adobe PageMaker publications. `read(path)` /
`read_bytes(bytes)` return a crate-local `PmDocument`; `dump(bytes)` prints the
header, record table and decoded records (see `examples/pmdump.rs`).

Geometry is converted from twips with a page-centre origin to PostScript
points with the origin at the top-left of each page (y down). Story text is
decoded one byte → one `char` (Windows-1252 for Windows files, Mac Roman for
Mac files) and every character run also carries its `raw` bytes and
`font_name`, so legacy 8-bit Indic fonts can be converted downstream.

## Version support

| Version | Container | Detection | Record table | Shapes | Text & runs | Pages/settings | Colours | Confidence |
|---|---|---|---|---|---|---|---|---|
| 6.5 / 7.0 (.p65 .pmd .pm7 .t65 .pmt) | OLE2 `PageMaker` stream | ✅ | ✅ | full (258 B): rect, ellipse, polygon, line, text frame, bitmap/metafile, groups, rotation | full char + paragraph runs, threading slices, stored lines | full: size, margins, columns, numbering, unit | RGB/CMYK/HLS | **verified on `shapes.pmd`** (LE) |
| 6.0 (.pm6 .pt6) | OLE2 | ✅ | ✅ | 136 B: shared prefix (type, bbox, id, xform, stroke/fill codes, text-frame ids, picture fields); fill tint defaults to 100 | as 6.5 (assumed) | as 6.5 (assumed) | as 6.5 (assumed) | synthetic tests only |
| 5.0 (.pm5 .pt5) | flat | ✅ | ✅ | 78 B: shared prefix as 6.0 | text, font, size, leading, colour, style bits, h-scale; paragraph alignment/indents | page size/margins (assumed 6.5 offsets); page side by parity | names only | synthetic tests only |
| 4.x (.pm4 .pt4) | flat | ✅ | ✅ | 58 B: type, bbox, id, picture data/crop | as PM5; stories not linked to frames | as PM5 | names only | synthetic tests only |
| 3.x and unknown | flat | ✅ (marker at 2) | – | – | heuristic text recovery (`text_only = true`) | – | – | – |
| Mac (big-endian) any of the above | same | ✅ `99 FF` | ✅ | pairs de-swapped (y,x → x,y) | Mac Roman | same as Windows | same | synthetic tests only |

Images: embedded TIFF/WMF/PICT bytes are concatenated from the picture's data
sequence and the following one, as PageMaker writes them in two chunks. Crop
(pixels), original size and link id are read for PM4+; link paths come from
type-0x10 records matched by link id.

## Not determined (kept raw or omitted)

* Facing-pages/double-sided option bits (`PageSetup::options` is raw; page
  sides come from each page record's side flag).
* Master ↔ page assignment; master side; master records are parsed as a
  36-byte header followed by a page body (shape sequence at +0x26).
* Ruler guides (not located), tab stops (type 0x0C kept raw per story),
  style-sheet attribute blocks (kept raw; names and ids decoded).
* Layer membership of shapes, image crop/scale beyond the stored fields,
  image control settings, tint-colour base references.
* Line-break, non-breaking space and non-breaking hyphen bytes (no public
  source; undocumented control bytes decode as spaces). Known codes:
  0x05 en dash, 0x06 em dash, 0x09 tab, 0x0D paragraph, 0x15–0x17
  discretionary hyphen, 0x18 page number (decoded as U+E000), 0x19 em space,
  0x1A en space, 0x1B thin space.
* PM4/PM5/PM6.0 layouts beyond the shared fields, Mac bit-field order.

## Source conflicts

PM4/PM5 record sizes follow the Old File Viewer format notes (page 286/290,
colour 64/86, text block 34/36, character run 26/30, paragraph run 70/76).
Oletoy's size table disagrees for PM5 (page 472, colour 210, paragraph 80).
All sizes live in `records::schema_for`, so a real sample can settle this
with a one-line change.

## Verified PM 6.5 offsets beyond the research report

* Document settings: resolution at 0x576, greek at 0x578, unit at 0x8AE,
  margin boxes at 0x8BA (the report's sample margins were 1"/0.75", not 0.5").
* Page record: column counts 0x10/0x12, gutters 0x1C/0x1E, column edge lists
  0x20/0x74, margin boxes 0x1C0/0x1C8.
* Frame records (0x1B) are 24 bytes: u32 char count, u16 line count at +4,
  frame id at +20; text-frame shapes hold the frame id at +0x24.
* Line records (0x09): advance/ascent/x-offset/ink width/column width at +6…+14.
* Transforms: the 26-byte record's frame is relative to the frame centre and
  the "pivot" is where the unrotated top-left corner lands.

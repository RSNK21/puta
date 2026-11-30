# Aldus / Adobe PageMaker publication format — implementer's spec (PM3 → PM7)

Sources actually read (all under /root/research/src):
* **libpagemaker 0.0.4** (Document Liberation Project, MPL-2.0) — `src/lib/PMDParser.cpp`, `PMDCollector.cpp`, `constants.h`, `offsets.h`, `PMDRecord.h`, `geometry.h`, `NOTES`. Tarball from https://dev-www.libreoffice.org/src/libpagemaker-0.0.4.tar.xz (the GitHub/gerrit URLs in the brief are not cloneable from this sandbox). README: "versions 6–7, Windows and Mac; older versions untested". Its test corpus is not in the tarball.
* **Oletoy / re-lab** `oletoy/pm6.py` (GPL — read for facts only; do not copy code). It is the only open parser that also knows PM4/PM5 record sizes.
* `file(1)` magic patches by J. Jenderek (Nov 2021 / Jan 2022), PRONOM fmt/876, 1687 and the PM5 signature, TrID defs referenced from there, and the "Old File Viewer" format notes (closed source viewer; summary only, no byte tables). It claims to render PM3–PM7, which shows the PM3–5 layouts are decodable but nothing public documents them.
* **Empirical check**: I wrote a ~60-line prototype TOC walker (`/root/research/fixtures/pagemaker/pmproto.py`) and ran it against a real 6.5/7 file (`shapes.pmd`). Everything in the "verified" notes below was confirmed on that file; items marked *(libpagemaker)* or *(oletoy)* come from source only; items marked *(unknown)* are not documented anywhere I could find.

Nothing here required Ghidra for PM6+: the format is documented well enough in the above. Ghidra/Pm70.exe analysis is only needed for the gaps listed in §12 (PM3–PM5 internals, tab rulers, style sheets, link records).

---------------------------------------------------------------------------

## 1. Container and version detection

| Family | Extensions | Container | Byte order |
|---|---|---|---|
| PM3 | .pm3 .pt3 | flat, **not** versioned header (see §11) | LE (Win) |
| PM4 | .pm4 .pt4 | flat file | LE (Win, marker `MP`) / BE (Mac, marker `PM`) |
| PM5 | .pm5 .pt5 | flat file | same |
| PM6.0 | .pm6 .pt6 | **OLE2 compound file**, stream named `PageMaker` | LE / BE |
| PM6.5 / 7.0 | .p65 .t65 .pmd .pmt | OLE2, stream `PageMaker` | LE / BE |

* OLE2 signature `D0 CF 11 E0 A1 B1 1A E1`. libpagemaker accepts a file iff it is structured and has a sub-stream called `PageMaker` (the stream name may have a leading control char — oletoy strips chars <0x20). Real OLE2 reading is needed (FAT/miniFAT, 512-byte sectors; the sample uses 4096-byte-ish layout via olefile). Use a small TS CFB reader (or the `cfb` npm package, Apache-2.0).
* **Flat/inner payload header** (the stream content for 6.x; the whole file for PM4/PM5). Offsets relative to payload start:

| Offset | Size | Meaning |
|---|---|---|
| 0x00 | 6 | usually zero (PM3: only 2 zero bytes before the marker) |
| 0x06 | 2 | **endianness marker**: bytes `FF 99` = little-endian (Windows); `99 FF` = big-endian (Mac). libpagemaker reads u16 LE: 0x99FF → LE, 0xFF99 → BE. The `file` rule tests u32 BE at offset 4 = 0x0000FF99 / 0x000099FF. |
| 0x2A | 1 | version byte *(oletoy)*: 0x2A = PM4, 0x2F = PM5, 0x32 = PM6.0, 0x33 = PM6.5/7 (verified 0x33 on the sample) |
| 0x2E | 2 | **TOC entry count** (payload endianness) (verified: 32) |
| 0x30 | 4 | **TOC offset** (verified: 61184) |
| 0x6C | 2 | ASCII marker `MP` (Win v4+) or `PM` (Mac v4) — absent in PM3 |
| 0x6E | 2 | **version word, LE-read as written on Windows**: 0x0400 PM4, 0x0500 PM5, 0x0600 PM6.0, **0x0632 PM6.5 and PM7 (indistinguishable)**. (`file` magic reads this with `uleshort` for both byte orders; for Mac read it raw as bytes `[0x6E]=minor,[0x6F]=major`: verify with a Mac sample.) PM3 has 0 here ("maybe version 3"). |
| 0x36 | – | start of data area (oletoy treats 0x00–0x35 as "header") |

Recommended detection order: OLE2 magic → open `PageMaker` stream; else look for `FF99`/`99FF` at offset 6; version = byte 0x6F (major) then 0x6E; cross-check with 0x2A. PM6.5 vs 7.0 vs template (`.t65/.pmt`) cannot be told apart from the header (libmagic authors say so); treat as one code path. Version 6.0 vs 6.5 *record* differences are real (shape 136 vs 258 bytes, §4).

PRONOM: PM5 PC signature = offset 6 `FF99`, then `4D500005` 100 bytes later (i.e. `MP` + 0x0500 at 0x6C/0x6E). Mac PM5 = fmt/1687. Mac type/creator codes: `ALD4/ALB4`, `ALD5/ALB5`, `ALD6/ALB6`, `AD65/AB65`, PM7 `????PUBF`.

---------------------------------------------------------------------------

## 2. Record table (TOC) — fully verified

The "trailer"/TOC lives at the offset in the header; there are `count` (header 0x2E) top-level entries of **16 bytes**:

```
+0  u8   flag (0)
+1  u8   record type          (0 = continuation block, 1 = grouped/fragmented, else a type)
+2  u16  count                (number of fixed-size elements, or for type 0/1 the number of sub-entries)
+4  u32  offset               (absolute offset in payload; for type 0/1 → offset of a nested table)
+8  u16  0xFFFF (unknown)
+10 u8   1 (unknown)
+11 u8   "sub-type" = repeat of record type for simple entries; for type 1 it is the real element type of the sub-entries
+12 u32  0 (unknown)
```
Sub-entries (inside a type-1 group) are **10 bytes**: `[0]flag [1]type [2..3]count [4..7]offset [8..9] unknown`.

Sequence numbers (the identifier used by every cross-reference):
* A counter `seq` starts at 0. Walk top-level entries in order.
* type 0, count 0 → empty slot, `seq++`.
* type 1 (group) → read `count` 10-byte sub-entries at `offset`; **all of them share the current `seq`** (a logical array stored in fragments, e.g. fonts 85 + 77 elements, concatenated in order), element type = entry byte +11 (use it if the sub-entry's own type differs), then `seq++`.
* type 0, count>0 → continuation: read `count` further 16-byte entries at `offset`, continuing the same `seq` counter (extended TOC).
* any other type → one record array `{type, offset, seq, count}` (only if count>0 and offset≠0), `seq++` (even if empty).
* Keep a set of visited table offsets to stop loops; clamp `count` by `(fileLen-offset)/minEntrySize`.
* Array element `i` of a record array lives at `offset + i*elemSize`; elemSize depends on record type and version (§3). Variable-size "byte arrays" (text 0x0D, TIFF 0x0E, WMF 0x0F, 0x2E, 0x24, 0x29) have element size **1**, so `count` = byte length; consumers concatenate all fragments with the same seq.

Verified on `shapes.pmd`: 32 entries, 19 usable arrays, seqs as expected (e.g. fonts group seq 3 = two fragments; shape array seq 20 count 4).

### 2.1 Record types and element sizes

| Type | Name | PM6.5/7 | PM6.0 | PM5 | PM4 | Notes |
|---|---|---|---|---|---|---|
| 0x01 | group (TOC only) | 10 | | | | fragmented array descriptor |
| 0x04 | print ops? | 104 | | | | (oletoy) |
| 0x05 | **Page** | 472 | 472 | 472 | **286** | |
| 0x09 | line records (text line geometry) | 1-ish? unknown | | | | referenced by text block word[1]; PM3–5 viewers render stored lines *(unknown layout)* |
| 0x0B | **Paragraph runs** | 80 | | | | |
| 0x0C | tabs/rulers ("TxtStyles") | 164 | | | | text block word[5] *(layout unknown)* |
| 0x0D | **Story text** bytes | 1 | | | | |
| 0x0E | TIFF data | 1 | | | | |
| 0x0F | WMF (Win metafile) / PICT | 1 | | | | |
| 0x10 | ? | 332 | | | | |
| 0x11 | **Polygon line-set points** | 4 | | | | two s16 per point |
| 0x12 | ? | 298 | | | | (oletoy FIXME) |
| 0x13 | **Fonts** | 94 | 94 | 94 | **144** | NUL-terminated name at +0 |
| 0x14 | **Style sheets** | 334 | | 334 | **320** | name at +276 (PM4: +262), style id = last u32 |
| 0x15 | **Colours** | 210 | 210 | 210 | **64** | |
| 0x18 | **Document settings** (global info) | 2496 | | | | one element |
| 0x19 | **Shapes** | **258** | **136** | **78** | **58** | last u32 = shape id |
| 0x1A | **Text block** | 36 | | | | last u32 = text block id |
| 0x1B | frame/props | 64 (0x40) | | | | text block word[0]; real size maybe 0x18 (oletoy) |
| 0x1C | **Character runs** | 30 | | | | |
| 0x1F | ? | 62 | | | | |
| 0x21 | ? | 32 | | | | |
| 0x24 | image props | 1 | | | | |
| 0x25 | ? | 562 | | | | |
| 0x28 | **XForm** (rotation/skew) | 26 | | | | |
| 0x29 | link/path strings | 1 | | | | "two dwords of string lengths, then two strings" (oletoy) |
| 0x2A / 0x2D | ? | 192 | | | | |
| 0x2E | ? (16384 bytes in sample) | 1 | | | | |
| 0x2F | **Master pages** | 508 | | | | name at +0, id = last u32 |
| 0x30 | ? | – | | | | in TOC only |
| 0x31 | **Layers** | 46 | | | | name at +0, id = last u32 (PM6.5+) |

PM4/PM5/PM6.0 size columns come only from oletoy's size table; I could **not** verify them without samples. libpagemaker (known sizes only for 6.5/7): shape 258, global 2496, page 472, lineset 4, xform 26, textblock 36, chars 30, para 80, fonts 94, fonts-parent 10, colours 210.

---------------------------------------------------------------------------

## 3. Document settings (type 0x18, 2496 bytes; PM6.5/7 offsets, verified)

All integer fields in payload byte order. Geometry unit: **twip = 1/1440 inch = 1/20 pt**, **y grows downward**, origin is the centre of the page (single page) or of the spread edge for facing pages: left page spans x ∈ [-W,0], right page x ∈ [0,W] (verified: L=(-12240,-7920,0,7920), R=(0,-7920,12240,7920) for Letter 8.5×11 in).

| Offset | Size | Field |
|---|---|---|
| 0x00 | u8 | options bit field: LE bits: 0x20 portrait?, 0x40 facing pages, 0x80 double-sided (oletoy) — libpagemaker uses LE `& 0x02` for "double-sided". The two sources disagree on which bit means what (sample byte = 0x2F, single page). **Treat as unresolved; derive double-sidedness from the page bounding boxes**, see NOTES: if left-page right edge = 0 and right-page left edge = 0 the layout is facing. |
| 0x2E | u16 | current page |
| 0x30 | u16 | number of pages (verified 1) |
| 0x32 | u16 | start page number |
| 0x36 | 4×s16 | **left-page box** left, top, right, bottom (LE order; BE files store pairs swapped: top,left,bottom,right) |
| 0x3E | 4×s16 | **right-page box** (repeated for single-sided) |
| 0x46+1173 = 0x4DB | u8 | page numbering style 0 arabic, 1 upper roman, 2 lower roman, 3 upper alpha, 4 lower alpha |
| next 16 | char[16] | ToC/index prefix |
| +138 | u16 | target output resolution (dpi) |
| next | u16 | greek text below (px) (verified: resolution 0, greek 300) |
| +820 | u16 | measurement unit 0 picas, 1 inches, 2 decimal inches, 3 mm, 4 ciceros (verified 1) |
| +10 | 4×s16 ×2 | margins: left page (L,T,R,B as inside/outside offsets from page origin) then right page. Verified: L=(-11160,-6840,-1440,6840) R=(1440,-6840,11160,6840) → 0.5" margins on 8.5×11. |

**Page size** = (rightBox.right − leftBox.left… use) `width = leftBox.right − leftBox.left`, `height = leftBox.bottom − leftBox.top` (libpagemaker: width = right−left of the *first* readDims pair set, i.e. page width, not spread). Verified 12240×15840 twips = 8.5×11 in. Orientation = width>height. **The file stores only dimensions, not a paper-size name** — "all publisher sizes" is therefore an *export/new-document* feature (preset table) not an importer concern; on import match the dims to a preset to display the name. Column guides/column count are *not* located yet (*unknown*; probably in master page records 0x2F or page record).

For PM4/PM5 the 0x18 record offsets above may shift (size known only as "settings"): *(unknown)*.

---------------------------------------------------------------------------

## 4. Pages and masters

**Page record (0x05, 472 B; 286 B in PM4)**, verified: 
* +0 u16 id1 (unknown), **+2 u16 = shape-array seq number** (the 0x19 record array that holds this page's shapes; sample page → seq 20, which is the 0x19 array), +4 u16 id3, +8 u16 page width? (6110 in sample; libpagemaker ignores it), **+0x1BC u8 side flag** (oletoy: 1 = left page, otherwise right; sample = 2). Everything else unknown (master assignment, per-page guides are surely here: 472 B).
* libpagemaker: page `i` (i-th element of the *first* 0x05 array) → `addPage()`; shapes = all records whose **seq == page.shapesSeq**. Each such array contains `count` shape elements.
* Odd/even: first page of a double-sided document is a right page.
* Hidden pitfall: shape arrays whose TOC entry has count 0 still consume a seq number (seen in sample: seq 6, 10, 18, 19).

**Masters:** type 0x2F, 508 B, name NUL-terminated at +0, id at +504. Master objects are ordinary 0x19 arrays; how master↔page and master-item records link (and left/right master) is *not documented*. "Old File Viewer" paints master objects beneath page objects; it says it "reports master-page references it could not place" → the link layout is partly unknown even there.

**Layers (PM6.5+):** type 0x31, 46 B: name at +0, id = last u32. A shape's layer id location is not documented (oletoy has only "0xdc group ID" in the 258-byte shape).

**Guides:** not located in any parser. Likely in the 472-byte page record or in 0x2F master record (508 B, includes margin/column guides). Gap.

---------------------------------------------------------------------------

## 5. Shapes (type 0x19, 258 B in PM6.5/7)

Common prefix (verified): `+0 u8 type`, `+1 u8 flags (sample 0x03; &0x20 lock position (oletoy comment), 2 = no transparent bg, 4 = non-printing)`, `+6 s16×4 bbox: left, top, right, bottom` (BE: pairs swapped), `last u32 = shape id`. Types: `1 text frame`, `2 image?`, `3 line`, `4 rectangle`, `5 ellipse`, `6 bitmap (TIFF)`, `0x0A metafile`, `0x0C polygon`, `0x0E group marker (+0x28: 2 = start else end)`.

Rect/ellipse/polygon common layout (verified byte-by-byte on sample):

| Offset | Size | Field |
|---|---|---|
| +2 | u8 | fill overprint |
| +4 | u8 | fill colour **index into colour table (TOC order, 0-based)** |
| +6..+0xD | 4×s16 | bbox |
| +0x0E | u16 | frame text wrap option *(oletoy comment)* |
| +0x0F | | frame text-flow option |
| +0x10..0x16 | 4×u16 | standoff L,R,T,B (pt×20) |
| +0x1C | u32 | **xform id** (0 or 0xFFFFFFFF = none) → XForm record with that id |
| +0x20 | u8 | stroke type 0 single,1 double fine,2 thick/fine,3 fine/thick,4 triple,5 dashes,6 square dots,7 round dots (libpagemaker: STROKE_DASHED=5, dots=6/7) |
| +0x21 | u8 | &1 reverse |
| +0x23 | u16 | **stroke width in 0.2 pt units** (width_pt = v/5; u32@0x22 / 1280) (verified: 5 → 1 pt) |
| +0x26 | u8 | fill type: 0 none, 1 paper, 2 solid, 3 vertical bars, 4 tight vertical, 5 horizontal, 6 tight horizontal, 7 tilted, 8 tight tilted, 9 grid, 0x0A tight grid |
| +0x27 | u8 | rounded-corner preset |
| +0x28 | u8 | stroke colour index |
| +0x2A | u8 | stroke overprint (&1) |
| +0x2C | u8 | stroke tint % (255 seen in garbage text frames) |
| polygon only: +0x2E u16 | | **line-set seq number** (array of 0x11 elements = polygon points) |
| polygon only: +0x38 u8 | | 0 = regular polygon (closed), 1 = open, 3 = closed |
| +0x34 | | frame inset pt×20 (oletoy) |
| +0x3B/3C/3D/3E | u8 | frame h-align 0/1/2, v-align 0/1/2, 1 size-frame-to-content / 2 scale-content, keep aspect (oletoy) |
| +0xE0 | u8 | **fill tint %** (verified 100; libpagemaker reads at 0xE0 for rect/ellipse, 0xE0 polygon (0xA7+...) ) — oletoy comment says 0x90, which is wrong for 258-byte records |
| +0xDC | u32 | group id (oletoy) |

* **Polygon points**: 0x11 array, each element `s16 x, s16 y` (BE: y,x). Coordinates are absolute in the same twip space as bbox (libpagemaker feeds them straight through).
* **Line (type 3)** — different layout *(libpagemaker)*: +4 u8 stroke colour; +6 bbox; +0x26 u16 "mirrored" flag (anything not 0/0x0101 ⇒ the line runs from bottom-left to top-right; else top-left to bottom-right); +0x2E u8 stroke type; +0x30 u16 width (same 0.2 pt unit); +0x33 u8 tint; +0x3A u8 overprint.
* **Ellipse**: bbox; geometry = ellipse inscribed in bbox (before xform).
* **XForm (0x28, 26 B)**: `s32 rotation ×1000 (degrees, counter-clockwise → libpagemaker uses −deg)`, `s32 skew ×1000`, `2 pad`, `bbox s16×4` (unrotated frame), `rotation pivot s16×2`, `u32 xform id`. A shape's bbox + its xform: render the *xform bbox* rotated by `rotation` about the pivot. Skew: parsed but rarely handled (libpagemaker passes through; Old File Viewer "reports skew but doesn't draw it").
* **Bitmap (type 6) / Metafile (0x0A)**: +6 bbox; +0x1C u32 xform id; **+0x30 u16 = seq of embedded data**: concatenate the byte arrays whose seq == that value **and the one with seq+1** (libpagemaker does both; the TIFF is written in two chunks). Payload is a complete TIFF (type 0x0E) — or WMF/PICT for metafile (0x0F). *Linked-only* images: path strings live in 0x29 (two u32 lengths + strings) and a low-res TIFF preview is stored; the preview is what viewers draw. Crop: Old File Viewer says "embedded TIFF previews retain their stored crop", but the crop/scale fields are *unknown* (likely in 0x24 "image props" or the unused bytes of the shape record).
* **Text frame (type 1)**: +6 bbox; +0x1C u32 xform id; **+0x20 u32 text block id** (match to 0x1A element whose last u32 == id).
* **Group (0x0E)**: begin/end markers (+0x28 == 2 start) in shape order; members are the shapes between markers; no explicit transform.

**PM6.0 (136 B), PM5 (78 B), PM4 (58 B) shape records**: only the type byte, flags, bbox at +6 and trailing u32 id are assumed common. All other offsets *unknown* — this is the PM5 gap (§11).

---------------------------------------------------------------------------

## 6. Text: blocks, stories, character and paragraph runs

**Text block (0x1A, 36 B)** — verified:
`u16[6]` at +0: seq numbers of (0) frame props 0x1B, (1) lines 0x09, (2) **text bytes 0x0D**, (3) **char runs 0x1C**, (4) **paragraph runs 0x0B**, (5) tab/style records 0x0C; `+0x20 u32` = text block id (matched from frame).  
Sample: block → [21,22,23,24,25,26], each equals the seq of a record array of the expected type. **Threading**: a story (text block) is shared by all frames with the same block id; frames split the story by cumulative char counts stored in 0x1B/0x09 *(layout unknown; libpagemaker places the whole story in each frame — i.e. no threading support)*. Old File Viewer says threaded frames use cumulative character counts.

**Story text (0x0D)**: 1 byte per char, all fragments with that seq concatenated. Encoding: Windows-1252 on Windows files, MacRoman on Mac files (Indic/Praja fonts use the same bytes as ASCII — relevant to the user's font converter: the font id says which map to use). Paragraph separator CR (0x0D); PM4+ control codes: 0x17 discretionary hyphen *(Old File Viewer note)*; others (bullets, em/en space, auto page number) are in 0x00–0x1F — exact map *(unknown)*. libpagemaker only treats `\t`, `\r`, ` ` specially.

**Character run (0x1C, 30 B)** — verified in sample (one run: len 5, font 0, size 120 = 12 pt, colour 3):

| Off | Size | Field |
|---|---|---|
| 0 | u16 | run length in chars (runs tile the story) |
| 2 | u16 | font index into the concatenated 0x13 font array (all fragments, in order) |
| 4 | u16 | size ×10 (pt) |
| 6 | s16 | leading ×10 pt; −1 / 0xFFFF = auto (verified 0xFFFF) |
| 8 | u16 | colour index (0x15 table index; verified 3 = Black; libpagemaker bounds-checks against colour count) |
| 10 | u16 | flags: 0x1 bold, 0x2 italic, 0x4 underline, 0x8 outline, 0x10 shadow, 0x100 strike, 0x200 super, 0x400 sub, 0x800 all caps, 0x1000 small caps |
| 12 | u16 | horizontal scale ×10 % (−1 normal) |
| 14 | u8 | tracking: −2 very tight … 2 very loose, 0x7F none |
| 15 | s8 | line-end: 0 break, 8 no-break |
| 16 | s16 | **kerning** (manual, in 1/1000 em) |
| 18 | s16 | small-caps size ×10 % |
| 20 | u16 | super/sub size ×10 % |
| 22 | u16 | subscript position ×10 % |
| 24 | u16 | superscript position ×10 % |
| 26 | s16 | baseline shift (twips) |
| 28 | u16 | tint % (colour intensity, 100 = full) |

Font name table: PM6.5 94-byte element, name NUL-terminated at +0 (verified e.g. "WenQuanYi Micro Hei Mono"); the remaining bytes (PANOSE/style bits?) unknown. Colour on screen = colour*tint + white*(1−tint) (libpagemaker's formula).

**Paragraph run (0x0B, 80 B)** *(libpagemaker + oletoy)*:

| Off | Size | Field |
|---|---|---|
| 0 | u16 | length in chars (ends with the CR) |
| 2 | u8 | flags 0x1 pair kerning, 0x8 hyphenate, 0x40 include in TOC |
| 3 | u8 | alignment 0 left, 1 right, 2 center, 3 justify, 4 force-justify |
| 5 | u8 | dictionary |
| 6 | u32 | style-sheet id (0xFFFFFFFF = none → 0x14 style records) |
| 0x0A | s16 | left indent (twips) |
| 0x0C | s16 | first-line indent |
| 0x0E | s16 | right indent |
| 0x10 | s16 | space before |
| 0x12 | s16 | space after |
| 0x14 | s16 | pair-kern auto above (pt×10) |
| 0x16 | s16 | auto leading % |
| 0x18/1A/1C | s16×3 | word spacing min / max / desired % |
| 0x1E/20/22 | s16×3 | letter spacing min / max / desired % |
| 0x24 | s16 | hyphenation zone (twips) |
| 0x26 | u8 | consecutive-hyphen limit (0 = no limit) |
| 0x27 | u8 | leading method 0 proportional, 1 baseline, 2 top of caps |
| 0x28 | u16 | options: bit0 keep together; bits1-2 keep-with-next; bits 4-5 widows; bits 7-8 orphans; 0x400 page-break-before; 0x800 column-break-before |
| 0x2A | u16 | grid size ×10 pt |
| 0x2C | 18 B | rule above |
| 0x3E | 18 B | rule below |

(libpagemaker reads hyphens-count at +0x26 as `skip(2+6+10+...)` — same offset; `indents` as unsigned but they are signed.)

Rule (18 B): `u16 flags (1 enabled, 2 width of text, 4 align next to grid)`, `u8 style (same 0–7 as strokes)`, `u8 transparent-bg (0 yes)`, `u32 width (/1280 pt)`, `u16 colour`, `u16 tint %`, `s16 left indent`, `s16 right indent`, `s16 distance above baseline (−1 auto)`.

**Tabs**: stored in the 0x0C (164 B) records referenced from text block word[5] — layout *unknown*. **Style sheets**: 0x14 (334 B, name at +276, id last u32): contains a paragraph-prop block + char-prop block; mapping to the run structs *unknown* but expected to mirror them (style id in paragraph run +6).

---------------------------------------------------------------------------

## 7. Colours (0x15, 210 B; PM4 64 B)

Verified table in sample: None, Registration, Paper, Black, Red, Green, Blue, Cyan, Magenta, Yellow (index = position; **index 0 = "None", 1 = Registration, 2 = Paper, 3 = Black** — default fill/stroke/text indexes in shapes reference these).
`+0` NUL-terminated name (up to ~0x20); `+0x20 u8` bit 0x80 = overprint; `+0x21 u8` bit 1 = process, 0x20 = tint (else spot), (sample Black = 5: process+?); `+0x22 u8` **model: 0x08 CMYK, 0x10 HLS, 0x18 RGB**; `+0x26` data: RGB = 3 bytes (r,g,b); CMYK = 4×u16 (0–0xFFFF); HLS is *stored in CMYK form* (libpagemaker comment). CMYK→RGB used by libpagemaker: `R=255*(1−min(1,C+K))` etc.; a proper ICC-free conversion is fine. Tints derive a base-colour reference *(unknown offset)*. Verified: Cyan = `ffff 0000 0000 0000`, Black = `0000 0000 0000 ffff`.

---------------------------------------------------------------------------

## 8. Fonts / fragmentation gotchas
* Fonts, colours, etc. can span several TOC entries of the same seq — always concatenate **all** arrays with the same `seq` (sample: font table 85+77 in two fragments).
* libpagemaker's `parseFonts` numbers fonts by traversing all 0x13 records in TOC order — same as concatenation by seq order.

---------------------------------------------------------------------------

## 9. Mac (big-endian) differences — from libpagemaker/oletoy, **not verified (no Mac sample)**
* All u16/u32/s16 fields byte-swapped.
* **Pairs are stored swapped**: `readDims` and `readPoint` read the 1st s16 as *y* and the 2nd as *x* → bbox order is (top, left, bottom, right) and polygon points (y,x).
* Bit-field bytes are bit-reversed: doc options (`0x40` instead of `0x02` for double-sided), same likely for other u8 flag fields (e.g. paragraph flags) — oletoy applies `reverse_bits` only to the doc options.
* Strings: MacRoman. TIFF/PICT payloads unchanged (TIFF carries its own byte order). WMF replaced by PICT.
* Marker bytes `99 FF` at 0x06; PM4/5 Mac has `PM` at 0x6C.

---------------------------------------------------------------------------

## 10. PM3 (Windows)
No `MP` marker; allocation descriptors of 22 bytes starting at 0x180; references are packed 10-byte structures; stories use CR for paragraphs and `0x17` for discretionary hyphen; only a subset of bitmap shapes. Old File Viewer decodes "pages, shapes, text blocks, fonts" from validated Windows v3 samples only. Mac v3 and OS/2 v3 layouts are not established anywhere. **No open spec; recommend text-recovery-only for PM3.**

---------------------------------------------------------------------------

## 11. PM4 / PM5 specifics (everything we know)
* Flat files, same header and same 16-byte TOC walker (header: marker at 6, TOC count 0x2E, TOC offset 0x30), versions 0x0400 / 0x0500 at 0x6E, `MP` at 0x6C.
* Record element sizes from oletoy, which the oletoy author gets from sample files: page 472 (PM5) / 286 (PM4); fonts 94 / **144**; style 334 / 320; colours 210 / **64**; shapes **78 (PM5), 58 (PM4)** vs 136 (PM6) and 258 (PM6.5). Text block 36, char 30, para 80, xform 26 are the same for all (oletoy uses one size for all versions).
* PM5: rotation is supported (xforms exist, Old File Viewer renders rotated frames/boxes/pictures); skew is parsed but not drawn. PM4 has 6 "shade" presets in fills (flat tints).
* Pictures: v4/v5 Windows: separate embedded TIFF (0x0E) and WMF (0x0F) arrays; Mac: TIFF or PICT. Linked TIFF/PCX paths are metadata only; the frame preview is stored.
* Windows v5 templates carry named and tinted swatches.
* **Unknown / needs a PM5 sample or a Ghidra pass:** shape record layouts for 78/58/136-byte records; whether fill/stroke/xform-id offsets keep the 258-byte offsets (they probably don't); the page record contents; document-settings offsets; rotation bit; colour record layout for the 64-byte PM4 colour.

---------------------------------------------------------------------------

## 12. Known gaps (all versions)
1. PM3/PM4/PM5/PM6.0 shape layouts (above).
2. Frame threading: 0x1B / 0x09 layouts and cumulative char counts.
3. Line records (0x09): per-line geometry (PM3–5 viewers render stored lines; libpagemaker re-flows the text).
4. Tab rulers (0x0C), style sheets (0x14), TOC/index markers, index entries, hyphenation exceptions.
5. Page record contents (master assignment, guides, columns), master records (0x2F) — only name/id known. Column count / gutter not located.
6. Image crop/scale/link records (0x24, 0x29), image control (lightness/contrast).
7. Layer id on shapes; group semantics.
8. Gradient/transparency do not exist in PM (PM7 has none either); drop-shadow/text-wrap polygon unknown.
9. HLS colour handling, tint-colour base reference.
10. Text control chars map (0x00–0x1F) beyond 0x17.
11. Kerning pair tables / PANOSE in the font record; font embedding is not a thing.
12. PM6.5 vs PM7 distinction and PM7 features (PDF import, embedded ICC?) — no structure differences observed.
13. Mac fields' bit order apart from doc options.
14. libpagemaker bugs to avoid porting: `parseFonts/parseColors` debug messages inverted; bitmap parser needs two consecutive seq numbers; indents are read as unsigned; libpagemaker's TOC entry reader appears to consume only 12 bytes when the sub-type byte is non-zero (as I read the code), while the on-disk entry is 16 bytes; my prototype and oletoy both advance 16 and the prototype reproduces a consistent 32-entry TOC — use 16.

---------------------------------------------------------------------------

## 13. Public fixtures

| File | Source | Licence | Version | Copied? |
|---|---|---|---|---|
| `shapes.pmd` (96 256 B; 4 shapes: rect, text "Hello", ellipse, rect; 1 page Letter; LE; PM 6.5/7 OLE) | LibreOffice core `writerperfect/qa/unit/data/draw/libpagemaker/pass/shapes.pmd` (same file as libpagemaker's test) | MPL-2.0 (LibreOffice core test data; no separate notice in the binary) | 0x0632 | **yes**, `/root/research/fixtures/pagemaker/shapes.pmd` |

Nothing else permissively-licensed was found: libpagemaker's release tarball ships no test files; LibreOffice's `fail/` and `indeterminate/` dirs are empty; openpreserve/format-corpus contains no PageMaker files (only InDesign); Oletoy ships none; I found no downloadable PM3–PM5/PM6.0/Mac PageMaker sample. **No PM5 or Mac sample exists in the public sources I could reach**, so PM5 needs either (a) private user samples, (b) Adobe/PM7 installer-bundled templates (e.g. `.pmt`/`.t65` inside `/root/pm7re/Pm70.exe` — Adobe proprietary: use for private testing only, never commit), or (c) the Internet Archive PageMaker 6.5/5 CD images (`archive.org/details/adobe-pagemaker-6.5-1997-adobe-cd`, copyrighted: private testing only).

Also `/root/research/fixtures/pagemaker/pmproto.py` — my Python TOC/record walker used for verification (own work; usable as a test oracle for the TS port).

---------------------------------------------------------------------------

## 14. Recommended TypeScript module structure

```
packages/pagemaker/src/
  container.ts      // OLE2 (CFB) reader + flat payload; returns Uint8Array payload
  header.ts         // endianness, version detection (0x2A, 0x6C, 0x6E), PM3 detection
  reader.ts         // ByteReader(u8,u16,u32,s16,s32) with endian + "swapped pair" mode for Mac
  toc.ts            // 16/10-byte TOC walker → RecordArray{type,offset,seq,count} (+tests vs pmproto.py)
  schemas/
    v65.ts v6.ts v5.ts v4.ts   // element-size tables + field offset tables per version
  records/
    docSettings.ts page.ts shape.ts xform.ts textBlock.ts charRun.ts paraRun.ts
    font.ts color.ts masters.ts layers.ts picture.ts
  model.ts          // Document → Pages[] → Items[] (Frame, Rect, Ellipse, Polygon, Line, Image, Group) + Stories[]
  text.ts           // story assembly, run tiling, encoding hook (cp1252 / MacRoman / font-aware legacy map)
  geometry.ts       // twip→pt, centre-origin→page-origin, facing pages, rotate-about-pivot
  color.ts          // CMYK/RGB/HLS → RGB, tint
  index.ts          // importPageMaker(buf): Document
test/               // golden JSON for shapes.pmd; fuzz (truncate, flip bytes) for bounds-safety
```
Important design points: always bounds-check offsets/counts (clamp `count` as libpagemaker does; protect against TOC loops); treat unknown record sizes as byte blobs; keep raw bytes of unparsed structs to ease later reverse engineering; keep text as bytes + font name so the Praja/ASCII→Unicode converter can run per font run (legacy-font maps keyed by font name).

## 15. Effort estimates (one engineer, with samples)

| Version | Scope | Estimate |
|---|---|---|
| PM6.5 / 7.0 (.p65/.pmd/.pmt, LE) | port libpagemaker + paragraph/char/rules + masters/layers names; reuse verified layouts | **4–6 days** (CFB + TOC 1 d, shapes/colours/xforms 1.5 d, text/stories 1.5 d, images (TIFF/WMF) 1 d, tests 1 d) |
| PM6.0 (.pm6) | same container, 136-byte shape → decode with Ghidra or sample | **+2–3 days** (needs sample) |
| Mac big-endian PM6.x | swapped pairs, bit order, MacRoman | **+2 days** (needs sample) |
| PM5 (.pm5) | flat file, shape 78 B, no OLE; page/text layouts partly unknown; Ghidra on PM5 binary or 3+ real samples required | **8–12 days** |
| PM4 | 58-byte shapes, 144/64-byte font/colour | **+4–6 days** |
| PM3 | undocumented, allocation descriptors | text recovery only: **2–3 days**; full layout: not recommended |
| Masters/guides/columns/threading/tabs/style sheets (all versions) | needs reverse engineering | **+5–8 days** |

Total for a credible "open any .p65/.pmd/.pm6/.pm5 and show text + shapes + images" ≈ 3–4 weeks; PM6.5/7 text+shape import is the sensible first milestone.

Licensing: libpagemaker is MPL-2.0 (a TS port of its parser is a derivative; keep file-level MPL notices); Oletoy is GPL (use only for facts; re-implement from the layouts above); `file(1)` rules are BSD-like.

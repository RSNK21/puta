# Third-party notices — puta-pagemaker

## libpagemaker (MPL-2.0)

Format knowledge (record table walk, record sizes and field offsets for
PageMaker 6.5/7.0, CMYK→RGB approximation, bitmap data in two consecutive
sequences) follows libpagemaker 0.0.4 by the Document Liberation Project,
via `docs/research/pagemaker-format.md`. No source file was copied; the
logic was re-implemented in Rust. libpagemaker is licensed under the
Mozilla Public License 2.0: https://mozilla.org/MPL/2.0/ — source at
https://gerrit.libreoffice.org/plugins/gitiles/libpagemaker

## Test fixture `fixtures/pagemaker/shapes.pmd` (MPL-2.0)

From LibreOffice core (`writerperfect/qa/unit/data/draw/libpagemaker/pass/`),
licensed MPL-2.0. Used only by the tests.

## Facts-only sources (no code used)

* Oletoy / re-lab `pm6.py` (GPL): record sizes and field meanings were read
  from the research report only; no code or tables were copied.
* Old File Viewer "PageMaker publication file format" notes
  (https://old-file-viewer.bobpritchett.com/docs/pagemaker-file-format):
  control-character codes, frame/line record layouts, PM4/PM5 record sizes
  and picture-shape offsets (facts only).
* `file(1)` magic and PRONOM signatures for version detection.

No decompiled PageMaker code was used.

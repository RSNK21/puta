# Third-party material used by puta-indesign

## indd-utils (code dependency)

- Source: https://github.com/storytold/indd-utils, pinned to commit
  `368a72e486749bf9689857d6fdc85292ebe017aa` (workspace dependency `indd`).
- Licence: MIT OR Apache-2.0. Copyright the indd-utils authors.
- Use: INDD/INDT → IDML conversion behind the default `indd-convert` feature.
  It is linked as a dependency, not vendored; no code was copied. Its README
  says it was built clean-room, without Adobe binaries, SDKs or other readers
  (`CLEANROOM.md`).
- The `<?ACE n?>` encoding (n is the control-character code in hexadecimal,
  e.g. `<?ACE 18?>` = U+0018 automatic page number) was confirmed against its
  IDML writer.

## SimpleIDML test fixtures

- `fixtures/indesign/idml/*.idml` and the matching `*.indd` files come from the
  SimpleIDML test corpus (https://github.com/Starou/SimpleIDML), BSD-3-Clause.
  Provenance is in `fixtures/indesign/LICENSES.md`.

## Other INDD/INDT fixtures

- `fixtures/indesign/indd/` holds files under CC0-1.0, MIT and BSD-3-Clause
  (OPF format corpus, lizdenys.com, bootstrap3-indesign-template, Adobe
  XMP-Toolkit-SDK sample, scribenet SCML templates). URLs, hashes and licences
  are in `fixtures/indesign/indd/source-manifest.json`.

## Specifications (reference only, not redistributed)

- Adobe IDML File Format Specification v8.0 (CS6). Mirror:
  https://raw.githubusercontent.com/jorisros/IDMLlib/master/docs/idml-specification.pdf.
  Copyright Adobe; used for reference only, no text or schema is included.
- Adobe XMP Toolkit SDK (BSD-3-Clause) `InDesign_Handler` and ExifTool
  `InDesign.pm`, used as descriptions of the INDD master-page and
  contiguous-object layout. No code was copied from either.

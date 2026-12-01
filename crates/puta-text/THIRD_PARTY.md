# Third-party material in puta-text

## Test fonts (`testfonts/`)

`NotoSans-Regular.ttf`, `NotoSansKannada-Regular.ttf`, `NotoSansTelugu-Regular.ttf`,
`NotoSansDevanagari-Regular.ttf` and `NotoSansTamil-Regular.ttf` (unhinted builds from
<https://github.com/notofonts/notofonts.github.io>) are Copyright 2022 The Noto Project Authors and
licensed under the SIL Open Font License 1.1; see `testfonts/OFL.txt`. They are used only by tests and
are not shipped in the library.

## Hyphenation patterns

Hyphenation uses the `hypher` crate (MIT/Apache-2.0), which embeds TeX hyphenation patterns under their
respective permissive licences.

# Glyph tables

One TSV file per layout, loaded with `include_str!`. The format is kannadi's
(openkannada/kannadi, MIT OR Apache-2.0), extended with classes for Devanagari and
Telugu. File prefixes: `kn-` Kannada, `dv-` Devanagari, `te-` Telugu, `la-` Latin.

Every table starts with a comment header giving its source, licence and
completeness (`# completeness: complete` or `# completeness: partial`).

## Columns

Tab-separated; blank lines and lines starting with `#` are skipped.

1. **Codes**: one or more hexadecimal Windows-1252 byte values separated by spaces
   (`50`, `49 C4`). Tokenising is greedy longest-match over these sequences.
2. **Class**: how the glyph takes part in a syllable (below).
3. **Unicode**: the text the glyph stands for, in Unicode order; may be empty.
4. **Preference** (optional): `read` = recognised when decoding, never written;
   `prefer` = the spelling to write when several rows share a value; `on X` /
   `with X` / `after-ottu` as in kannadi. Engines ignore preferences they do not use.

## Classes

Kannada tables (`kn-*.tsv`) use kannadi's kinds: `letter`, `base`, `sign`, `ottu`,
`arka`, `mod`, `aspirate`, `ignore`, `literal` (documented in
`src/kannada/table.rs`).

Devanagari and Telugu tables use:

| Class | Meaning |
|---|---|
| `vowel` | Independent vowel. |
| `consonant` | Full consonant (or consonant + vowel sign written as one glyph). |
| `conjunct` | Ready-made conjunct glyph (value is the whole cluster). |
| `half` | Half form (value ends in virama). |
| `sign-pre` | Vowel sign drawn before its consonant cluster (Devanagari i-matra). |
| `sign-post`, `sign-above`, `sign-below` | Vowel sign drawn after / above / below. |
| `reph` | Repha (र्/ర్ written as a mark); moved to the cluster start. |
| `vattu`, `vattu-pre` | Subscript (below-base) consonant; `-pre` if drawn before the base. |
| `nukta` | Nukta. |
| `aspirate` | Tick that turns a consonant into its aspirate. |
| `mod` | Anusvara, candrabindu, visarga. |
| `virama` | Explicit virama / halant. |
| `digit`, `punct` | Drawn as themselves (value is the Unicode text). |
| `spacer` | Spacing glyph with no text. |

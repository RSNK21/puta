# Legacy 8-bit Indic fonts <-> Unicode: research for the typesetter

Local clones: /root/research/src (all depth 1). BV's own current converter, downloaded from the
BV Mudrana page: /root/research/src/bvconv.js (the owner's engine, see "Already owned").

## 0. What BV Mudrana (brahmavidya.co.in/bv-mudrana, v0.9.2, github.com/RSNK21/bvmudrana) does
- Opens PMD/P65/PM6 (PageMaker 6-7), PM5, IDML, INDD/INDT/INX, DOCX/RTF/TXT. Saves BVM, PMD/P65/PMT (Unicode turned back to Nudi/Praja/Chanakya), IDML, INDD, PDF, HTML.
- "Smart open": every legacy font in the file is surveyed, a Unicode font and size suggested, measured on the user's own text so line breaks stay as in PageMaker; user decides per font before conversion.
- Converters (live on the page, "both directions"): Nudi/Baraha, Praja, Chanakya, Walkman-Chanakya-901, Chanakya Math, Nalanda (IAST). Menu "Convert Legacy Text to Unicode" for text already in a publication. Own Unicode fonts: BV Matanga, Praja Unicode, BV Chitkala (from Chanakya), BV Nanda (from Nalandagar).
- Other features: PageMaker menus/toolbox/shortcuts, Story Editor, masters, autoflow, Nudi KGP + phonetic Kannada keyboards, phonetic Devanagari/IAST, Kannada<->Devanagari<->IAST transliteration, find/change + Find Font, footnotes/index/TOC, preflight, Demy/Crown/Royal sizes, tabs, 4 UI modes.

## 0a. Already owned (no licence issue)
/root/research/src/bvconv.js (89 KB, concatenation of 4 IIFEs):
- L1-364 `BV Kannada engine` Nudi/Baraha<->Unicode, syllable-level both ways, `toUnicode(text,opts)` / `toAscii(text,opts)` -> {text,unknown,clean}. Tables: SERIES (consonant x vowel-form), SUB (ottu glyphs), VOWELS, TAIL_LEN, English-word protection (`protectEnglish`), run continuation.
- L365-705 `praja2unicode.js` v1.0.1 Praja<->Unicode (`prajaToUnicode`/`unicodeToPraja`), syllable assembler `Syl` (kinds C, VA, YA, ZR, RI; subs=ottus; reph; tick=aspirate; dot=ra->tha, da->tha).
- L706-969 Chanakya / Chanakyamath / Walkman-Chanakya-901 -> Devanagari and Nalanda -> IAST; table `T` = {font:{code:[kind,unicode]}} with kinds like X (literal), V (vowel sign), ... Nalanda accents are zero-width dead-key glyphs typed BEFORE the letter.
- L970+ older "legacy ASCII Kannada" (BASE table, talakattu À, `H` virama).
=> Missing: Telugu (all), Shree-Kan/Akruti/Kan-Eng (Kannada, kannadi has them), Kruti Dev/Shivaji/etc. (Devanagari), IAST<->Indic transliteration (separate).

## 1. Source inventory (licence matters)

| Source | URL | Licence | Local |
|---|---|---|---|
| **kannadi** (Rust; Nudi, Nudi-B, Baraha, Kan-Eng/Praja, Akruti, Shree-Lipi; glyph TSVs) | github.com/openkannada/kannadi | **MIT OR Apache-2.0** (tables explicitly included; docs CC-BY) | src/kannadi/crates/kannadi/data/*.tsv |
| **Padma** (Telugu, Kannada, Devanagari, Tamil, Malayalam, Bengali, Gujarati, Gurmukhi; ~70 font encodings, JS) | github.com/pankaj28843/padma (orig. padma.mozdev.org, Nagarjuna Venna) | **GPL v2+ (files) / v3.0 (AMO)** -- copyleft | src/padma/src/content/encodings/ |
| ascii2unicode (Kannada Nudi/Baraha, Aravinda VK) | github.com/aravindavk/ascii2unicode | GPL-3 (COPYING) | src/ascii2unicode |
| sanka (Elm port of same) | github.com/aravindavk/sanka | MIT | src/sanka/src/Main.elm |
| asciikannada2unicode (Java port) | github.com/looped-labs/asciikannada2unicode | MIT (but derived from GPL ascii2unicode: dubious) | src/asciikannada2unicode |
| indic2unicode (Chanakya, Nudi, Priyaanka/Telugu, Gautami, NATS...) | github.com/sushant354/indic2unicode | README says CC-BY-SA, COPYING is GPL-3 -> treat as GPL | src/indic2unicode/fonts/{hindi,kannada,telugu}/ |
| telugu-encoder (Anu Modular <-> Unicode, ~415 entries, uses Priyanka TTF) | github.com/vignesh-seven/telugu-encoder | **no licence file = all rights reserved** | src/telugu-encoder/app.js |
| Anu 6/7 mapping table (790 forms, CSV/JSON) | unicodetononunicode.com/anu-font-mapping-table/ | CC BY 4.0 (per page; verify the download) | web only |
| indic_transliteration (Python; has krutidev2unicode.py, gaudiya.py, tech_hindi) | github.com/indic-transliteration/indic_transliteration_py | MIT (setup.py) | src/indic_transliteration/indic_transliteration/font_converter/ |
| sanscript.js | github.com/indic-transliteration/sanscript.js | **MIT** | not cloned (fetch via npm `@indic-transliteration/sanscript`) |
| Aksharamukha (roman/Indic scripts, ISO, IAST, HK, ITRANS, Velthuis...) | github.com/virtualvinodh/aksharamukha | **AGPL-3.0** (gpl-3.0.txt / license-agpl-3.0.txt) | src/aksharamukha/aksharamukha-back/resources/script_matrix/*.json (data only; do not embed) |
| indic-trans (ML transliteration) | github.com/libindic/indic-trans | AGPL-3.0 | src/indic-trans |
| payyans (libindic; Malayalam ASCII<->Unicode, map files pulled separately) | github.com/libindic/payyans | LGPL-3.0 | src/payyans (no maps shipped in repo) |
| vidyut-lipi (Rust transliterator) | github.com/ambuda-org/vidyut | MIT | not cloned |
| libpagemaker, SimpleIDML, indd-utils, scribus | (parent already cloned; relevant to file import) | MPL-2.0 (libpagemaker) | src/ |

## 2. Per-font detail

### Kannada
- **Nudi / Baraha ANSI (BRH Kannada, Nudi 01 e ... Nudi 05, "Nudi Akshar"/KGP)**. Same glyph layout. Best: kannadi `data/nudi.tsv` (179 lines; MIT/Apache; derived by rendering Nudi 01 e and matching to HarfBuzz-shaped Unicode, verified on 35 govt pages). Example lines (hex Win-1252 code, kind, value): `43 letter ಅ`, `49 C4 letter ಋ`, `50 base ಕ`, `67 base ರ`. Also BV's bvconv.js (owner-owned; SERIES table). ascii2unicode is GPL - avoid. Handles reorder: subscript (ottu) glyphs stored AFTER vowel sign; arkavattu last; talakattu `À` (C0) completes base shapes; split vowel signs (ೊ = e-head + aa tail) in 2-3 glyphs; aspirate mark for ಫ ಭ ಢ ಧ; spacer `ö` for 2nd ottu.
- **Nudi B-Akshara**: kannadi `data/nudi-b.tsv` (224 lines). **Akruti (AkrutiKndPadma*)**: `akruti.tsv` (221). **Shree-Lipi / Shree-Kan-0850**: `shree-lipi.tsv` (212). **Kan-Eng (Praja, Deepa)**: `kan-eng.tsv` (211). `fonts.rs::font_layout()` maps font names -> layout (BRH*, Nudi*, AkrutiKndPadma*, Shree-Kan-0850, NudiB-Akshar, Kan-EngPraja...).
- **Praja (Prajavani; Praja01-08)**: only in BV's own bvconv.js (`praja2unicode.js`, owned) -- complete both directions. kannadi `kan-eng.tsv` is a Kan-Eng/"Kan-EngPraja" layout, not the same as the Prajavani Praja fonts; cross-check before trusting.
- **Shree-Kan 0850, Nandi** (Padma, GPL): src/padma/.../Kannada/ShreeKan0850.js (674 lines), Nandi.js (538). Constants `Shree_Kan_0850.combo_GHI`...; prefer kannadi shree-lipi.tsv.
- **ISM/ISFOC Kannada**: no open table found. Derive (section 4).

### Telugu
- Padma (GPL): src/padma/src/content/encodings/Telugu/{Hemalatha.js (735 lines), TLTTHemalatha.js, Eenadu.js (756), Vaartha.js (646), VaarthaText.js, ShreeTel0900/0902.js, SHREE_0908W.js, RTS.js, TeluguLipi.js, Tikkana.js, SuriTln.js, TCSMith.js, VikaasWebFont.js}. Anu fonts = Hemalatha/Tikkana family in Padma terms (TLW-TTHemalatha is the Anu-compatible "Telugu Lipi Writer" encoding, NOT Anu Script Manager 6/7 itself). Example constants: `Hemalatha.consnt_KA = "\u004E"`, `Hemalatha.virama_2 = "\u00A3"`, `Hemalatha.vowelsn_I_1 = "\u0054"`; reverse table `toPadma[str]`; `prefixList` (glyphs typed before the base: virama_2, vowelsn_I_3, vowelsn_II_3), `overloadList`, `handleTwoPartVowelSigns` (AILEN+E -> AI, AA+E -> OO...), `maxLookupLen = 4` (greedy longest match of up to 4 glyphs), `Telugu.initialize` auto-generates vattu (below-base) and half-form entries.
- Anu 6/7 (Anu Script Manager): CC BY 4.0 table of 790 forms (unicodetononunicode.com; e.g. అ -> 'n' 6E in Anu7, 'J' in Anu6; ఆ -> 0x80). telugu-encoder/app.js is unlicensed: use only as a cross-check; Priyanka TTF in that repo is a font - do not redistribute.
- indic2unicode `fonts/telugu/priyaanka.py` (GPL-3), gautami, nats.
- Shree-Tel, Eenadu, Vaartha, Godavari, Suguna, TeluguLipi: only Padma (GPL) has tables (Godavari/Suguna: none found). Padma has Telugu transliteration (ITRANS.js, Common/ITRANS.js) too.

### Devanagari
- Padma (GPL): .../Devanagari/{Chanakya.js, HTChanakya.js, Krutidev.js (727 lines), Shivaji.js, Shusha.js, Kiran.js, Bhaskar.js, DV_TTGanesh.js, DVW_TTGanesh.js, Jagran.js, Mithi.js, Pudhari.js, Subak.js, Ujala.js, Manjusha.js, Millennium*.js, BEJA.js (shared Chanakya-family table `BEJA.toPadma_JA`), Shree_Dev_0714.js, EPatrika.js}. `Chanakya.hasSuffixes = true` (suffix glyph e.g. reph/aa-bar typed after). Example: `Krutidev.consnt_KA_1 = "Dk"` (half-KA + bar), `Krutidev.consnt_KA_2 = "d"`, `Krutidev.vowelsn_I = "f"`, `Krutidev.vowelsn_IM = "\u00C7"` (i-matra prefixed form with ligature), `BEJA.consnt_KA = "\u00B7"`.
- **Kruti Dev -> Unicode, MIT**: indic_transliteration/font_converter/krutidev2unicode.py (ordered replace-list + reph/ि fix-up regex; one-directional; the classic "kruti2uni" lists). Also `tech_hindi` (DV-TTVedic via an HTML-extracted table) and `gaudiya.py`.
- Chanakya: BV owns table `T.chanakya` in bvconv.js (Chanakya, Chanakyamath, Walkman-Chanakya-901, Devanagari). indic2unicode `fonts/hindi/chanakya.py` GPL.
- Nalanda: BV owns (bvconv.js) (IAST accents are zero-width, typed before the letter).
- Nalanda/DV-TTYogesh/Shusha/Shivaji/APS/Akruti: DV-TTYogesh/ISFOC/APS/Akruti Devanagari have no permissive open table; only Padma (Shivaji, Shusha) is available. Others: derive.

### Transliteration
- sanscript.js (MIT): schemes devanagari, kannada, telugu, iast, hk, itrans, velthuis, slp1, iso, etc.; one JSON map per scheme (vowels, vowel_marks, yogavaahas, virama, consonants, symbols, extra); algorithm: Brahmic->roman uses consonant+mark lookup with implicit 'a'; roman->Brahmic greedy longest-match with virama insertion. Same data model in aksharamukha (AGPL: use as reference only) and vidyut-lipi (MIT, Rust).
- Baraha/ITRANS/RTS phonetic *input*: ITRANS in Padma Common/ITRANS.js (GPL) and sanscript.js (MIT). Baraha direct scheme is published in Baraha's own help (re-implement: ka, kaa, ki, kRu, kRU...). Kannada Nudi KGP keyboard layout: publicly documented (Nudi layout in kannadi `crates/kannadi-typing`, MIT/Apache; check).
- BV already ships Kannada<->Devanagari<->IAST in one keystroke; implement through a Unicode-block offset (Devanagari 0900, Telugu 0C00, Kannada 0C80 share the ISCII layout, offsets differ for a few signs) plus IAST table, via sanscript.js (MIT).

## 3. Algorithms

### Legacy -> Unicode
1. Run extraction: only runs whose font name (after the style suffix is stripped) matches a known layout are converted; the rest (English reuse of ASCII codes) is untouched. Normalise code units to Win-1252 bytes (PageMaker stores bytes in the font's codepage; U+2219 etc. appear for 0x95-0x9F positions).
2. Tokenise with greedy longest match (Padma maxLookupLen 3-4) against the glyph table; table entries typed as: letter (independent vowel), base consonant (needs completion), full consonant, half/dead consonant, vowel sign (pre-, post-, above, split-parts), vattu/ottu (subscript consonant, optionally with vowel sign drawn with it), reph/arkavattu, anusvara/visarga/candrabindu, nukta, virama, digit, punctuation, ignorable spacer.
3. Assemble per syllable (state machine): sequence of glyphs forms a cluster; C1 [virama C2 ...] [vowel sign] [modifiers]. Rules:
   - Pre-base vowel sign (Devanagari ि i-matra, Kannada/Telugu e/ai heads in some layouts): glyph appears BEFORE its consonant; hold it ("prefix list") and emit after the whole cluster (including conjuncts) it applies to. Cluster end = next glyph that cannot extend it (new base/letter/space).
   - Reph (Devanagari र् / Kannada arkavattu ರ್): glyph appears AFTER the cluster (Devanagari Chanakya: after vowel sign; Nudi: last) but Unicode wants ra+virama BEFORE the base: prepend.
   - Below-base (vattu/ottu, Kannada/Telugu): attach virama+consonant after the base, in stored order (Nudi puts them after the vowel sign: reorder so vowel sign comes after the ottus).
   - Half forms (Devanagari): half glyph = consonant+virama joined with the following consonant; e.g. Kruti `Dk` = half KA + bar -> क.
   - Split vowel signs: ೊ = [e-head glyph before] + [aa tail after]; Padma `handleTwoPartVowelSigns` merges (AILEN+E->AI, AA+E->OO). Rules: match head state (HEAD_STATE in bvconv) then tail (TAIL_LEN).
   - Conjunct glyph codes: table maps one glyph to several consonants (क्ष, ज्ञ, श्र, ತ್ರ ...) -> expand to C+virama+C. Special base forms (ಯ, ವ, ಝ, ಋ with "arming" glyphs in Praja) need a flag set by the following piece.
   - Nukta, aspirate marks (Kannada ಪ+tick = ಫ), digits (legacy ASCII digits vs Indic digits; keep as ASCII or map by option), punctuation (danda from `|`), ZWJ/ZWNJ for Telugu/Kannada conjunct control, anusvara placement (legacy often before dependent signs: reorder to after the vowel sign).
   - Spacer glyphs (e.g. Nudi `ö`) dropped; report `unknown` glyphs so the UI can highlight.
4. Normalise: NFC, merge ZWJ, fix multiple virama, Unicode order  C (virama C)* + [nukta before virama] + vowel + modifiers.
5. Round-trip tests: kannadi corpus/nudi-2002.tsv (pairs) is CC/see NOTICE; use only for tests.

### Unicode -> legacy
1. Parse text into aksharas: [ra virama]? C (virama C)* [nukta] [vowel sign] [anusvara|visarga|candrabindu].
2. Choose glyph spelling per the layout: consonant shape with inherent a (base + talakattu; or full glyph), look up conjunct glyph for the longest C-virama-C run (Padma: reverse of toPadma; kannadi 'ottu' entries with preference rules `on X`, `with X`, `after-ottu`), else base + individual vattu glyphs; ottus after vowel sign in Nudi; arkavattu last; Devanagari: half form + bar, reph glyph placed after cluster, i-matra before cluster with width-correct variant (IM/IIM forms in Kruti Dev: vowelsn_IM = Ç depends on following conjunct width).
3. Aspirates (ಫ ಭ ಢ ಧ) = base + tick glyph in Nudi/Praja. Digits and ASCII passthrough: protect Latin text (BV's `protectEnglish`) by wrapping in a Latin font or leaving as is.
4. Report unencodable characters; tables with several glyphs for same meaning need a preference ordering (kannadi TSV 'prefer' column).
5. Output run must be given the legacy font name (Nudi/Praja/Chanakya) in PMD/P65 export.

## 4. Re-deriving tables when only a GPL source exists
For each legacy TTF (user-provided or the fonts included by the typesetter): with fontTools, read `cmap` (code -> glyph name), `post` glyph names (often `ka`, `ka_aa`, `i_matra`, `reph`, `ottu_ra`), and `GSUB`/`hmtx` for zero-width glyphs (spacers/accents). Then for each code render the glyph (Pillow/FreeType at 128 px) and compare to the shape of Unicode-shaped candidates in a reference Unicode font (Noto Sans Kannada/Telugu/Devanagari; HarfBuzz shaping C, C+virama+C, C+vowel; compare with SSIM/hamming) -- the exact method kannadi used (see kannadi/data/nudi.tsv header). Glyphs with no match are vowel-sign pieces/matras: classify by position (lsb/advance: negative lsb or zero advance = combining; ink to left of origin = prefixed sign) and by pairing with vowel signs in the font's own sample chart. Validate against real documents (e.g. kar.nic.in 2002 PDFs; PageMaker files). Then write TSV in the format of kannadi/src/legacy/table.rs (letter/base/sign/ottu/arka/mod/aspirate/ignore/literal + prefer). Never copy Padma/ascii2unicode/indic2unicode constant tables verbatim into a non-GPL product; deriving from the font itself is clean. Using the font's own glyph-to-code relationship is not copyrightable, though the *selection/arrangement* in the GPL files is; a clean-room pass (derive from fonts, only compare to GPL output in tests) is the safe route.

## 5. Smart open
1. Font survey: PageMaker 6.5/7: the font table in the .pmd/.p65 (names in a font-name list; text runs carry font index); PM5 similar (libpagemaker reads font list). INDD/IDML: IDML `Resources/Fonts.xml` plus `CharacterStyleRange AppliedFont`, `FontFamily`. Collect (name, style, char count, sample text).
2. Detect encoding: normalise the name (lowercase, strip spaces, "-", style words Bold/Italic/Demi/Light/Narrow/Wide, version digits, trailing `01`): patterns -> layout: `nudi*|brh*kannada|baraha*` -> Nudi; `praja*|prajavani` -> Praja (+ Kan-Eng); `shree-kan*|srikan*` -> ShreeLipi; `akrutikndpadma*` -> Akruti; `anu*|hemalatha*|tikkana*|pothana*|priyanka*|padmini*` -> Anu/Hemalatha; `eenadu|vaartha|shree-tel*|tlw*|rts|telugulipi` -> Padma ids; `chanakya|walkman*chanakya*|hindi*chanakya*` -> Chanakya; `kruti ?dev|kdev*` -> KrutiDev; `dv-tt*|dvw-tt*` -> Ganesh/ISFOC; `shivaji*|shusha*` -> as such; `nalanda*|nalandagar` -> IAST. Check with content: >=90% of characters in 0x20-0xFF and statistically plausible (consonant-base codes frequent; presence of known high-byte glyphs `À Á Ä Æ` in Nudi) to reject Latin text mis-tagged, and the converse (Latin font used for IAST/ASCII English). kannadi `font_layout()` and `is_unicode()` are good references (MIT).
3. Unicode font replacement + size: map layout -> target (Kannada -> Praja Unicode/BV Matanga/Noto Sans Kannada; Devanagari -> BV Chitkala; IAST -> BV Nanda). To keep line breaks: measure the same text in the old font (using its advance widths from hmtx via fontTools/opentype.js, summing legacy glyph advances) and in the new font (HarfBuzz/canvas measureText on converted Unicode text); size_new = size_old * width_old/width_new, clamped (e.g. 0.8-1.2) and rounded to 0.5 pt; do per-font, using the mean of many lines (weight by paragraph length). When the old font is not installed, use shipped metrics tables (store per-code advance widths for the supported fonts, 256 numbers each) rather than the font files.
4. UI: list the fonts with counts, preview before/after, per-font choose: convert / keep / ignore; remember choices.

## 6. Recommendations
- Use kannadi (MIT/Apache) tables + BV's own bvconv.js for Kannada; vendor its TSV format and write a TS reader (table.rs documents the format). Port decode/encode logic from src/legacy/{decode,encode}.rs (Rust, permissive).
- Telugu: nothing permissive exists except the CC BY 4.0 Anu-7 table; derive Hemalatha/Anu/Eenadu/Vaartha/Shree-Tel tables from fonts (section 4) -- Padma is the only complete source and is GPL (flag). Mozilla extension and files are GPL 2+/3; if the product stays closed or MIT, do not copy.
- Devanagari: Chanakya family owned; Kruti Dev from MIT krutidev2unicode.py; others derive.
- Transliteration: sanscript.js (MIT) + own Brahmi block shifts; do not embed Aksharamukha (AGPL) or indic-trans (AGPL).
- Unverified: exact licence of the unicodetononunicode.com CSV; whether Padma's `Padma.js` header allows "or later" in every file (Telugu.js says v2 or later); Praja01-08 variance beyond bvconv.js; ISM/Anu 6 for Kannada (no source found); network was fine but gh search returned an auth error so GitHub discovery was via web search only.

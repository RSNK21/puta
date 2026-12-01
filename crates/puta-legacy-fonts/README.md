# puta-legacy-fonts

Converts text typed in legacy 8-bit ("ASCII") Indic fonts to Unicode and back,
detects the layout from a font name, transliterates between Indic scripts and
romanisations, and suggests replacement font sizes. Pure Rust, no GUI.

```rust
use puta_legacy_fonts::{decode, detect_encoding, encode};

let nudi = detect_encoding("Nudi 01 e").unwrap();
assert_eq!(decode(nudi, &[0x50, 0xC0, 0xA3, 0xC0, 0xDF, 0x71, 0xC0]).text, "ಕನ್ನಡ");
assert_eq!(encode(nudi, "ಕನ್ನಡ").text, [0x50, 0xC0, 0xA3, 0xC0, 0xDF, 0x71, 0xC0]);
```

## Encodings

| id | Fonts | Script | Completeness | Source |
|---|---|---|---|---|
| `nudi` | Nudi 01–05 e/k, Nudi Akshar, Baraha BRH, Praja01–08 | Kannada | complete (no ಌ) | kannadi |
| `nudi-b` | NudiB-Akshar | Kannada | partial | kannadi |
| `akruti-kannada` | AkrutiKndPadma… | Kannada | partial | kannadi |
| `shree-kan` | Shree-Kan-0850… | Kannada | partial | kannadi |
| `kan-eng` | Kan-EngPraja, Kan-EngDeepa… | Kannada | partial | kannadi |
| `praja` | Praja, Praja_Bold, Praja_Demi… (Prajavani) | Kannada | partial | BV Mudrana |
| `chanakya` | Chanakya | Devanagari | complete | BV Mudrana |
| `chanakya-math` | Chanakya Math | Devanagari | complete | BV Mudrana |
| `walkman-chanakya-901` | Walkman-Chanakya-901 | Devanagari | partial | BV Mudrana |
| `krutidev` | Kruti Dev 010, DevLys 010 | Devanagari | partial | unicodetononunicode.com (CC BY 4.0) |
| `anu7` | Anu Script 7, Hemalatha, Priyanka, Padmini, Tikkana… | Telugu | partial | unicodetononunicode.com (CC BY 4.0) |
| `anu6` | Anu Script 6 | Telugu | partial | unicodetononunicode.com (CC BY 4.0) |
| `nalanda` | Nalanda, Nalandagar | Latin (IAST) | complete | BV Mudrana |

Partial tables list their unmapped codes or letters in the tests. Not shipped (no
permissively licensed table and no verified derivation yet): Shusha, Shivaji,
DV-TTYogesh, APS (Devanagari); Shree-Tel 0900/0902, Eenadu, Vaartha, TeluguLipi,
Suguna, Godavari (Telugu).

Transliteration (`transliterate`): Devanagari, Kannada, Telugu, IAST, ISO 15919,
ITRANS, Baraha, RTS, in any direction.

Table format: `tables/README.md`. Sources and licences: `THIRD_PARTY.md`.

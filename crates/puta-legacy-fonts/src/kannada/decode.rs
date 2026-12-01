use std::ops::Range;
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization;

use crate::kannada::chars::{class, Class, ANUSVARA, VIRAMA};
use crate::kannada::lookup::Lookup;
use crate::kannada::numerals::to_kannada_digit;

use crate::kannada::table::{rows, Entry};
use crate::kannada::{aspirated, is_passthrough, is_unicode_kannada, Layout};

/// Settings for [`to_unicode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Write digits as Kannada digits. Use this for text set in the `k` variants of
    /// the Nudi fonts, which draw Kannada digits at the ASCII digit positions.
    pub kannada_digits: bool,
    /// Turn a zero typed between a Kannada letter or vowel sign and the next letter
    /// into an anusvara (ಂ), a common typing habit in legacy documents: ಪ್ರಾರ0ಭ
    /// becomes ಪ್ರಾರಂಭ.
    pub zero_as_anusvara: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            kannada_digits: false,
            zero_as_anusvara: true,
        }
    }
}

/// A glyph the converter could not place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unknown {
    /// Byte offset of the glyph in the input.
    pub offset: usize,
    /// The glyph, as it appears in the input.
    pub glyph: char,
}

/// The result of a conversion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversion {
    /// The Unicode text. Unknown glyphs are kept as they were.
    pub text: String,
    /// Glyphs the converter could not place: glyphs with no known meaning, and
    /// known glyphs in a position they cannot take, such as a second arkavattu.
    pub unknown: Vec<Unknown>,
    /// Byte ranges in `text` that are not valid syllables: a mark with no letter,
    /// 2 vowel signs on 1 consonant, a sign on a vowel letter, or a consonant shape
    /// typed without its sign. A clean conversion has none.
    pub malformed: Vec<Range<usize>>,
}

impl Conversion {
    /// True if every glyph was converted and every syllable is well formed.
    pub fn is_clean(&self) -> bool {
        self.unknown.is_empty() && self.malformed.is_empty()
    }
}

/// Converts text typed in a legacy font with glyph layout `layout` to Unicode
/// Kannada.
///
/// The input is the text as stored, read as Windows-1252: Word documents and web
/// pages give it that way. For raw bytes, use [`decode_windows_1252`](crate::kannada::decode_windows_1252) first.
/// Only pass text that was set in a legacy font; English text in the same document
/// would be converted too.
///
/// ```ignore
/// use kannadi::legacy::{to_unicode, Layout, Options};
///
/// let converted = to_unicode("PÀ£ÀßqÀ", Layout::Nudi, &Options::default());
/// assert_eq!(converted.text, "ಕನ್ನಡ");
/// assert!(converted.is_clean());
/// ```
pub fn to_unicode(text: &str, layout: Layout, options: &Options) -> Conversion {
    let table = table(layout);
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut writer = Writer::with_capacity(text.len() * 2);
    let mut i = 0;
    while i < chars.len() {
        // A sequence that starts with a space joins the syllable before it, if any.
        let matched = table
            .longest_match(chars[i..].iter().map(|&(_, c)| c))
            .filter(|_| !chars[i].1.is_whitespace() || writer.in_syllable());
        let Some((entry, len)) = matched else {
            let starts_syllable = matches!(
                table.longest_match(chars[i + 1..].iter().map(|&(_, c)| c)),
                Some((Entry::Letter(_) | Entry::Base(_), _))
            ) || chars.get(i + 1).is_some_and(|&(_, c)| is_letter(c));
            writer.plain(chars[i], options, starts_syllable);
            i += 1;
            continue;
        };
        writer.apply(entry, &chars[i..i + len]);
        i += len;
    }
    writer.finish()
}

/// Converts text typed in a Nudi or Baraha ANSI font to Unicode Kannada: the same
/// as [`to_unicode`] with [`Layout::Nudi`].
///
/// ```ignore
/// use kannadi::legacy::{nudi_to_unicode, Options};
///
/// assert_eq!(nudi_to_unicode("PÀ£ÀßqÀ", &Options::default()).text, "ಕನ್ನಡ");
/// ```
pub fn nudi_to_unicode(text: &str, options: &Options) -> Conversion {
    to_unicode(text, Layout::Nudi, options)
}

/// The layout `text` reads best in: the one whose conversion has the fewest unknown
/// glyphs and malformed syllables, then the fewest Latin letters, then the fewest
/// viramas, then the first in [`Layout::ALL`]. Use it for legacy text whose font is not known, such as
/// pasted text. Short text can read cleanly in more than 1 layout; the more text,
/// the surer the choice.
///
/// ```ignore
/// use kannadi::legacy::{best_layout, Layout};
///
/// assert_eq!(best_layout("PÀ£ÀßqÀ"), Layout::Nudi);
/// assert_eq!(best_layout("dâ}â"), Layout::Akruti);
/// ```
pub fn best_layout(text: &str) -> Layout {
    // On a tie, fewer Latin letters wins, as a layout that draws Latin at the ASCII
    // codes reads any other layout's text cleanly as English; then fewer viramas, as
    // legacy text read in the wrong layout often comes out as a run of clusters,
    // such as ದ್ಬ್ಟ for ಅಥವಾ.
    let score = |layout: Layout| {
        let c = to_unicode(text, layout, &Options::default());
        let latin = c.text.chars().filter(char::is_ascii_alphabetic).count();
        let viramas = c.text.chars().filter(|&ch| ch == VIRAMA).count();
        (c.unknown.len() + c.malformed.len(), latin, viramas)
    };
    Layout::ALL
        .into_iter()
        .min_by_key(|&layout| score(layout))
        .unwrap_or(Layout::Nudi)
}

/// Byte offsets in legacy `text` where a syllable or other character starts, in
/// order, always including 0 for text that is not empty. Text split only at
/// these offsets converts piece by piece the same way as whole, apart from a zero
/// typed for ಂ at a split. Signs, subscripts and other marks start a piece only at
/// offset 0.
///
/// ```ignore
/// use kannadi::legacy::{syllable_starts, Layout};
///
/// assert_eq!(syllable_starts("PÀ£ÀßqÀ", Layout::Nudi), [0, 3, 9]);
/// ```
pub fn syllable_starts(text: &str, layout: Layout) -> Vec<usize> {
    let table = table(layout);
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut starts = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let (starts_here, len) = match table.longest_match(chars[i..].iter().map(|&(_, c)| c)) {
            Some((entry, len)) => (
                matches!(entry, Entry::Letter(_) | Entry::Base(_) | Entry::Literal(_)),
                len,
            ),
            None => (true, 1),
        };
        if starts_here || i == 0 {
            starts.push(chars[i].0);
        }
        i += len;
    }
    starts
}

/// [`syllable_starts`] for [`Layout::Nudi`].
pub fn nudi_syllable_starts(text: &str) -> Vec<usize> {
    syllable_starts(text, Layout::Nudi)
}

/// True if `layout` has an entry for `c` on its own.
pub(super) fn is_glyph_code(layout: Layout, c: char) -> bool {
    table(layout).longest_match(std::iter::once(c)).is_some()
}

fn table(layout: Layout) -> &'static Lookup<Entry> {
    static TABLES: OnceLock<Vec<Lookup<Entry>>> = OnceLock::new();
    let tables = TABLES.get_or_init(|| {
        Layout::ALL
            .iter()
            .map(|&layout| {
                let mut lookup = Lookup::new();
                for row in rows(layout) {
                    lookup.insert(row.key, row.entry);
                }
                lookup
            })
            .collect()
    });
    &tables[layout.index()]
}

/// Builds the output and both reports in 1 pass.
struct Writer {
    out: String,
    unknown: Vec<Unknown>,
    malformed: Vec<Range<usize>>,
    syllable: Option<Syllable>,
}

impl Writer {
    fn with_capacity(capacity: usize) -> Self {
        Writer {
            out: String::with_capacity(capacity),
            unknown: Vec::new(),
            malformed: Vec::new(),
            syllable: None,
        }
    }

    fn apply(&mut self, entry: &Entry, glyphs: &[(usize, char)]) {
        match entry {
            Entry::Letter(letter) => self.start(letter, false),
            Entry::Base(letter) => self.start(letter, true),
            Entry::Ignore => {}
            Entry::Literal(l) => {
                self.flush();
                self.out.push_str(l);
            }
            _ => match self.syllable.as_mut() {
                Some(s) => {
                    if !s.add(entry) {
                        s.rejected.extend(glyphs.iter().map(|&(_, g)| g));
                        self.report(glyphs);
                    }
                }
                None => self.stray(entry, glyphs),
            },
        }
    }

    fn in_syllable(&self) -> bool {
        self.syllable.is_some()
    }

    fn start(&mut self, letter: &str, needs_sign: bool) {
        self.flush();
        self.syllable = Some(Syllable::new(letter, needs_sign));
    }

    /// Writes a sign, subscript or mark that has no syllable to attach to.
    fn stray(&mut self, entry: &Entry, glyphs: &[(usize, char)]) {
        let start = self.out.len();
        match entry {
            Entry::Sign(sign) if !sign.is_empty() => self.out.push_str(sign),
            Entry::Mod(m) => self.out.push(*m),
            Entry::Virama => self.out.push(VIRAMA),
            Entry::Ottu(consonants, sign) => {
                for &c in consonants {
                    self.out.push(VIRAMA);
                    self.out.push(c);
                }
                self.out.extend(sign);
            }
            _ => {
                self.report(glyphs);
                self.out.extend(glyphs.iter().map(|&(_, g)| g));
                return;
            }
        }
        self.malformed.push(start..self.out.len());
    }

    /// Writes a character the table does not cover: digits, spaces, punctuation,
    /// Unicode Kannada already in the text, or an unknown glyph.
    fn plain(&mut self, (offset, c): (usize, char), options: &Options, starts_syllable: bool) {
        self.flush();
        if c.is_ascii_digit() {
            let between_letters =
                starts_syllable && self.out.chars().next_back().is_some_and(is_letter);
            if options.zero_as_anusvara && c == '0' && between_letters {
                self.out.push(ANUSVARA);
            } else if options.kannada_digits {
                self.out.push(to_kannada_digit(c));
            } else {
                self.out.push(c);
            }
            return;
        }
        if !is_passthrough(c) && !is_unicode_kannada(c) {
            self.unknown.push(Unknown { offset, glyph: c });
        }
        self.out.push(c);
    }

    fn report(&mut self, glyphs: &[(usize, char)]) {
        self.unknown.extend(
            glyphs
                .iter()
                .map(|&(offset, glyph)| Unknown { offset, glyph }),
        );
    }

    fn flush(&mut self) {
        if let Some(s) = self.syllable.take() {
            let start = self.out.len();
            if !s.write(&mut self.out) {
                self.malformed.push(start..self.out.len());
            }
        }
    }

    fn finish(mut self) -> Conversion {
        self.flush();
        Conversion {
            text: self.out,
            unknown: self.unknown,
            malformed: self.malformed,
        }
    }
}

struct Syllable {
    letter: String,
    needs_sign: bool,
    signed: bool,
    signs: String,
    virama: bool,
    ottus: Vec<char>,
    arka: bool,
    mods: String,
    /// Known glyphs that cannot belong here; written after the syllable.
    rejected: String,
}

impl Syllable {
    fn new(letter: &str, needs_sign: bool) -> Self {
        Syllable {
            letter: letter.to_string(),
            needs_sign,
            signed: false,
            signs: String::new(),
            virama: false,
            ottus: Vec::new(),
            arka: false,
            mods: String::new(),
            rejected: String::new(),
        }
    }

    /// Adds a glyph to the syllable; false if it cannot belong here.
    fn add(&mut self, entry: &Entry) -> bool {
        match entry {
            Entry::Virama => {
                self.signed = true;
                !std::mem::replace(&mut self.virama, true)
            }
            Entry::Sign(sign) => {
                self.signed = true;
                self.signs.push_str(sign);
                true
            }
            Entry::Ottu(consonants, sign) => {
                self.ottus.extend(consonants);
                if let Some(sign) = sign {
                    self.signed = true;
                    self.signs.push(*sign);
                }
                true
            }
            Entry::Arka => !std::mem::replace(&mut self.arka, true),
            Entry::Mod(m) => {
                self.mods.push(*m);
                true
            }
            Entry::Aspirate => self.aspirate(),
            _ => false,
        }
    }

    fn aspirate(&mut self) -> bool {
        let mut chars = self.letter.chars();
        let Some(aspirated) = chars.next().and_then(aspirated) else {
            return false;
        };
        self.letter = std::iter::once(aspirated).chain(chars).collect();
        true
    }

    /// Writes the syllable in Unicode order; false if it is not a valid syllable.
    fn write(&self, out: &mut String) -> bool {
        let letter: Vec<char> = self.letter.chars().collect();
        let head = letter.first().copied();
        let mut s = String::new();
        if self.arka {
            s.push('ರ');
            s.push(VIRAMA);
        }
        let cluster = cluster_len(&letter);
        s.extend(&letter[..cluster]);
        for &o in &self.ottus {
            s.push(VIRAMA);
            s.push(o);
        }
        s.extend(&letter[cluster..]);
        s.push_str(&self.signs);
        if self.virama {
            s.push(VIRAMA);
        }
        s.push_str(&self.mods);
        let composed: String = s.nfc().collect();
        let vowel_signs = composed
            .chars()
            .filter(|&c| class(c) == Class::VowelSign)
            .count();
        let on_vowel = head.is_some_and(|c| class(c) == Class::Vowel);
        let valid = !(self.needs_sign && !self.signed)
            && vowel_signs <= 1
            && !(on_vowel && (self.arka || self.signed || !self.ottus.is_empty()));
        out.push_str(&composed);
        out.push_str(&self.rejected);
        valid
    }
}

/// Where subscripts typed after a letter join it: after its consonant cluster, such
/// as ಕ್ಷ in ಕ್ಷಿ, but before a final ್ರ, which Unicode keeps last (ಶ್ರೀ with ಕ is
/// ಶ್ಕ್ರೀ). A vowel letter counts as 1.
fn cluster_len(letter: &[char]) -> usize {
    let mut end = usize::from(!letter.is_empty());
    while end + 1 < letter.len()
        && letter[end] == VIRAMA
        && class(letter[end + 1]) == Class::Consonant
    {
        end += 2;
    }
    if end >= 3 && letter[end - 2] == VIRAMA && letter[end - 1] == 'ರ' {
        end -= 2;
    }
    end
}

fn is_letter(c: char) -> bool {
    matches!(class(c), Class::Vowel | Class::Consonant | Class::VowelSign)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kannada::decode_windows_1252;

    fn conv(legacy: &[u8]) -> Conversion {
        nudi_to_unicode(&decode_windows_1252(legacy), &Options::default())
    }

    fn text(legacy: &[u8]) -> String {
        let c = conv(legacy);
        assert!(c.is_clean(), "{c:?}");
        c.text
    }

    #[test]
    fn head_stroke_gives_the_inherent_vowel() {
        assert_eq!(text(&[0x50, 0xC0]), "ಕ");
        assert_eq!(text(&[0x50, 0xEF]), "ಕ್");
        assert_eq!(text(&[0x50, 0xC1]), "ಕಾ");
        assert_eq!(text(&[0x51]), "ಕಿ");
    }

    #[test]
    fn split_vowel_signs_join() {
        assert_eq!(text(&[0x51, 0xC3]), "ಕೀ");
        assert_eq!(text(&[0x50, 0xC9, 0xC3]), "ಕೇ");
        assert_eq!(text(&[0x50, 0xC9, 0xCA]), "ಕೈ");
        assert_eq!(text(&[0x50, 0xC9, 0xC6]), "ಕೊ");
        assert_eq!(text(&[0x50, 0xC9, 0xC6, 0xC3]), "ಕೋ");
    }

    #[test]
    fn subscripts_move_before_the_vowel_sign() {
        assert_eq!(text(&[0x50, 0xC0, 0xCC]), "ಕ್ಕ");
        assert_eq!(
            text(&[0xB8, 0xC9, 0xD6, 0xE7, 0xF6, 0xCA, 0x6D, 0xEF]),
            "ಸ್ಟ್ರೈಟ್"
        );
        assert_eq!(text(&[0xAE, 0x50, 0xC0, 0xEB, 0xF6, 0xE5]), "ಲಕ್ಷ್ಯ");
    }

    #[test]
    fn arkavattu_moves_to_the_front() {
        assert_eq!(text(&[0x44, 0x67, 0xEF, 0xA9, 0x4C]), "ಆರ್ಬಿಐ");
        assert_eq!(text(&[0x50, 0xC0, 0xF0]), "ರ್ಕ");
    }

    #[test]
    fn composite_consonants() {
        assert_eq!(text(&[0xAA, 0xC0, 0xC4]), "ಮ");
        assert_eq!(text(&[0xAA, 0xC0, 0xC4, 0xC4]), "ಮು");
        assert_eq!(text(&[0xAA, 0xC0, 0xC5]), "ವು");
        assert_eq!(text(&[0xAA, 0xC9, 0xC6]), "ಮೊ");
        assert_eq!(text(&[0xAA, 0xC9, 0xC7]), "ವೊ");
        assert_eq!(text(&[0x41, 0x69, 0xC0, 0xC4]), "ಯ");
        assert_eq!(text(&[0x67, 0xC0, 0x68, 0x69, 0xC1]), "ಝಾ");
    }

    #[test]
    fn mahaprana_mark() {
        assert_eq!(text(&[0xA5, 0x73, 0xC0]), "ಫ");
        assert_eq!(text(&[0xA9, 0xFC]), "ಭಿ");
        assert_eq!(text(&[0x7A, 0x73, 0xC0]), "ಧ");
    }

    #[test]
    fn standalone_vowels_and_marks() {
        assert_eq!(text(&[0x43, 0x41]), "ಅಂ");
        assert_eq!(text(&[0x49, 0xC4]), "ಋ");
        assert_eq!(text(&[0x50, 0xC0, 0x42]), "ಕಃ");
    }

    #[test]
    fn punctuation_from_the_windows_1252_range() {
        assert_eq!(text(&[0x50, 0xC0, 0x86]), "ಕ।");
        assert_eq!(text(&[0x50, 0xC0, 0x87]), "ಕ॥");
        assert_eq!(text(&[0x4A, 0x41, 0x8B, 0x4A, 0x41, 0x8B]), "ಎಂ.ಎಂ.");
    }

    #[test]
    fn zero_between_letters_is_an_anusvara() {
        let prarambha = [0xA5, 0xC0, 0xE6, 0xC1, 0x67, 0xC0, 0x30, 0xA8, 0x73, 0xC0];
        assert_eq!(text(&prarambha), "ಪ್ರಾರಂಭ");
        let off = Options {
            zero_as_anusvara: false,
            ..Options::default()
        };
        let raw = decode_windows_1252(&prarambha);
        assert_eq!(nudi_to_unicode(&raw, &off).text, "ಪ್ರಾರ0ಭ");
        assert_eq!(
            nudi_to_unicode("PÀ 2002", &Options::default()).text,
            "ಕ 2002"
        );
        assert_eq!(nudi_to_unicode("PÀ10", &Options::default()).text, "ಕ10");
    }

    #[test]
    fn kannada_digits_option() {
        let k = Options {
            kannada_digits: true,
            ..Options::default()
        };
        assert_eq!(nudi_to_unicode("PÀ 2026", &k).text, "ಕ ೨೦೨೬");
    }

    #[test]
    fn uncertain_glyphs_stay_unknown() {
        let c = conv(&[0xA5, 0xC0, 0xE6, 0x59, 0xF5, 0xEF]);
        assert_eq!(c.unknown.len(), 1, "{c:?}");
        assert_eq!(c.unknown[0].glyph, '\u{F5}');
    }

    #[test]
    fn unknown_glyphs_are_reported_and_kept() {
        let c = nudi_to_unicode("PÀ\u{F1}", &Options::default());
        assert_eq!(c.text, "ಕ\u{F1}");
        assert_eq!(
            c.unknown,
            [Unknown {
                offset: 3,
                glyph: '\u{F1}'
            }]
        );
    }

    #[test]
    fn unicode_kannada_passes_through_unreported() {
        for layout in Layout::ALL {
            let text = "ಕನ್ನಡ ನಾಡು। ಆರ್\u{200C}ಎನ್\u{200D}ಎ ೧೨೩॥";
            let c = to_unicode(text, layout, &Options::default());
            assert_eq!(c.text, text, "{layout:?}");
            assert!(c.is_clean(), "{layout:?}: {c:?}");
        }
    }

    #[test]
    fn a_zero_before_a_unicode_letter_is_an_anusvara() {
        let c = nudi_to_unicode("PÀ0ಕ", &Options::default());
        assert_eq!(c.text, "ಕಂಕ");
    }

    #[test]
    fn unicode_kannada_beside_legacy_text_keeps_both() {
        let c = nudi_to_unicode("PÀ£ÀßqÀ ನಾಡು PÀ", &Options::default());
        assert_eq!(c.text, "ಕನ್ನಡ ನಾಡು ಕ");
        assert!(c.is_clean(), "{c:?}");
    }

    #[test]
    fn stray_signs_are_reported() {
        let c = conv(&[0xC1, 0x50, 0xC0]);
        assert_eq!(c.text, "ಾಕ");
        assert_eq!(c.malformed, vec![0..3]);
    }

    fn report(input: &str) -> Conversion {
        nudi_to_unicode(input, &Options::default())
    }

    #[test]
    fn stray_marks_after_spaces_and_digits_are_malformed() {
        for input in [" Á", "PÀ Á", "1Á", " A", "\nÌ", "†A", " ï"] {
            assert!(!report(input).malformed.is_empty(), "{input:?}");
        }
    }

    #[test]
    fn misplaced_known_glyphs_are_reported() {
        assert_eq!(report("À").unknown.len(), 1);
        assert_eq!(report("PÀðð").unknown.len(), 1);
        assert_eq!(report("Pïï").unknown.len(), 1);
        let c = report("PsÀ");
        assert_eq!(c.unknown.len(), 1);
        assert!(c.text.contains('s'), "{c:?}");
    }

    #[test]
    fn invalid_syllables_are_malformed() {
        for input in ["PÁÁ", "QÁ", "PÉÃÆ", "CÁ", "Dð", "P", "PP"] {
            assert!(!report(input).malformed.is_empty(), "{input:?}");
        }
        assert!(report("PÉÆÃ").is_clean());
    }

    #[test]
    fn syllable_starts_skip_marks() {
        assert_eq!(nudi_syllable_starts(""), Vec::<usize>::new());
        assert_eq!(nudi_syllable_starts("ÀP"), [0, 2]);
        let ksha = decode_windows_1252(&[0x50, 0xC0, 0xEB, 0x20, 0x41, 0x69, 0xC0, 0xC4]);
        assert_eq!(nudi_syllable_starts(&ksha), [0, 5, 6]);
    }

    #[test]
    fn zero_after_an_anusvara_stays_a_digit() {
        assert_eq!(report("PÀA0PÀ").text, "ಕಂ0ಕ");
    }

    fn akruti(legacy: &[u8]) -> Conversion {
        to_unicode(
            &decode_windows_1252(legacy),
            Layout::Akruti,
            &Options::default(),
        )
    }

    #[test]
    fn each_layout_reads_its_own_table() {
        let codes = [0x64, 0xE2];
        assert_eq!(akruti(&codes).text, "ಕ");
        assert_ne!(conv(&codes).text, "ಕ");
    }

    #[test]
    fn a_glyph_can_draw_several_subscripts_and_a_sign() {
        assert_eq!(akruti(&[0xB8, 0xE5, 0xA9, 0xCC, 0xE2, 0xB0]).text, "ಷ್ಟ್ರೀಯ");
        assert_eq!(akruti(&[0xC9, 0xE2, 0xAF, 0xBB]).text, "ಸ್ಕೃತಿ");
        assert_eq!(akruti(&[0x79, 0xEA, 0xE8]).text, "ತ್ತೈ");
        let stray = akruti(&[0x20, 0xE5]);
        assert_eq!(stray.text, " ್ಟ್ರ");
        assert_eq!(stray.malformed.len(), 1);
    }

    fn nudi_b(legacy: &[u8]) -> Conversion {
        to_unicode(
            &decode_windows_1252(legacy),
            Layout::NudiB,
            &Options::default(),
        )
    }

    #[test]
    fn nudi_b_builds_ma_ya_and_jha_and_keeps_latin() {
        for (codes, text) in [
            (&[0xC0, 0xD0, 0xD4][..], "ಮ"),
            (&[0xC0, 0xD0, 0xA6, 0xD1], "ಮಾ"),
            (&[0xC0, 0xD0, 0xA6, 0xFD], "ಮ್"),
            (&[0x81, 0xA6, 0xD0, 0xD4], "ಯ"),
            (
                &[0xB3, 0xD0, 0x81, 0xB7, 0xD9, 0x81, 0xA6, 0xD0, 0xD4],
                "ತಂದೆಯ",
            ),
            (&[0xBE, 0xB0, 0xD1], "ಭಾ"),
            (&[0x42, 0x4A, 0x50, 0x20, 0xB1, 0xD2], "BJP ಣಿ"),
            (&[0xA6, 0xD0, 0xD4], "ಯ"),
            (&[0xBA, 0x20, 0xA6, 0xD0, 0xD4], "ನಿಯ"),
            (&[0xBA, 0x20, 0x20, 0xA6, 0xD0, 0xD4], "ನಿ  ಯ"),
            (&[0x81, 0xA6, 0xD9, 0xD6, 0xD3], "ಯೋ"),
            (&[0xA4, 0xD0, 0xA5, 0xD4, 0xD6], "ಝೂ"),
            (&[0x8F, 0xA2, 0xD1], "ಓಜಾ"),
            (&[0x91, 0xD0, 0x9D, 0xD9, 0xD3], "ಕಛೇ"),
        ] {
            let c = nudi_b(codes);
            assert!(c.is_clean(), "{c:?}");
            assert_eq!(c.text, text);
        }
    }

    fn kan_eng(legacy: &[u8]) -> Conversion {
        to_unicode(
            &decode_windows_1252(legacy),
            Layout::KanEng,
            &Options::default(),
        )
    }

    #[test]
    fn kan_eng_reads_both_typings_of_ma_and_keeps_latin() {
        for (codes, text) in [
            (&[0xC9, 0xDC, 0xE1][..], "ಮ"),
            (&[0xC9, 0xE5, 0xE1, 0xDE], "ಮೊ"),
            (&[0xC9, 0xE5, 0xE3], "ಮೊ"),
            (&[0xC9, 0xE5, 0xE3, 0xE0], "ಮೋ"),
            (&[0xF9, 0xE1, 0xDC, 0xE1], "ಯ"),
            (&[0xB0, 0xDD], "ತ್"),
            (&[0xDA, 0xDC, 0xCD], "ಕ್ಷ"),
            (&[0x81, 0x9D, 0xDC], "ಆಚ"),
            (&[0xB0, 0xDC, 0xAD, 0xDE], "ತ್ಣಾ"),
            (&[0xDA, 0xDC, 0x8D], "ಕಃ"),
            (&[0x4D, 0x65, 0x67, 0x61, 0x20, 0xB0, 0xDC], "Mega ತ"),
        ] {
            let c = kan_eng(codes);
            assert!(c.is_clean(), "{c:?}");
            assert_eq!(c.text, text);
        }
    }

    #[test]
    fn a_subscript_after_a_letter_with_ra_goes_before_the_ra() {
        assert_eq!(akruti(&[0xDE, 0x22]).text, "ಶ್ಕ್ರೀ");
    }

    #[test]
    fn e_with_the_vocalic_r_glyph_reads_as_ai() {
        assert_eq!(akruti(&[0xC0, 0xEA, 0xBD, 0x70, 0xD2]).text, "ವೈರ್");
    }

    #[test]
    fn a_sign_typed_after_a_space_joins_the_syllable_before() {
        let c = akruti(&[0xC9, 0xE2, 0xAA, 0xC9, 0xE2, 0x22, 0x20, 0xBD, 0xBB]);
        assert!(c.is_clean(), "{c:?}");
        assert_eq!(c.text, "ಸಂಸ್ಕೃತಿ");
        assert_eq!(akruti(&[0x79, 0xEA, 0x20, 0xF4]).text, "ತೈ");
        assert_eq!(
            akruti(&[0xC9, 0xD6, 0x64, 0xE2, 0x5F, 0x20, 0x58]).text,
            "ಸಾಕ್ಷ್ಯ"
        );
        assert_eq!(akruti(&[0x64, 0xE2, 0x5F, 0x20, 0x57]).text, "ಕ್ಷ್ಮ");
        assert_eq!(akruti(&[0x79, 0xE2, 0x20, 0x79, 0xE2]).text, "ತ ತ");
    }

    #[test]
    fn a_space_before_a_sign_is_kept_with_no_syllable_before_it() {
        assert_eq!(akruti(&[0x2E, 0x20, 0xBD]).text, ". ೃ");
        assert_eq!(akruti(&[0x31, 0x20, 0x58]).text, "1 ್ಯ");
        assert_eq!(akruti(&[0x20, 0xBD]).text, " ೃ");
    }

    #[test]
    fn the_no_break_space_is_a_space() {
        assert_eq!(akruti(&[0x64, 0xE2, 0xA0, 0x64, 0xE2]).text, "ಕ\u{A0}ಕ");
        assert_eq!(akruti(&[0x64, 0xE2, 0x5F, 0xA0, 0x58]).text, "ಕ್ಷ್ಯ");
    }

    fn shree(legacy: &[u8]) -> Conversion {
        to_unicode(
            &decode_windows_1252(legacy),
            Layout::ShreeLipi,
            &Options::default(),
        )
    }

    #[test]
    fn shree_lipi_builds_ma_ya_and_jha_from_parts() {
        for (codes, text) in [
            (&[0xCA, 0xDC, 0xE1, 0xE1][..], "ಮು"),
            (&[0xCA, 0xDC, 0xDE], "ಮಾ"),
            (&[0xCA, 0xDC, 0xE5, 0x85], "ಮ್"),
            (&[0xBF, 0xE1], "ಯ"),
            (&[0xC1, 0xE5, 0x85], "ಯ್"),
            (&[0xC3, 0xDC, 0x6B, 0xDE], "ಝಾ"),
            (&[0xC4, 0x6B, 0xE1, 0xE0], "ಝೀ"),
            (&[0x4D, 0xE1], "ಋ"),
            (&[0xC3, 0xE6, 0x6B, 0xE1], "ಝೆ"),
            (&[0xC3, 0xDC, 0x6B, 0xE5, 0x85], "ಝ್"),
        ] {
            let c = shree(codes);
            assert!(c.is_clean(), "{c:?}");
            assert_eq!(c.text, text);
        }
    }

    #[test]
    fn shree_lipi_reads_cluster_glyphs_and_typing_habits() {
        assert_eq!(shree(&[0xFB, 0xDC]).text, "ಕ್ಷ");
        assert_eq!(shree(&[0xC6, 0xFC, 0xBE]).text, "ಲಕ್ಷ್ಮಿ");
        assert_eq!(shree(&[0xC6, 0xFB, 0xDC, 0xC2]).text, "ಲಕ್ಷ್ಯ");
        assert_eq!(shree(&[0x76, 0xE6, 0xF9]).text, "ಡೈ");
        assert_eq!(shree(&[0x50, 0xDC, 0x24, 0x20, 0xAE, 0xDC]).text, "ಕ ನ");
        assert_eq!(shree(&[0xFE, 0xDD]).text, "ಜ್ಞಾ");
        assert_eq!(shree(&[0xAE, 0xDC, 0x24, 0xC2]).text, "ನ್ಯ");
        assert_eq!(shree(&[0xD3, 0xDD, 0xE7]).text, "ಸೈ");
        assert_eq!(shree(&[0x50, 0xDC, 0x2D]).text, "ಕ");
        assert_eq!(shree(&[0x50, 0xDC, 0x26, 0x3E]).text, "ಕ-।");
    }

    /// Every row of every table reads without an unknown glyph: letters and
    /// literals alone, the rest, and rows typed after a space, after a consonant.
    #[test]
    fn every_table_row_reads() {
        for layout in Layout::ALL {
            let carrier = crate::kannada::from_unicode("ಪ", layout).text;
            for row in rows(layout) {
                let after_space = row.key.starts_with(char::is_whitespace);
                let alone = matches!(
                    row.entry,
                    Entry::Letter(_) | Entry::Base(_) | Entry::Literal(_) | Entry::Ignore
                );
                let input = if alone && !after_space {
                    row.key.clone()
                } else {
                    format!("{carrier}{}", row.key)
                };
                let c = to_unicode(&input, layout, &Options::default());
                assert!(c.unknown.is_empty(), "{layout} {:?}: {c:?}", row.key);
                if let Entry::Letter(value) | Entry::Literal(value) = &row.entry {
                    let before = if after_space { "ಪ" } else { "" };
                    let expected: String = format!("{before}{value}").nfc().collect();
                    assert_eq!(c.text, expected, "{layout} {:?}", row.key);
                }
            }
        }
    }

    #[test]
    fn the_best_layout_has_the_fewest_problems() {
        assert_eq!(best_layout("PÀ£ÀßqÀ"), Layout::Nudi);
        assert_eq!(best_layout("ಸರ್ಕಾರ"), Layout::Nudi);
        assert_eq!(
            best_layout(&decode_windows_1252(&[
                0xC9, 0xE2, 0x64, 0xD6, 0xCB, 0x70, 0xE2
            ])),
            Layout::Akruti
        );
        assert_eq!(best_layout(""), Layout::Nudi);
    }
}

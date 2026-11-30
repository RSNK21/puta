//! Legacy glyph codes to Unicode, for glyph-table layouts.
//!
//! Glyphs are tokenised by greedy longest match and assembled per syllable: a pre-base
//! sign is held until the cluster it belongs to is complete, a reph typed after the
//! cluster moves before it, subscripts typed after the vowel sign move before it,
//! half forms join the next consonant, split vowel signs join, and anusvara moves
//! after the vowel sign. The approach follows kannadi's `legacy/decode.rs` (MIT OR
//! Apache-2.0) and BV Mudrana's Devanagari assembler.

use std::ops::Range;

use unicode_normalization::UnicodeNormalization;

use crate::cp1252::{units, Unit};
use crate::script::{aspirated, class, native_digit, Class, Script};
use crate::table::{Kind, Table};

/// Settings for decoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DecodeOptions {
    /// Write ASCII digits as the script's digits.
    pub native_digits: bool,
    /// Read a zero typed between letters as an anusvara (a Kannada typing habit:
    /// ಪ್ರಾರ0ಭ is ಪ್ರಾರಂಭ).
    pub zero_as_anusvara: bool,
}

impl Default for DecodeOptions {
    fn default() -> Self {
        DecodeOptions {
            native_digits: false,
            zero_as_anusvara: false,
        }
    }
}

/// The result of a conversion.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Conversion<T = String> {
    /// The converted text.
    pub text: T,
    /// Legacy glyph codes that could not be placed, with their offsets in the input
    /// (byte offsets into a `&str` input, indexes into a byte input).
    pub unknown: Vec<(usize, u8)>,
    /// Unicode characters with no glyph in the layout, with their byte offsets in the
    /// NFC form of the input (encoding only).
    pub unencodable: Vec<(usize, char)>,
    /// Byte ranges of the output (decoding) or input (encoding) that are not valid
    /// syllables, such as a vowel sign with no consonant.
    pub malformed: Vec<Range<usize>>,
}

impl<T> Conversion<T> {
    /// True if everything was converted and every syllable is well formed.
    pub fn is_clean(&self) -> bool {
        self.unknown.is_empty() && self.unencodable.is_empty() && self.malformed.is_empty()
    }
}

pub(crate) fn decode_str(table: &Table, script: Script, text: &str, options: &DecodeOptions) -> Conversion {
    let units = units(text);
    let mut w = Writer::new(table, script, *options, text.len() * 2);
    let mut i = 0;
    while i < units.len() {
        let matched = table.longest(&units[i..], w.syl.is_some());
        let Some(m) = matched else {
            let starts_syllable = matches!(
                table.longest(&units[i + 1..], false).map(|m| table.row(m.row).kind),
                Some(Kind::Letter | Kind::Base | Kind::Half)
            ) || units.get(i + 1).is_some_and(|&(_, u)| is_letter(u.char()));
            w.plain(units[i], starts_syllable);
            i += 1;
            continue;
        };
        let glyphs = &units[i..i + m.len];
        w.apply(m.row, glyphs);
        for &inner in &m.inner {
            w.apply(inner, &[]);
        }
        i += m.len;
    }
    w.finish()
}

struct Writer<'t> {
    table: &'t Table,
    script: Script,
    options: DecodeOptions,
    out: String,
    unknown: Vec<(usize, u8)>,
    malformed: Vec<Range<usize>>,
    syl: Option<Syllable>,
    /// A pre-base sign waiting for its consonants.
    pending: Option<Pending>,
}

struct Pending {
    signs: String,
    reph: bool,
    mods: String,
    glyphs: Vec<(usize, Unit)>,
}

impl<'t> Writer<'t> {
    fn new(table: &'t Table, script: Script, options: DecodeOptions, capacity: usize) -> Self {
        Writer {
            table,
            script,
            options,
            out: String::with_capacity(capacity),
            unknown: Vec::new(),
            malformed: Vec::new(),
            syl: None,
            pending: None,
        }
    }

    fn apply(&mut self, row: usize, glyphs: &[(usize, Unit)]) {
        let r = self.table.row(row);
        let value = r.value.as_str();
        let virama = self.script.virama();
        let halves = self.script.half_forms();
        match r.kind {
            Kind::Letter | Kind::Base | Kind::Half => {
                let starts_consonant = value.chars().next().is_some_and(|c| class(c) == Class::Consonant);
                if let Some(s) = self.syl.as_mut().filter(|s| halves && starts_consonant && s.open()) {
                    if s.virama {
                        s.letter.push(virama);
                        s.virama = false;
                    }
                    s.letter.push_str(value);
                    s.half_only = r.kind == Kind::Half;
                    s.needs_sign = r.kind == Kind::Base;
                } else {
                    self.start(value, r.kind);
                }
            }
            Kind::Pre => {
                self.flush();
                let (signs, reph, mods) = split_marks(self.script, value);
                if let Some(old) = self.pending.take() {
                    self.stray_pending(old);
                }
                self.pending = Some(Pending { signs, reph, mods, glyphs: glyphs.to_vec() });
            }
            Kind::Ignore => {}
            Kind::Literal => {
                self.flush();
                self.out.push_str(value);
            }
            Kind::Accent => self.report(glyphs),
            _ => match self.syl.as_mut() {
                Some(s) => {
                    if !s.add(r.kind, value, self.script) {
                        s.rejected.extend(glyphs.iter().map(|&(_, u)| u.char()));
                        self.report(glyphs);
                    }
                }
                None => self.stray(r.kind, value, glyphs),
            },
        }
    }

    fn start(&mut self, value: &str, kind: Kind) {
        self.flush();
        let mut s = Syllable::new(value, kind);
        if let Some(p) = self.pending.take() {
            s.pre = p.signs;
            s.reph |= p.reph;
            s.mods.push_str(&p.mods);
            s.signed = true;
        }
        self.syl = Some(s);
    }

    /// A sign, subscript or mark with no syllable to attach to.
    fn stray(&mut self, kind: Kind, value: &str, glyphs: &[(usize, Unit)]) {
        self.flush_pending();
        let start = self.out.len();
        let virama = self.script.virama();
        match kind {
            Kind::Sign | Kind::Mod | Kind::Nukta if !value.is_empty() => self.out.push_str(value),
            Kind::Reph => {
                self.out.push(self.script.ra());
                self.out.push(virama);
                self.out.push_str(value);
            }
            Kind::Ottu => {
                for c in value.chars() {
                    if class(c) == Class::Consonant {
                        self.out.push(virama);
                    }
                    self.out.push(c);
                }
            }
            _ => {
                self.report(glyphs);
                self.out.extend(glyphs.iter().map(|&(_, u)| u.char()));
                return;
            }
        }
        self.malformed.push(start..self.out.len());
    }

    fn stray_pending(&mut self, p: Pending) {
        let start = self.out.len();
        if p.reph {
            self.out.push(self.script.ra());
            self.out.push(self.script.virama());
        }
        self.out.push_str(&p.signs);
        self.out.push_str(&p.mods);
        if self.out.len() > start {
            self.malformed.push(start..self.out.len());
        } else {
            self.report(&p.glyphs);
        }
    }

    fn flush_pending(&mut self) {
        if let Some(p) = self.pending.take() {
            self.stray_pending(p);
        }
    }

    /// A character the table does not cover.
    fn plain(&mut self, (offset, unit): (usize, Unit), starts_syllable: bool) {
        self.flush();
        self.flush_pending();
        let c = unit.char();
        if c.is_ascii_digit() {
            let between_letters = starts_syllable && self.out.chars().next_back().is_some_and(is_letter);
            if self.options.zero_as_anusvara && c == '0' && between_letters {
                self.out.push(self.script.char_at(0x02).unwrap_or('0'));
            } else if self.options.native_digits {
                self.out.push(native_digit(self.script, c));
            } else {
                self.out.push(c);
            }
            return;
        }
        if !is_passthrough(c) && Script::of(c).is_none() {
            if let Some(b) = unit.byte() {
                self.unknown.push((offset, b));
            }
        }
        self.out.push(c);
    }

    fn report(&mut self, glyphs: &[(usize, Unit)]) {
        self.unknown
            .extend(glyphs.iter().filter_map(|&(o, u)| u.byte().map(|b| (o, b))));
    }

    fn flush(&mut self) {
        if let Some(s) = self.syl.take() {
            let start = self.out.len();
            if !s.write(self.script, &mut self.out) {
                self.malformed.push(start..self.out.len());
            }
        }
    }

    fn finish(mut self) -> Conversion {
        self.flush();
        self.flush_pending();
        Conversion {
            text: self.out,
            unknown: self.unknown,
            unencodable: Vec::new(),
            malformed: self.malformed,
        }
    }
}

/// Splits a pre-base value into its signs, a leading reph, and marks.
fn split_marks(script: Script, value: &str) -> (String, bool, String) {
    let mut chars: Vec<char> = value.chars().collect();
    let reph = chars.len() >= 2 && chars[0] == script.ra() && chars[1] == script.virama();
    if reph {
        chars.drain(..2);
    }
    let (mods, signs): (Vec<char>, Vec<char>) = chars.into_iter().partition(|&c| class(c) == Class::Modifier);
    (signs.into_iter().collect(), reph, mods.into_iter().collect())
}

struct Syllable {
    letter: String,
    needs_sign: bool,
    signed: bool,
    /// Only half forms so far: the next consonant joins.
    half_only: bool,
    signs: String,
    pre: String,
    virama: bool,
    ottus: Vec<char>,
    nukta: bool,
    reph: bool,
    tick: bool,
    mods: String,
    rejected: String,
}

impl Syllable {
    fn new(value: &str, kind: Kind) -> Self {
        Syllable {
            letter: value.to_string(),
            needs_sign: kind == Kind::Base,
            signed: false,
            half_only: kind == Kind::Half,
            signs: String::new(),
            pre: String::new(),
            virama: false,
            ottus: Vec::new(),
            nukta: false,
            reph: false,
            tick: false,
            mods: String::new(),
            rejected: String::new(),
        }
    }

    /// A consonant typed next joins this cluster (Devanagari): only half forms so
    /// far, or a consonant with an explicit virama and nothing after it.
    fn open(&self) -> bool {
        self.half_only
            || (self.virama && self.signs.is_empty() && self.mods.is_empty() && self.ottus.is_empty() && !self.reph)
    }

    fn add(&mut self, kind: Kind, value: &str, script: Script) -> bool {
        let virama = script.virama();
        match kind {
            Kind::Sign if value.starts_with(virama) && value.chars().count() == 1 => {
                if self.half_only {
                    return false;
                }
                self.signed = true;
                !std::mem::replace(&mut self.virama, true)
            }
            Kind::Sign => {
                // A half form followed by the aa sign is the full consonant.
                if self.half_only && value == "\u{093E}" {
                    if self.letter.ends_with(virama) {
                        self.letter.pop();
                    }
                    self.half_only = false;
                    return true;
                }
                if self.half_only {
                    return false;
                }
                self.signed = true;
                let (signs, reph, mods) = split_marks(script, value);
                self.signs.push_str(&signs);
                self.mods.push_str(&mods);
                if reph {
                    if self.reph {
                        return false;
                    }
                    self.reph = true;
                }
                true
            }
            Kind::Ottu => {
                let mut chars = value.chars().peekable();
                while let Some(&c) = chars.peek() {
                    if class(c) != Class::Consonant {
                        break;
                    }
                    self.ottus.push(c);
                    chars.next();
                }
                let rest: String = chars.collect();
                if !rest.is_empty() {
                    self.signed = true;
                    self.signs.push_str(&rest);
                }
                true
            }
            Kind::Reph => {
                if self.half_only {
                    return false;
                }
                self.mods.push_str(value);
                !std::mem::replace(&mut self.reph, true)
            }
            Kind::Mod => {
                self.mods.push_str(value);
                true
            }
            Kind::Nukta => !std::mem::replace(&mut self.nukta, true),
            Kind::Aspirate => {
                let first = self.letter.chars().next();
                if first.and_then(aspirated).is_some() && !self.tick {
                    self.tick = true;
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    /// Writes the syllable in Unicode order; false if it is not well formed.
    fn write(&self, script: Script, out: &mut String) -> bool {
        let virama = script.virama();
        let mut letter: Vec<char> = self.letter.chars().collect();
        if self.tick {
            if let Some(a) = letter.first().copied().and_then(aspirated) {
                letter[0] = a;
            }
        }
        let head = letter.first().copied();
        let on_vowel = head.is_some_and(|c| class(c) == Class::Vowel);
        let mut s = String::new();
        let mut reph = self.reph;
        // i + reph is the long ii in Kruti Dev and Chanakya.
        if reph && on_vowel && head == Some('\u{0907}') {
            letter[0] = '\u{0908}';
            reph = false;
        }
        if reph {
            s.push(script.ra());
            s.push(virama);
        }
        let cluster = cluster_len(&letter, script);
        let mut cluster_text: String = letter[..cluster].iter().collect();
        if self.nukta {
            // The nukta sits on the last consonant, before a trailing virama.
            let at = cluster_text.trim_end_matches(virama).len();
            cluster_text.insert(at, script.nukta());
        }
        s.push_str(&cluster_text);
        for &o in &self.ottus {
            s.push(virama);
            s.push(o);
        }
        s.extend(&letter[cluster..]);
        s.push_str(&self.signs);
        s.push_str(&self.pre);
        if self.virama {
            s.push(virama);
        }
        s.push_str(&self.mods);
        let s = tidy(script, &s);
        let composed: String = s.nfc().collect();
        let vowel_signs = composed.chars().filter(|&c| class(c) == Class::VowelSign).count();
        let vowel_letters = composed.chars().filter(|&c| class(c) == Class::Vowel).count();
        let valid = !(self.needs_sign && !self.signed)
            && vowel_signs <= 1
            && !(on_vowel && (vowel_signs > 0 || vowel_letters > 1 || !self.ottus.is_empty()));
        out.push_str(&composed);
        out.push_str(&self.rejected);
        valid
    }
}

/// Where subscripts typed after a letter join it: after its consonant cluster, but
/// before a final subscript ra, which Unicode keeps last. A vowel letter counts as 1.
fn cluster_len(letter: &[char], script: Script) -> usize {
    let virama = script.virama();
    let mut end = usize::from(!letter.is_empty());
    while end < letter.len() && class(letter[end]) == Class::Nukta {
        end += 1;
    }
    while end + 1 < letter.len() && letter[end] == virama && class(letter[end + 1]) == Class::Consonant {
        end += 2;
        while end < letter.len() && class(letter[end]) == Class::Nukta {
            end += 1;
        }
    }
    if end >= 3 && letter[end - 2] == virama && letter[end - 1] == script.ra() {
        end -= 2;
    }
    // A half-form cluster keeps its trailing virama.
    if end < letter.len() && letter[end] == virama && end + 1 == letter.len() {
        end += 1;
    }
    end
}

/// Joins vowel signs and letters typed in parts, and puts marks in Unicode order.
fn tidy(script: Script, s: &str) -> String {
    let mut s = s.to_string();
    if script == Script::Devanagari {
        const PAIRS: [(&str, &str); 14] = [
            ("\u{093E}\u{0947}", "\u{094B}"),
            ("\u{0947}\u{093E}", "\u{094B}"),
            ("\u{093E}\u{0948}", "\u{094C}"),
            ("\u{0948}\u{093E}", "\u{094C}"),
            ("\u{093E}\u{0945}", "\u{0949}"),
            ("\u{0905}\u{093E}", "\u{0906}"),
            ("\u{0906}\u{0947}", "\u{0913}"),
            ("\u{0906}\u{0948}", "\u{0914}"),
            ("\u{0905}\u{094B}", "\u{0913}"),
            ("\u{0905}\u{094C}", "\u{0914}"),
            ("\u{090F}\u{0947}", "\u{0910}"),
            ("\u{0905}\u{0949}", "\u{0911}"),
            ("\u{0905}\u{0945}", "\u{0911}"),
            ("\u{0907}\u{0902}\u{0930}\u{094D}", "\u{0908}\u{0902}"),
        ];
        for _ in 0..2 {
            for (from, to) in PAIRS {
                if s.contains(from) {
                    s = s.replace(from, to);
                }
            }
        }
    }
    // Marks after vowel signs and the virama; nukta before them.
    let mut chars: Vec<char> = s.chars().collect();
    let rank = |c: char| match class(c) {
        Class::Nukta => 0,
        Class::VowelSign | Class::Virama => 1,
        Class::Modifier => 2,
        _ => 3,
    };
    let mut i = 0;
    while i < chars.len() {
        if rank(chars[i]) < 3 {
            let start = i;
            while i < chars.len() && rank(chars[i]) < 3 {
                i += 1;
            }
            chars[start..i].sort_by_key(|&c| rank(c));
        } else {
            i += 1;
        }
    }
    chars.into_iter().collect()
}

pub(crate) fn is_letter(c: char) -> bool {
    matches!(class(c), Class::Vowel | Class::Consonant | Class::VowelSign)
}

/// Characters that legacy text keeps as they are.
pub(crate) fn is_passthrough(c: char) -> bool {
    c.is_whitespace()
        || c.is_ascii_punctuation()
        || matches!(c, '\u{200C}' | '\u{200D}' | '\u{0964}' | '\u{0965}' | '\u{00A0}')
}

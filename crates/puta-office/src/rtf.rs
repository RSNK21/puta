//! RTF import: tokenizer, font/colour/style tables, pictures, footnotes, basic tables.

use crate::builder::ParaBuilder;
use crate::legacy::is_legacy_font;
use crate::model::*;
use crate::OfficeError;
use encoding_rs::Encoding;
use std::collections::HashMap;

const MAX_GROUP_DEPTH: usize = 4096;

// ---------------------------------------------------------------- tokenizer

#[derive(Debug, PartialEq)]
enum Tok<'a> {
    Open,
    Close,
    Word(&'a str, Option<i32>),
    Sym(u8),
    Hex(u8),
    Text(&'a [u8]),
    Bin(&'a [u8]),
}

struct Lexer<'a> {
    data: &'a [u8],
    pos: usize,
}

fn hex_val(b: u8) -> Option<u8> {
    (b as char).to_digit(16).map(|v| v as u8)
}

impl<'a> Lexer<'a> {
    fn next_tok(&mut self) -> Option<Tok<'a>> {
        let d = self.data;
        loop {
            let b = *d.get(self.pos)?;
            match b {
                b'{' => {
                    self.pos += 1;
                    return Some(Tok::Open);
                }
                b'}' => {
                    self.pos += 1;
                    return Some(Tok::Close);
                }
                b'\r' | b'\n' | 0 => self.pos += 1,
                b'\\' => {
                    let Some(&c) = d.get(self.pos + 1) else {
                        self.pos += 1;
                        return None;
                    };
                    if c.is_ascii_alphabetic() {
                        let start = self.pos + 1;
                        let mut i = start;
                        while i < d.len() && d[i].is_ascii_alphabetic() && i - start < 32 {
                            i += 1;
                        }
                        let name = std::str::from_utf8(&d[start..i]).unwrap_or("");
                        let mut param = None;
                        let neg =
                            d.get(i) == Some(&b'-') && d.get(i + 1).is_some_and(u8::is_ascii_digit);
                        let mut j = if neg { i + 1 } else { i };
                        let ds = j;
                        while j < d.len() && d[j].is_ascii_digit() && j - ds < 10 {
                            j += 1;
                        }
                        if j > ds {
                            let v: i64 = std::str::from_utf8(&d[ds..j])
                                .ok()
                                .and_then(|s| s.parse().ok())
                                .unwrap_or(0);
                            let v = if neg { -v } else { v };
                            param = Some(v.clamp(i32::MIN as i64, i32::MAX as i64) as i32);
                            i = j;
                        }
                        if d.get(i) == Some(&b' ') {
                            i += 1;
                        }
                        self.pos = i;
                        if name == "bin" {
                            let n = param.unwrap_or(0).max(0) as usize;
                            let end = self.pos.saturating_add(n).min(d.len());
                            let bin = &d[self.pos..end];
                            self.pos = end;
                            return Some(Tok::Bin(bin));
                        }
                        return Some(Tok::Word(name, param));
                    }
                    if c == b'\'' {
                        let h = d.get(self.pos + 2).copied().and_then(hex_val);
                        let l = d.get(self.pos + 3).copied().and_then(hex_val);
                        if let (Some(h), Some(l)) = (h, l) {
                            self.pos += 4;
                            return Some(Tok::Hex(h << 4 | l));
                        }
                        self.pos += 2;
                        continue;
                    }
                    self.pos += 2;
                    if c == b'\r' || c == b'\n' {
                        return Some(Tok::Word("par", None));
                    }
                    return Some(Tok::Sym(c));
                }
                _ => {
                    let start = self.pos;
                    while self.pos < d.len()
                        && !matches!(d[self.pos], b'{' | b'}' | b'\\' | b'\r' | b'\n' | 0)
                    {
                        self.pos += 1;
                    }
                    return Some(Tok::Text(&d[start..self.pos]));
                }
            }
        }
    }
}

// ---------------------------------------------------------------- state

#[derive(Debug, Clone, Copy, PartialEq)]
enum Dest {
    Body,
    Skip,
    FontTbl,
    ColorTbl,
    StyleSheet,
    StyleEntry,
    Pict,
}

#[derive(Debug, Clone)]
struct CharState {
    font: Option<i32>,
    size_hp: i32,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    sup: bool,
    sub: bool,
    caps: bool,
    scaps: bool,
    hidden: bool,
    color: usize,
    lang: Option<i32>,
    expnd_tw: Option<i32>,
    up_hp: i32,
}

impl CharState {
    fn new(deff: Option<i32>) -> Self {
        CharState {
            font: deff,
            size_hp: 24,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            sup: false,
            sub: false,
            caps: false,
            scaps: false,
            hidden: false,
            color: 0,
            lang: None,
            expnd_tw: None,
            up_hp: 0,
        }
    }
}

#[derive(Debug, Clone)]
struct ParaState {
    props: ParaProps,
    style: i32,
    in_table: bool,
    tab_kind: TabKind,
    tab_leader: Option<char>,
    sl: i32,
    slmult: bool,
}

impl Default for ParaState {
    fn default() -> Self {
        ParaState {
            props: ParaProps::default(),
            style: 0,
            in_table: false,
            tab_kind: TabKind::Left,
            tab_leader: None,
            sl: 0,
            slmult: false,
        }
    }
}

impl ParaState {
    fn resolved(&self) -> ParaProps {
        let mut p = self.props.clone();
        if self.sl != 0 {
            p.line_spacing = Some(if self.slmult {
                LineSpacing::Multiple(self.sl.abs() as f64 / 240.0)
            } else if self.sl > 0 {
                LineSpacing::AtLeast(self.sl as f64 / 20.0)
            } else {
                LineSpacing::Exact(-(self.sl as f64) / 20.0)
            });
        }
        p
    }
}

#[derive(Debug, Clone)]
struct State {
    dest: Dest,
    ch: CharState,
    pa: ParaState,
    uc: usize,
}

#[derive(Debug, Default)]
struct FontEntry {
    name: String,
    charset: Option<i32>,
    cpg: Option<u32>,
}

#[derive(Debug, Default)]
struct StyleEntry {
    num: i32,
    kind: Option<StyleKind>,
    based_on: Option<i32>,
    next: Option<i32>,
    name: Vec<u8>,
    done: bool,
}

#[derive(Debug, Default)]
struct Pict {
    mime: Option<&'static str>,
    data: Vec<u8>,
    nibble: Option<u8>,
    wgoal: Option<i32>,
    hgoal: Option<i32>,
    scalex: Option<i32>,
    scaley: Option<i32>,
}

#[derive(Debug, Default)]
struct TableBuild {
    idx: usize,
    rows: Vec<TableRow>,
    cells: Vec<TableCell>,
    cell_paras: Vec<Paragraph>,
}

#[derive(Debug, Default)]
struct Target {
    paras: Vec<Paragraph>,
    cur: ParaBuilder,
    table: Option<TableBuild>,
    /// Group level (saved-state count) at which the footnote group was opened.
    level: usize,
    footnote: Option<usize>,
}

struct Rtf {
    out: ImportedText,
    st: State,
    stack: Vec<State>,
    ansi_cp: u32,
    deff: Option<i32>,
    fonts: HashMap<i32, FontEntry>,
    font_cur: Option<i32>,
    font_name: Vec<u8>,
    colors: Vec<Option<[u8; 3]>>,
    color_cur: [Option<u8>; 3],
    styles: HashMap<(bool, i32), usize>,
    style_links: Vec<(usize, Option<i32>, Option<i32>, bool)>,
    entry: Option<StyleEntry>,
    pict: Option<Pict>,
    targets: Vec<Target>,
    pending: Vec<u8>,
    skip: usize,
    high_surrogate: Option<u16>,
    star: bool,
    cellx: Vec<i32>,
    row_header: bool,
    cp_warned: bool,
}

pub(crate) fn import(data: &[u8]) -> Result<ImportedText, OfficeError> {
    let start = data
        .iter()
        .position(|&b| b == b'{')
        .ok_or_else(|| malformed("no opening brace"))?;
    if !data[start..].starts_with(b"{\\rtf") {
        return Err(malformed("missing {\\rtf header"));
    }
    let mut r = Rtf::new();
    let mut lx = Lexer {
        data: &data[start..],
        pos: 0,
    };
    while let Some(tok) = lx.next_tok() {
        r.token(tok)?;
    }
    Ok(r.finish())
}

fn malformed(msg: &str) -> OfficeError {
    OfficeError::Malformed {
        format: "RTF",
        message: msg.to_string(),
    }
}

fn cp_encoding(cp: u32) -> Option<&'static Encoding> {
    use encoding_rs::*;
    Some(match cp {
        65001 => UTF_8,
        10000 => MACINTOSH,
        932 => SHIFT_JIS,
        936 => GBK,
        949 => EUC_KR,
        950 => BIG5,
        874 => WINDOWS_874,
        866 => IBM866,
        20866 => KOI8_R,
        1250..=1258 => return Encoding::for_label(format!("windows-{cp}").as_bytes()),
        28591..=28606 => return Encoding::for_label(format!("iso-8859-{}", cp - 28590).as_bytes()),
        _ => return None,
    })
}

fn charset_cp(charset: i32, ansi: u32) -> u32 {
    match charset {
        0 | 2 => 1252,
        77 => 10000,
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        255 => 437,
        _ => ansi,
    }
}

/// Windows LCID to BCP 47 for the languages this app cares about.
fn lcid_tag(n: i32) -> Option<String> {
    let s = match n {
        1024 | 0 => return None,
        1033 => "en-US",
        2057 => "en-GB",
        16393 => "en-IN",
        1081 => "hi-IN",
        1099 => "kn-IN",
        1098 => "te-IN",
        1097 => "ta-IN",
        1100 => "ml-IN",
        1102 => "mr-IN",
        1093 => "bn-IN",
        1095 => "gu-IN",
        1094 => "pa-IN",
        1096 => "or-IN",
        1103 => "sa-IN",
        1031 => "de-DE",
        1036 => "fr-FR",
        1034 | 3082 => "es-ES",
        1040 => "it-IT",
        1049 => "ru-RU",
        1041 => "ja-JP",
        2052 => "zh-CN",
        1028 => "zh-TW",
        1042 => "ko-KR",
        1025 => "ar-SA",
        1037 => "he-IL",
        _ => return Some(format!("x-lcid-{n}")),
    };
    Some(s.to_string())
}

impl Rtf {
    fn new() -> Self {
        let mut out = ImportedText::new(SourceFormat::Rtf);
        out.encoding_note = Some("ANSI code page 1252".into());
        Rtf {
            out,
            st: State {
                dest: Dest::Body,
                ch: CharState::new(None),
                pa: ParaState::default(),
                uc: 1,
            },
            stack: Vec::new(),
            ansi_cp: 1252,
            deff: None,
            fonts: HashMap::new(),
            font_cur: None,
            font_name: Vec::new(),
            colors: Vec::new(),
            color_cur: [None; 3],
            styles: HashMap::new(),
            style_links: Vec::new(),
            entry: None,
            pict: None,
            targets: vec![Target::default()],
            pending: Vec::new(),
            skip: 0,
            high_surrogate: None,
            star: false,
            cellx: Vec::new(),
            row_header: false,
            cp_warned: false,
        }
    }

    fn target(&mut self) -> &mut Target {
        if self.targets.is_empty() {
            self.targets.push(Target::default());
        }
        let n = self.targets.len() - 1;
        &mut self.targets[n]
    }

    fn font_encoding(&mut self) -> &'static Encoding {
        let cp = match self.st.ch.font.and_then(|f| self.fonts.get(&f)) {
            Some(f) => f
                .cpg
                .unwrap_or_else(|| charset_cp(f.charset.unwrap_or(1), self.ansi_cp)),
            None => self.ansi_cp,
        };
        match cp_encoding(cp) {
            Some(e) => e,
            None => {
                if !self.cp_warned {
                    self.cp_warned = true;
                    self.out.warnings.push(format!(
                        "code page {cp} is not supported; decoded as windows-1252"
                    ));
                }
                encoding_rs::WINDOWS_1252
            }
        }
    }

    fn char_props(&self) -> CharProps {
        let c = &self.st.ch;
        let font = c.font.and_then(|f| self.fonts.get(&f));
        CharProps {
            font_name: font.map(|f| f.name.clone()).filter(|n| !n.is_empty()),
            complex_font: None,
            size: Some(c.size_hp as f64 / 2.0),
            bold: Some(c.bold),
            italic: Some(c.italic),
            underline: Some(c.underline),
            strike: Some(c.strike),
            superscript: Some(c.sup),
            subscript: Some(c.sub),
            all_caps: Some(c.caps),
            small_caps: Some(c.scaps),
            color: self
                .colors
                .get(c.color)
                .copied()
                .flatten()
                .map(|[r, g, b]| Color::rgb(r, g, b)),
            tracking: c
                .expnd_tw
                .filter(|&v| v != 0)
                .map(|v| Tracking::Points(v as f64 / 20.0)),
            kern: None,
            baseline_shift: (c.up_hp != 0).then(|| c.up_hp as f64 / 2.0),
            leading: None,
            language: c.lang.and_then(lcid_tag),
        }
    }

    fn flush(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let bytes = std::mem::take(&mut self.pending);
        if self.st.ch.hidden {
            return;
        }
        let enc = self.font_encoding();
        let (text, _) = enc.decode_without_bom_handling(&bytes);
        let props = self.char_props();
        let legacy = props.font_name.as_deref().is_some_and(is_legacy_font);
        let raw = legacy.then_some(bytes.as_slice());
        self.target().cur.push_raw(&text, &props, raw);
    }

    fn push_str(&mut self, s: &str) {
        self.flush();
        if self.st.ch.hidden || self.st.dest != Dest::Body {
            return;
        }
        let props = self.char_props();
        let enc = self.font_encoding();
        let enc = enc.is_single_byte().then_some(enc);
        self.target().cur.push(s, &props, enc);
    }

    fn token(&mut self, tok: Tok<'_>) -> Result<(), OfficeError> {
        let star = std::mem::take(&mut self.star);
        match tok {
            Tok::Open => {
                self.flush();
                self.skip = 0;
                if self.stack.len() >= MAX_GROUP_DEPTH {
                    return Err(malformed("groups nested too deeply"));
                }
                self.stack.push(self.st.clone());
                match self.st.dest {
                    Dest::StyleSheet => {
                        self.st.dest = Dest::StyleEntry;
                        self.st.ch = CharState::new(self.deff);
                        self.st.pa = ParaState::default();
                        self.entry = Some(StyleEntry {
                            kind: Some(StyleKind::Paragraph),
                            ..Default::default()
                        });
                    }
                    Dest::StyleEntry | Dest::FontTbl => {
                        // nested groups inside entries carry no text we need
                    }
                    _ => {}
                }
            }
            Tok::Close => self.close_group(),
            Tok::Text(t) => self.text(t),
            Tok::Hex(b) => {
                if self.skip > 0 {
                    self.skip -= 1;
                } else {
                    self.text(&[b]);
                }
            }
            Tok::Bin(b) => {
                if self.skip > 0 {
                    self.skip = 0;
                } else if self.st.dest == Dest::Pict {
                    if let Some(p) = self.pict.as_mut() {
                        p.data.extend_from_slice(b);
                    }
                }
            }
            Tok::Sym(c) => {
                if self.skip > 0 {
                    self.skip -= 1;
                    return Ok(());
                }
                match c {
                    b'*' => self.star = true,
                    b'{' | b'}' | b'\\' => self.text(&[c]),
                    b'~' => self.push_str("\u{00A0}"),
                    b'-' => self.push_str("\u{00AD}"),
                    b'_' => self.push_str("\u{2011}"),
                    b'\t' => self.push_str("\t"),
                    _ => {}
                }
            }
            Tok::Word(w, p) => {
                if self.skip > 0 {
                    self.skip -= 1;
                    return Ok(());
                }
                self.word(w, p, star);
            }
        }
        Ok(())
    }

    fn text(&mut self, t: &[u8]) {
        match self.st.dest {
            Dest::Body => {
                let n = self.skip.min(t.len());
                self.skip -= n;
                self.pending.extend_from_slice(&t[n..]);
            }
            Dest::FontTbl => {
                for &b in t {
                    if b == b';' {
                        self.commit_font();
                    } else {
                        self.font_name.push(b);
                    }
                }
            }
            Dest::ColorTbl => {
                for &b in t {
                    if b == b';' {
                        let c = self.color_cur;
                        self.colors.push(if c.iter().all(Option::is_none) {
                            None
                        } else {
                            Some([c[0].unwrap_or(0), c[1].unwrap_or(0), c[2].unwrap_or(0)])
                        });
                        self.color_cur = [None; 3];
                    }
                }
            }
            Dest::StyleEntry => {
                for &b in t {
                    if b == b';' {
                        self.commit_style();
                    } else if let Some(e) = self.entry.as_mut() {
                        if !e.done {
                            e.name.push(b);
                        }
                    }
                }
            }
            Dest::Pict => {
                if let Some(p) = self.pict.as_mut() {
                    for &b in t {
                        if let Some(v) = hex_val(b) {
                            match p.nibble.take() {
                                Some(h) => p.data.push(h << 4 | v),
                                None => p.nibble = Some(v),
                            }
                        }
                    }
                }
            }
            Dest::Skip | Dest::StyleSheet => {}
        }
    }

    fn commit_font(&mut self) {
        let name = std::mem::take(&mut self.font_name);
        let Some(id) = self.font_cur else { return };
        let cp = self
            .fonts
            .get(&id)
            .and_then(|f| f.cpg.or(f.charset.map(|c| charset_cp(c, self.ansi_cp))))
            .unwrap_or(self.ansi_cp);
        let enc = cp_encoding(cp).unwrap_or(encoding_rs::WINDOWS_1252);
        let (s, _) = enc.decode_without_bom_handling(&name);
        let entry = self.fonts.entry(id).or_default();
        entry.name = s.trim().to_string();
    }

    fn commit_style(&mut self) {
        let Some(e) = self.entry.as_mut() else { return };
        if e.done {
            return;
        }
        e.done = true;
        let (s, _) = encoding_rs::WINDOWS_1252.decode_without_bom_handling(&e.name);
        let name = s.trim().to_string();
        let kind = e.kind.unwrap_or(StyleKind::Paragraph);
        let (num, based_on, next) = (e.num, e.based_on, e.next);
        let is_char = kind == StyleKind::Character;
        let mut chars = self.char_props();
        // Unset flags are "not specified" in a style.
        for f in [
            &mut chars.bold,
            &mut chars.italic,
            &mut chars.underline,
            &mut chars.strike,
            &mut chars.superscript,
            &mut chars.subscript,
            &mut chars.all_caps,
            &mut chars.small_caps,
        ] {
            if *f == Some(false) {
                *f = None;
            }
        }
        let para = if is_char {
            ParaProps::default()
        } else {
            self.st.pa.resolved()
        };
        self.out.styles.push(StyleDef {
            id: if is_char {
                format!("cs{num}")
            } else {
                num.to_string()
            },
            name,
            kind,
            based_on: None,
            next: None,
            is_default: !is_char && num == 0,
            para,
            chars,
        });
        let idx = self.out.styles.len() - 1;
        self.styles.insert((is_char, num), idx);
        self.style_links.push((idx, based_on, next, is_char));
    }

    fn close_group(&mut self) {
        self.flush();
        self.skip = 0;
        let Some(parent) = self.stack.pop() else {
            return;
        };
        let closing = std::mem::replace(&mut self.st, parent);
        match closing.dest {
            Dest::StyleEntry if self.st.dest == Dest::StyleSheet => {
                // Commit with the entry's own state if no ';' terminated it.
                let saved = std::mem::replace(&mut self.st, closing);
                self.commit_style();
                self.st = saved;
                self.entry = None;
            }
            Dest::FontTbl if self.st.dest == Dest::FontTbl && !self.font_name.is_empty() => {
                self.commit_font();
            }
            Dest::Pict if self.st.dest != Dest::Pict => self.commit_pict(&closing),
            _ => {}
        }
        let level = self.stack.len();
        if self.targets.len() > 1 {
            let n = self.targets.len() - 1;
            if self.targets[n].footnote.is_some() && level < self.targets[n].level {
                self.close_target();
            }
        }
    }

    fn commit_pict(&mut self, closing: &State) {
        let Some(p) = self.pict.take() else { return };
        if p.data.is_empty() {
            return;
        }
        let scale = |goal: Option<i32>, sc: Option<i32>| {
            goal.filter(|&g| g > 0)
                .map(|g| g as f64 / 20.0 * sc.unwrap_or(100) as f64 / 100.0)
        };
        self.out.images.push(Image {
            name: None,
            mime: p.mime.unwrap_or("application/octet-stream").to_string(),
            data: p.data,
            width: scale(p.wgoal, p.scalex),
            height: scale(p.hgoal, p.scaley),
        });
        let idx = self.out.images.len() - 1;
        if closing.ch.hidden {
            return;
        }
        let props = self.char_props();
        self.target().cur.push_image(&props, idx);
    }

    fn close_target(&mut self) {
        self.finish_pending_para();
        let Some(mut t) = self.targets.pop() else {
            return;
        };
        close_table(&mut self.out, &mut t);
        if let Some(i) = t.footnote {
            if let Some(f) = self.out.footnotes.get_mut(i) {
                f.paragraphs = t.paras;
            }
        }
    }

    fn finish_pending_para(&mut self) {
        self.flush();
        if !self.target().cur.is_empty() {
            self.end_para(false);
        }
    }

    fn style_name(&self, n: i32) -> Option<String> {
        self.styles
            .get(&(false, n))
            .map(|&i| self.out.styles[i].name.clone())
    }

    /// End the current paragraph; in tables it goes into the open cell.
    fn end_para(&mut self, force_cell: bool) {
        self.flush();
        let style = self.style_name(self.st.pa.style);
        let props = self.st.pa.resolved();
        let in_table = self.st.pa.in_table || force_cell;
        let out = &mut self.out;
        let n = self.targets.len() - 1;
        let t = &mut self.targets[n];
        let mut p = t.cur.take();
        p.style_name = style;
        p.para = props;
        if in_table {
            let tb = t.table.get_or_insert_with(|| {
                out.tables.push(Table::default());
                let idx = out.tables.len() - 1;
                t.paras.push(Paragraph {
                    table: Some(idx),
                    ..Default::default()
                });
                TableBuild {
                    idx,
                    ..Default::default()
                }
            });
            tb.cell_paras.push(p);
        } else {
            close_table(out, t);
            t.paras.push(p);
        }
    }

    fn end_cell(&mut self) {
        self.flush();
        let n = self.targets.len() - 1;
        let need = !self.targets[n].cur.is_empty()
            || self.targets[n]
                .table
                .as_ref()
                .is_none_or(|t| t.cell_paras.is_empty());
        if need {
            self.end_para(true);
        }
        if let Some(tb) = self.targets[n].table.as_mut() {
            let paragraphs = std::mem::take(&mut tb.cell_paras);
            tb.cells.push(TableCell {
                paragraphs,
                col_span: 1,
                v_merge: VMerge::None,
                width: None,
            });
        }
    }

    fn end_row(&mut self) {
        self.flush();
        let cellx = self.cellx.clone();
        let header = self.row_header;
        let n = self.targets.len() - 1;
        if let Some(tb) = self.targets[n].table.as_mut() {
            let mut cells = std::mem::take(&mut tb.cells);
            let mut prev = 0;
            for (c, &x) in cells.iter_mut().zip(cellx.iter()) {
                if x > prev {
                    c.width = Some((x - prev) as f64 / 20.0);
                }
                prev = x;
            }
            tb.rows.push(TableRow {
                cells,
                is_header: header,
            });
        }
    }

    fn start_footnote(&mut self) {
        self.flush();
        let idx = self.out.footnotes.len();
        let mark = (idx + 1).to_string();
        let props = self.char_props();
        self.target().cur.push_footnote_ref(&mark, &props, idx);
        self.out.footnotes.push(Footnote {
            id: mark.clone(),
            kind: NoteKind::Footnote,
            mark,
            paragraphs: Vec::new(),
        });
        self.targets.push(Target {
            level: self.stack.len(),
            footnote: Some(idx),
            ..Default::default()
        });
    }

    fn word(&mut self, w: &str, p: Option<i32>, star: bool) {
        let dest = self.st.dest;
        if dest == Dest::Skip {
            return;
        }
        if star {
            let allowed = matches!(w, "shppict" | "footnote")
                || (dest == Dest::StyleEntry && matches!(w, "cs" | "ts" | "ds"));
            if !allowed {
                self.flush();
                self.st.dest = Dest::Skip;
                return;
            }
        }
        let on = p.is_none_or(|v| v != 0);
        let v = p.unwrap_or(0);
        // Destinations and document-level words.
        match w {
            "fonttbl" => {
                self.st.dest = Dest::FontTbl;
                return;
            }
            "colortbl" => {
                self.st.dest = Dest::ColorTbl;
                return;
            }
            "stylesheet" => {
                self.st.dest = Dest::StyleSheet;
                return;
            }
            "pict" => {
                self.flush();
                self.st.dest = Dest::Pict;
                self.pict = Some(Pict::default());
                return;
            }
            "info" | "header" | "footer" | "headerl" | "headerr" | "headerf" | "footerl"
            | "footerr" | "footerf" | "nonshppict" | "xmlnstbl" | "listtable"
            | "listoverridetable" | "revtbl" | "rsidtbl" | "generator" | "filetbl"
            | "themedata" | "colorschememapping" | "datastore" | "latentstyles" | "pgdsctbl"
            | "fldinst" | "txe" | "xe" | "tc" | "annotation" | "atnid" | "objdata" | "objclass"
            | "shpinst" | "do" => {
                self.flush();
                self.st.dest = Dest::Skip;
                return;
            }
            "ansi" => self.set_cp(1252),
            "mac" => self.set_cp(10000),
            "pc" => self.set_cp(437),
            "pca" => self.set_cp(850),
            "ansicpg" if v > 0 => self.set_cp(v as u32),
            "deff" => {
                self.deff = p;
                if self.st.ch.font.is_none() {
                    self.st.ch.font = p;
                }
            }
            "uc" => self.st.uc = v.max(0) as usize,
            _ => {}
        }
        match dest {
            Dest::FontTbl => {
                match w {
                    "f" => {
                        if !self.font_name.is_empty() {
                            self.commit_font();
                        }
                        self.font_cur = p;
                        if let Some(id) = p {
                            self.fonts.insert(id, FontEntry::default());
                        }
                    }
                    "fcharset" => {
                        if let Some(f) = self.font_cur.and_then(|id| self.fonts.get_mut(&id)) {
                            f.charset = p;
                        }
                    }
                    "cpg" => {
                        if let Some(f) = self.font_cur.and_then(|id| self.fonts.get_mut(&id)) {
                            f.cpg = p.map(|v| v as u32);
                        }
                    }
                    _ => {}
                }
                return;
            }
            Dest::ColorTbl => {
                let c = v.clamp(0, 255) as u8;
                match w {
                    "red" => self.color_cur[0] = Some(c),
                    "green" => self.color_cur[1] = Some(c),
                    "blue" => self.color_cur[2] = Some(c),
                    _ => {}
                }
                return;
            }
            Dest::Pict => {
                if let Some(pict) = self.pict.as_mut() {
                    match w {
                        "pngblip" => pict.mime = Some("image/png"),
                        "jpegblip" => pict.mime = Some("image/jpeg"),
                        "emfblip" => pict.mime = Some("image/emf"),
                        "wmetafile" => pict.mime = Some("image/wmf"),
                        "dibitmap" | "wbitmap" => pict.mime = Some("image/x-dib"),
                        "macpict" => pict.mime = Some("image/x-pict"),
                        "picwgoal" => pict.wgoal = p,
                        "pichgoal" => pict.hgoal = p,
                        "picscalex" => pict.scalex = p,
                        "picscaley" => pict.scaley = p,
                        _ => {}
                    }
                }
                return;
            }
            Dest::StyleSheet => return,
            Dest::StyleEntry => {
                if let Some(e) = self.entry.as_mut() {
                    match w {
                        "s" => {
                            e.num = v;
                            e.kind = Some(StyleKind::Paragraph);
                        }
                        "cs" => {
                            e.num = v;
                            e.kind = Some(StyleKind::Character);
                        }
                        "ts" => {
                            e.num = v;
                            e.kind = Some(StyleKind::Table);
                        }
                        "ds" => {
                            e.num = v;
                            e.kind = Some(StyleKind::Paragraph);
                        }
                        "sbasedon" => e.based_on = p,
                        "snext" => e.next = p,
                        _ => {}
                    }
                }
            }
            Dest::Body | Dest::Skip => {}
        }

        // Character and paragraph formatting (body and style entries).
        let text_dest = dest == Dest::Body;
        let ch_words = matches!(
            w,
            "plain"
                | "b"
                | "i"
                | "strike"
                | "striked"
                | "super"
                | "sub"
                | "nosupersub"
                | "caps"
                | "scaps"
                | "v"
                | "f"
                | "fs"
                | "cf"
                | "lang"
                | "expndtw"
                | "expnd"
                | "up"
                | "dn"
        ) || w.starts_with("ul");
        if ch_words {
            self.flush();
        }
        let ch = &mut self.st.ch;
        match w {
            "plain" => *ch = CharState::new(self.deff),
            "b" => ch.bold = on,
            "i" => ch.italic = on,
            "strike" | "striked" => ch.strike = on,
            "ulnone" => ch.underline = false,
            _ if w.starts_with("ul") && !w.starts_with("ulc") => ch.underline = on,
            "super" => {
                ch.sup = true;
                ch.sub = false;
            }
            "sub" => {
                ch.sub = true;
                ch.sup = false;
            }
            "nosupersub" => {
                ch.sup = false;
                ch.sub = false;
            }
            "caps" => ch.caps = on,
            "scaps" => ch.scaps = on,
            "v" => ch.hidden = on,
            "f" => ch.font = p,
            "fs" => ch.size_hp = if v > 0 { v } else { 24 },
            "cf" => ch.color = v.max(0) as usize,
            "lang" => ch.lang = p,
            "expndtw" => ch.expnd_tw = p,
            "expnd" => ch.expnd_tw = p.map(|q| q.saturating_mul(5)),
            "up" => ch.up_hp = if p.is_none() { 6 } else { v },
            "dn" => ch.up_hp = -(if p.is_none() { 6 } else { v }),
            _ => {}
        }
        let pa = &mut self.st.pa;
        let tw = v as f64 / 20.0;
        match w {
            "pard" => *pa = ParaState::default(),
            "s" => pa.style = v,
            "ql" => pa.props.alignment = Some(Alignment::Left),
            "qc" => pa.props.alignment = Some(Alignment::Center),
            "qr" => pa.props.alignment = Some(Alignment::Right),
            "qj" => pa.props.alignment = Some(Alignment::Justify),
            "qd" => pa.props.alignment = Some(Alignment::ForceJustify),
            "li" | "lin" => pa.props.left_indent = Some(tw),
            "ri" | "rin" => pa.props.right_indent = Some(tw),
            "fi" => pa.props.first_line_indent = Some(tw),
            "sb" => pa.props.space_before = Some(tw),
            "sa" => pa.props.space_after = Some(tw),
            "sl" => pa.sl = v,
            "slmult" => pa.slmult = on,
            "keep" => pa.props.keep_together = Some(on),
            "keepn" => pa.props.keep_with_next = Some(on),
            "pagebb" => pa.props.page_break_before = Some(on),
            "widctlpar" => pa.props.widow_control = Some(true),
            "nowidctlpar" => pa.props.widow_control = Some(false),
            "outlinelevel" => pa.props.outline_level = u8::try_from(v).ok().filter(|&l| l < 9),
            "intbl" => pa.in_table = true,
            "itap" => pa.in_table = v > 0,
            "tqr" => pa.tab_kind = TabKind::Right,
            "tqc" => pa.tab_kind = TabKind::Center,
            "tqdec" => pa.tab_kind = TabKind::Decimal,
            "tldot" => pa.tab_leader = Some('.'),
            "tlmdot" => pa.tab_leader = Some('·'),
            "tlhyph" => pa.tab_leader = Some('-'),
            "tlul" | "tlth" => pa.tab_leader = Some('_'),
            "tleq" => pa.tab_leader = Some('='),
            "tx" | "tb" => {
                let kind = if w == "tb" { TabKind::Bar } else { pa.tab_kind };
                let stop = TabStop {
                    position: tw,
                    kind,
                    leader: pa.tab_leader.take(),
                };
                pa.props.tabs.push(stop);
                pa.tab_kind = TabKind::Left;
            }
            _ => {}
        }
        if !text_dest {
            return;
        }
        // Text-producing and structural words.
        match w {
            "par" => self.end_para(false),
            "sect" => self.finish_pending_para(),
            "line" => self.push_str("\u{2028}"),
            "page" => self.push_str("\u{000C}"),
            "column" => self.push_str("\u{000B}"),
            "tab" => self.push_str("\t"),
            "emdash" => self.push_str("\u{2014}"),
            "endash" => self.push_str("\u{2013}"),
            "emspace" => self.push_str("\u{2003}"),
            "enspace" => self.push_str("\u{2002}"),
            "qmspace" => self.push_str("\u{2005}"),
            "bullet" => self.push_str("\u{2022}"),
            "lquote" => self.push_str("\u{2018}"),
            "rquote" => self.push_str("\u{2019}"),
            "ldblquote" => self.push_str("\u{201C}"),
            "rdblquote" => self.push_str("\u{201D}"),
            "zwj" => self.push_str("\u{200D}"),
            "zwnj" => self.push_str("\u{200C}"),
            "ltrmark" => self.push_str("\u{200E}"),
            "rtlmark" => self.push_str("\u{200F}"),
            "cell" => self.end_cell(),
            "nestcell" => self.end_para(true),
            "row" => self.end_row(),
            "trowd" => {
                self.cellx.clear();
                self.row_header = false;
            }
            "cellx" => self.cellx.push(v),
            "trhdr" => self.row_header = true,
            "footnote" => self.start_footnote(),
            "ftnalt" => {
                if let Some(i) = self.targets.last().and_then(|t| t.footnote) {
                    self.out.footnotes[i].kind = NoteKind::Endnote;
                }
            }
            "chftn" => {
                if let Some(i) = self.targets.last().and_then(|t| t.footnote) {
                    let mark = self.out.footnotes[i].mark.clone();
                    self.push_str(&mark);
                }
            }
            "u" => self.unicode(v),
            _ => {}
        }
    }

    fn unicode(&mut self, v: i32) {
        let u = if v < 0 { v + 65536 } else { v } as u32;
        self.skip = 0;
        let c = if (0xD800..0xDC00).contains(&u) {
            self.high_surrogate = Some(u as u16);
            None
        } else if (0xDC00..0xE000).contains(&u) {
            self.high_surrogate.take().and_then(|h| {
                char::decode_utf16([h, u as u16])
                    .next()
                    .and_then(Result::ok)
            })
        } else {
            self.high_surrogate = None;
            char::from_u32(u)
        };
        if let Some(c) = c {
            let mut buf = [0u8; 4];
            self.push_str(c.encode_utf8(&mut buf));
        }
        self.skip = self.st.uc;
    }

    fn set_cp(&mut self, cp: u32) {
        self.ansi_cp = cp;
        self.out.encoding_note = Some(format!("ANSI code page {cp}"));
    }

    fn finish(mut self) -> ImportedText {
        self.flush();
        while self.targets.len() > 1 {
            self.close_target();
        }
        self.finish_pending_para();
        if let Some(mut t) = self.targets.pop() {
            close_table(&mut self.out, &mut t);
            self.out.paragraphs = t.paras;
        }
        // Resolve style links now that every entry is known.
        for (idx, based, next, is_char) in std::mem::take(&mut self.style_links) {
            let name = |n: Option<i32>| {
                n.and_then(|n| self.styles.get(&(is_char, n)))
                    .filter(|&&i| i != idx)
                    .map(|&i| self.out.styles[i].name.clone())
            };
            let (b, nx) = (name(based), name(next));
            self.out.styles[idx].based_on = b;
            self.out.styles[idx].next = nx;
        }
        self.out
    }
}

fn close_table(out: &mut ImportedText, t: &mut Target) {
    let Some(mut tb) = t.table.take() else { return };
    if !tb.cell_paras.is_empty() || !tb.cells.is_empty() {
        // Unterminated row: keep its content.
        let paragraphs = std::mem::take(&mut tb.cell_paras);
        if !paragraphs.is_empty() {
            tb.cells.push(TableCell {
                paragraphs,
                col_span: 1,
                ..Default::default()
            });
        }
        let cells = std::mem::take(&mut tb.cells);
        tb.rows.push(TableRow {
            cells,
            is_header: false,
        });
    }
    let widths = tb
        .rows
        .first()
        .map(|r| r.cells.iter().filter_map(|c| c.width).collect())
        .unwrap_or_default();
    if let Some(table) = out.tables.get_mut(tb.idx) {
        table.rows = tb.rows;
        table.column_widths = widths;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(s: &[u8]) -> Vec<Tok<'_>> {
        let mut lx = Lexer { data: s, pos: 0 };
        std::iter::from_fn(|| lx.next_tok()).collect()
    }

    #[test]
    fn tokenizes() {
        let t = toks(b"{\\rtf1\\b0 Hi\\'e9\\u-3913?\\{x}");
        assert_eq!(
            t,
            vec![
                Tok::Open,
                Tok::Word("rtf", Some(1)),
                Tok::Word("b", Some(0)),
                Tok::Text(b"Hi"),
                Tok::Hex(0xE9),
                Tok::Word("u", Some(-3913)),
                Tok::Text(b"?"),
                Tok::Sym(b'{'),
                Tok::Text(b"x"),
                Tok::Close,
            ]
        );
        let t = toks(b"\\bin3 a}b}");
        assert_eq!(t, vec![Tok::Bin(b"a}b"), Tok::Close]);
    }
}

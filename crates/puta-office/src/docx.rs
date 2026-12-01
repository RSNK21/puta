//! DOCX (WordprocessingML) import.

use crate::builder::ParaBuilder;
use crate::model::*;
use crate::xml::{self, Element, Node};
use crate::{OfficeError, MAX_PART_SIZE};
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::rc::Rc;
use zip::result::ZipError;
use zip::ZipArchive;

const MAX_NESTING: usize = 64;

pub(crate) fn import(data: &[u8]) -> Result<ImportedText, OfficeError> {
    let zip = ZipArchive::new(Cursor::new(data))?;
    Docx {
        zip,
        out: ImportedText::new(SourceFormat::Docx),
        theme: HashMap::new(),
        styles: HashMap::new(),
        style_order: Vec::new(),
        default_para_style: None,
        defaults: (DPara::default(), DChar::default()),
        numbering: Numbering::default(),
        counters: HashMap::new(),
        notes: HashMap::new(),
        note_index: HashMap::new(),
        note_mark: None,
        images: HashMap::new(),
        depth: 0,
    }
    .import_all()
}

fn malformed(msg: impl Into<String>) -> OfficeError {
    OfficeError::Malformed {
        format: "DOCX",
        message: msg.into(),
    }
}

// ---------------------------------------------------------------- property bags

#[derive(Debug, Clone, Default)]
struct DChar {
    props: CharProps,
    ascii: Option<String>,
    hansi: Option<String>,
    cs: Option<String>,
    ea: Option<String>,
    size_cs: Option<f64>,
    cs_flag: Option<bool>,
    hidden: Option<bool>,
    lang_bidi: Option<String>,
    lang_ea: Option<String>,
    style: Option<String>,
}

impl DChar {
    fn apply(&mut self, o: &DChar) {
        self.props.apply(&o.props);
        macro_rules! take {
            ($($f:ident),*) => { $( if o.$f.is_some() { self.$f = o.$f.clone(); } )* };
        }
        take!(ascii, hansi, cs, ea, size_cs, cs_flag, hidden, lang_bidi, lang_ea, style);
    }

    /// Summary properties for style output and marks (Latin font).
    fn simple(&self) -> CharProps {
        let mut p = self.props.clone();
        p.font_name = self.ascii.clone().or_else(|| self.hansi.clone());
        p.complex_font = self.cs.clone();
        p
    }
}

#[derive(Debug, Clone, Default)]
struct DPara {
    props: ParaProps,
    tab_clears: Vec<f64>,
    num_id: Option<String>,
    ilvl: Option<u8>,
    style: Option<String>,
}

impl DPara {
    fn apply(&mut self, o: &DPara) {
        self.props.apply(&o.props);
        for c in &o.tab_clears {
            self.props.tabs.retain(|t| (t.position - c).abs() > 0.01);
        }
        if o.num_id.is_some() {
            self.num_id = o.num_id.clone();
        }
        if o.ilvl.is_some() {
            self.ilvl = o.ilvl;
        }
    }
}

struct RawStyle {
    name: String,
    kind: StyleKind,
    based_on: Option<String>,
    next: Option<String>,
    is_default: bool,
    para: DPara,
    chars: DChar,
}

#[derive(Debug, Clone)]
struct Level {
    start: i64,
    fmt: String,
    text: String,
    suffix: &'static str,
    para: DPara,
    chars: DChar,
}

#[derive(Default)]
struct Numbering {
    abstracts: HashMap<String, Vec<Option<Level>>>,
    style_links: HashMap<String, String>,
    nums: HashMap<String, NumInst>,
}

struct NumInst {
    abstract_id: String,
    start_overrides: HashMap<u8, i64>,
    level_overrides: HashMap<u8, Level>,
}

struct Rel {
    kind: String,
    target: String,
    external: bool,
}

struct PartCtx {
    base: String,
    rels: HashMap<String, Rel>,
}

type NoteKey = (bool, String);

struct Docx<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    out: ImportedText,
    theme: HashMap<&'static str, String>,
    styles: HashMap<String, RawStyle>,
    style_order: Vec<String>,
    default_para_style: Option<String>,
    defaults: (DPara, DChar),
    numbering: Numbering,
    counters: HashMap<String, [Option<i64>; 9]>,
    notes: HashMap<NoteKey, (Element, Rc<PartCtx>)>,
    note_index: HashMap<NoteKey, usize>,
    note_mark: Option<String>,
    images: HashMap<String, usize>,
    depth: usize,
}

// ---------------------------------------------------------------- helpers

fn onoff(e: &Element) -> bool {
    !matches!(e.attr("val"), Some("0" | "false" | "off" | "none"))
}

fn twips(s: Option<&str>) -> Option<f64> {
    s.and_then(|v| v.trim().parse::<f64>().ok())
        .map(|v| v / 20.0)
}

fn num_attr<T: std::str::FromStr>(e: &Element, a: &str) -> Option<T> {
    e.attr(a).and_then(|v| v.trim().parse().ok())
}

fn parent_dir(path: &str) -> String {
    path.rsplit_once('/')
        .map(|(d, _)| d.to_string())
        .unwrap_or_default()
}

fn resolve_path(base: &str, target: &str) -> String {
    let joined = if let Some(abs) = target.strip_prefix('/') {
        abs.to_string()
    } else if base.is_empty() {
        target.to_string()
    } else {
        format!("{base}/{target}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in joined.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn rels_path(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}

fn mime_for(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" | "dib" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "emf" => "image/emf",
        "wmf" => "image/wmf",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
}

fn parse_color(v: &str) -> Option<Color> {
    if v.eq_ignore_ascii_case("auto") || v.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(v, 16).ok()?;
    Some(Color::rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Class {
    Ascii,
    HAnsi,
    EastAsia,
    Complex,
}

/// Word font slot for a character; `None` for neutral characters (spaces, punctuation).
fn class_of(c: char) -> Option<Class> {
    let u = c as u32;
    if c.is_whitespace() || (c.is_ascii_punctuation()) {
        return None;
    }
    Some(match u {
        0..=0x7F => Class::Ascii,
        0x0590..=0x08FF
        | 0x0900..=0x0DFF
        | 0x0E00..=0x0EFF
        | 0x1000..=0x109F
        | 0x1780..=0x17FF
        | 0xFB1D..=0xFDFF
        | 0xFE70..=0xFEFF => Class::Complex,
        0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF => {
            Class::EastAsia
        }
        _ => Class::HAnsi,
    })
}

fn bullet_char(text: &str) -> String {
    text.chars()
        .map(|c| match c as u32 {
            0xF0B7 | 0xB7 => '\u{2022}',
            0xF0A7 => '\u{25AA}',
            0xF0D8 => '\u{27A2}',
            0xF0FC => '\u{2713}',
            0xF076 => '\u{2756}',
            0xF06E => '\u{25A0}',
            0xF0A8 => '\u{25A1}',
            _ => c,
        })
        .collect()
}

fn roman(mut n: i64) -> String {
    if n <= 0 || n >= 4000 {
        return n.to_string();
    }
    let table = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut s = String::new();
    for (v, r) in table {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

fn letters(n: i64) -> String {
    if n <= 0 {
        return n.to_string();
    }
    // Word style: a..z, aa..zz, aaa..
    let c = (b'a' + ((n - 1) % 26) as u8) as char;
    std::iter::repeat_n(c, ((n - 1) / 26 + 1) as usize).collect()
}

fn format_num(v: i64, fmt: &str) -> String {
    match fmt {
        "lowerLetter" => letters(v),
        "upperLetter" => letters(v).to_uppercase(),
        "lowerRoman" => roman(v),
        "upperRoman" => roman(v).to_uppercase(),
        "decimalZero" => format!("{v:02}"),
        "ordinal" => {
            let suf = match (v % 10, v % 100) {
                (_, 11..=13) => "th",
                (1, _) => "st",
                (2, _) => "nd",
                (3, _) => "rd",
                _ => "th",
            };
            format!("{v}{suf}")
        }
        "none" => String::new(),
        _ => v.to_string(),
    }
}

// ---------------------------------------------------------------- importer

impl Docx<'_> {
    fn read_part(&mut self, path: &str) -> Result<Option<Vec<u8>>, OfficeError> {
        let mut f = match self.zip.by_name(path) {
            Ok(f) => f,
            Err(ZipError::FileNotFound) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if f.size() > MAX_PART_SIZE {
            return Err(malformed(format!("part {path} is too large")));
        }
        let mut buf = Vec::new();
        (&mut f).take(MAX_PART_SIZE + 1).read_to_end(&mut buf)?;
        if buf.len() as u64 > MAX_PART_SIZE {
            return Err(malformed(format!("part {path} is too large")));
        }
        Ok(Some(buf))
    }

    fn read_xml(&mut self, path: &str) -> Result<Option<Element>, OfficeError> {
        match self.read_part(path)? {
            Some(b) => Ok(Some(xml::parse(&xml::decode_xml_bytes(&b), path)?)),
            None => Ok(None),
        }
    }

    fn read_rels(&mut self, part: &str) -> Result<PartCtx, OfficeError> {
        let mut rels = HashMap::new();
        if let Some(root) = self.read_xml(&rels_path(part))? {
            for r in root.children_named("Relationship") {
                let (Some(id), Some(target)) = (r.attr("Id"), r.attr("Target")) else {
                    continue;
                };
                let kind = r
                    .attr("Type")
                    .and_then(|t| t.rsplit('/').next())
                    .unwrap_or("")
                    .to_string();
                rels.insert(
                    id.to_string(),
                    Rel {
                        kind,
                        target: target.to_string(),
                        external: r.attr("TargetMode") == Some("External"),
                    },
                );
            }
        }
        Ok(PartCtx {
            base: parent_dir(part),
            rels,
        })
    }

    fn rel_target(&self, ctx: &PartCtx, kind: &str) -> Option<String> {
        ctx.rels
            .values()
            .find(|r| r.kind == kind && !r.external)
            .map(|r| resolve_path(&ctx.base, &r.target))
    }

    fn import_all(mut self) -> Result<ImportedText, OfficeError> {
        let pkg = self.read_rels("")?;
        let main = self
            .rel_target(&pkg, "officeDocument")
            .unwrap_or_else(|| "word/document.xml".to_string());
        let ctx = Rc::new(self.read_rels(&main)?);
        let base = ctx.base.clone();
        let part = |s: &Self, kind: &str, default: &str| {
            s.rel_target(&ctx, kind)
                .unwrap_or_else(|| resolve_path(&base, default))
        };

        let theme = part(&self, "theme", "theme/theme1.xml");
        if let Some(t) = self.read_xml(&theme)? {
            self.load_theme(&t);
        }
        let styles = part(&self, "styles", "styles.xml");
        if let Some(s) = self.read_xml(&styles)? {
            self.load_styles(&s);
        }
        let numbering = part(&self, "numbering", "numbering.xml");
        if let Some(n) = self.read_xml(&numbering)? {
            self.load_numbering(&n);
        }
        for (endnote, kind, default) in [
            (false, "footnotes", "footnotes.xml"),
            (true, "endnotes", "endnotes.xml"),
        ] {
            let path = part(&self, kind, default);
            self.load_notes(&path, endnote)?;
        }

        let doc = self
            .read_xml(&main)?
            .ok_or_else(|| malformed(format!("missing main document part {main}")))?;
        let body = doc
            .child("body")
            .ok_or_else(|| malformed("document has no w:body"))?;
        let mut paras = Vec::new();
        self.block_content(body, &ctx, &mut paras)?;
        self.out.paragraphs = paras;
        self.export_styles();
        Ok(self.out)
    }

    fn load_theme(&mut self, t: &Element) {
        let Some(fs) = t.find("fontScheme") else {
            return;
        };
        for (which, el) in [("major", "majorFont"), ("minor", "minorFont")] {
            let Some(f) = fs.child(el) else { continue };
            for (slot, tag) in [("HAnsi", "latin"), ("EastAsia", "ea"), ("Bidi", "cs")] {
                if let Some(tf) = f
                    .child(tag)
                    .and_then(|e| e.attr("typeface"))
                    .filter(|s| !s.is_empty())
                {
                    let key: &'static str = match (which, slot) {
                        ("major", "HAnsi") => "majorHAnsi",
                        ("major", "EastAsia") => "majorEastAsia",
                        ("major", _) => "majorBidi",
                        ("minor", "HAnsi") => "minorHAnsi",
                        ("minor", "EastAsia") => "minorEastAsia",
                        _ => "minorBidi",
                    };
                    self.theme.insert(key, tf.to_string());
                }
            }
        }
    }

    fn theme_font(&self, name: Option<&str>) -> Option<String> {
        let n = name?;
        let key = match n {
            "majorAscii" | "majorHAnsi" => "majorHAnsi",
            "minorAscii" | "minorHAnsi" => "minorHAnsi",
            "majorEastAsia" => "majorEastAsia",
            "minorEastAsia" => "minorEastAsia",
            "majorBidi" => "majorBidi",
            "minorBidi" => "minorBidi",
            _ => return None,
        };
        self.theme.get(key).cloned()
    }

    fn parse_rpr(&self, rpr: &Element) -> DChar {
        let mut d = DChar::default();
        for c in rpr.elems() {
            match c.name.as_str() {
                "rStyle" => d.style = c.attr("val").map(str::to_string),
                "rFonts" => {
                    let pick = |a: &str, t: &str| {
                        c.attr(a)
                            .map(str::to_string)
                            .or_else(|| self.theme_font(c.attr(t)))
                    };
                    d.ascii = pick("ascii", "asciiTheme");
                    d.hansi = pick("hAnsi", "hAnsiTheme");
                    d.cs = pick("cs", "cstheme");
                    d.ea = pick("eastAsia", "eastAsiaTheme");
                }
                "b" => d.props.bold = Some(onoff(c)),
                "i" => d.props.italic = Some(onoff(c)),
                "caps" => d.props.all_caps = Some(onoff(c)),
                "smallCaps" => d.props.small_caps = Some(onoff(c)),
                "strike" => d.props.strike = Some(onoff(c)),
                "dstrike" if onoff(c) => d.props.strike = Some(true),
                "vanish" => d.hidden = Some(onoff(c)),
                "u" => d.props.underline = Some(c.attr("val") != Some("none")),
                "vertAlign" => {
                    let v = c.attr("val").unwrap_or("baseline");
                    d.props.superscript = Some(v == "superscript");
                    d.props.subscript = Some(v == "subscript");
                }
                "color" => {
                    if let Some(v) = c.attr("val") {
                        d.props.color = parse_color(v);
                    }
                }
                "sz" => d.props.size = num_attr::<f64>(c, "val").map(|v| v / 2.0),
                "szCs" => d.size_cs = num_attr::<f64>(c, "val").map(|v| v / 2.0),
                "spacing" => {
                    d.props.tracking = num_attr::<f64>(c, "val").map(|v| Tracking::Points(v / 20.0))
                }
                "position" => d.props.baseline_shift = num_attr::<f64>(c, "val").map(|v| v / 2.0),
                "lang" => {
                    d.props.language = c.attr("val").map(str::to_string);
                    d.lang_bidi = c.attr("bidi").map(str::to_string);
                    d.lang_ea = c.attr("eastAsia").map(str::to_string);
                }
                "cs" => d.cs_flag = Some(onoff(c)),
                "rtl" if onoff(c) => d.cs_flag = Some(true),
                _ => {}
            }
        }
        d
    }

    fn parse_ppr(&self, ppr: &Element) -> DPara {
        let mut d = DPara::default();
        let p = &mut d.props;
        for c in ppr.elems() {
            match c.name.as_str() {
                "pStyle" => d.style = c.attr("val").map(str::to_string),
                "jc" => {
                    p.alignment = match c.attr("val") {
                        Some("left" | "start") => Some(Alignment::Left),
                        Some("right" | "end") => Some(Alignment::Right),
                        Some("center") => Some(Alignment::Center),
                        Some(
                            "both" | "justify" | "thaiDistribute" | "lowKashida" | "mediumKashida"
                            | "highKashida",
                        ) => Some(Alignment::Justify),
                        Some("distribute") => Some(Alignment::ForceJustify),
                        _ => None,
                    }
                }
                "ind" => {
                    if let Some(v) = twips(c.attr("left").or(c.attr("start"))) {
                        p.left_indent = Some(v);
                    }
                    if let Some(v) = twips(c.attr("right").or(c.attr("end"))) {
                        p.right_indent = Some(v);
                    }
                    if let Some(v) = twips(c.attr("firstLine")) {
                        p.first_line_indent = Some(v);
                    }
                    if let Some(v) = twips(c.attr("hanging")) {
                        p.first_line_indent = Some(-v);
                    }
                }
                "spacing" => {
                    if let Some(v) = twips(c.attr("before")) {
                        p.space_before = Some(v);
                    }
                    if let Some(v) = twips(c.attr("after")) {
                        p.space_after = Some(v);
                    }
                    if let Some(line) = num_attr::<f64>(c, "line") {
                        p.line_spacing = Some(match c.attr("lineRule") {
                            Some("exact") => LineSpacing::Exact(line / 20.0),
                            Some("atLeast") => LineSpacing::AtLeast(line / 20.0),
                            _ => LineSpacing::Multiple(line / 240.0),
                        });
                    }
                }
                "tabs" => {
                    for t in c.children_named("tab") {
                        let Some(pos) = twips(t.attr("pos")) else {
                            continue;
                        };
                        let kind = match t.attr("val") {
                            Some("clear") => {
                                d.tab_clears.push(pos);
                                continue;
                            }
                            Some("center") => TabKind::Center,
                            Some("right" | "end") => TabKind::Right,
                            Some("decimal") => TabKind::Decimal,
                            Some("bar") => TabKind::Bar,
                            _ => TabKind::Left,
                        };
                        let leader = match t.attr("leader") {
                            Some("dot") => Some('.'),
                            Some("hyphen") => Some('-'),
                            Some("underscore" | "heavy") => Some('_'),
                            Some("middleDot") => Some('\u{00B7}'),
                            _ => None,
                        };
                        p.tabs.retain(|e| (e.position - pos).abs() > 0.01);
                        p.tabs.push(TabStop {
                            position: pos,
                            kind,
                            leader,
                        });
                    }
                    p.tabs.sort_by(|a, b| a.position.total_cmp(&b.position));
                }
                "keepNext" => p.keep_with_next = Some(onoff(c)),
                "keepLines" => p.keep_together = Some(onoff(c)),
                "pageBreakBefore" => p.page_break_before = Some(onoff(c)),
                "widowControl" => p.widow_control = Some(onoff(c)),
                "outlineLvl" => {
                    p.outline_level = num_attr::<u8>(c, "val").filter(|&l| l < 9);
                }
                "numPr" => {
                    d.num_id = c.child_val("numId").map(str::to_string);
                    d.ilvl = c.child("ilvl").and_then(|e| num_attr::<u8>(e, "val"));
                }
                _ => {}
            }
        }
        d
    }

    fn load_styles(&mut self, root: &Element) {
        if let Some(dd) = root.child("docDefaults") {
            if let Some(r) = dd.child("rPrDefault").and_then(|e| e.child("rPr")) {
                self.defaults.1 = self.parse_rpr(r);
            }
            if let Some(p) = dd.child("pPrDefault").and_then(|e| e.child("pPr")) {
                self.defaults.0 = self.parse_ppr(p);
            }
        }
        for s in root.children_named("style") {
            let Some(id) = s.attr("styleId") else {
                continue;
            };
            let kind = match s.attr("type") {
                Some("character") => StyleKind::Character,
                Some("table") => StyleKind::Table,
                Some("numbering") => StyleKind::Numbering,
                _ => StyleKind::Paragraph,
            };
            let is_default = matches!(s.attr("default"), Some("1" | "true" | "on"));
            if is_default && kind == StyleKind::Paragraph {
                self.default_para_style = Some(id.to_string());
            }
            let raw = RawStyle {
                name: s.child_val("name").unwrap_or(id).to_string(),
                kind,
                based_on: s.child_val("basedOn").map(str::to_string),
                next: s.child_val("next").map(str::to_string),
                is_default,
                para: s
                    .child("pPr")
                    .map(|p| self.parse_ppr(p))
                    .unwrap_or_default(),
                chars: s
                    .child("rPr")
                    .map(|r| self.parse_rpr(r))
                    .unwrap_or_default(),
            };
            if !self.styles.contains_key(id) {
                self.style_order.push(id.to_string());
            }
            self.styles.insert(id.to_string(), raw);
        }
    }

    /// Merged properties of a style and its `basedOn` ancestors.
    fn resolve_style(&self, id: &str) -> (DPara, DChar) {
        let mut chain: Vec<&RawStyle> = Vec::new();
        let mut cur = Some(id);
        let mut seen: Vec<&str> = Vec::new();
        while let Some(i) = cur {
            if seen.contains(&i) || seen.len() > 32 {
                break;
            }
            seen.push(i);
            let Some(s) = self.styles.get(i) else { break };
            chain.push(s);
            cur = s.based_on.as_deref();
        }
        let (mut p, mut c) = (DPara::default(), DChar::default());
        for s in chain.into_iter().rev() {
            p.apply(&s.para);
            c.apply(&s.chars);
        }
        (p, c)
    }

    fn style_name(&self, id: &str) -> String {
        self.styles
            .get(id)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| id.to_string())
    }

    fn export_styles(&mut self) {
        let mut defs = Vec::new();
        for id in &self.style_order {
            let Some(s) = self.styles.get(id) else {
                continue;
            };
            defs.push(StyleDef {
                id: id.clone(),
                name: s.name.clone(),
                kind: s.kind,
                based_on: s.based_on.as_deref().map(|b| self.style_name(b)),
                next: s.next.as_deref().map(|b| self.style_name(b)),
                is_default: s.is_default,
                para: s.para.props.clone(),
                chars: s.chars.simple(),
            });
        }
        self.out.styles = defs;
    }

    fn parse_level(&self, l: &Element) -> Level {
        Level {
            start: l
                .child("start")
                .and_then(|e| num_attr(e, "val"))
                .unwrap_or(1),
            fmt: l.child_val("numFmt").unwrap_or("decimal").to_string(),
            text: l.child_val("lvlText").unwrap_or("").to_string(),
            suffix: match l.child_val("suff") {
                Some("space") => " ",
                Some("nothing") => "",
                _ => "\t",
            },
            para: l
                .child("pPr")
                .map(|p| self.parse_ppr(p))
                .unwrap_or_default(),
            chars: l
                .child("rPr")
                .map(|r| self.parse_rpr(r))
                .unwrap_or_default(),
        }
    }

    fn load_numbering(&mut self, root: &Element) {
        for a in root.children_named("abstractNum") {
            let Some(id) = a.attr("abstractNumId") else {
                continue;
            };
            let mut levels: Vec<Option<Level>> = vec![None; 9];
            for l in a.children_named("lvl") {
                if let Some(i) = num_attr::<usize>(l, "ilvl").filter(|&i| i < 9) {
                    levels[i] = Some(self.parse_level(l));
                }
            }
            if let Some(link) = a.child_val("numStyleLink") {
                self.numbering
                    .style_links
                    .insert(id.to_string(), link.to_string());
            }
            self.numbering.abstracts.insert(id.to_string(), levels);
        }
        for n in root.children_named("num") {
            let (Some(id), Some(abs)) = (n.attr("numId"), n.child_val("abstractNumId")) else {
                continue;
            };
            let mut inst = NumInst {
                abstract_id: abs.to_string(),
                start_overrides: HashMap::new(),
                level_overrides: HashMap::new(),
            };
            for o in n.children_named("lvlOverride") {
                let Some(i) = num_attr::<u8>(o, "ilvl").filter(|&i| i < 9) else {
                    continue;
                };
                if let Some(s) = o.child("startOverride").and_then(|e| num_attr(e, "val")) {
                    inst.start_overrides.insert(i, s);
                }
                if let Some(l) = o.child("lvl") {
                    inst.level_overrides.insert(i, self.parse_level(l));
                }
            }
            self.numbering.nums.insert(id.to_string(), inst);
        }
    }

    fn levels_for(&self, num_id: &str, depth: usize) -> Option<Vec<Option<Level>>> {
        let inst = self.numbering.nums.get(num_id)?;
        if let Some(link) = self.numbering.style_links.get(&inst.abstract_id) {
            // Numbering style indirection: the style's numPr names the real list.
            if depth < 4 {
                let (p, _) = self.resolve_style(link);
                if let Some(n) = p.num_id.filter(|n| n != num_id) {
                    return self.levels_for(&n, depth + 1);
                }
            }
        }
        let mut levels = self.numbering.abstracts.get(&inst.abstract_id)?.clone();
        for (i, l) in &inst.level_overrides {
            levels[*i as usize] = Some(l.clone());
        }
        for (i, s) in &inst.start_overrides {
            if let Some(l) = levels[*i as usize].as_mut() {
                l.start = *s;
            }
        }
        Some(levels)
    }

    /// Advance the list counter and render the label for a numbered paragraph.
    fn list_label(&mut self, num_id: &str, ilvl: u8) -> Option<(String, Level)> {
        let levels = self.levels_for(num_id, 0)?;
        let lvl = (ilvl as usize).min(8);
        let level = levels[lvl].clone()?;
        let start = |i: usize| levels[i].as_ref().map_or(1, |l| l.start);
        let counters = self.counters.entry(num_id.to_string()).or_insert([None; 9]);
        counters[lvl] = Some(counters[lvl].map_or(start(lvl), |v| v + 1));
        for c in counters.iter_mut().skip(lvl + 1) {
            *c = None;
        }
        let snapshot = *counters;
        let label = if level.fmt == "bullet" {
            bullet_char(&level.text)
        } else {
            let mut s = level.text.clone();
            for k in (1..=9).rev() {
                let pat = format!("%{k}");
                if s.contains(&pat) {
                    let v = snapshot[k - 1].unwrap_or(start(k - 1));
                    let fmt = levels[k - 1].as_ref().map_or("decimal", |l| l.fmt.as_str());
                    s = s.replace(&pat, &format_num(v, fmt));
                }
            }
            s
        };
        let label = if label.is_empty() {
            label
        } else {
            format!("{label}{}", level.suffix)
        };
        Some((label, level))
    }

    fn load_notes(&mut self, path: &str, endnote: bool) -> Result<(), OfficeError> {
        let Some(root) = self.read_xml(path)? else {
            return Ok(());
        };
        let ctx = Rc::new(self.read_rels(path)?);
        for n in root.children {
            let Node::Elem(e) = n else { continue };
            if e.name != "footnote" && e.name != "endnote" {
                continue;
            }
            if matches!(
                e.attr("type"),
                Some("separator" | "continuationSeparator" | "continuationNotice")
            ) {
                continue;
            }
            let Some(id) = e.attr("id").map(str::to_string) else {
                continue;
            };
            self.notes.insert((endnote, id), (e, ctx.clone()));
        }
        Ok(())
    }

    fn enter(&mut self) -> Result<(), OfficeError> {
        self.depth += 1;
        if self.depth > MAX_NESTING {
            return Err(malformed("content nested too deeply"));
        }
        Ok(())
    }

    fn block_content(
        &mut self,
        el: &Element,
        ctx: &Rc<PartCtx>,
        out: &mut Vec<Paragraph>,
    ) -> Result<(), OfficeError> {
        self.enter()?;
        for c in el.elems() {
            match c.name.as_str() {
                "p" => self.paragraph(c, ctx, out)?,
                "tbl" => self.table(c, ctx, out)?,
                "sdt" => {
                    if let Some(sc) = c.child("sdtContent") {
                        self.block_content(sc, ctx, out)?;
                    }
                }
                "customXml" | "ins" | "moveTo" | "smartTag" => self.block_content(c, ctx, out)?,
                _ => {}
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn paragraph(
        &mut self,
        p: &Element,
        ctx: &Rc<PartCtx>,
        out: &mut Vec<Paragraph>,
    ) -> Result<(), OfficeError> {
        let direct = p
            .child("pPr")
            .map(|e| self.parse_ppr(e))
            .unwrap_or_default();
        let style_id = direct
            .style
            .clone()
            .or_else(|| self.default_para_style.clone());
        let (mut para, mut chars) = self.defaults.clone();
        if let Some(id) = &style_id {
            let (sp, sc) = self.resolve_style(id);
            para.apply(&sp);
            chars.apply(&sc);
        }
        let num_id = direct.num_id.clone().or_else(|| para.num_id.clone());
        let ilvl = direct.ilvl.or(para.ilvl).unwrap_or(0);
        let mut label = None;
        if let Some(n) = num_id.filter(|n| n != "0") {
            if let Some((text, level)) = self.list_label(&n, ilvl) {
                para.apply(&level.para);
                label = Some((text, level.chars));
            }
        }
        para.apply(&direct);

        let mut b = ParaBuilder::new();
        if let Some((text, lchars)) = label {
            let mut lc = chars.clone();
            if !text.chars().any(|c| ('\u{F000}'..='\u{F0FF}').contains(&c)) {
                // Mapped bullets/numbers keep the paragraph font.
                let mut l = lchars;
                l.ascii = None;
                l.hansi = None;
                lc.apply(&l);
            } else {
                lc.apply(&lchars);
            }
            self.emit(&mut b, &text, &lc);
            para.props.list = Some(ListInfo {
                level: ilvl,
                label: text,
            });
        }
        self.inline_content(p, ctx, &chars, &mut b)?;
        let mut paragraph = b.take();
        paragraph.style_name = style_id.as_deref().map(|id| self.style_name(id));
        paragraph.para = para.props;
        out.push(paragraph);
        Ok(())
    }

    fn inline_content(
        &mut self,
        el: &Element,
        ctx: &Rc<PartCtx>,
        base: &DChar,
        b: &mut ParaBuilder,
    ) -> Result<(), OfficeError> {
        self.enter()?;
        for c in el.elems() {
            match c.name.as_str() {
                "r" => self.run(c, ctx, base, b)?,
                "hyperlink" | "smartTag" | "ins" | "moveTo" | "fldSimple" | "customXml" | "dir"
                | "bdo" => self.inline_content(c, ctx, base, b)?,
                "sdt" => {
                    if let Some(sc) = c.child("sdtContent") {
                        self.inline_content(sc, ctx, base, b)?;
                    }
                }
                "oMath" | "oMathPara" => {
                    let mut s = String::new();
                    collect_text(c, "t", &mut s);
                    self.emit(b, &s, base);
                }
                _ => {}
            }
        }
        self.depth -= 1;
        Ok(())
    }

    fn run(
        &mut self,
        r: &Element,
        ctx: &Rc<PartCtx>,
        base: &DChar,
        b: &mut ParaBuilder,
    ) -> Result<(), OfficeError> {
        let rpr = r
            .child("rPr")
            .map(|e| self.parse_rpr(e))
            .unwrap_or_default();
        let mut chars = base.clone();
        if let Some(rs) = &rpr.style {
            let (_, sc) = self.resolve_style(rs);
            chars.apply(&sc);
        }
        chars.apply(&rpr);
        for c in r.elems() {
            match c.name.as_str() {
                "t" => self.emit(b, &c.text(), &chars),
                "tab" | "ptab" => self.emit(b, "\t", &chars),
                "br" => {
                    let s = match c.attr("type") {
                        Some("page") => PAGE_BREAK,
                        Some("column") => COLUMN_BREAK,
                        _ => LINE_BREAK,
                    };
                    self.emit(b, s.encode_utf8(&mut [0; 4]), &chars);
                }
                "cr" => self.emit(b, "\u{2028}", &chars),
                "noBreakHyphen" => self.emit(b, "\u{2011}", &chars),
                "softHyphen" => self.emit(b, "\u{00AD}", &chars),
                "sym" => {
                    let code = c
                        .attr("char")
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .and_then(char::from_u32);
                    if let Some(ch) = code {
                        let mut sc = chars.clone();
                        if let Some(f) = c.attr("font") {
                            sc.ascii = Some(f.to_string());
                            sc.hansi = Some(f.to_string());
                            sc.ea = Some(f.to_string());
                        }
                        // Symbol code points are bytes in the PUA; keep them in the
                        // HAnsi slot so the run uses the w:sym font.
                        sc.cs_flag = Some(false);
                        self.emit(b, ch.encode_utf8(&mut [0; 4]), &sc);
                    }
                }
                "footnoteReference" | "endnoteReference" => {
                    let endnote = c.name == "endnoteReference";
                    let custom = c
                        .attr("customMarkFollows")
                        .is_some_and(|v| v != "0" && v != "false");
                    if let Some(id) = c.attr("id") {
                        self.note_ref(endnote, id, custom, &chars, b)?;
                    }
                }
                "footnoteRef" | "endnoteRef" => {
                    if let Some(m) = self.note_mark.clone() {
                        let mut p = chars.simple();
                        p.superscript = Some(true);
                        b.push_raw(&m, &p, None);
                    }
                }
                "drawing" => {
                    if let Some(blip) = c.find("blip") {
                        if let Some(rid) = blip.attr("embed").or(blip.attr("link")) {
                            let ext = c.find("extent");
                            let emu = |a: &str| {
                                ext.and_then(|e| num_attr::<f64>(e, a)).map(|v| v / 12700.0)
                            };
                            let name = c.find("docPr").and_then(|e| {
                                e.attr("descr")
                                    .filter(|s| !s.is_empty())
                                    .or(e.attr("name"))
                                    .map(str::to_string)
                            });
                            let (w, h) = (emu("cx"), emu("cy"));
                            if let Some(i) = self.image(ctx, rid, name, w, h)? {
                                b.push_image(&chars.simple(), i);
                            }
                        }
                    }
                }
                "pict" | "object" => {
                    if let Some(rid) = c.find("imagedata").and_then(|e| e.attr("id")) {
                        if let Some(i) = self.image(ctx, rid, None, None, None)? {
                            b.push_image(&chars.simple(), i);
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Emit text, choosing the ascii/hAnsi/eastAsia/cs font per character class.
    fn emit(&mut self, b: &mut ParaBuilder, text: &str, d: &DChar) {
        if text.is_empty() || d.hidden == Some(true) {
            return;
        }
        let forced = d.cs_flag == Some(true);
        let mut seg = String::new();
        let mut seg_class: Option<Class> = None;
        for c in text.chars() {
            let cls = if forced {
                Some(Class::Complex)
            } else {
                class_of(c)
            };
            match (cls, seg_class) {
                (None, _) => {}
                (Some(k), None) => seg_class = Some(k),
                (Some(k), Some(cur)) if k != cur => {
                    self.emit_segment(b, &seg, d, cur);
                    seg.clear();
                    seg_class = Some(k);
                }
                _ => {}
            }
            seg.push(c);
        }
        if !seg.is_empty() {
            self.emit_segment(b, &seg, d, seg_class.unwrap_or(Class::Ascii));
        }
    }

    fn emit_segment(&self, b: &mut ParaBuilder, seg: &str, d: &DChar, cls: Class) {
        let mut p = d.props.clone();
        let latin = || d.ascii.clone().or_else(|| d.hansi.clone());
        p.font_name = match cls {
            Class::Ascii => latin(),
            Class::HAnsi => d.hansi.clone().or_else(|| d.ascii.clone()),
            Class::EastAsia => d.ea.clone().or_else(latin),
            Class::Complex => d.cs.clone().or_else(latin),
        };
        p.complex_font = d.cs.clone();
        match cls {
            Class::Complex => {
                if d.size_cs.is_some() {
                    p.size = d.size_cs;
                }
                if d.lang_bidi.is_some() {
                    p.language = d.lang_bidi.clone();
                }
            }
            Class::EastAsia if d.lang_ea.is_some() => p.language = d.lang_ea.clone(),
            _ => {}
        }
        b.push(seg, &p, None);
    }

    fn note_ref(
        &mut self,
        endnote: bool,
        id: &str,
        custom: bool,
        chars: &DChar,
        b: &mut ParaBuilder,
    ) -> Result<(), OfficeError> {
        let key = (endnote, id.to_string());
        let props = chars.simple();
        if let Some(&idx) = self.note_index.get(&key) {
            let mark = self.out.footnotes[idx].mark.clone();
            b.push_footnote_ref(&mark, &props, idx);
            return Ok(());
        }
        let Some((el, ctx)) = self.notes.remove(&key) else {
            self.out
                .warnings
                .push(format!("reference to missing note {id}"));
            return Ok(());
        };
        let kind = if endnote {
            NoteKind::Endnote
        } else {
            NoteKind::Footnote
        };
        let count = self.out.footnotes.iter().filter(|f| f.kind == kind).count() as i64 + 1;
        let mark = match (custom, endnote) {
            (true, _) => String::new(),
            (false, true) => roman(count),
            (false, false) => count.to_string(),
        };
        let idx = self.out.footnotes.len();
        self.out.footnotes.push(Footnote {
            id: id.to_string(),
            kind,
            mark: mark.clone(),
            paragraphs: Vec::new(),
        });
        self.note_index.insert(key, idx);
        b.push_footnote_ref(&mark, &props, idx);
        let prev = self.note_mark.replace(mark);
        let mut paras = Vec::new();
        self.block_content(&el, &ctx, &mut paras)?;
        self.note_mark = prev;
        self.out.footnotes[idx].paragraphs = paras;
        Ok(())
    }

    fn image(
        &mut self,
        ctx: &PartCtx,
        rid: &str,
        name: Option<String>,
        width: Option<f64>,
        height: Option<f64>,
    ) -> Result<Option<usize>, OfficeError> {
        let Some(rel) = ctx.rels.get(rid) else {
            self.out
                .warnings
                .push(format!("image relationship {rid} not found"));
            return Ok(None);
        };
        if rel.external {
            self.out
                .warnings
                .push(format!("linked external image skipped: {}", rel.target));
            return Ok(None);
        }
        let path = resolve_path(&ctx.base, &rel.target);
        if let Some(&i) = self.images.get(&path) {
            return Ok(Some(i));
        }
        let Some(data) = self.read_part(&path)? else {
            self.out.warnings.push(format!("image part {path} missing"));
            return Ok(None);
        };
        self.out.images.push(Image {
            name,
            mime: mime_for(&path).to_string(),
            data,
            width,
            height,
        });
        let i = self.out.images.len() - 1;
        self.images.insert(path, i);
        Ok(Some(i))
    }

    fn table(
        &mut self,
        tbl: &Element,
        ctx: &Rc<PartCtx>,
        out: &mut Vec<Paragraph>,
    ) -> Result<(), OfficeError> {
        self.enter()?;
        let idx = self.out.tables.len();
        self.out.tables.push(Table::default());
        out.push(Paragraph {
            table: Some(idx),
            ..Default::default()
        });
        let style_name = tbl
            .child("tblPr")
            .and_then(|p| p.child_val("tblStyle"))
            .map(|id| self.style_name(id));
        let column_widths = tbl
            .child("tblGrid")
            .map(|g| {
                g.children_named("gridCol")
                    .filter_map(|c| twips(c.attr("w")))
                    .collect()
            })
            .unwrap_or_default();
        let mut rows = Vec::new();
        for tr in rows_of(tbl) {
            let is_header = tr
                .child("trPr")
                .and_then(|p| p.child("tblHeader"))
                .is_some_and(onoff);
            let mut cells = Vec::new();
            for tc in tr.children_named("tc") {
                let pr = tc.child("tcPr");
                let col_span = pr
                    .and_then(|p| p.child("gridSpan"))
                    .and_then(|e| num_attr::<u32>(e, "val"))
                    .unwrap_or(1)
                    .max(1);
                let v_merge = match pr.and_then(|p| p.child("vMerge")) {
                    Some(v) if v.attr("val") == Some("restart") => VMerge::Restart,
                    Some(_) => VMerge::Continue,
                    None => VMerge::None,
                };
                let width = pr
                    .and_then(|p| p.child("tcW"))
                    .filter(|w| matches!(w.attr("type"), Some("dxa") | None))
                    .and_then(|w| twips(w.attr("w")));
                let mut paragraphs = Vec::new();
                self.block_content(tc, ctx, &mut paragraphs)?;
                cells.push(TableCell {
                    paragraphs,
                    col_span,
                    v_merge,
                    width,
                });
            }
            rows.push(TableRow { cells, is_header });
        }
        self.out.tables[idx] = Table {
            style_name,
            column_widths,
            rows,
        };
        self.depth -= 1;
        Ok(())
    }
}

/// Table rows, looking through content controls and custom XML wrappers.
fn rows_of(tbl: &Element) -> Vec<&Element> {
    let mut rows = Vec::new();
    for c in tbl.elems() {
        match c.name.as_str() {
            "tr" => rows.push(c),
            "sdt" | "customXml" => {
                let inner = c.child("sdtContent").unwrap_or(c);
                rows.extend(inner.children_named("tr"));
            }
            _ => {}
        }
    }
    rows
}

fn collect_text(e: &Element, local: &str, out: &mut String) {
    for c in e.elems() {
        if c.name == local {
            out.push_str(&c.text());
        } else {
            collect_text(c, local, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbering_formats() {
        assert_eq!(format_num(4, "lowerRoman"), "iv");
        assert_eq!(format_num(28, "lowerLetter"), "bb");
        assert_eq!(format_num(3, "upperLetter"), "C");
        assert_eq!(format_num(2, "ordinal"), "2nd");
        assert_eq!(resolve_path("word", "../media/a.png"), "media/a.png");
        assert_eq!(resolve_path("word", "media/a.png"), "word/media/a.png");
        assert_eq!(resolve_path("word", "/word/x.xml"), "word/x.xml");
        assert_eq!(
            rels_path("word/document.xml"),
            "word/_rels/document.xml.rels"
        );
    }
}

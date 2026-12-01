//! PageMaker Tagged Text (`<PMTags1.0 win>`) import.
//!
//! Tag set from the PageMaker 6.5/7 online help ("Text files with tags",
//! "Character and paragraph tags"): `<@name=defs>` style definitions with `|`-separated
//! attributes, `<@-parent "x">`/`<@-next "x">`, `<@name:>` application (the colon-less
//! `<@name>` form is accepted too), character tags (`<p>`, `<b>`, `<i>`, `<u>`, `<x>`,
//! `<+>`, `<->`, `<font>`/`<f>`, `<size>`/`<s>`, `<leading>`/`<cleading>`, `<ccolor>`,
//! `<ctrack>`, `<kern>`/`<k>`, `<call>`, `<csmall>`, `<cbaseline>`), paragraph tags
//! (`<gleft>`, `<gright>`, `<gfirst>`, `<galignment>`, `<g+before>`, `<g+after>`,
//! `<gtabs>`, keeps, breaks) and special characters (`<m>`, `<n>`, `<t>`, `<r>`, `<d>`,
//! `<\->`, `<\-->`, `<\#n>`, `<\\>`, `<\<>`, `<\>>`, `<\d>`). Tag names are case-insensitive.

use crate::builder::ParaBuilder;
use crate::model::*;
use crate::txt;
use encoding_rs::{Encoding, MACINTOSH, WINDOWS_1252};
use std::collections::HashMap;

pub(crate) fn import(data: &[u8]) -> ImportedText {
    let fallback = if header_is_mac(data) {
        MACINTOSH
    } else {
        WINDOWS_1252
    };
    let (text, note, enc) = txt::decode_with_fallback(data, fallback);
    let mut p = Parser::new(enc);
    p.out.encoding_note = Some(note);
    p.run(&text);
    p.finish()
}

fn header_is_mac(data: &[u8]) -> bool {
    let head = &data[..data.len().min(64)];
    let head: String = head
        .iter()
        .filter(|b| **b != 0)
        .map(|&b| (b as char).to_ascii_lowercase())
        .collect();
    head.find("<pmtags")
        .and_then(|i| head[i..].find('>').map(|j| head[i..i + j].contains("mac")))
        .unwrap_or(false)
}

/// Result of applying one attribute tag.
enum Applied {
    Done,
    Insert(&'static str),
    Unknown,
}

struct Parser {
    out: ImportedText,
    enc: Option<&'static Encoding>,
    styles: HashMap<String, usize>,
    colors: HashMap<String, Color>,
    style: Option<String>,
    local: CharProps,
    para_local: ParaProps,
    cur: ParaBuilder,
    defs_on_line: bool,
}

impl Parser {
    fn new(enc: Option<&'static Encoding>) -> Self {
        Parser {
            out: ImportedText::new(SourceFormat::TaggedText),
            enc,
            styles: HashMap::new(),
            colors: HashMap::new(),
            style: None,
            local: CharProps::default(),
            para_local: ParaProps::default(),
            cur: ParaBuilder::new(),
            defs_on_line: false,
        }
    }

    fn chain(&self, name: Option<&str>) -> Vec<usize> {
        let mut chain = Vec::new();
        let mut n = name.map(str::to_string);
        while let Some(x) = n {
            if chain.len() > 32 {
                break;
            }
            let Some(&i) = self.styles.get(&x.to_lowercase()) else {
                break;
            };
            if chain.contains(&i) {
                break;
            }
            chain.push(i);
            n = self.out.styles[i].based_on.clone();
        }
        chain
    }

    fn effective(&self) -> CharProps {
        let mut acc = CharProps::default();
        for i in self.chain(self.style.as_deref()).into_iter().rev() {
            acc.apply(&self.out.styles[i].chars);
        }
        acc.apply(&self.local);
        acc
    }

    fn push_text(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let eff = self.effective();
        self.cur.push(s, &eff, self.enc);
    }

    fn end_paragraph(&mut self) {
        if self.cur.is_empty() && self.defs_on_line {
            self.defs_on_line = false;
            return;
        }
        self.defs_on_line = false;
        let mut para = ParaProps::default();
        for i in self.chain(self.style.as_deref()).into_iter().rev() {
            para.apply(&self.out.styles[i].para);
        }
        para.apply(&self.para_local);
        let mut p = self.cur.take();
        p.style_name = self.style.clone();
        p.para = para;
        self.out.paragraphs.push(p);
        self.para_local = ParaProps::default();
        if let Some(next) = self
            .style
            .as_ref()
            .and_then(|s| self.styles.get(&s.to_lowercase()))
            .and_then(|&i| self.out.styles[i].next.clone())
        {
            self.style = Some(next);
        }
    }

    fn run(&mut self, text: &str) {
        let chars: Vec<char> = text.trim_start_matches('\u{FEFF}').chars().collect();
        let mut buf = String::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            match c {
                '<' => {
                    let s = std::mem::take(&mut buf);
                    self.push_text(&s);
                    i = self.tag_at(&chars, i);
                }
                '\\' if matches!(chars.get(i + 1), Some('<' | '>' | '@' | '\\')) => {
                    buf.push(chars[i + 1]);
                    i += 2;
                }
                '\r' | '\n' => {
                    let s = std::mem::take(&mut buf);
                    self.push_text(&s);
                    self.end_paragraph();
                    i += if c == '\r' && chars.get(i + 1) == Some(&'\n') {
                        2
                    } else {
                        1
                    };
                }
                '\u{2029}' => {
                    let s = std::mem::take(&mut buf);
                    self.push_text(&s);
                    self.end_paragraph();
                    i += 1;
                }
                _ => {
                    buf.push(c);
                    i += 1;
                }
            }
        }
        let s = std::mem::take(&mut buf);
        self.push_text(&s);
    }

    /// Handle the tag starting at `chars[i] == '<'`; returns the index after it.
    fn tag_at(&mut self, chars: &[char], i: usize) -> usize {
        // Comment <# ... #>
        if chars.get(i + 1) == Some(&'#') {
            let mut j = i + 2;
            while j + 1 < chars.len() && !(chars[j] == '#' && chars[j + 1] == '>') {
                j += 1;
            }
            return (j + 2).min(chars.len());
        }
        // Escapes / special characters <\x...>
        if chars.get(i + 1) == Some(&'\\') {
            let Some(&c1) = chars.get(i + 2) else {
                return chars.len();
            };
            let mut j = i + 3;
            let mut rest = String::new();
            while j < chars.len() && chars[j] != '>' {
                rest.push(chars[j]);
                j += 1;
            }
            self.special(c1, rest.trim());
            return (j + 1).min(chars.len());
        }
        let mut depth = 1;
        let mut quote = false;
        let mut j = i + 1;
        let mut content = String::new();
        while j < chars.len() {
            let c = chars[j];
            if c == '"' {
                quote = !quote;
            } else if !quote && c == '<' {
                depth += 1;
            } else if !quote && c == '>' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            } else if !quote && (c == '\r' || c == '\n') && depth == 1 && content.is_empty() {
                break;
            }
            content.push(c);
            j += 1;
        }
        if j >= chars.len() {
            self.out
                .warnings
                .push(format!("unterminated tag <{}", truncate(&content)));
        }
        self.tag(&content);
        (j + 1).min(chars.len())
    }

    fn special(&mut self, c1: char, rest: &str) {
        let s: String = match (c1, rest) {
            ('\\', "") => "\\".into(),
            ('<', "") => "<".into(),
            ('>', "") => ">".into(),
            ('@', "") => "@".into(),
            ('-', "") => "\u{2013}".into(),
            ('-', "-") => "\u{2014}".into(),
            ('!', "-") => "\u{2011}".into(),
            ('!', "/") => "/".into(),
            ('d', "") | ('D', "") => PAGE_NUMBER_MARKER.to_string(),
            ('#', n) => match n.parse::<u32>() {
                Ok(13) => {
                    self.end_paragraph();
                    return;
                }
                Ok(v) => self.char_code(v).to_string(),
                Err(_) => {
                    self.out
                        .warnings
                        .push(format!("bad character code <\\#{n}>"));
                    return;
                }
            },
            _ => {
                self.out
                    .warnings
                    .push(format!("unknown special character <\\{c1}{rest}>"));
                return;
            }
        };
        self.push_text(&s);
    }

    fn char_code(&self, v: u32) -> char {
        if (0x80..0x100).contains(&v) {
            let enc = self.enc.unwrap_or(WINDOWS_1252);
            let byte = [v as u8];
            let (s, _) = enc.decode_without_bom_handling(&byte);
            if let Some(c) = s.chars().next() {
                if enc.is_single_byte() {
                    return c;
                }
            }
            let (s, _) = WINDOWS_1252.decode_without_bom_handling(&byte);
            return s.chars().next().unwrap_or('\u{FFFD}');
        }
        char::from_u32(v).unwrap_or('\u{FFFD}')
    }

    fn tag(&mut self, content: &str) {
        let t = content.trim();
        if t.is_empty() {
            return;
        }
        if t.len() >= 6 && t.is_char_boundary(6) && t[..6].eq_ignore_ascii_case("pmtags") {
            return;
        }
        if let Some(rest) = t.strip_prefix('@') {
            self.style_tag(rest);
            return;
        }
        let (name, arg) = split_tag(t);
        let lname = name.to_ascii_lowercase();
        if lname == "c-colortable" {
            self.define_colors(arg);
            return;
        }
        let eff = self.effective();
        let mut local = std::mem::take(&mut self.local);
        let mut para = std::mem::take(&mut self.para_local);
        let r = apply_attr(
            &lname,
            arg.trim(),
            &mut local,
            &mut para,
            &eff,
            false,
            &self.colors,
        );
        if lname == "p" {
            local = CharProps::default();
        }
        self.local = local;
        self.para_local = para;
        match r {
            Applied::Done => {}
            Applied::Insert(s) => self.push_text(s),
            Applied::Unknown => self
                .out
                .warnings
                .push(format!("unknown tag <{}>", truncate(t))),
        }
    }

    fn style_tag(&mut self, rest: &str) {
        let rest = rest.trim();
        if rest.starts_with('-') {
            // <@-next>/<@-parent> outside a definition have no effect.
            return;
        }
        if let Some(eq) = find_unquoted(rest, '=') {
            let name = rest[..eq].trim().to_string();
            self.define(&name, &rest[eq + 1..]);
            self.defs_on_line = true;
            return;
        }
        let name = rest.trim_end_matches(':').trim();
        if name.is_empty() {
            return;
        }
        self.ensure_style(name);
        self.style = Some(name.to_string());
        self.local = CharProps::default();
    }

    fn ensure_style(&mut self, name: &str) -> usize {
        if let Some(&i) = self.styles.get(&name.to_lowercase()) {
            return i;
        }
        self.out.styles.push(StyleDef {
            id: name.to_string(),
            name: name.to_string(),
            kind: StyleKind::Paragraph,
            based_on: None,
            next: None,
            is_default: false,
            para: ParaProps::default(),
            chars: CharProps::default(),
        });
        let i = self.out.styles.len() - 1;
        self.styles.insert(name.to_lowercase(), i);
        i
    }

    fn define(&mut self, name: &str, def: &str) {
        let mut chars = CharProps::default();
        let mut para = ParaProps::default();
        let mut parent = None;
        let mut next = None;
        let base = CharProps::default();
        for item in split_def(def) {
            if let Some(r) = item.strip_prefix("@-") {
                let (k, v) = split_tag(r);
                match k.to_ascii_lowercase().as_str() {
                    "parent" | "p" => parent = Some(unquote(v).to_string()),
                    "next" | "n" => next = Some(unquote(v).to_string()),
                    _ => self
                        .out
                        .warnings
                        .push(format!("unknown style option @-{r}")),
                }
                continue;
            }
            let (n, a) = split_tag(&item);
            let lname = n.to_ascii_lowercase();
            if lname == "c-colortable" {
                self.define_colors(a);
                continue;
            }
            if let Applied::Unknown = apply_attr(
                &lname,
                a.trim(),
                &mut chars,
                &mut para,
                &base,
                true,
                &self.colors,
            ) {
                self.out
                    .warnings
                    .push(format!("unknown tag in style {name}: {item}"));
            }
        }
        let i = self.ensure_style(name);
        let s = &mut self.out.styles[i];
        s.chars = chars;
        s.para = para;
        s.based_on = parent.filter(|p| !p.is_empty());
        s.next = next.filter(|p| !p.is_empty());
    }

    fn define_colors(&mut self, arg: &str) {
        for group in paren_groups(arg) {
            let toks = tokens(&group);
            let Some(name) = toks.first() else { continue };
            let nums: Vec<f64> = toks[1..].iter().filter_map(|t| t.parse().ok()).collect();
            let rgb = match nums.as_slice() {
                [model, c, m, y, k, ..] if *model == 0.0 => {
                    let f = |v: f64| {
                        if *c > 1.0 || *m > 1.0 || *y > 1.0 || *k > 1.0 {
                            v / 100.0
                        } else {
                            v
                        }
                    };
                    let (c, m, y, k) = (f(*c), f(*m), f(*y), f(*k));
                    let ch =
                        |v: f64| (255.0 * (1.0 - v) * (1.0 - k)).round().clamp(0.0, 255.0) as u8;
                    Some([ch(c), ch(m), ch(y)])
                }
                [model, r, g, b, ..] if *model == 1.0 => {
                    let s = if *r <= 1.0 && *g <= 1.0 && *b <= 1.0 {
                        255.0
                    } else {
                        1.0
                    };
                    let ch = |v: f64| (v * s).round().clamp(0.0, 255.0) as u8;
                    Some([ch(*r), ch(*g), ch(*b)])
                }
                _ => None,
            };
            self.colors.insert(
                name.to_lowercase(),
                Color {
                    rgb,
                    name: Some(name.clone()),
                },
            );
        }
    }

    fn finish(mut self) -> ImportedText {
        if !self.cur.is_empty() {
            self.end_paragraph();
        }
        self.out
    }
}

fn truncate(s: &str) -> String {
    s.chars().take(40).collect()
}

fn toggle(field: &mut Option<bool>, eff: Option<bool>, in_def: bool) {
    *field = Some(in_def || !eff.unwrap_or(false));
}

fn color_named(name: &str, colors: &HashMap<String, Color>) -> Color {
    let l = name.to_lowercase();
    if let Some(c) = colors.get(&l) {
        return c.clone();
    }
    let (rgb, canonical) = match l.as_str() {
        "p" | "paper" | "none" => (Some([255, 255, 255]), "Paper"),
        "k" | "black" | "registration" => (Some([0, 0, 0]), "Black"),
        "b" | "blue" => (Some([0, 0, 255]), "Blue"),
        "g" | "green" => (Some([0, 255, 0]), "Green"),
        "r" | "red" => (Some([255, 0, 0]), "Red"),
        _ => (None, name),
    };
    Color {
        rgb,
        name: Some(canonical.to_string()),
    }
}

/// Apply one attribute tag to `chars`/`para`. `eff` is the current effective character
/// state (for toggles); inside a style definition toggles switch the attribute on.
fn apply_attr(
    name: &str,
    arg: &str,
    chars: &mut CharProps,
    para: &mut ParaProps,
    eff: &CharProps,
    in_def: bool,
    colors: &HashMap<String, Color>,
) -> Applied {
    let num = || measure(arg);
    match name {
        "p" => {
            if in_def {
                *chars = CharProps::default();
            }
        }
        "b" => toggle(&mut chars.bold, eff.bold, in_def),
        "i" => toggle(&mut chars.italic, eff.italic, in_def),
        "u" => toggle(&mut chars.underline, eff.underline, in_def),
        "x" => toggle(&mut chars.strike, eff.strike, in_def),
        "+" => {
            toggle(&mut chars.superscript, eff.superscript, in_def);
            chars.subscript = Some(false);
        }
        "-" => {
            toggle(&mut chars.subscript, eff.subscript, in_def);
            chars.superscript = Some(false);
        }
        "call" | "ca" => toggle(&mut chars.all_caps, eff.all_caps, in_def),
        "csmall" | "cs" => toggle(&mut chars.small_caps, eff.small_caps, in_def),
        "o" | "~" => {} // outline / shadow: no model field
        "font" | "f" => chars.font_name = Some(unquote(arg).to_string()),
        "size" | "s" => chars.size = num(),
        "leading" | "cleading" | "cl" => chars.leading = num(),
        "color" | "ccolor" => chars.color = Some(color_named(unquote(arg), colors)),
        "track" | "ctrack" | "ct" => {
            chars.tracking = match unquote(arg).to_ascii_lowercase().as_str() {
                "none" | "" => None,
                "vt" | "-2" | "verytight" | "very tight" => Some(Tracking::Level(-2)),
                "t" | "-1" | "tight" => Some(Tracking::Level(-1)),
                "n" | "0" | "normal" => Some(Tracking::Level(0)),
                "l" | "1" | "loose" => Some(Tracking::Level(1)),
                "vl" | "2" | "veryloose" | "very loose" => Some(Tracking::Level(2)),
                other => other.parse().ok().map(Tracking::EmThousandths),
            }
        }
        "kern" | "k" => chars.kern = arg.trim().parse().ok(),
        "cbaseline" | "cb" => chars.baseline_shift = num(),
        "g&" => chars.language = Some(unquote(arg).to_string()),
        "letterspace" | "l" | "horizontal" | "h" | "cnobreak" | "cssize" | "css" | "c+size"
        | "c+s" | "c+position" | "c+p" | "c-position" | "c-p" => {}
        "gleft" | "gl" => para.left_indent = num(),
        "gright" | "gr" => para.right_indent = num(),
        "gfirst" | "gf" => para.first_line_indent = num(),
        "galignment" | "ga" => {
            para.alignment = match arg.trim() {
                "0" => Some(Alignment::Left),
                "1" => Some(Alignment::Right),
                "2" => Some(Alignment::Center),
                "3" => Some(Alignment::Justify),
                "4" => Some(Alignment::ForceJustify),
                _ => None,
            }
        }
        "g+before" | "g+b" => para.space_before = num(),
        "g+after" | "g+a" => para.space_after = num(),
        "gtabs" => para.tabs = parse_tabs(arg),
        "gktogether" => para.keep_together = Some(true),
        "gknext" => para.keep_with_next = Some(arg.trim().parse::<f64>().map_or(true, |v| v > 0.0)),
        "gkwidow" | "gkorphan" => {
            para.widow_control = Some(arg.trim().parse::<f64>().map_or(true, |v| v > 0.0))
        }
        "g+page" | "g+p" => para.page_break_before = Some(true),
        "g+column" | "g+c" => para.column_break_before = Some(true),
        "gkbegin" | "gkend" | "ggrid" | "gg" | "g%" | "gmethod" | "gm" | "gwordspace" | "gw"
        | "gspace" | "gs" | "gpairs" | "gp" | "ghyphenation" | "g0" | "g1" | "g2" | "g3"
        | "gcontents" | "gc" | "gbabove" | "gbbelow" | "*index" => {}
        "tab" => return Applied::Insert("\t"),
        "m" | "!m" => return Applied::Insert("\u{2003}"),
        "n" | "!n" => return Applied::Insert("\u{2002}"),
        "t" | "!t" => return Applied::Insert("\u{2005}"),
        "w" => return Applied::Insert(" "),
        "!w" => return Applied::Insert("\u{00A0}"),
        "r" => return Applied::Insert("\u{2028}"),
        "d" => return Applied::Insert("\u{00AD}"),
        _ => return Applied::Unknown,
    }
    Applied::Done
}

/// Names that end in digits and must not be split into name + numeric argument.
const DIGIT_NAMES: &[&str] = &["g0", "g1", "g2", "g3"];

/// Split `size 12`, `s12`, `font "Times"`, `gl1p6` into (name, argument).
fn split_tag(t: &str) -> (String, &str) {
    let t = t.trim();
    let head_end = t
        .find(|c: char| c.is_whitespace() || c == '"' || c == '(')
        .unwrap_or(t.len());
    let (head, rest) = t.split_at(head_end);
    if rest.trim().is_empty() && !DIGIT_NAMES.contains(&head.to_ascii_lowercase().as_str()) {
        let b = head.as_bytes();
        let pos = (1..b.len()).find(|&i| {
            b[i].is_ascii_digit()
                || ((b[i] == b'-' || b[i] == b'.') && b.get(i + 1).is_some_and(u8::is_ascii_digit))
        });
        if let Some(p) = pos {
            return (head[..p].to_string(), &head[p..]);
        }
    }
    (head.to_string(), rest)
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('"')
        .and_then(|x| x.strip_suffix('"'))
        .unwrap_or(s)
        .trim()
}

fn find_unquoted(s: &str, needle: char) -> Option<usize> {
    let mut quote = false;
    for (i, c) in s.char_indices() {
        if c == '"' {
            quote = !quote;
        } else if c == needle && !quote {
            return Some(i);
        }
    }
    None
}

/// Split a style definition body into attribute items (`|`- or `<..>`-separated).
fn split_def(def: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut cur = String::new();
    let mut quote = false;
    let mut paren = 0;
    for c in def.chars() {
        match c {
            '"' => {
                quote = !quote;
                cur.push(c);
            }
            '(' if !quote => {
                paren += 1;
                cur.push(c);
            }
            ')' if !quote => {
                paren -= 1;
                cur.push(c);
            }
            '|' | '<' | '>' if !quote && paren <= 0 => {
                if !cur.trim().is_empty() {
                    items.push(cur.trim().to_string());
                }
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        items.push(cur.trim().to_string());
    }
    items
}

fn paren_groups(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    let mut quote = false;
    for c in s.chars() {
        match (c, cur.as_mut()) {
            ('"', Some(g)) => {
                quote = !quote;
                g.push(c);
            }
            ('(', None) if !quote => cur = Some(String::new()),
            (')', Some(_)) if !quote => out.extend(cur.take()),
            (_, Some(g)) => g.push(c),
            _ => {}
        }
    }
    out
}

/// Whitespace tokens; quoted strings become one token without quotes.
fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote = false;
    let mut had_quote = false;
    for c in s.chars() {
        if c == '"' {
            quote = !quote;
            had_quote = true;
        } else if c.is_whitespace() && !quote {
            if !cur.is_empty() || had_quote {
                out.push(std::mem::take(&mut cur));
            }
            had_quote = false;
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() || had_quote {
        out.push(cur);
    }
    out
}

fn parse_tabs(arg: &str) -> Vec<TabStop> {
    let mut tabs = Vec::new();
    for g in paren_groups(arg) {
        let toks = tokens(&g);
        let Some(pos) = toks.first().and_then(|t| measure(t)) else {
            continue;
        };
        let kind = match toks.get(1).map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("1" | "r" | "right") => TabKind::Right,
            Some("2" | "c" | "center") => TabKind::Center,
            Some("3" | "d" | "decimal") => TabKind::Decimal,
            _ => TabKind::Left,
        };
        let leader = toks
            .get(2)
            .filter(|t| !t.eq_ignore_ascii_case("none"))
            .and_then(|t| t.chars().next());
        tabs.push(TabStop {
            position: pos,
            kind,
            leader,
        });
    }
    tabs.sort_by(|a, b| a.position.total_cmp(&b.position));
    tabs
}

/// Parse a PageMaker measurement: points by default, `12p6` picas, `c` ciceros,
/// `mm`/`m` millimetres, `"`/`i`/`in` inches.
fn measure(s: &str) -> Option<f64> {
    let s = unquote(s.trim().trim_matches(|c| c == '(' || c == ')'));
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    if let Some(n) = lower.strip_suffix("pt") {
        return n.trim().parse().ok();
    }
    for (sep, unit, sub) in [('p', 12.0, 1.0), ('c', 12.789, 1.0657)] {
        if let Some(i) = lower.find(sep) {
            let (a, b) = (&lower[..i], &lower[i + 1..]);
            if a.is_empty() && b.is_empty() {
                return None;
            }
            let neg = a.starts_with('-');
            let av: f64 = if a.is_empty() || a == "-" {
                0.0
            } else {
                a.parse().ok()?
            };
            let bv: f64 = if b.is_empty() { 0.0 } else { b.parse().ok()? };
            let v = av.abs() * unit + bv * sub;
            return Some(if neg { -v } else { v });
        }
    }
    let (n, factor) = if let Some(n) = lower.strip_suffix("mm") {
        (n, 72.0 / 25.4)
    } else if let Some(n) = lower.strip_suffix('m') {
        (n, 72.0 / 25.4)
    } else if let Some(n) = lower.strip_suffix("in") {
        (n, 72.0)
    } else if let Some(n) = lower.strip_suffix('"').or_else(|| lower.strip_suffix('i')) {
        (n, 72.0)
    } else {
        (lower.as_str(), 1.0)
    };
    n.trim().parse::<f64>().ok().map(|v| v * factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures() {
        assert_eq!(measure("12"), Some(12.0));
        assert_eq!(measure("1p6"), Some(18.0));
        assert_eq!(measure("p6"), Some(6.0));
        assert_eq!(measure("1i"), Some(72.0));
        assert!((measure("25.4mm").unwrap_or(0.0) - 72.0).abs() < 1e-9);
        assert_eq!(measure("-3"), Some(-3.0));
        assert_eq!(measure("x"), None);
    }

    #[test]
    fn splits_tags() {
        assert_eq!(split_tag("s12"), ("s".to_string(), "12"));
        assert_eq!(split_tag("g+b6").0, "g+b");
        assert_eq!(split_tag("k-0.04"), ("k".to_string(), "-0.04"));
        assert_eq!(split_tag("-"), ("-".to_string(), ""));
        assert_eq!(split_tag("g2"), ("g2".to_string(), ""));
        assert_eq!(split_tag("font \"Times\"").1.trim(), "\"Times\"");
        assert_eq!(split_tag("f\"Times\"").0, "f");
    }

    #[test]
    fn def_items() {
        assert_eq!(
            split_def("font \"A|B\"|size 12|b"),
            vec!["font \"A|B\"", "size 12", "b"]
        );
        assert_eq!(split_def("<b><size 10>"), vec!["b", "size 10"]);
    }
}

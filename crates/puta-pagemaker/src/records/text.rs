//! Text blocks (0x1A), frames (0x1B), lines (0x09), character runs (0x1C),
//! paragraph runs (0x0B) and style sheets (0x14).

use super::{Detail, Schema};
use crate::bytes::Rd;
use crate::model::{
    twips, Alignment, CharRun, CharStyle, ParaRun, ParagraphRule, StoryFrame, StrokeStyle, TextLine,
};

/// Text block: six sequence numbers plus the block (story) id.
#[derive(Debug, Clone, Copy)]
pub struct RawTextBlock {
    pub id: u32,
    pub frames_seq: u16,
    pub lines_seq: u16,
    pub text_seq: u16,
    pub chars_seq: u16,
    pub paras_seq: u16,
    pub tabs_seq: u16,
}

pub fn text_block(r: Rd) -> RawTextBlock {
    RawTextBlock {
        frames_seq: r.u16(0),
        lines_seq: r.u16(2),
        text_seq: r.u16(4),
        chars_seq: r.u16(6),
        paras_seq: r.u16(8),
        tabs_seq: r.u16(10),
        id: r.last_u32(),
    }
}

pub fn frame(r: Rd, s: &Schema) -> StoryFrame {
    StoryFrame {
        chars: if s.frame_count_u32 {
            r.u32(0)
        } else {
            u32::from(r.u16(0))
        },
        lines: r.u16(4),
        frame_id: r.u32(20),
    }
}

pub fn line(r: Rd, s: &Schema) -> TextLine {
    let b = s.line_fields_at;
    let f = |o: usize| twips(i32::from(r.i16(b + o)));
    TextLine {
        chars: r.u16(0),
        advance: f(0),
        ascent: f(2),
        x_offset: f(4),
        ink_width: f(6),
        column_width: f(8),
    }
}

/// Character run without its text/font name (filled in by the assembler).
pub fn char_run(r: Rd, s: &Schema, start: usize) -> CharRun {
    let full = s.char_detail >= Detail::Assumed;
    let leading = r.u16(6);
    let hscale = r.u16(s.hscale_at);
    let pct = |o: usize| full.then(|| f64::from(r.i16(o)) / 10.0);
    let flags = r.u16(10);
    CharRun {
        start,
        len: usize::from(r.u16(0)),
        text: String::new(),
        raw: Vec::new(),
        font_index: r.u16(2),
        font_name: String::new(),
        size: f64::from(r.u16(4)) / 10.0,
        leading: (leading != 0xFFFF).then(|| f64::from(leading) / 10.0),
        colour: r.u16(8),
        tint: full.then(|| r.u16(28)),
        style: CharStyle::from_bits(flags),
        flags,
        horizontal_scale: (hscale != 0xFFFF && hscale != 0).then(|| f64::from(hscale) / 10.0),
        tracking: if full {
            let t = r.u8(14) as i8;
            (t != 0x7F).then_some(t)
        } else {
            None
        },
        no_break: full && r.u8(15) == 8,
        kerning: full.then(|| r.i16(16)),
        baseline_shift: full.then(|| twips(i32::from(r.i16(26)))),
        small_caps_size: pct(18),
        super_sub_size: pct(20),
        subscript_position: pct(22),
        superscript_position: pct(24),
        raw_record: r.b.to_vec(),
    }
}

fn rule(r: Rd, o: usize) -> Option<ParagraphRule> {
    let flags = r.u16(o);
    if flags & 1 == 0 {
        return None;
    }
    let off = r.i16(o + 15);
    Some(ParagraphRule {
        width_of_text: flags & 2 != 0,
        style: StrokeStyle::from_code(r.u8(o + 2)),
        // u32 at +3 in 1/1280 pt (equivalently the u16 at +4 in 0.2 pt).
        width: f64::from(r.u32(o + 3)) / 1280.0,
        colour: r.u16(o + 7),
        tint: r.u16(o + 9),
        left_indent: twips(i32::from(r.i16(o + 11))),
        right_indent: twips(i32::from(r.i16(o + 13))),
        offset: (off != -1).then(|| twips(i32::from(off))),
    })
}

pub fn para_run(r: Rd, s: &Schema, start: usize) -> ParaRun {
    let full = s.para_detail >= Detail::Assumed;
    let flags = r.u8(2);
    let opts = r.u16(0x28);
    let style = r.u32(6);
    let tw = |o: usize| twips(i32::from(r.i16(o)));
    let trio = |o: usize| full.then(|| [r.i16(o), r.i16(o + 2), r.i16(o + 4)]);
    let (above, below) = match (full, s.para_rules) {
        (true, Some((a, b))) => (rule(r, a), rule(r, b)),
        _ => (None, None),
    };
    ParaRun {
        start,
        len: usize::from(r.u16(0)),
        alignment: match r.u8(3) {
            0 => Alignment::Left,
            1 => Alignment::Right,
            2 => Alignment::Centre,
            3 => Alignment::Justify,
            4 => Alignment::ForceJustify,
            o => Alignment::Other(o),
        },
        style_id: (full && style != u32::MAX).then_some(style),
        style_name: None,
        left_indent: tw(0x0A),
        first_line_indent: tw(0x0C),
        right_indent: tw(0x0E),
        space_before: full.then(|| tw(0x10)),
        space_after: full.then(|| tw(0x12)),
        pair_kerning: full.then_some(flags & 0x1 != 0),
        hyphenate: full.then_some(flags & 0x8 != 0),
        include_in_toc: full.then_some(flags & 0x40 != 0),
        auto_leading_percent: full.then(|| r.i16(0x16)),
        word_spacing: trio(0x18),
        letter_spacing: trio(0x1E),
        hyphenation_zone: full.then(|| tw(0x24)),
        hyphen_limit: full.then(|| r.u8(0x26)),
        leading_method: full.then(|| r.u8(0x27)),
        keep_together: full.then_some(opts & 1 != 0),
        keep_with_next: full.then_some(((opts >> 1) & 3) as u8),
        widows: full.then_some(((opts >> 4) & 3) as u8),
        orphans: full.then_some(((opts >> 7) & 3) as u8),
        page_break_before: full.then_some(opts & 0x400 != 0),
        column_break_before: full.then_some(opts & 0x800 != 0),
        rule_above: above,
        rule_below: below,
        raw_record: r.b.to_vec(),
    }
}

/// Style sheet: (id, raw name).
pub fn style(r: Rd, s: &Schema) -> (u32, Vec<u8>) {
    (r.last_u32(), r.cstr(s.style_name_at, 40).to_vec())
}

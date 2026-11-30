//! Shapes (0x19), transforms (0x28) and polygon points (0x11).

use super::{Detail, Schema};
use crate::bytes::{Rd, TwipRect};
use crate::model::{Fill, FillKind, Stroke, StrokeStyle};

pub mod kind {
    pub const TEXT_FRAME: u8 = 1;
    pub const LINE: u8 = 3;
    pub const RECTANGLE: u8 = 4;
    pub const ELLIPSE: u8 = 5;
    pub const BITMAP: u8 = 6;
    pub const METAFILE: u8 = 0x0A;
    pub const POLYGON: u8 = 0x0C;
    pub const GROUP: u8 = 0x0E;
}

#[derive(Debug, Clone)]
pub struct RawPicture {
    pub crop: [u16; 4],
    pub size: (u16, u16),
    pub data_seq: u16,
    pub link_id: u32,
}

#[derive(Debug, Clone)]
pub struct RawShape {
    pub kind: u8,
    pub flags: u8,
    pub bbox: TwipRect,
    pub id: u32,
    pub xform_id: Option<u32>,
    pub stroke: Option<Stroke>,
    pub fill: Option<Fill>,
    pub corner_preset: u8,
    /// Line runs bottom-left → top-right.
    pub line_mirrored: bool,
    /// (story id, frame id).
    pub text: Option<(u32, u32)>,
    pub picture: Option<RawPicture>,
    /// (points seq, closed).
    pub polygon: Option<(u16, bool)>,
    pub group_start: bool,
    pub raw: Vec<u8>,
}

fn id_or_none(v: u32) -> Option<u32> {
    (v != 0 && v != u32::MAX).then_some(v)
}

pub fn shape(r: Rd, s: &Schema) -> RawShape {
    let k = r.u8(0);
    let detail = s.shape_detail;
    let prefix = detail >= Detail::Assumed;
    let full = detail >= Detail::Verified || (detail >= Detail::Assumed && r.b.len() >= 258);
    let mut sh = RawShape {
        kind: k,
        flags: r.u8(1),
        bbox: r.rect(6),
        id: r.last_u32(),
        xform_id: if prefix {
            id_or_none(r.u32(0x1C))
        } else {
            None
        },
        stroke: None,
        fill: None,
        corner_preset: 0,
        line_mirrored: false,
        text: None,
        picture: None,
        polygon: None,
        group_start: false,
        raw: r.b.to_vec(),
    };
    match k {
        kind::RECTANGLE | kind::ELLIPSE | kind::POLYGON if prefix => {
            sh.stroke = Some(Stroke {
                style: StrokeStyle::from_code(r.u8(0x20)),
                width: f64::from(r.u32(0x22)) / 1280.0,
                colour: usize::from(r.u8(0x28)),
                tint: r.u8(0x2C),
                overprint: r.u8(0x2A) & 1 != 0,
                reversed: r.u8(0x21) & 1 != 0,
            });
            sh.fill = Some(Fill {
                kind: FillKind::from_code(r.u8(0x26)),
                colour: usize::from(r.u8(4)),
                // Fill tint sits beyond the 136/78-byte records of PM6.0/PM5.
                tint: if full { r.u8(0xE0) } else { 100 },
                overprint: r.u8(2) & 1 != 0,
            });
            sh.corner_preset = r.u8(0x27);
            if k == kind::POLYGON {
                sh.polygon = Some((r.u16(0x2E), r.u8(0x38) != 1));
            }
        }
        kind::LINE if prefix => {
            let m = r.u16(0x26);
            sh.line_mirrored = m != 0 && m != 0x0101;
            sh.stroke = Some(Stroke {
                style: StrokeStyle::from_code(r.u8(0x2E)),
                width: f64::from(r.u16(0x30)) / 5.0,
                colour: usize::from(r.u8(4)),
                tint: r.u8(0x33),
                overprint: r.u8(0x3A) & 1 != 0,
                reversed: false,
            });
        }
        kind::TEXT_FRAME => {
            if let Some((story, frame)) = s.text_frame_ids {
                sh.text = Some((r.u32(story), r.u32(frame)));
            }
        }
        kind::BITMAP | kind::METAFILE => {
            let p = s.picture;
            sh.picture = Some(RawPicture {
                crop: [
                    r.u16(p.crop),
                    r.u16(p.crop + 2),
                    r.u16(p.crop + 4),
                    r.u16(p.crop + 6),
                ],
                size: (r.u16(p.size), r.u16(p.size + 2)),
                data_seq: r.u16(p.data_seq),
                link_id: r.u32(p.link_id),
            });
        }
        kind::GROUP => sh.group_start = r.u8(0x28) == 2,
        _ => {}
    }
    sh
}

/// Transform record (0x28, 26 bytes), raw twips.
#[derive(Debug, Clone, Copy)]
pub struct RawXform {
    pub id: u32,
    /// Degrees ×1000, counter-clockwise.
    pub rotation: i32,
    pub skew: i32,
    /// Unrotated frame relative to the frame centre.
    pub frame: TwipRect,
    /// Rotated position of the frame's top-left corner (absolute).
    pub pivot: (i32, i32),
}

pub fn xform(r: Rd) -> RawXform {
    RawXform {
        rotation: r.i32(0),
        skew: r.i32(4),
        frame: r.rect(10),
        pivot: r.point(18),
        id: r.u32(22),
    }
}

pub fn point(r: Rd) -> (i32, i32) {
    r.point(0)
}

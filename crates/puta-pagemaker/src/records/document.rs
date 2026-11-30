//! Document settings (0x18), pages (0x05), master pages (0x2F), layers (0x31).

use super::{Detail, Schema};
use crate::bytes::{Rd, TwipRect};

/// Document settings in raw twips.
#[derive(Debug, Clone)]
pub struct RawSettings {
    pub options: u8,
    pub current_page: u16,
    pub page_count: u16,
    pub start_page: u16,
    pub left_box: TwipRect,
    pub right_box: TwipRect,
    pub numbering: u8,
    pub resolution: u16,
    pub greek_below: u16,
    pub unit: u16,
    pub left_margin_box: Option<TwipRect>,
    pub right_margin_box: Option<TwipRect>,
}

const NUMBERING_AT: usize = 0x4DB;
const RESOLUTION_AT: usize = 0x576;
const UNIT_AT: usize = 0x8AE;
const MARGINS_AT: usize = 0x8BA;

pub fn settings(r: Rd, s: &Schema) -> RawSettings {
    let full = s.settings_detail >= Detail::Assumed;
    let opt = |o: usize| full && r.b.len() >= o + 2;
    RawSettings {
        options: r.u8(0),
        current_page: r.u16(0x2E),
        page_count: r.u16(0x30),
        start_page: r.u16(0x32),
        left_box: r.rect(0x36),
        right_box: r.rect(0x3E),
        numbering: if opt(NUMBERING_AT) {
            r.u8(NUMBERING_AT)
        } else {
            0
        },
        resolution: if opt(RESOLUTION_AT) {
            r.u16(RESOLUTION_AT)
        } else {
            0
        },
        greek_below: if opt(RESOLUTION_AT + 2) {
            r.u16(RESOLUTION_AT + 2)
        } else {
            0
        },
        unit: if opt(UNIT_AT) { r.u16(UNIT_AT) } else { 1 },
        left_margin_box: opt(MARGINS_AT + 16).then(|| r.rect(MARGINS_AT)),
        right_margin_box: opt(MARGINS_AT + 16).then(|| r.rect(MARGINS_AT + 8)),
    }
}

/// Column guides of one page side, raw twips.
#[derive(Debug, Clone, Default)]
pub struct RawColumns {
    pub count: u16,
    pub gutter: i32,
    pub edges: Vec<(i32, i32)>,
}

/// Page body (shared by page records and master records at +0x24).
#[derive(Debug, Clone)]
pub struct RawPage {
    pub shapes_seq: u16,
    pub side: u8,
    pub columns: Option<[RawColumns; 2]>,
    /// Margin boxes (left page, right page).
    pub margins: Option<[TwipRect; 2]>,
}

/// Offsets inside the 472-byte page body (verified on PM6.5; inferred:
/// counts at 0x10/0x12, gutters 0x1C/0x1E, up to 21 column edge pairs at
/// 0x20 / 0x74, margin boxes at 0x1C0).
const COLS_LEFT_LIST: usize = 0x20;
const COLS_RIGHT_LIST: usize = 0x74;
const MAX_COLUMNS: usize = 21;

pub fn page_body(r: Rd, s: &Schema) -> RawPage {
    let full = s.page_detail >= Detail::Assumed && r.b.len() >= 472;
    let columns = full.then(|| {
        let side = |count_at: usize, gutter_at: usize, list: usize| {
            let count = r.u16(count_at);
            let edges = (0..usize::from(count).min(MAX_COLUMNS))
                .map(|i| {
                    (
                        i32::from(r.i16(list + i * 4)),
                        i32::from(r.i16(list + i * 4 + 2)),
                    )
                })
                .collect();
            RawColumns {
                count,
                gutter: i32::from(r.i16(gutter_at)),
                edges,
            }
        };
        [
            side(0x10, 0x1C, COLS_LEFT_LIST),
            side(0x12, 0x1E, COLS_RIGHT_LIST),
        ]
    });
    RawPage {
        shapes_seq: r.u16(2),
        side: if full { r.u8(0x1BC) } else { 0 },
        columns,
        margins: full.then(|| [r.rect(0x1C0), r.rect(0x1C8)]),
    }
}

#[derive(Debug, Clone)]
pub struct RawMaster {
    pub id: u32,
    pub name: Vec<u8>,
    pub body: RawPage,
}

/// Master record: 36-byte header (name at +0) followed by a page body;
/// the id is the page body's trailing u32.
pub fn master(r: Rd, s: &Schema) -> RawMaster {
    let body = Rd::new(r.slice(0x24, r.b.len()), r.bo);
    RawMaster {
        id: r.last_u32(),
        name: r.cstr(0, 0x22).to_vec(),
        body: page_body(body, s),
    }
}

pub fn layer(r: Rd) -> (u32, Vec<u8>) {
    (r.last_u32(), r.cstr(0, 32).to_vec())
}

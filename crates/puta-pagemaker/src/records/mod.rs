//! Record parsers and the per-version schema table.
//!
//! Every size/offset that differs between versions lives in [`Schema`], so a
//! real PM4/PM5/PM6.0/Mac sample can be accommodated by editing one table.

pub mod document;
pub mod resources;
pub mod shape;
pub mod text;

use crate::header::PmVersion;

/// Record type codes (TOC byte +1).
pub mod rt {
    pub const PAGE: u8 = 0x05;
    pub const LINES: u8 = 0x09;
    pub const PARA_RUNS: u8 = 0x0B;
    pub const TABS: u8 = 0x0C;
    pub const TEXT: u8 = 0x0D;
    pub const TIFF: u8 = 0x0E;
    pub const METAFILE: u8 = 0x0F;
    pub const LINK: u8 = 0x10;
    pub const POINTS: u8 = 0x11;
    pub const FONTS: u8 = 0x13;
    pub const STYLES: u8 = 0x14;
    pub const COLOURS: u8 = 0x15;
    pub const SETTINGS: u8 = 0x18;
    pub const SHAPES: u8 = 0x19;
    pub const TEXT_BLOCK: u8 = 0x1A;
    pub const FRAMES: u8 = 0x1B;
    pub const CHAR_RUNS: u8 = 0x1C;
    pub const XFORM: u8 = 0x28;
    pub const MASTERS: u8 = 0x2F;
    pub const LAYERS: u8 = 0x31;

    /// Variable-length byte arrays (element size 1).
    pub const BYTE_ARRAYS: &[u8] = &[TEXT, TIFF, METAFILE, 0x24, 0x29, 0x2E];

    pub fn name(t: u8) -> &'static str {
        match t {
            0x00 => "continuation",
            0x01 => "group",
            0x04 => "print options?",
            PAGE => "page",
            LINES => "text lines",
            PARA_RUNS => "paragraph runs",
            TABS => "tab rulers",
            TEXT => "story text",
            TIFF => "TIFF data",
            METAFILE => "WMF/PICT data",
            LINK => "links",
            POINTS => "polygon points",
            FONTS => "fonts",
            STYLES => "style sheets",
            COLOURS => "colours",
            SETTINGS => "document settings",
            SHAPES => "shapes",
            TEXT_BLOCK => "text blocks",
            FRAMES => "text frames",
            CHAR_RUNS => "character runs",
            0x24 => "image properties?",
            XFORM => "transforms",
            0x29 => "link strings?",
            0x2A => "default graphic style?",
            MASTERS => "master pages",
            LAYERS => "layers",
            _ => "?",
        }
    }
}

/// How much of a record layout is trusted for a version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Detail {
    /// Field offsets unknown: record is kept raw.
    Unknown,
    /// Only the fields believed common to all versions (type/bbox/id…).
    Minimal,
    /// Offsets carried over from a neighbouring version without a sample.
    Assumed,
    /// Documented by public sources but never checked against a sample.
    Documented,
    /// Checked byte-by-byte against a real file.
    Verified,
}

/// Field offsets for picture (bitmap/metafile) shapes.
#[derive(Debug, Clone, Copy)]
pub struct PictureFields {
    pub crop: usize,
    pub size: usize,
    pub data_seq: usize,
    pub link_id: usize,
}

/// Per-version record sizes and field layout switches.
#[derive(Debug, Clone)]
pub struct Schema {
    pub version: PmVersion,
    pub page: usize,
    pub shape: usize,
    pub text_block: usize,
    pub font: usize,
    pub char_run: usize,
    pub para_run: usize,
    pub colour: usize,
    pub style: usize,
    pub style_name_at: usize,
    pub xform: usize,
    pub frame: usize,
    pub line: usize,
    pub tab: usize,
    pub settings: usize,
    pub master: usize,
    pub layer: usize,
    pub link: usize,
    pub points: usize,

    pub shape_detail: Detail,
    pub page_detail: Detail,
    pub settings_detail: Detail,
    pub char_detail: Detail,
    pub para_detail: Detail,
    pub colour_detail: Detail,
    /// Text-frame shape: offset of story id and frame id (PM5+).
    pub text_frame_ids: Option<(usize, usize)>,
    pub picture: PictureFields,
    /// Frame-record character count is u32 (PM6+) rather than u16.
    pub frame_count_u32: bool,
    /// Line-record field base: PM3 +4, PM4+ +6.
    pub line_fields_at: usize,
    /// Horizontal scale offset in character runs.
    pub hscale_at: usize,
    /// Rule-above / rule-below offsets in paragraph runs (18-byte blocks).
    pub para_rules: Option<(usize, usize)>,
}

const PICTURE_PM5: PictureFields = PictureFields {
    crop: 0x20,
    size: 0x2C,
    data_seq: 0x30,
    link_id: 0x34,
};

/// PM 6.5 / 7.0: verified on `shapes.pmd` (see crate docs for the details).
const PM65: Schema = Schema {
    version: PmVersion::Pm65,
    page: 472,
    shape: 258,
    text_block: 36,
    font: 94,
    char_run: 30,
    para_run: 80,
    colour: 210,
    style: 334,
    style_name_at: 276,
    xform: 26,
    frame: 24,
    line: 16,
    tab: 164,
    settings: 2496,
    master: 508,
    layer: 46,
    link: 332,
    points: 4,
    shape_detail: Detail::Verified,
    page_detail: Detail::Verified,
    settings_detail: Detail::Verified,
    char_detail: Detail::Verified,
    para_detail: Detail::Verified,
    colour_detail: Detail::Verified,
    text_frame_ids: Some((0x20, 0x24)),
    picture: PICTURE_PM5,
    frame_count_u32: true,
    line_fields_at: 6,
    hscale_at: 12,
    para_rules: Some((0x2C, 0x3E)),
};

pub fn schema_for(v: PmVersion) -> Schema {
    match v {
        PmVersion::Pm65 => PM65,
        // Same container and sizes as 6.5 except the 136-byte shape record.
        PmVersion::Pm6 => Schema {
            version: v,
            shape: 136,
            shape_detail: Detail::Assumed,
            page_detail: Detail::Assumed,
            settings_detail: Detail::Assumed,
            char_detail: Detail::Assumed,
            para_detail: Detail::Assumed,
            colour_detail: Detail::Assumed,
            ..PM65
        },
        // Sizes from the Old File Viewer notes (oletoy disagrees on page,
        // colour and paragraph sizes; see README).
        PmVersion::Pm5 => Schema {
            version: v,
            page: 290,
            shape: 78,
            para_run: 76,
            colour: 86,
            link: 180,
            shape_detail: Detail::Assumed,
            page_detail: Detail::Minimal,
            settings_detail: Detail::Assumed,
            char_detail: Detail::Minimal,
            para_detail: Detail::Minimal,
            colour_detail: Detail::Minimal,
            frame_count_u32: false,
            hscale_at: 14,
            para_rules: None,
            ..PM65
        },
        PmVersion::Pm4 | PmVersion::Pm3 => Schema {
            version: v,
            page: 286,
            shape: 58,
            text_block: 34,
            font: 144,
            char_run: 26,
            para_run: 70,
            colour: 64,
            style: 320,
            style_name_at: 262,
            link: 174,
            shape_detail: Detail::Minimal,
            page_detail: Detail::Minimal,
            settings_detail: Detail::Assumed,
            char_detail: Detail::Minimal,
            para_detail: Detail::Minimal,
            colour_detail: Detail::Minimal,
            text_frame_ids: None,
            picture: PictureFields {
                crop: 26,
                size: 38,
                data_seq: 42,
                link_id: 46,
            },
            frame_count_u32: false,
            hscale_at: 14,
            para_rules: None,
            ..PM65
        },
    }
}

impl Schema {
    /// Element size of a record type in this version, if known.
    pub fn size_of(&self, t: u8) -> Option<usize> {
        use rt::*;
        Some(match t {
            PAGE => self.page,
            LINES => self.line,
            PARA_RUNS => self.para_run,
            TABS => self.tab,
            LINK => self.link,
            POINTS => self.points,
            FONTS => self.font,
            STYLES => self.style,
            COLOURS => self.colour,
            SETTINGS => self.settings,
            SHAPES => self.shape,
            TEXT_BLOCK => self.text_block,
            FRAMES => self.frame,
            CHAR_RUNS => self.char_run,
            XFORM => self.xform,
            MASTERS => self.master,
            LAYERS => self.layer,
            t if BYTE_ARRAYS.contains(&t) => 1,
            _ => return None,
        })
    }
}

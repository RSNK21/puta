//! Fonts (0x13), colours (0x15) and link records (0x10).

use super::{Detail, Schema};
use crate::bytes::Rd;
use crate::model::ColourModel;

pub fn font_name(r: Rd) -> Vec<u8> {
    r.cstr(0, r.b.len()).to_vec()
}

#[derive(Debug, Clone)]
pub struct RawColour {
    pub name: Vec<u8>,
    pub model: ColourModel,
    pub rgb: [u8; 3],
    pub cmyk: Option<[f64; 4]>,
    pub process: bool,
    pub overprint: bool,
}

/// CMYK (0–1) → display RGB, as libpagemaker does (no ICC).
pub fn cmyk_to_rgb(c: [f64; 4]) -> [u8; 3] {
    let ch = |x: f64| (255.0 * (1.0 - (x + c[3]).min(1.0))).round() as u8;
    [ch(c[0]), ch(c[1]), ch(c[2])]
}

pub fn colour(r: Rd, s: &Schema) -> RawColour {
    let name = r.cstr(0, 0x20).to_vec();
    if s.colour_detail < Detail::Assumed {
        return RawColour {
            name,
            model: ColourModel::Unknown(0),
            rgb: [0, 0, 0],
            cmyk: None,
            process: false,
            overprint: false,
        };
    }
    let model_code = r.u8(0x22);
    let cmyk = || {
        let c = |i: usize| f64::from(r.u16(0x26 + i * 2)) / 65535.0;
        [c(0), c(1), c(2), c(3)]
    };
    let (model, rgb, cmyk) = match model_code {
        0x18 => (ColourModel::Rgb, [r.u8(0x26), r.u8(0x27), r.u8(0x28)], None),
        0x08 | 0x10 => {
            let c = cmyk();
            let m = if model_code == 0x08 {
                ColourModel::Cmyk
            } else {
                ColourModel::Hls
            };
            (m, cmyk_to_rgb(c), Some(c))
        }
        o => (ColourModel::Unknown(o), [0, 0, 0], None),
    };
    RawColour {
        name,
        model,
        rgb,
        cmyk,
        process: r.u8(0x21) & 1 != 0,
        overprint: r.u8(0x20) & 0x80 != 0,
    }
}

/// Link record: path at +16, link id = trailing u32 (PM4/PM5 documented;
/// PM6+ assumed).
pub fn link(r: Rd) -> (u32, Vec<u8>) {
    (r.last_u32(), r.cstr(16, 144).to_vec())
}

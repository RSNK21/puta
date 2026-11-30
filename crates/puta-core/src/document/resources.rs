//! Publication-level resources: colours, fonts, layers, embedded assets,
//! preferences and metadata.

use serde::{Deserialize, Serialize};

use super::ids::{ColorId, FontId, ImageId, LayerId};
use super::text::{CharFormat, ParaFormat};
use crate::units::Unit;

/// Colour components.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ColorValue {
    /// Process or spot colour in CMYK, components 0–1.
    Cmyk {
        /// Cyan.
        c: f64,
        /// Magenta.
        m: f64,
        /// Yellow.
        y: f64,
        /// Black.
        k: f64,
    },
    /// RGB, components 0–1.
    Rgb {
        /// Red.
        r: f64,
        /// Green.
        g: f64,
        /// Blue.
        b: f64,
    },
    /// HLS as used by PageMaker's colour picker; hue in degrees, others 0–1.
    Hls {
        /// Hue.
        h: f64,
        /// Lightness.
        l: f64,
        /// Saturation.
        s: f64,
    },
    /// CIE L*a*b*.
    Lab {
        /// Lightness 0–100.
        l: f64,
        /// a* axis.
        a: f64,
        /// b* axis.
        b: f64,
    },
}

impl ColorValue {
    /// Approximate sRGB components (0–1) for screen display.
    pub fn to_rgb(&self) -> [f64; 3] {
        match *self {
            ColorValue::Rgb { r, g, b } => [r, g, b],
            ColorValue::Cmyk { c, m, y, k } => [
                (1.0 - c) * (1.0 - k),
                (1.0 - m) * (1.0 - k),
                (1.0 - y) * (1.0 - k),
            ],
            ColorValue::Hls { h, l, s } => {
                let q = if l < 0.5 {
                    l * (1.0 + s)
                } else {
                    l + s - l * s
                };
                let p = 2.0 * l - q;
                let f = |t: f64| {
                    let t = t.rem_euclid(1.0);
                    if t < 1.0 / 6.0 {
                        p + (q - p) * 6.0 * t
                    } else if t < 0.5 {
                        q
                    } else if t < 2.0 / 3.0 {
                        p + (q - p) * (2.0 / 3.0 - t) * 6.0
                    } else {
                        p
                    }
                };
                let h = h / 360.0;
                [f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0)]
            }
            ColorValue::Lab { l, .. } => [l / 100.0; 3],
        }
    }
}

/// What kind of swatch a colour is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum ColorKind {
    /// Separated into process inks.
    #[default]
    Process,
    /// Printed on its own plate.
    Spot,
    /// A percentage tint of another colour.
    Tint {
        /// Base colour.
        base: ColorId,
        /// Tint percentage 0–100.
        percent: f64,
    },
    /// The built-in "None" (transparent).
    None,
    /// Prints on every plate.
    Registration,
    /// The paper colour.
    Paper,
}

/// A named colour swatch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Color {
    /// Id.
    pub id: ColorId,
    /// Swatch name.
    pub name: String,
    /// Process, spot, tint or built-in.
    pub kind: ColorKind,
    /// Components (for tints, the resolved value at the tint).
    pub value: ColorValue,
    /// Overprint rather than knock out.
    pub overprint: bool,
    /// Library or source name when imported from a colour library.
    #[serde(default)]
    pub library: Option<String>,
}

impl Color {
    /// Built-in None colour id.
    pub const NONE: ColorId = ColorId(0);
    /// Built-in Registration colour id.
    pub const REGISTRATION: ColorId = ColorId(1);
    /// Built-in Paper colour id.
    pub const PAPER: ColorId = ColorId(2);
    /// Built-in Black colour id.
    pub const BLACK: ColorId = ColorId(3);

    /// The four built-in colours in PageMaker's index order.
    pub fn builtins() -> Vec<Color> {
        let mk = |id, name: &str, kind, value| Color {
            id,
            name: name.into(),
            kind,
            value,
            overprint: false,
            library: None,
        };
        let cmyk = |c, m, y, k| ColorValue::Cmyk { c, m, y, k };
        vec![
            mk(
                Self::NONE,
                "None",
                ColorKind::None,
                cmyk(0.0, 0.0, 0.0, 0.0),
            ),
            mk(
                Self::REGISTRATION,
                "Registration",
                ColorKind::Registration,
                cmyk(1.0, 1.0, 1.0, 1.0),
            ),
            mk(
                Self::PAPER,
                "Paper",
                ColorKind::Paper,
                cmyk(0.0, 0.0, 0.0, 0.0),
            ),
            mk(
                Self::BLACK,
                "Black",
                ColorKind::Process,
                cmyk(0.0, 0.0, 0.0, 1.0),
            ),
        ]
    }
}

/// A font used by the publication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontDef {
    /// Id.
    pub id: FontId,
    /// Family name, e.g. `Noto Serif Devanagari`.
    pub family: String,
    /// Style name, e.g. `Regular`, `Bold Italic`.
    pub style: String,
    /// PostScript name when known.
    #[serde(default)]
    pub postscript_name: Option<String>,
    /// Legacy 8-bit encoding tag (e.g. `shree-dev-0714`, `krutidev`) for
    /// non-Unicode Indic fonts; `None` for Unicode fonts.
    #[serde(default)]
    pub legacy_encoding: Option<String>,
    /// File name under `fonts/` in the `.puta` package when embedded.
    #[serde(default)]
    pub embedded_file: Option<String>,
}

/// A drawing layer. Items reference layers by id; list order is bottom to top.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    /// Id.
    pub id: LayerId,
    /// Name.
    pub name: String,
    /// Shown on screen and printed.
    pub visible: bool,
    /// Items cannot be selected.
    pub locked: bool,
    /// Selection highlight colour as sRGB.
    pub color: [u8; 3],
}

/// An image embedded in the publication package (`images/<id>`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageAsset {
    /// Id; also the file name inside `images/`.
    pub id: ImageId,
    /// Original file name or link path.
    pub name: String,
    /// MIME type, e.g. `image/tiff`.
    pub media_type: String,
    /// Raw bytes; stored outside `publication.json`.
    #[serde(skip)]
    pub data: Vec<u8>,
}

/// A font file embedded in the publication package (`fonts/<file_name>`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontAsset {
    /// Plain file name (no directories).
    pub file_name: String,
    /// Raw bytes; stored outside `publication.json`.
    #[serde(skip)]
    pub data: Vec<u8>,
}

/// Application and typing preferences saved with the publication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// Measurement system for dialogs and horizontal ruler.
    pub units: Unit,
    /// Vertical ruler unit.
    pub vertical_ruler: Unit,
    /// Custom vertical ruler increment in points (usually the body leading).
    pub vertical_ruler_custom_pt: Option<f64>,
    /// Flow placed text onto new pages automatically.
    pub autoflow: bool,
    /// Convert straight quotes to typographer's quotes while typing.
    pub typographers_quotes: bool,
    /// Default hyphenation/spelling language (BCP 47).
    pub hyphenation_language: String,
    /// Snap to guides.
    pub snap_to_guides: bool,
    /// Snap to rulers.
    pub snap_to_rulers: bool,
    /// Draw guides in front of items.
    pub guides_in_front: bool,
    /// Greek text smaller than this many screen pixels.
    pub greek_below_px: f64,
    /// Highlight loose/tight lines.
    pub show_loose_tight_lines: bool,
    /// Highlight keeps violations.
    pub show_keeps_violations: bool,
    /// Superscript/subscript size as percent of the font size.
    pub superscript_size_pct: f64,
    /// Superscript baseline shift as percent of the font size.
    pub superscript_position_pct: f64,
    /// Subscript baseline shift as percent of the font size.
    pub subscript_position_pct: f64,
    /// Small caps size as percent of the font size.
    pub small_caps_size_pct: f64,
    /// Root paragraph format every style cascades from.
    pub default_para: ParaFormat,
    /// Root character format every style cascades from.
    pub default_char: CharFormat,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            units: Unit::Inches,
            vertical_ruler: Unit::Inches,
            vertical_ruler_custom_pt: None,
            autoflow: false,
            typographers_quotes: true,
            hyphenation_language: "en-US".into(),
            snap_to_guides: true,
            snap_to_rulers: false,
            guides_in_front: true,
            greek_below_px: 9.0,
            show_loose_tight_lines: false,
            show_keeps_violations: false,
            superscript_size_pct: 58.3,
            superscript_position_pct: 33.3,
            subscript_position_pct: 33.3,
            small_caps_size_pct: 70.0,
            default_para: ParaFormat::default(),
            default_char: CharFormat::default(),
        }
    }
}

/// Descriptive metadata.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Metadata {
    /// Author.
    pub author: String,
    /// Subject / description.
    pub subject: String,
    /// Keywords.
    pub keywords: Vec<String>,
    /// Creation time, ISO 8601.
    pub created: Option<String>,
    /// Last modification time, ISO 8601.
    pub modified: Option<String>,
    /// Format the publication was imported from, e.g. `PageMaker`, `IDML`, `DOCX`.
    pub source_format: Option<String>,
    /// Version of the source format, e.g. `6.5`.
    pub source_version: Option<String>,
    /// Original file name.
    pub source_file: Option<String>,
    /// Importer warnings worth keeping with the document.
    pub import_warnings: Vec<String>,
}

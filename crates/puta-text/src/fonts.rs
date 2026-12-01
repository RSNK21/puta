//! Font discovery, fallback and metrics on top of `fontdb`.
//!
//! Face bytes are loaded once and kept in an `Arc`; `ttf-parser`/`rustybuzz`
//! faces are re-parsed per use (parsing only reads the table directory).

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};

use unicode_script::Script;

use crate::error::TextError;

/// Identifies a loaded font face (a face inside a font file).
pub type FaceId = fontdb::ID;

/// Requested font: family, CSS-style weight and slant.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FontRequest {
    /// Family name, e.g. `Noto Sans Kannada`.
    pub family: String,
    /// Weight, 100–900 (400 regular, 700 bold).
    pub weight: u16,
    /// Italic or oblique.
    pub italic: bool,
}

impl FontRequest {
    /// Regular face of `family`.
    pub fn new(family: impl Into<String>) -> Self {
        Self {
            family: family.into(),
            weight: 400,
            italic: false,
        }
    }
}

/// A face chosen for some text, with the styling the face itself lacks and the
/// renderer has to synthesise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResolvedFont {
    /// Face.
    pub face: FaceId,
    /// Bold was requested but the face is not bold: embolden when painting.
    pub synthetic_bold: bool,
    /// Italic was requested but the face is upright: slant when painting.
    pub synthetic_italic: bool,
}

/// Vertical metrics of a face at a given size, in points (all positive
/// distances; `descent` is below the baseline).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontMetrics {
    /// Size the metrics were scaled to.
    pub size: f64,
    /// Ascender above the baseline.
    pub ascent: f64,
    /// Descender below the baseline.
    pub descent: f64,
    /// Line gap.
    pub line_gap: f64,
    /// Capital height.
    pub cap_height: f64,
    /// x-height.
    pub x_height: f64,
    /// Underline position (negative = below the baseline, font convention).
    pub underline_position: f64,
    /// Underline thickness.
    pub underline_thickness: f64,
}

/// One outline drawing command, in points, y down, relative to the glyph
/// origin on the baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathCommand {
    /// Start a contour.
    MoveTo(f64, f64),
    /// Straight segment.
    LineTo(f64, f64),
    /// Quadratic Bézier (control, end).
    QuadTo(f64, f64, f64, f64),
    /// Cubic Bézier (control 1, control 2, end).
    CurveTo(f64, f64, f64, f64, f64, f64),
    /// Close the contour.
    Close,
}

/// Loaded bytes and cached facts about one face.
#[derive(Debug)]
pub struct FaceData {
    /// Id.
    pub id: FaceId,
    /// Whole font file.
    pub data: Arc<Vec<u8>>,
    /// Face index inside a collection.
    pub index: u32,
    /// Family name.
    pub family: String,
    /// PostScript name.
    pub postscript_name: String,
    /// Weight (100–900).
    pub weight: u16,
    /// Italic or oblique.
    pub italic: bool,
    /// Design units per em.
    pub units_per_em: f64,
    ascender: f64,
    descender: f64,
    line_gap: f64,
    cap_height: f64,
    x_height: f64,
    underline: (f64, f64),
    /// Sorted, merged inclusive code point ranges mapped by the cmap.
    coverage: Vec<(u32, u32)>,
}

impl FaceData {
    /// Parses the face for `ttf-parser` queries.
    pub fn ttf(&self) -> Option<ttf_parser::Face<'_>> {
        ttf_parser::Face::parse(&self.data, self.index).ok()
    }

    /// Parses the face for shaping.
    pub fn shaper(&self) -> Option<rustybuzz::Face<'_>> {
        rustybuzz::Face::from_slice(&self.data, self.index)
    }

    /// Whether the cmap maps `c`.
    pub fn covers(&self, c: char) -> bool {
        let c = c as u32;
        self.coverage
            .binary_search_by(|&(lo, hi)| {
                if hi < c {
                    std::cmp::Ordering::Less
                } else if lo > c {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .is_ok()
    }

    /// Whether every visible character of `text` is mapped (default
    /// ignorables and layout controls are not required).
    pub fn covers_str(&self, text: &str) -> bool {
        text.chars().all(|c| is_ignorable(c) || self.covers(c))
    }

    /// Points per font unit at `size`.
    pub fn scale(&self, size: f64) -> f64 {
        size / self.units_per_em
    }

    /// Metrics at `size` points.
    pub fn metrics(&self, size: f64) -> FontMetrics {
        let s = self.scale(size);
        FontMetrics {
            size,
            ascent: self.ascender * s,
            descent: self.descender * s,
            line_gap: self.line_gap * s,
            cap_height: self.cap_height * s,
            x_height: self.x_height * s,
            underline_position: self.underline.0 * s,
            underline_thickness: self.underline.1 * s,
        }
    }

    /// Horizontal advance of a glyph at `size`.
    pub fn glyph_advance(&self, glyph: u16, size: f64) -> f64 {
        self.ttf()
            .and_then(|f| f.glyph_hor_advance(ttf_parser::GlyphId(glyph)))
            .map_or(0.0, |a| a as f64 * self.scale(size))
    }

    /// Outline of a glyph at `size` in points, y down. `None` for empty
    /// glyphs (spaces) or unparsable faces.
    pub fn glyph_outline(&self, glyph: u16, size: f64) -> Option<Vec<PathCommand>> {
        let face = self.ttf()?;
        let mut b = OutlineSink {
            s: self.scale(size),
            cmds: Vec::new(),
        };
        face.outline_glyph(ttf_parser::GlyphId(glyph), &mut b)?;
        Some(b.cmds)
    }

    fn load(
        id: FaceId,
        data: Arc<Vec<u8>>,
        index: u32,
        info: &fontdb::FaceInfo,
    ) -> Result<Self, TextError> {
        let face = ttf_parser::Face::parse(&data, index)
            .map_err(|_| TextError::BadFace(info.post_script_name.clone()))?;
        let upem = face.units_per_em().max(1) as f64;
        let asc = face.ascender() as f64;
        let mut ranges: Vec<(u32, u32)> = Vec::new();
        if let Some(cmap) = face.tables().cmap {
            let mut cps: Vec<u32> = Vec::new();
            for st in cmap.subtables {
                if st.is_unicode() {
                    st.codepoints(|c| {
                        if st.glyph_index(c).is_some_and(|g| g.0 != 0) {
                            cps.push(c)
                        }
                    });
                }
            }
            cps.sort_unstable();
            cps.dedup();
            for c in cps {
                match ranges.last_mut() {
                    Some((_, hi)) if *hi + 1 == c => *hi = c,
                    _ => ranges.push((c, c)),
                }
            }
        }
        let ul = face
            .underline_metrics()
            .map_or((-0.1 * upem, 0.05 * upem), |m| {
                (m.position as f64, m.thickness as f64)
            });
        let out = Self {
            id,
            index,
            family: info
                .families
                .first()
                .map(|f| f.0.clone())
                .unwrap_or_default(),
            postscript_name: info.post_script_name.clone(),
            weight: info.weight.0,
            italic: info.style != fontdb::Style::Normal,
            units_per_em: upem,
            ascender: asc,
            descender: -(face.descender() as f64),
            line_gap: face.line_gap() as f64,
            cap_height: face.capital_height().map_or(asc * 0.7, |v| v as f64),
            x_height: face.x_height().map_or(asc * 0.5, |v| v as f64),
            underline: ul,
            coverage: ranges,
            data: Arc::clone(&data),
        };
        Ok(out)
    }
}

struct OutlineSink {
    s: f64,
    cmds: Vec<PathCommand>,
}

impl ttf_parser::OutlineBuilder for OutlineSink {
    fn move_to(&mut self, x: f32, y: f32) {
        self.cmds
            .push(PathCommand::MoveTo(x as f64 * self.s, -(y as f64) * self.s));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.cmds
            .push(PathCommand::LineTo(x as f64 * self.s, -(y as f64) * self.s));
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let s = self.s;
        self.cmds.push(PathCommand::QuadTo(
            x1 as f64 * s,
            -(y1 as f64) * s,
            x as f64 * s,
            -(y as f64) * s,
        ));
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let s = self.s;
        self.cmds.push(PathCommand::CurveTo(
            x1 as f64 * s,
            -(y1 as f64) * s,
            x2 as f64 * s,
            -(y2 as f64) * s,
            x as f64 * s,
            -(y as f64) * s,
        ));
    }
    fn close(&mut self) {
        self.cmds.push(PathCommand::Close);
    }
}

/// Characters that need no glyph of their own for coverage purposes.
pub(crate) fn is_ignorable(c: char) -> bool {
    matches!(
        c,
        '\u{200B}'..='\u{200F}'
            | '\u{00AD}'
            | '\u{2060}'..='\u{2064}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFFC}'
            | '\u{2028}'
            | '\u{2029}'
    ) || c.is_control()
}

/// Built-in per-script fallback family chains (tried in order).
fn default_fallbacks() -> HashMap<Script, Vec<String>> {
    let v = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    HashMap::from([
        (
            Script::Kannada,
            v(&[
                "Noto Sans Kannada",
                "Noto Serif Kannada",
                "Noto Sans Kannada UI",
                "Tunga",
                "Nirmala UI",
                "Lohit Kannada",
                "Kedage",
            ]),
        ),
        (
            Script::Telugu,
            v(&[
                "Noto Sans Telugu",
                "Noto Serif Telugu",
                "Noto Sans Telugu UI",
                "Gautami",
                "Nirmala UI",
                "Lohit Telugu",
                "Pothana2000",
            ]),
        ),
        (
            Script::Devanagari,
            v(&[
                "Noto Sans Devanagari",
                "Noto Serif Devanagari",
                "Noto Sans Devanagari UI",
                "Mangal",
                "Nirmala UI",
                "Lohit Devanagari",
                "Kohinoor Devanagari",
            ]),
        ),
        (
            Script::Tamil,
            v(&[
                "Noto Sans Tamil",
                "Noto Serif Tamil",
                "Noto Sans Tamil UI",
                "Latha",
                "Nirmala UI",
                "Lohit Tamil",
            ]),
        ),
        (
            Script::Latin,
            v(&[
                "Noto Sans",
                "Noto Serif",
                "DejaVu Sans",
                "Liberation Sans",
                "Arial",
                "Helvetica",
            ]),
        ),
    ])
}

/// Font database with face cache and script fallback.
pub struct FontSystem {
    db: fontdb::Database,
    faces: RwLock<HashMap<FaceId, Arc<FaceData>>>,
    fallbacks: HashMap<Script, Vec<String>>,
    /// `None` cached means "no face covers this".
    any_cover: RwLock<HashMap<char, Option<FaceId>>>,
    /// Family used when a requested family is missing.
    pub default_family: String,
}

impl std::fmt::Debug for FontSystem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontSystem")
            .field("faces", &self.db.len())
            .field("default_family", &self.default_family)
            .finish()
    }
}

impl Default for FontSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl FontSystem {
    /// An empty font system (no system fonts); load fonts explicitly.
    pub fn new() -> Self {
        Self {
            db: fontdb::Database::new(),
            faces: RwLock::new(HashMap::new()),
            fallbacks: default_fallbacks(),
            any_cover: RwLock::new(HashMap::new()),
            default_family: "Noto Sans".into(),
        }
    }

    /// A font system with the installed system fonts loaded.
    pub fn with_system_fonts() -> Self {
        let mut s = Self::new();
        s.load_system_fonts();
        s
    }

    /// Loads installed system fonts.
    pub fn load_system_fonts(&mut self) {
        self.db.load_system_fonts();
        self.invalidate();
    }

    /// Loads every font file under `dir` (recursively).
    pub fn load_fonts_dir(&mut self, dir: impl AsRef<Path>) {
        self.db.load_fonts_dir(dir);
        self.invalidate();
    }

    /// Loads one font file and returns the ids of its faces.
    pub fn load_font_file(&mut self, path: impl AsRef<Path>) -> Result<Vec<FaceId>, TextError> {
        let data = std::fs::read(path.as_ref())?;
        let ids = self.load_font_data(data);
        if ids.is_empty() {
            return Err(TextError::BadFace(path.as_ref().display().to_string()));
        }
        Ok(ids)
    }

    /// Loads a font from memory (e.g. embedded in a `.puta` package).
    pub fn load_font_data(&mut self, data: Vec<u8>) -> Vec<FaceId> {
        let ids = self
            .db
            .load_font_source(fontdb::Source::Binary(Arc::new(data)));
        self.invalidate();
        ids.to_vec()
    }

    fn invalidate(&mut self) {
        if let Ok(mut m) = self.any_cover.write() {
            m.clear();
        }
    }

    /// Replaces the fallback family chain for a script.
    pub fn set_fallback_families(&mut self, script: Script, families: Vec<String>) {
        self.fallbacks.insert(script, families);
        self.invalidate();
    }

    /// Fallback family chain for a script.
    pub fn fallback_families(&self, script: Script) -> &[String] {
        self.fallbacks.get(&script).map_or(&[], |v| v.as_slice())
    }

    /// Underlying database.
    pub fn db(&self) -> &fontdb::Database {
        &self.db
    }

    /// All loaded faces' family names (deduplicated, sorted).
    pub fn families(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .db
            .faces()
            .filter_map(|f| f.families.first().map(|n| n.0.clone()))
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// Best face of `family` for weight/slant, matching the family name
    /// case-insensitively or the PostScript name.
    pub fn query(&self, family: &str, weight: u16, italic: bool) -> Option<FaceId> {
        let style = if italic {
            fontdb::Style::Italic
        } else {
            fontdb::Style::Normal
        };
        let q = |name: &str| {
            self.db.query(&fontdb::Query {
                families: &[fontdb::Family::Name(name)],
                weight: fontdb::Weight(weight),
                stretch: fontdb::Stretch::Normal,
                style,
            })
        };
        if let Some(id) = q(family) {
            return Some(id);
        }
        // Case-insensitive family / PostScript name match.
        let lower = family.to_lowercase();
        let found = self.db.faces().find(|f| {
            f.families.iter().any(|(n, _)| n.to_lowercase() == lower)
                || f.post_script_name.to_lowercase() == lower
        })?;
        let fam = found.families.first().map(|f| f.0.clone())?;
        q(&fam).or(Some(found.id))
    }

    /// Resolves a request to a face (falling back to the default family and
    /// then any face), recording synthetic styling.
    pub fn resolve(&self, req: &FontRequest) -> Option<ResolvedFont> {
        let id = self
            .query(&req.family, req.weight, req.italic)
            .or_else(|| self.query(&self.default_family, req.weight, req.italic))
            .or_else(|| self.db.faces().next().map(|f| f.id))?;
        Some(self.resolved(id, req))
    }

    fn resolved(&self, id: FaceId, req: &FontRequest) -> ResolvedFont {
        let (w, it) = self.db.face(id).map_or((400, false), |f| {
            (f.weight.0, f.style != fontdb::Style::Normal)
        });
        ResolvedFont {
            face: id,
            synthetic_bold: req.weight >= 600 && w < 600,
            synthetic_italic: req.italic && !it,
        }
    }

    /// Face data (bytes + cached metrics), loading it on first use.
    pub fn face(&self, id: FaceId) -> Result<Arc<FaceData>, TextError> {
        if let Some(f) = self.faces.read().ok().and_then(|m| m.get(&id).cloned()) {
            return Ok(f);
        }
        let info = self.db.face(id).ok_or(TextError::UnknownFace)?;
        let bytes = self
            .db
            .with_face_data(id, |d, _| d.to_vec())
            .ok_or(TextError::UnknownFace)?;
        // Faces of one collection file share bytes.
        let shared = self.faces.read().ok().and_then(|m| {
            m.values()
                .find(|f| f.data.len() == bytes.len() && *f.data == bytes)
                .map(|f| Arc::clone(&f.data))
        });
        let data = shared.unwrap_or_else(|| Arc::new(bytes));
        let fd = Arc::new(FaceData::load(id, data, info.index, info)?);
        if let Ok(mut m) = self.faces.write() {
            m.insert(id, Arc::clone(&fd));
        }
        Ok(fd)
    }

    /// Font file bytes and face index, for embedding by a renderer.
    pub fn face_bytes(&self, id: FaceId) -> Result<(Arc<Vec<u8>>, u32), TextError> {
        let f = self.face(id)?;
        Ok((Arc::clone(&f.data), f.index))
    }

    /// Metrics of a face at `size` points.
    pub fn metrics(&self, id: FaceId, size: f64) -> Result<FontMetrics, TextError> {
        Ok(self.face(id)?.metrics(size))
    }

    /// Glyph outline in points, y down.
    pub fn glyph_outline(&self, id: FaceId, glyph: u16, size: f64) -> Option<Vec<PathCommand>> {
        self.face(id).ok()?.glyph_outline(glyph, size)
    }

    /// Picks a face for one cluster: the requested face when it covers the
    /// text, else the script's fallback chain, else any face with coverage,
    /// else the requested face (rendering `.notdef`).
    pub fn face_for_cluster(
        &self,
        preferred: ResolvedFont,
        req: &FontRequest,
        cluster: &str,
        script: Script,
    ) -> ResolvedFont {
        if self
            .face(preferred.face)
            .is_ok_and(|f| f.covers_str(cluster))
        {
            return preferred;
        }
        for fam in self.fallback_families(script) {
            if let Some(id) = self.query(fam, req.weight, req.italic) {
                if self.face(id).is_ok_and(|f| f.covers_str(cluster)) {
                    return self.resolved(id, req);
                }
            }
        }
        let Some(key) = cluster.chars().find(|c| !is_ignorable(*c)) else {
            return preferred;
        };
        let cached = self
            .any_cover
            .read()
            .ok()
            .and_then(|m| m.get(&key).copied());
        let found = match cached {
            Some(v) => v,
            None => {
                // Probe cmaps without caching every system face's bytes.
                let v = self.db.faces().map(|f| f.id).find(|&id| {
                    self.db
                        .with_face_data(id, |d, i| {
                            ttf_parser::Face::parse(d, i).is_ok_and(|f| {
                                cluster.chars().all(|c| {
                                    is_ignorable(c) || f.glyph_index(c).is_some_and(|g| g.0 != 0)
                                })
                            })
                        })
                        .unwrap_or(false)
                });
                if let Ok(mut m) = self.any_cover.write() {
                    m.insert(key, v);
                }
                v
            }
        };
        found.map_or(preferred, |id| self.resolved(id, req))
    }
}

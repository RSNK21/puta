//! InDesign (IDML / INDD / INX) <-> Publication.
//!
//! IDML import maps spreads to pages (items are re-based to page-local
//! coordinates), master spreads to master pages, layers, guides, swatches,
//! paragraph/character styles and stories with their formatting runs.
//! IDML export writes one single-page spread per publication page plus master
//! spreads, text frames with threading, shapes, styles, swatches and stories.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use puta_core::document as d;
use puta_core::Publication;
use puta_indesign::idml::builder::{
    DOM_VERSION, NORMAL_PARAGRAPH_STYLE, NO_CHARACTER_STYLE, NO_PARAGRAPH_STYLE, PACKAGING_NS,
};
use puta_indesign::idml::model as m;
use puta_indesign::xml::DEFAULT_DECL;
use puta_indesign::IdmlDocument;

use crate::error::Result;

const EPS: f64 = 1e-6;

// ---------------------------------------------------------------------------
// Public API

/// Maps an IDML document to a publication.
pub fn idml_to_publication(doc: &IdmlDocument) -> Result<Publication> {
    let mut imp = Importer::new(doc);
    imp.import_layers();
    imp.import_colors();
    imp.import_styles();
    imp.import_stories();
    imp.import_masters();
    imp.import_spreads();
    imp.thread_frames()?;
    imp.finish()
}

/// Builds an IDML document from a publication.
pub fn publication_to_idml(publication: &Publication) -> Result<IdmlDocument> {
    publication.validate()?;
    let mut doc = IdmlDocument::new_blank(
        publication.setup.width_pt,
        publication.setup.height_pt,
        publication.pages.len().max(1),
    );
    let mut ex = Exporter::new(publication);
    ex.export_colors(&mut doc);
    ex.export_layers(&mut doc);
    ex.export_styles(&mut doc);
    ex.export_stories(&mut doc);
    ex.export_masters(&mut doc);
    ex.export_pages(&mut doc);
    ex.export_preferences(&mut doc);
    Ok(doc)
}

/// Reads an `.idml` file.
pub fn read_idml(path: impl AsRef<Path>) -> Result<Publication> {
    let path = path.as_ref();
    let mut publication = idml_to_publication(&puta_indesign::read_idml(path)?)?;
    publication.metadata.source_file = file_name(path);
    Ok(publication)
}

/// Reads an `.indd`/`.indt` file. The file is converted to IDML when possible;
/// otherwise a skeleton publication (page size, page count, swatches and fonts
/// from the XMP metadata) is returned with the reason in
/// `metadata.import_warnings`.
pub fn read_indd(path: impl AsRef<Path>) -> Result<Publication> {
    let path = path.as_ref();
    let indd = puta_indesign::read_indd(path)?;
    let mut warnings: Vec<String> = indd.conversion_warnings.clone();
    let mut publication = match &indd.idml {
        Some(idml) => idml_to_publication(idml)?,
        None => {
            let p = skeleton_from_indd(&indd);
            warnings.push("INDD content could not be converted to IDML; only page setup, swatches and fonts were imported".into());
            if let Some(e) = &indd.conversion_error {
                warnings.push(format!("INDD conversion error: {e}"));
            }
            p.validate()?;
            p
        }
    };
    if indd.idml.is_some() {
        if let Some(e) = &indd.conversion_error {
            warnings.push(format!("INDD conversion error: {e}"));
        }
    }
    let md = &mut publication.metadata;
    md.source_format = Some(if indd.is_template { "INDT" } else { "INDD" }.into());
    md.source_version = Some(indd.header.version_string());
    md.source_file = file_name(path);
    if md.author.is_empty() {
        md.author = indd.metadata.creator.join(", ");
    }
    if md.created.is_none() {
        md.created = indd.metadata.create_date.clone();
    }
    if md.modified.is_none() {
        md.modified = indd.metadata.modify_date.clone();
    }
    if let Some(t) = &indd.metadata.title {
        if publication.title.is_empty() {
            publication.title = t.clone();
        }
    }
    for w in warnings {
        push_unique(&mut publication.metadata.import_warnings, w);
    }
    Ok(publication)
}

/// Reads an `.inx` file (best effort: story text only, one text block per
/// story on a single page).
pub fn read_inx(path: impl AsRef<Path>) -> Result<Publication> {
    let path = path.as_ref();
    let inx = puta_indesign::read_inx(path)?;
    let stories = inx.stories();
    let mut p = Publication::new(d::PageSetup::default());
    let page = p.add_page();
    let area = p.setup.margin_rect(1);
    let n = stories.len().max(1) as f64;
    let band = area.height / n;
    for (i, s) in stories.iter().enumerate() {
        let text = s.text.replace("\r\n", "\n").replace('\r', "\n");
        let story = p.add_story(text);
        if let (Some(st), Some(name)) = (p.story_mut(story), s.self_id.as_ref()) {
            st.name = Some(name.clone());
        }
        let bounds = d::Rect::new(area.x, area.y + band * i as f64, area.width, band);
        let item = d::Item::new(
            d::ItemId(0),
            Publication::DEFAULT_LAYER,
            d::ItemKind::TextBlock(d::TextBlock::new(story)),
            bounds,
        );
        p.add_item(page, item)?;
    }
    let md = &mut p.metadata;
    md.source_format = Some("INX".into());
    md.source_version = inx.dom_version.clone();
    md.source_file = file_name(path);
    md.import_warnings.push(
        "INX import is best effort: only story text was imported, laid out in equal bands on one page".into(),
    );
    p.validate()?;
    Ok(p)
}

/// Writes a publication as `.idml`.
pub fn write_idml(publication: &Publication, path: impl AsRef<Path>) -> Result<()> {
    puta_indesign::write_idml(&publication_to_idml(publication)?, path)?;
    Ok(())
}

fn file_name(path: &Path) -> Option<String> {
    path.file_name().map(|n| n.to_string_lossy().into_owned())
}

fn push_unique(v: &mut Vec<String>, s: String) {
    if !v.contains(&s) {
        v.push(s);
    }
}

fn unit_to_pt(unit: &str) -> f64 {
    match unit.to_ascii_lowercase().as_str() {
        "inches" | "inch" => 72.0,
        "millimeters" | "millimetres" => 72.0 / 25.4,
        "centimeters" | "centimetres" => 72.0 / 2.54,
        "picas" => 12.0,
        _ => 1.0,
    }
}

fn skeleton_from_indd(indd: &puta_indesign::IndesignDocument) -> Publication {
    let size = indd.page_size.or_else(|| {
        indd.metadata
            .max_page_size
            .as_ref()
            .map(|(w, h, u)| (w * unit_to_pt(u), h * unit_to_pt(u)))
    });
    let mut setup = d::PageSetup::default();
    if let Some((w, h)) = size.filter(|(w, h)| *w > 0.0 && *h > 0.0) {
        apply_page_size(&mut setup, w, h);
    }
    let mut p = Publication::new(setup);
    let count = indd
        .page_count
        .or_else(|| indd.metadata.page_count.map(|c| c as usize))
        .unwrap_or(1)
        .clamp(1, 10_000);
    for _ in 0..count {
        p.add_page();
    }
    for s in &indd.metadata.swatches {
        let v = &s.values;
        let value = match s.mode.as_deref().map(str::to_ascii_uppercase).as_deref() {
            Some("CMYK") if v.len() >= 4 => d::ColorValue::Cmyk {
                c: v[0] / 100.0,
                m: v[1] / 100.0,
                y: v[2] / 100.0,
                k: v[3] / 100.0,
            },
            Some("RGB") if v.len() >= 3 => d::ColorValue::Rgb {
                r: v[0] / 255.0,
                g: v[1] / 255.0,
                b: v[2] / 255.0,
            },
            Some("LAB") if v.len() >= 3 => d::ColorValue::Lab {
                l: v[0],
                a: v[1],
                b: v[2],
            },
            _ => continue,
        };
        let Some(name) = s.name.clone() else { continue };
        if p.colors.iter().any(|c| c.name == name) {
            continue;
        }
        let spot = s
            .swatch_type
            .as_deref()
            .is_some_and(|t| t.eq_ignore_ascii_case("SPOT"));
        p.add_color(d::Color {
            id: d::ColorId(0),
            name,
            kind: if spot {
                d::ColorKind::Spot
            } else {
                d::ColorKind::Process
            },
            value,
            overprint: false,
            library: None,
        });
    }
    for f in &indd.metadata.fonts {
        if let Some(family) = f.family.as_deref().or(f.name.as_deref()) {
            p.intern_font(family, f.face.as_deref().unwrap_or("Regular"));
        }
    }
    p
}

fn apply_page_size(setup: &mut d::PageSetup, w: f64, h: f64) {
    setup.width_pt = w;
    setup.height_pt = h;
    setup.orientation = if w > h {
        d::Orientation::Wide
    } else {
        d::Orientation::Tall
    };
    setup.page_size_id = puta_core::page_sizes::best_match(w, h, 1.0)
        .or_else(|| puta_core::page_sizes::best_match(h, w, 1.0))
        .map(|s| s.id.clone());
}

// ---------------------------------------------------------------------------
// Shared helpers

fn strip(s: &str) -> &str {
    m::strip_id_prefix(s)
}

fn extra_attr<'a>(extra: &'a [(String, String)], name: &str) -> Option<&'a str> {
    extra
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn is_root_style(id: &str) -> bool {
    id.ends_with("[No paragraph style]") || id.ends_with("[No character style]")
}

const LANGUAGES: &[(&str, &str)] = &[
    ("English: USA", "en-US"),
    ("English: UK", "en-GB"),
    ("English: Canadian", "en-CA"),
    ("English: Australian", "en-AU"),
    ("Hindi", "hi-IN"),
    ("Kannada", "kn-IN"),
    ("Marathi", "mr-IN"),
    ("Tamil", "ta-IN"),
    ("Telugu", "te-IN"),
    ("Malayalam", "ml-IN"),
    ("Gujarati", "gu-IN"),
    ("Bengali", "bn-IN"),
    ("Punjabi", "pa-IN"),
    ("Oriya", "or-IN"),
    ("Sanskrit", "sa-IN"),
    ("Nepali", "ne-NP"),
];

fn language_tag(name: &str) -> String {
    let n = strip(name);
    LANGUAGES
        .iter()
        .find(|(k, _)| *k == n)
        .map_or_else(|| n.to_string(), |(_, v)| (*v).to_string())
}

fn language_name(tag: &str) -> String {
    LANGUAGES
        .iter()
        .find(|(_, v)| *v == tag)
        .map_or_else(|| format!("$ID/{tag}"), |(k, _)| format!("$ID/{k}"))
}

/// `(bold, italic)` for plain Regular/Bold/Italic style names; `None` for
/// anything else (e.g. `Semibold Condensed`).
fn simple_font_style(style: &str) -> Option<(bool, bool)> {
    let (mut bold, mut italic) = (false, false);
    for tok in style.split_whitespace() {
        match tok.to_ascii_lowercase().as_str() {
            "regular" | "roman" | "normal" | "book" => {}
            "bold" => bold = true,
            "italic" | "oblique" => italic = true,
            _ => return None,
        }
    }
    Some((bold, italic))
}

fn alignment(s: &str) -> Option<d::Alignment> {
    Some(match s {
        "LeftAlign" | "ToBindingSide" => d::Alignment::Left,
        "CenterAlign" => d::Alignment::Center,
        "RightAlign" | "AwayFromBindingSide" => d::Alignment::Right,
        "LeftJustified" | "CenterJustified" | "RightJustified" => d::Alignment::Justify,
        "FullyJustified" => d::Alignment::ForceJustify,
        _ => return None,
    })
}

fn composer_in(c: &m::Composer) -> d::Composer {
    match c.kind {
        m::ComposerKind::WorldReadyParagraph | m::ComposerKind::WorldReadySingleLine => {
            d::Composer::WorldReady
        }
        m::ComposerKind::AdobeParagraph => d::Composer::Paragraph,
        m::ComposerKind::AdobeSingleLine => d::Composer::SingleLine,
        m::ComposerKind::Other(_) => d::Composer::Default,
    }
}

fn color_value_in(space: &str, v: &[f64]) -> Option<d::ColorValue> {
    match space.to_ascii_uppercase().as_str() {
        "CMYK" if v.len() >= 4 => Some(d::ColorValue::Cmyk {
            c: v[0] / 100.0,
            m: v[1] / 100.0,
            y: v[2] / 100.0,
            k: v[3] / 100.0,
        }),
        "RGB" if v.len() >= 3 => Some(d::ColorValue::Rgb {
            r: v[0] / 255.0,
            g: v[1] / 255.0,
            b: v[2] / 255.0,
        }),
        "LAB" if v.len() >= 3 => Some(d::ColorValue::Lab {
            l: v[0],
            a: v[1],
            b: v[2],
        }),
        _ => None,
    }
}

fn tint_value(base: &d::ColorValue, percent: f64) -> d::ColorValue {
    let t = (percent / 100.0).clamp(0.0, 1.0);
    match *base {
        d::ColorValue::Cmyk { c, m, y, k } => d::ColorValue::Cmyk {
            c: c * t,
            m: m * t,
            y: y * t,
            k: k * t,
        },
        d::ColorValue::Rgb { r, g, b } => d::ColorValue::Rgb {
            r: 1.0 - (1.0 - r) * t,
            g: 1.0 - (1.0 - g) * t,
            b: 1.0 - (1.0 - b) * t,
        },
        d::ColorValue::Lab { l, a, b } => d::ColorValue::Lab {
            l: 100.0 - (100.0 - l) * t,
            a: a * t,
            b: b * t,
        },
        d::ColorValue::Hls { h, l, s } => d::ColorValue::Hls {
            h,
            l: 1.0 - (1.0 - l) * t,
            s,
        },
    }
}

fn pt(t: &m::Transform, x: f64, y: f64) -> d::Point {
    let (a, b) = m::transform_point(t, x, y);
    d::Point::new(a, b)
}

/// Flattens a path into a polyline in the target space (Béziers sampled).
fn flatten(path: &m::GeometryPath, t: &m::Transform) -> Vec<d::Point> {
    let n = path.points.len();
    if n == 0 {
        return Vec::new();
    }
    let segs = if path.open { n - 1 } else { n };
    let mut out = Vec::new();
    for i in 0..segs {
        let (a, b) = (&path.points[i], &path.points[(i + 1) % n]);
        out.push(pt(t, a.anchor.0, a.anchor.1));
        if a.right != a.anchor || b.left != b.anchor {
            const STEPS: usize = 8;
            for s in 1..STEPS {
                let u = s as f64 / STEPS as f64;
                let v = 1.0 - u;
                let f = |p0: f64, p1: f64, p2: f64, p3: f64| {
                    v * v * v * p0 + 3.0 * v * v * u * p1 + 3.0 * v * u * u * p2 + u * u * u * p3
                };
                out.push(pt(
                    t,
                    f(a.anchor.0, a.right.0, b.left.0, b.anchor.0),
                    f(a.anchor.1, a.right.1, b.left.1, b.anchor.1),
                ));
            }
        }
    }
    if path.open {
        let last = &path.points[n - 1];
        out.push(pt(t, last.anchor.0, last.anchor.1));
    }
    out
}

fn is_axis_rect(pts: &[d::Point]) -> bool {
    pts.len() == 4
        && (0..4).all(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % 4]);
            (a.x - b.x).abs() < EPS || (a.y - b.y).abs() < EPS
        })
}

fn has_rotation(t: &m::Transform) -> bool {
    t[1].abs() > 1e-9 || t[2].abs() > 1e-9
}

fn shift(p: &mut d::Point, dx: f64, dy: f64) {
    p.x += dx;
    p.y += dy;
}

fn translate_item(it: &mut d::Item, dx: f64, dy: f64) {
    it.bounds = it.bounds.translate(dx, dy);
    match &mut it.kind {
        d::ItemKind::Line(l) => {
            shift(&mut l.start, dx, dy);
            shift(&mut l.end, dx, dy);
        }
        d::ItemKind::Polygon(pg) => pg.points.iter_mut().for_each(|p| shift(p, dx, dy)),
        d::ItemKind::Frame(f) => {
            if let d::FrameShape::Polygon(pts) = &mut f.shape {
                pts.iter_mut().for_each(|p| shift(p, dx, dy));
            }
            if let Some(d::FrameContent::Image(r)) = &mut f.content {
                r.content_bounds = r.content_bounds.translate(dx, dy);
            }
        }
        d::ItemKind::Image(r) => r.content_bounds = r.content_bounds.translate(dx, dy),
        d::ItemKind::Group(kids) => kids.iter_mut().for_each(|k| translate_item(k, dx, dy)),
        _ => {}
    }
}

/// Page whose rectangle contains the item's centre, else the page it overlaps most.
fn pick_page(rects: &[d::Rect], bounds: &d::Rect) -> Option<usize> {
    let c = bounds.center();
    if let Some(i) = rects.iter().position(|r| r.contains(c)) {
        return Some(i);
    }
    rects
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.intersection(bounds).map(|x| (i, x.width * x.height)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

fn page_rect(page: &m::Page, w: f64, h: f64) -> d::Rect {
    let b = page.geometric_bounds.unwrap_or([0.0, 0.0, h, w]);
    let t = page.item_transform.unwrap_or(m::IDENTITY);
    let pts = [
        pt(&t, b[1], b[0]),
        pt(&t, b[3], b[0]),
        pt(&t, b[3], b[2]),
        pt(&t, b[1], b[2]),
    ];
    d::Rect::from_points(&pts).unwrap_or(d::Rect::new(0.0, 0.0, w, h))
}

// ---------------------------------------------------------------------------
// IDML -> Publication

struct FrameRec {
    story: d::StoryId,
    idml_id: String,
    item: d::ItemId,
    prev: Option<String>,
    next: Option<String>,
}

#[derive(Clone, Default)]
struct CharCtx {
    style: Option<d::StyleId>,
    attrs: d::CharAttrs,
}

#[derive(Default)]
struct StoryAcc {
    text: String,
    para_runs: Vec<d::Run<d::ParaAttrs>>,
    segs: Vec<(usize, usize, CharCtx)>,
    skipped_objects: usize,
}

impl StoryAcc {
    fn push(&mut self, s: &str, ctx: &CharCtx) {
        if s.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(s);
        self.segs.push((start, self.text.len(), ctx.clone()));
    }
}

struct Importer<'a> {
    doc: &'a IdmlDocument,
    p: Publication,
    colors: HashMap<String, d::ColorId>,
    layers: HashMap<String, d::LayerId>,
    default_layer: d::LayerId,
    para_styles: HashMap<String, d::StyleId>,
    char_styles: HashMap<String, d::StyleId>,
    stories: HashMap<String, d::StoryId>,
    masters: HashMap<String, d::MasterId>,
    frames: Vec<FrameRec>,
    warnings: Vec<String>,
}

fn import_setup(doc: &IdmlDocument) -> d::PageSetup {
    let pref = doc.document_preference();
    let pages = doc.pages();
    let first = pages.first().copied();
    let (w, h) = pref
        .and_then(|p| Some((p.page_width?, p.page_height?)))
        .or_else(|| first.and_then(m::Page::size))
        .filter(|(w, h)| *w > 0.0 && *h > 0.0)
        .unwrap_or((612.0, 792.0));
    let mut s = d::PageSetup::default();
    apply_page_size(&mut s, w, h);
    let facing = pref.and_then(|p| p.facing_pages).unwrap_or(false);
    s.double_sided = facing;
    s.facing_pages = facing;
    if let Some(mp) = first.and_then(m::Page::margin_preference) {
        s.margins = d::Margins {
            inside: mp.left.unwrap_or(s.margins.inside),
            outside: mp.right.unwrap_or(s.margins.outside),
            top: mp.top.unwrap_or(s.margins.top),
            bottom: mp.bottom.unwrap_or(s.margins.bottom),
        };
        s.columns = d::Columns {
            count: mp.column_count.unwrap_or(1).max(1),
            gutter: mp.column_gutter.unwrap_or(s.columns.gutter),
        };
    }
    if let Some(p) = pref {
        s.bleed = d::Bleed {
            top: p.document_bleed_top_offset.unwrap_or(0.0),
            bottom: p.document_bleed_bottom_offset.unwrap_or(0.0),
            inside: p.document_bleed_inside_or_left_offset.unwrap_or(0.0),
            outside: p.document_bleed_outside_or_right_offset.unwrap_or(0.0),
        };
    }
    if let Some(n) = doc
        .designmap
        .document
        .sections()
        .next()
        .and_then(|sec| sec.page_number_start)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
    {
        s.start_page_number = n;
    }
    s
}

impl<'a> Importer<'a> {
    fn new(doc: &'a IdmlDocument) -> Self {
        Self {
            doc,
            p: Publication::new(import_setup(doc)),
            colors: HashMap::new(),
            layers: HashMap::new(),
            default_layer: Publication::DEFAULT_LAYER,
            para_styles: HashMap::new(),
            char_styles: HashMap::new(),
            stories: HashMap::new(),
            masters: HashMap::new(),
            frames: Vec::new(),
            warnings: Vec::new(),
        }
    }

    fn warn(&mut self, s: impl Into<String>) {
        push_unique(&mut self.warnings, s.into());
    }

    // --- layers & colours -------------------------------------------------

    fn import_layers(&mut self) {
        let layers = self.doc.layers();
        if layers.is_empty() {
            return;
        }
        self.p.layers.clear();
        for (i, l) in layers.iter().enumerate() {
            let id: d::LayerId = self.p.alloc_id();
            if i == 0 {
                self.default_layer = id;
            }
            self.p.layers.push(d::Layer {
                id,
                name: l.name.clone().unwrap_or_default(),
                visible: l.visible.unwrap_or(true),
                locked: l.locked.unwrap_or(false),
                color: [0x30, 0x60, 0xff],
            });
            if let Some(s) = &l.self_id {
                self.layers.insert(s.clone(), id);
            }
        }
    }

    fn layer_id(&self, layer: Option<&str>) -> d::LayerId {
        layer
            .and_then(|l| self.layers.get(l).copied())
            .unwrap_or(self.default_layer)
    }

    fn import_colors(&mut self) {
        let doc = self.doc;
        for (id, c) in [
            ("Swatch/None", d::Color::NONE),
            ("Color/Black", d::Color::BLACK),
            ("Color/Paper", d::Color::PAPER),
            ("Color/Registration", d::Color::REGISTRATION),
        ] {
            self.colors.insert(id.into(), c);
        }
        for c in doc.colors() {
            let Some(id) = c.self_id.as_deref() else {
                continue;
            };
            if self.colors.contains_key(id) {
                continue;
            }
            let space = c.space.as_deref().unwrap_or("CMYK");
            let vals = c.color_value.as_deref().unwrap_or(&[]);
            let Some(value) = color_value_in(space, vals) else {
                self.warn(format!("colour {id} uses unsupported space {space}"));
                continue;
            };
            let spot = c.model.as_deref() == Some("Spot");
            let name = c.name.clone().unwrap_or_else(|| strip(id).to_string());
            let cid = self.p.add_color(d::Color {
                id: d::ColorId(0),
                name,
                kind: if spot {
                    d::ColorKind::Spot
                } else {
                    d::ColorKind::Process
                },
                value,
                overprint: false,
                library: None,
            });
            self.colors.insert(id.to_string(), cid);
        }
        // A second pass lets tints of tints resolve.
        for _ in 0..2 {
            for t in doc.tints() {
                let Some(id) = t.self_id.as_deref() else {
                    continue;
                };
                if self.colors.contains_key(id) {
                    continue;
                }
                let Some(base) = t
                    .base_color
                    .as_deref()
                    .and_then(|b| self.colors.get(b).copied())
                else {
                    continue;
                };
                let Some(base_value) = self.p.color(base).map(|c| c.value) else {
                    continue;
                };
                let percent = t.tint_value.unwrap_or(100.0);
                let name = t.name.clone().unwrap_or_else(|| strip(id).to_string());
                let cid = self.p.add_color(d::Color {
                    id: d::ColorId(0),
                    name,
                    kind: d::ColorKind::Tint { base, percent },
                    value: tint_value(&base_value, percent),
                    overprint: false,
                    library: None,
                });
                self.colors.insert(id.to_string(), cid);
            }
        }
    }

    fn color_id(&self, id: &str) -> Option<d::ColorId> {
        self.colors.get(id).copied()
    }

    fn fill(&self, color: Option<&str>, extra: &[(String, String)]) -> d::Fill {
        match color.and_then(|c| self.color_id(c)) {
            None => d::Fill::default(),
            Some(c) if c == d::Color::NONE => d::Fill::default(),
            Some(c) => d::Fill {
                pattern: if c == d::Color::PAPER {
                    d::FillPattern::Paper
                } else {
                    d::FillPattern::Solid
                },
                color: c,
                tint: extra_attr(extra, "FillTint")
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|t| *t >= 0.0)
                    .unwrap_or(100.0),
                overprint: false,
            },
        }
    }

    fn stroke(
        &self,
        color: Option<&str>,
        weight: Option<f64>,
        extra: &[(String, String)],
    ) -> d::Stroke {
        let width = weight.unwrap_or(1.0);
        match color.and_then(|c| self.color_id(c)) {
            None => d::Stroke {
                width,
                style: d::StrokeStyle::None,
                color: d::Color::NONE,
                ..d::Stroke::default()
            },
            Some(c) if c == d::Color::NONE => d::Stroke {
                width,
                style: d::StrokeStyle::None,
                color: c,
                ..d::Stroke::default()
            },
            Some(c) => {
                let kind = extra_attr(extra, "StrokeType")
                    .map(strip)
                    .unwrap_or("Solid");
                let style = match kind {
                    "Dashed" | "Dashed (3 and 2)" | "Dashed (4 and 4)" => d::StrokeStyle::Dashed,
                    "Dotted" | "Japanese Dots" => d::StrokeStyle::Dotted,
                    "Thick - Thin" => d::StrokeStyle::ThickThin,
                    "Thin - Thick" => d::StrokeStyle::ThinThick,
                    "Thin - Thick - Thin" => d::StrokeStyle::Triple,
                    "Thick - Thick" | "Thin - Thin" => d::StrokeStyle::Double,
                    _ => d::StrokeStyle::Solid,
                };
                d::Stroke {
                    width,
                    style,
                    color: c,
                    tint: extra_attr(extra, "StrokeTint")
                        .and_then(|v| v.parse::<f64>().ok())
                        .filter(|t| *t >= 0.0)
                        .unwrap_or(100.0),
                    ..d::Stroke::default()
                }
            }
        }
    }

    // --- text attributes & styles ----------------------------------------

    fn convert_text_attrs(
        &mut self,
        t: &m::TextAttrs,
        props: Option<&m::Properties>,
    ) -> (d::ParaAttrs, d::CharAttrs) {
        let mut pa = d::ParaAttrs::default();
        let mut ca = d::CharAttrs::default();

        pa.alignment = t.justification.as_deref().and_then(alignment);
        pa.left_indent = t.left_indent;
        pa.right_indent = t.right_indent;
        pa.first_indent = t.first_line_indent;
        pa.space_before = t.space_before;
        pa.space_after = t.space_after;
        pa.hyphenation = t.hyphenation.map(|enabled| d::Hyphenation {
            enabled,
            ..d::Hyphenation::default()
        });
        pa.keep_with_next = t
            .keep_with_next
            .map(|v| u8::try_from(v.max(0)).unwrap_or(u8::MAX));
        pa.keep_together = t.keep_lines_together;
        if t.drop_cap_lines.is_some() || t.drop_cap_characters.is_some() {
            let lines = u8::try_from(t.drop_cap_lines.unwrap_or(0).max(0)).unwrap_or(u8::MAX);
            let chars = u8::try_from(t.drop_cap_characters.unwrap_or(1).max(0)).unwrap_or(u8::MAX);
            pa.drop_cap = Some((lines > 0 && chars > 0).then_some(d::DropCap { lines, chars }));
        }
        pa.composer = t.composer.as_ref().map(composer_in);

        ca.size = t.point_size;
        ca.leading = match (t.leading, props.and_then(|p| p.text("Leading"))) {
            (Some(l), _) => Some(d::Leading::Fixed(l)),
            (None, Some(a)) if a.trim() == "Auto" => Some(d::Leading::Auto),
            _ => None,
        };
        ca.tracking = t.tracking.map(d::Tracking::Custom);
        ca.color = t.fill_color.as_deref().and_then(|c| self.color_id(c));
        ca.tint = t.fill_tint.filter(|v| *v >= 0.0);
        ca.case = t.capitalization.as_deref().and_then(|c| match c {
            "AllCaps" => Some(d::Case::AllCaps),
            "SmallCaps" | "CapToSmallCap" => Some(d::Case::SmallCaps),
            "Normal" => Some(d::Case::Normal),
            _ => None,
        });
        ca.position = t.position.as_deref().and_then(|c| match c {
            "Superscript" | "OTSuperscript" => Some(d::Position::Superscript),
            "Subscript" | "OTSubscript" => Some(d::Position::Subscript),
            "Normal" => Some(d::Position::Normal),
            _ => None,
        });
        ca.underline = t.underline;
        ca.strikethrough = t.strike_thru;
        ca.horizontal_scale = t.horizontal_scale;
        ca.baseline_shift = t.baseline_shift;
        ca.language = t.applied_language.as_deref().map(|l| Some(language_tag(l)));

        let family = props
            .and_then(|p| p.text("AppliedFont"))
            .map(|f| f.trim().to_string())
            .filter(|f| !f.is_empty());
        let mut style_name = "Regular".to_string();
        if let Some(fs) = &t.font_style {
            match simple_font_style(fs) {
                Some((b, i)) => {
                    ca.bold = Some(b);
                    ca.italic = Some(i);
                }
                None => style_name = fs.clone(),
            }
        }
        if let Some(family) = family {
            let id = self.p.intern_font(&family, &style_name);
            ca.font = Some(Some(id));
        }
        (pa, ca)
    }

    fn import_styles(&mut self) {
        let doc = self.doc;
        let pstyles = doc.paragraph_styles();
        let cstyles = doc.character_styles();
        for s in &pstyles {
            let Some(id) = s.self_id.as_deref() else {
                continue;
            };
            if !is_root_style(id) {
                let sid: d::StyleId = self.p.alloc_id();
                self.para_styles.insert(id.to_string(), sid);
            }
        }
        for s in &cstyles {
            let Some(id) = s.self_id.as_deref() else {
                continue;
            };
            if !is_root_style(id) {
                let sid: d::StyleId = self.p.alloc_id();
                self.char_styles.insert(id.to_string(), sid);
            }
        }
        for s in &pstyles {
            let Some(id) = s.self_id.as_deref() else {
                continue;
            };
            let (pa, ca) = self.convert_text_attrs(&s.text, s.properties());
            if is_root_style(id) {
                // The root style carries the document defaults.
                pa.apply_to(&mut self.p.prefs.default_para);
                ca.apply_to(&mut self.p.prefs.default_char);
                if let Some(Some(l)) = &ca.language {
                    self.p.prefs.hyphenation_language.clone_from(l);
                }
                continue;
            }
            let Some(&sid) = self.para_styles.get(id) else {
                continue;
            };
            let based_on = s.based_on().and_then(|b| self.lookup_style(&b, true));
            let next_style = s
                .next_style
                .as_deref()
                .and_then(|n| self.lookup_style(n, true))
                .filter(|n| *n != sid);
            self.p.para_styles.push(d::ParaStyle {
                id: sid,
                name: style_name(s.name.as_deref(), id),
                based_on: based_on.filter(|b| *b != sid),
                next_style,
                para: pa,
                char: ca,
            });
        }
        for s in &cstyles {
            let Some(id) = s.self_id.as_deref() else {
                continue;
            };
            let Some(&sid) = self.char_styles.get(id) else {
                continue;
            };
            let (_, ca) = self.convert_text_attrs(&s.text, s.properties());
            let based_on = s.based_on().and_then(|b| self.lookup_style(&b, false));
            self.p.char_styles.push(d::CharStyle {
                id: sid,
                name: style_name(s.name.as_deref(), id),
                based_on: based_on.filter(|b| *b != sid),
                char: ca,
            });
        }
    }

    fn lookup_style(&self, id: &str, para: bool) -> Option<d::StyleId> {
        let (map, prefix) = if para {
            (&self.para_styles, "ParagraphStyle/")
        } else {
            (&self.char_styles, "CharacterStyle/")
        };
        map.get(id)
            .or_else(|| map.get(&format!("{prefix}{id}")))
            .copied()
    }

    // --- stories ----------------------------------------------------------

    fn import_stories(&mut self) {
        let doc = self.doc;
        for s in doc.story_list() {
            let story = self.import_story(s);
            if let Some(id) = &s.self_id {
                self.stories.insert(id.clone(), story.id);
            }
            self.p.stories.push(story);
        }
    }

    fn import_story(&mut self, s: &m::Story) -> d::Story {
        let id: d::StoryId = self.p.alloc_id();
        let mut acc = StoryAcc::default();
        self.walk_text(&mut acc, &s.children, &CharCtx::default(), false);
        if acc.skipped_objects > 0 {
            self.warn("anchored objects and footnotes inside story text were skipped");
        }
        let mut char_runs: Vec<d::Run<d::CharAttrs>> = Vec::new();
        for (start, end, ctx) in &acc.segs {
            if ctx.style.is_none() && ctx.attrs.is_empty() {
                continue;
            }
            match char_runs.last_mut() {
                Some(last)
                    if last.end() == *start
                        && last.style == ctx.style
                        && last.overrides == ctx.attrs =>
                {
                    last.len += end - start;
                }
                _ => char_runs.push(d::Run {
                    start: *start,
                    len: end - start,
                    style: ctx.style,
                    overrides: ctx.attrs.clone(),
                }),
            }
        }
        let name = s
            .story_title
            .as_deref()
            .map(strip)
            .filter(|t| !t.is_empty())
            .map(str::to_string);
        d::Story {
            id,
            name,
            text: acc.text,
            para_runs: acc.para_runs,
            char_runs,
            ..d::Story::default()
        }
    }

    fn walk_text(
        &mut self,
        acc: &mut StoryAcc,
        nodes: &[m::TextNode],
        ctx: &CharCtx,
        in_psr: bool,
    ) {
        for n in nodes {
            match n {
                m::TextNode::ParagraphStyleRange(p) => {
                    let (pa, ca) = self.convert_text_attrs(&p.text, p.properties());
                    let style = p
                        .applied_paragraph_style
                        .as_deref()
                        .and_then(|s| self.lookup_style(s, true));
                    let mut inner = ctx.clone();
                    inner.attrs.merge(&ca);
                    let start = acc.text.len();
                    self.walk_text(acc, &p.children, &inner, true);
                    let len = acc.text.len() - start;
                    if !in_psr && len > 0 && (style.is_some() || !pa.is_empty()) {
                        acc.para_runs.push(d::Run {
                            start,
                            len,
                            style,
                            overrides: pa,
                        });
                    }
                }
                m::TextNode::CharacterStyleRange(c) => {
                    let (_, ca) = self.convert_text_attrs(&c.text, c.properties());
                    let mut inner = ctx.clone();
                    inner.style = c
                        .applied_character_style
                        .as_deref()
                        .and_then(|s| self.lookup_style(s, false));
                    inner.attrs.merge(&ca);
                    self.walk_text(acc, &c.children, &inner, in_psr);
                }
                m::TextNode::Content(c) => {
                    for part in &c.children {
                        match part {
                            m::ContentPart::Text(t) => acc.push(t, ctx),
                            m::ContentPart::Special(sc) => match sc.0 {
                                0x18 => acc.push(&d::PAGE_NUMBER.to_string(), ctx),
                                0x08 => acc.push("\t", ctx),
                                _ => {}
                            },
                            m::ContentPart::Other(_) => {}
                        }
                    }
                }
                m::TextNode::Br(_) => acc.push("\n", ctx),
                m::TextNode::Table(t) => {
                    for cell in t.cells() {
                        self.walk_text(acc, &cell.children, ctx, in_psr);
                        acc.push("\t", ctx);
                    }
                }
                m::TextNode::Container(c) => self.walk_text(acc, &c.children, ctx, in_psr),
                m::TextNode::Footnote(_) | m::TextNode::Item(_) => acc.skipped_objects += 1,
                m::TextNode::Properties(_)
                | m::TextNode::StoryPreference(_)
                | m::TextNode::Other(_) => {}
            }
        }
    }

    // --- items ------------------------------------------------------------

    fn make_item(
        &mut self,
        kind: d::ItemKind,
        bounds: d::Rect,
        layer: Option<&str>,
        name: Option<&String>,
        locked: Option<bool>,
        visible: Option<bool>,
    ) -> d::Item {
        let id: d::ItemId = self.p.alloc_id();
        let mut it = d::Item::new(id, self.layer_id(layer), kind, bounds);
        it.name = name.filter(|n| !n.is_empty()).cloned();
        it.locked = locked.unwrap_or(false);
        it.non_printing = visible == Some(false);
        it
    }

    fn convert_item(&mut self, item: &m::PageItem, parent: &m::Transform) -> Option<d::Item> {
        let total = m::compose(parent, &item.item_transform());
        match item {
            m::PageItem::Group(g) => {
                let mut kids = Vec::new();
                for c in &g.children {
                    if let m::ItemChild::Item(ci) = c {
                        if let Some(k) = self.convert_item(ci, &total) {
                            kids.push(k);
                        }
                    }
                }
                let bounds = kids.iter().map(|k| k.bounds).reduce(|a, b| a.union(&b))?;
                Some(self.make_item(
                    d::ItemKind::Group(kids),
                    bounds,
                    g.item_layer.as_deref(),
                    g.name.as_ref(),
                    g.locked,
                    g.visible,
                ))
            }
            m::PageItem::TextFrame(t) => self.convert_text_frame(item, t, &total),
            m::PageItem::Shape(s) => self.convert_shape(item, s, &total),
        }
    }

    fn convert_text_frame(
        &mut self,
        item: &m::PageItem,
        t: &m::TextFrame,
        total: &m::Transform,
    ) -> Option<d::Item> {
        let paths = item.path_geometry();
        let pts = flatten(paths.first()?, total);
        let bounds = d::Rect::from_points(&pts)?;
        let Some(&story) = t.parent_story.as_deref().and_then(|s| self.stories.get(s)) else {
            self.warn("text frame without a parent story was skipped");
            return None;
        };
        let mut tb = d::TextBlock::new(story);
        if let Some(pf) = t.preference() {
            if let Some(n) = pf.text_column_count {
                tb.columns.count = n.max(1);
            }
            if let Some(g) = pf.text_column_gutter {
                tb.columns.gutter = g;
            }
            match pf.inset_spacing.as_deref() {
                Some([top, left, bottom, right]) => {
                    tb.inset = d::Insets {
                        top: *top,
                        left: *left,
                        bottom: *bottom,
                        right: *right,
                    };
                }
                Some([v]) => tb.inset = d::Insets::uniform(*v),
                _ => {}
            }
            tb.vertical_alignment = match pf.vertical_justification.as_deref() {
                Some("CenterAlign") => d::VerticalAlignment::Center,
                Some("BottomAlign") => d::VerticalAlignment::Bottom,
                Some("JustifyAlign") => d::VerticalAlignment::Justify,
                _ => d::VerticalAlignment::Top,
            };
        }
        let fill = self.fill(t.fill_color.as_deref(), &t.extra);
        let stroke = self.stroke(t.stroke_color.as_deref(), t.stroke_weight, &t.extra);
        let axis = is_axis_rect(&pts);
        let plain =
            axis && fill.pattern == d::FillPattern::None && stroke.style == d::StrokeStyle::None;
        let kind = if plain {
            d::ItemKind::TextBlock(tb)
        } else {
            d::ItemKind::Frame(d::FrameItem {
                shape: if axis {
                    d::FrameShape::Rect
                } else {
                    d::FrameShape::Polygon(pts)
                },
                content: Some(d::FrameContent::Text(tb)),
                stroke,
                fill,
            })
        };
        let it = self.make_item(
            kind,
            bounds,
            t.item_layer.as_deref(),
            t.name.as_ref(),
            t.locked,
            t.visible,
        );
        self.frames.push(FrameRec {
            story,
            idml_id: t.self_id.clone().unwrap_or_default(),
            item: it.id,
            prev: t.previous().map(str::to_string),
            next: t.next().map(str::to_string),
        });
        Some(it)
    }

    fn image_ref(img: &m::Image, bounds: d::Rect) -> d::ImageRef {
        let link = img.link();
        let format = link
            .and_then(|l| l.link_resource_format.as_deref())
            .or(img.image_type_name.as_deref())
            .map(|f| strip(f).to_ascii_lowercase())
            .filter(|f| !f.is_empty())
            .unwrap_or_else(|| img.tag.to_ascii_lowercase());
        d::ImageRef {
            image: None,
            link: link.and_then(|l| l.link_resource_uri.clone()),
            format,
            content_bounds: bounds,
            ..d::ImageRef::default()
        }
    }

    fn convert_shape(
        &mut self,
        item: &m::PageItem,
        s: &m::Shape,
        total: &m::Transform,
    ) -> Option<d::Item> {
        let paths = item.path_geometry();
        let path = paths.first()?;
        if paths.len() > 1 {
            self.warn("compound paths were simplified to their first subpath");
        }
        let pts = flatten(path, total);
        let bounds = d::Rect::from_points(&pts)?;
        let closed = !path.open;
        let fill = self.fill(s.fill_color.as_deref(), &s.extra);
        let stroke = self.stroke(s.stroke_color.as_deref(), s.stroke_weight, &s.extra);
        let axis = closed && is_axis_rect(&pts);
        let rotated = has_rotation(total);
        let kind = if let Some(img) = s.images().next() {
            let shape = if s.tag == "Oval" && !rotated {
                d::FrameShape::Ellipse
            } else if axis {
                d::FrameShape::Rect
            } else {
                d::FrameShape::Polygon(pts)
            };
            d::ItemKind::Frame(d::FrameItem {
                shape,
                content: Some(d::FrameContent::Image(Self::image_ref(img, bounds))),
                stroke,
                fill,
            })
        } else {
            match s.tag.as_str() {
                "Rectangle" if axis => d::ItemKind::Rect(d::RectShape {
                    stroke,
                    fill,
                    corners: d::CornerStyle::Square,
                }),
                "Oval" if !rotated && closed => {
                    d::ItemKind::Ellipse(d::EllipseShape { stroke, fill })
                }
                "GraphicLine" if pts.len() == 2 => d::ItemKind::Line(d::LineShape {
                    start: pts[0],
                    end: pts[1],
                    stroke,
                }),
                _ => d::ItemKind::Polygon(d::PolygonShape {
                    points: pts,
                    closed,
                    sides: None,
                    star_inset_pct: 0.0,
                    stroke,
                    fill,
                }),
            }
        };
        Some(self.make_item(
            kind,
            bounds,
            s.item_layer.as_deref(),
            s.name.as_ref(),
            s.locked,
            s.visible,
        ))
    }

    // --- masters & spreads ------------------------------------------------

    fn import_masters(&mut self) {
        let doc = self.doc;
        let masters: Vec<&m::MasterSpread> = doc.master_spread_list().collect();
        if masters.is_empty() {
            return;
        }
        self.p.masters.clear();
        for ms in &masters {
            let id: d::MasterId = self.p.alloc_id();
            let two = ms.pages().count() == 2;
            let self_id = ms.self_id.clone().unwrap_or_default();
            let name = match (&ms.name_prefix, &ms.base_name) {
                (Some(p), Some(b)) => format!("{p}-{b}"),
                _ => ms
                    .name
                    .clone()
                    .unwrap_or_else(|| strip(&self_id).to_string()),
            };
            self.masters.insert(self_id, id);
            self.p.masters.push(d::MasterPage {
                id,
                name,
                based_on: None,
                left: two.then(d::MasterSide::default),
                right: d::MasterSide::default(),
            });
        }
        for (i, ms) in masters.iter().enumerate() {
            let based = ms
                .based_on
                .as_deref()
                .and_then(|b| self.masters.get(b).copied());
            let mid = self.p.masters[i].id;
            self.p.masters[i].based_on = based.filter(|b| *b != mid);
            let (pw, ph) = (self.p.setup.width_pt, self.p.setup.height_pt);
            let pages: Vec<&m::Page> = ms.pages().collect();
            let geoms: Vec<d::Rect> = pages.iter().map(|pg| page_rect(pg, pw, ph)).collect();
            let two = pages.len() == 2;
            let left_of = |idx: usize| two && idx == 0;
            for item in ms.items() {
                let Some(mut it) = self.convert_item(item, &m::IDENTITY) else {
                    continue;
                };
                let Some(idx) = pick_page(&geoms, &it.bounds) else {
                    continue;
                };
                translate_item(&mut it, -geoms[idx].x, -geoms[idx].y);
                self.p.masters[i].side_mut(left_of(idx)).items.push(it);
            }
            let n = pages.len();
            let mut guides: Vec<(usize, &m::Guide)> = Vec::new();
            for (idx, pg) in pages.iter().enumerate() {
                guides.extend(pg.guides().map(|g| (idx, g)));
            }
            for c in &ms.children {
                if let m::SpreadChild::Guide(g) = c {
                    guides.push((guide_page_index(g, n), g));
                }
            }
            for (idx, g) in guides {
                if let Some(g) = make_guide(g, d::GuideOwner::Master(mid)) {
                    self.p.masters[i].side_mut(left_of(idx)).guides.push(g);
                }
            }
        }
    }

    fn import_spreads(&mut self) {
        let doc = self.doc;
        let (pw, ph) = (self.p.setup.width_pt, self.p.setup.height_pt);
        for spread in doc.spread_list() {
            let pages: Vec<&m::Page> = spread.pages().collect();
            let geoms: Vec<d::Rect> = pages.iter().map(|pg| page_rect(pg, pw, ph)).collect();
            let mut ids = Vec::with_capacity(pages.len());
            for pg in &pages {
                let id = self.p.add_page();
                let master = pg
                    .applied_master
                    .as_deref()
                    .and_then(|a| self.masters.get(a).copied());
                let has_masters = !self.masters.is_empty();
                if let Some(page) = self.p.page_mut(id) {
                    if has_masters {
                        page.master = master;
                    }
                    page.hide_master_items = spread.show_master_items == Some(false);
                }
                ids.push(id);
            }
            let mut dropped = 0usize;
            for item in spread.items() {
                let Some(mut it) = self.convert_item(item, &m::IDENTITY) else {
                    continue;
                };
                let Some(idx) = pick_page(&geoms, &it.bounds) else {
                    dropped += 1;
                    continue;
                };
                translate_item(&mut it, -geoms[idx].x, -geoms[idx].y);
                if let Some(page) = self.p.page_mut(ids[idx]) {
                    page.items.push(it);
                }
            }
            if dropped > 0 {
                self.warn(format!(
                    "{dropped} pasteboard items outside any page were not imported"
                ));
            }
            let n = pages.len();
            let mut guides: Vec<(usize, &m::Guide)> = Vec::new();
            for (idx, pg) in pages.iter().enumerate() {
                guides.extend(pg.guides().map(|g| (idx, g)));
            }
            for c in &spread.children {
                if let m::SpreadChild::Guide(g) = c {
                    guides.push((guide_page_index(g, n), g));
                }
            }
            for (idx, g) in guides {
                let Some(&pid) = ids.get(idx) else { continue };
                if let (Some(guide), Some(page)) = (
                    make_guide(g, d::GuideOwner::Page(pid)),
                    self.p.page_mut(pid),
                ) {
                    page.guides.push(guide);
                }
            }
        }
    }

    fn thread_frames(&mut self) -> Result<()> {
        let mut by_story: BTreeMap<u32, Vec<&FrameRec>> = BTreeMap::new();
        for rec in &self.frames {
            if self.p.find_item(rec.item).is_some() {
                by_story.entry(rec.story.0).or_default().push(rec);
            }
        }
        let mut chains: Vec<Vec<d::ItemId>> = Vec::new();
        for recs in by_story.values() {
            let known: HashSet<&str> = recs.iter().map(|r| r.idml_id.as_str()).collect();
            let mut visited: HashSet<d::ItemId> = HashSet::new();
            let mut order: Vec<d::ItemId> = Vec::new();
            let heads = recs
                .iter()
                .filter(|r| r.prev.as_deref().is_none_or(|p| !known.contains(p)));
            for head in heads {
                let mut cur = Some(*head);
                while let Some(r) = cur {
                    if !visited.insert(r.item) {
                        break;
                    }
                    order.push(r.item);
                    cur = r
                        .next
                        .as_deref()
                        .and_then(|n| recs.iter().find(|x| x.idml_id == n).copied());
                }
            }
            for r in recs {
                if visited.insert(r.item) {
                    order.push(r.item);
                }
            }
            chains.push(order);
        }
        for chain in chains {
            self.p.thread_blocks(&chain)?;
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Publication> {
        self.p.renumber_pages();
        let md = &mut self.p.metadata;
        md.source_format = Some("IDML".into());
        md.source_version = self.doc.designmap.document.dom_version.clone();
        for w in std::mem::take(&mut self.warnings) {
            push_unique(&mut self.p.metadata.import_warnings, w);
        }
        self.p.validate()?;
        Ok(self.p)
    }
}

fn style_name(name: Option<&str>, id: &str) -> String {
    let raw = name.unwrap_or_else(|| {
        let tail = id.split_once('/').map_or(id, |(_, t)| t);
        tail
    });
    strip(raw).to_string()
}

fn make_guide(g: &m::Guide, owner: d::GuideOwner) -> Option<d::Guide> {
    let axis = match g.orientation.as_deref()? {
        "Horizontal" => d::Axis::Horizontal,
        "Vertical" => d::Axis::Vertical,
        _ => return None,
    };
    Some(d::Guide {
        axis,
        position_pt: g.location?,
        page_or_master: owner,
        locked: g.locked.unwrap_or(false),
    })
}

/// Spread guides carry a 1-based page index; anything else falls on the first page.
fn guide_page_index(g: &m::Guide, pages: usize) -> usize {
    match g.page_index.and_then(|i| usize::try_from(i).ok()) {
        Some(i) if i >= 1 && i <= pages => i - 1,
        _ => 0,
    }
}

// ---------------------------------------------------------------------------
// Publication -> IDML

struct ShapeAttrs {
    fill_color: Option<String>,
    stroke_color: Option<String>,
    stroke_weight: Option<f64>,
    extra: Vec<(String, String)>,
}

struct TextOut {
    attrs: m::TextAttrs,
    font: Option<String>,
    auto_leading: bool,
}

struct Exporter<'a> {
    p: &'a Publication,
    colors: HashMap<d::ColorId, String>,
    layers: HashMap<d::LayerId, String>,
    first_layer: String,
    para_ids: HashMap<d::StyleId, String>,
    char_ids: HashMap<d::StyleId, String>,
    story_ids: HashMap<d::StoryId, String>,
    master_ids: HashMap<d::MasterId, String>,
    guide_counter: usize,
}

fn part_header(path: &str, root: &str) -> m::PartHeader {
    m::PartHeader {
        path: path.into(),
        decl: Some(DEFAULT_DECL.into()),
        prolog: Vec::new(),
        root_name: root.into(),
        root_attrs: vec![
            ("xmlns:idPkg".into(), PACKAGING_NS.into()),
            ("DOMVersion".into(), DOM_VERSION.into()),
        ],
    }
}

fn package_ref(kind: &str, src: &str) -> m::DocChild {
    m::DocChild::PackageRef(m::PackageRef {
        kind: kind.into(),
        src: src.into(),
        extra: Vec::new(),
    })
}

fn unique_name(base: &str, used: &mut HashSet<String>) -> String {
    let mut name = base.to_string();
    let mut n = 2;
    while !used.insert(name.clone()) {
        name = format!("{base} {n}");
        n += 1;
    }
    name
}

fn encode_id(name: &str) -> String {
    name.replace(':', "%3a")
}

fn poly_path(pts: &[(f64, f64)], open: bool) -> m::GeometryPath {
    m::GeometryPath {
        open,
        points: pts
            .iter()
            .map(|&p| m::PathPoint {
                anchor: p,
                left: p,
                right: p,
            })
            .collect(),
    }
}

fn ellipse_path(r: &d::Rect, aff: &d::Affine) -> m::GeometryPath {
    const K: f64 = 0.552_284_749_8;
    let c = r.center();
    let (rx, ry) = (r.width / 2.0, r.height / 2.0);
    let ap = |x: f64, y: f64| {
        let q = aff.apply(d::Point::new(x, y));
        (q.x, q.y)
    };
    let pp = |a: (f64, f64), l: (f64, f64), rt: (f64, f64)| m::PathPoint {
        anchor: ap(a.0, a.1),
        left: ap(l.0, l.1),
        right: ap(rt.0, rt.1),
    };
    m::GeometryPath {
        open: false,
        points: vec![
            pp(
                (c.x, c.y - ry),
                (c.x - K * rx, c.y - ry),
                (c.x + K * rx, c.y - ry),
            ),
            pp(
                (c.x + rx, c.y),
                (c.x + rx, c.y - K * ry),
                (c.x + rx, c.y + K * ry),
            ),
            pp(
                (c.x, c.y + ry),
                (c.x + K * rx, c.y + ry),
                (c.x - K * rx, c.y + ry),
            ),
            pp(
                (c.x - rx, c.y),
                (c.x - rx, c.y + K * ry),
                (c.x - rx, c.y - K * ry),
            ),
        ],
    }
}

fn content_nodes(text: &str) -> Vec<m::TextNode> {
    let mut parts: Vec<m::ContentPart> = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        match ch {
            d::PAGE_NUMBER => {
                if !cur.is_empty() {
                    parts.push(m::ContentPart::Text(std::mem::take(&mut cur)));
                }
                parts.push(m::ContentPart::Special(m::SpecialChar::AUTO_PAGE_NUMBER));
            }
            '\t' | d::LINE_BREAK => cur.push(ch),
            c if c >= ' '
                && !matches!(
                    c,
                    '\u{7f}'..='\u{9f}' | d::INLINE_ANCHOR | '\u{FFFE}' | '\u{FFFF}'
                ) =>
            {
                cur.push(c);
            }
            _ => {}
        }
    }
    if !cur.is_empty() {
        parts.push(m::ContentPart::Text(cur));
    }
    if parts.is_empty() {
        return Vec::new();
    }
    vec![m::TextNode::Content(m::Content {
        children: parts,
        ..m::Content::default()
    })]
}

fn font_style_out(bold: Option<bool>, italic: Option<bool>, base: Option<&str>) -> Option<String> {
    let custom = base.filter(|b| simple_font_style(b).is_none());
    if bold.is_none() && italic.is_none() && custom.is_none() {
        return None;
    }
    if let Some(c) = custom {
        return Some(c.to_string());
    }
    Some(
        match (bold.unwrap_or(false), italic.unwrap_or(false)) {
            (false, false) => "Regular",
            (true, false) => "Bold",
            (false, true) => "Italic",
            (true, true) => "Bold Italic",
        }
        .to_string(),
    )
}

impl<'a> Exporter<'a> {
    fn new(p: &'a Publication) -> Self {
        Self {
            p,
            colors: HashMap::new(),
            layers: HashMap::new(),
            first_layer: String::new(),
            para_ids: HashMap::new(),
            char_ids: HashMap::new(),
            story_ids: HashMap::new(),
            master_ids: HashMap::new(),
            guide_counter: 0,
        }
    }

    fn color_str(&self, id: d::ColorId) -> String {
        self.colors
            .get(&id)
            .cloned()
            .unwrap_or_else(|| "Swatch/None".into())
    }

    // --- colours & layers -------------------------------------------------

    fn export_colors(&mut self, doc: &mut IdmlDocument) {
        let p = self.p;
        let mut used: HashSet<String> = ["Black", "Paper", "Registration", "None"]
            .into_iter()
            .map(String::from)
            .collect();
        self.colors.insert(d::Color::NONE, "Swatch/None".into());
        self.colors.insert(d::Color::BLACK, "Color/Black".into());
        self.colors.insert(d::Color::PAPER, "Color/Paper".into());
        self.colors
            .insert(d::Color::REGISTRATION, "Color/Registration".into());
        let Some(graphic) = doc.graphic.as_mut() else {
            return;
        };
        for c in &p.colors {
            if self.colors.contains_key(&c.id) {
                continue;
            }
            match c.kind {
                d::ColorKind::None => {
                    self.colors.insert(c.id, "Swatch/None".into());
                    continue;
                }
                d::ColorKind::Paper => {
                    self.colors.insert(c.id, "Color/Paper".into());
                    continue;
                }
                d::ColorKind::Registration => {
                    self.colors.insert(c.id, "Color/Registration".into());
                    continue;
                }
                d::ColorKind::Tint { .. } => continue,
                d::ColorKind::Process | d::ColorKind::Spot => {}
            }
            let name = unique_name(&c.name, &mut used);
            let id = format!("Color/{name}");
            let (space, vals) = match c.value {
                d::ColorValue::Cmyk { c, m, y, k } => {
                    ("CMYK", vec![c * 100.0, m * 100.0, y * 100.0, k * 100.0])
                }
                d::ColorValue::Rgb { r, g, b } => ("RGB", vec![r * 255.0, g * 255.0, b * 255.0]),
                d::ColorValue::Lab { l, a, b } => ("LAB", vec![l, a, b]),
                d::ColorValue::Hls { .. } => {
                    let [r, g, b] = c.value.to_rgb();
                    ("RGB", vec![r * 255.0, g * 255.0, b * 255.0])
                }
            };
            graphic.children.push(m::GraphicChild::Color(m::Color {
                self_id: Some(id.clone()),
                name: Some(name),
                model: Some(
                    if c.kind == d::ColorKind::Spot {
                        "Spot"
                    } else {
                        "Process"
                    }
                    .into(),
                ),
                space: Some(space.into()),
                color_value: Some(vals),
                color_editable: Some(true),
                color_removable: Some(true),
                visible: Some(true),
                ..m::Color::default()
            }));
            self.colors.insert(c.id, id);
        }
        for _ in 0..2 {
            for c in &p.colors {
                let d::ColorKind::Tint { base, percent } = c.kind else {
                    continue;
                };
                if self.colors.contains_key(&c.id) {
                    continue;
                }
                let Some(base_id) = self.colors.get(&base).cloned() else {
                    continue;
                };
                let name = unique_name(&c.name, &mut used);
                let id = format!("Tint/{name}");
                graphic.children.push(m::GraphicChild::Tint(m::Tint {
                    self_id: Some(id.clone()),
                    name: Some(name),
                    base_color: Some(base_id),
                    tint_value: Some(percent),
                    ..m::Tint::default()
                }));
                self.colors.insert(c.id, id);
            }
        }
    }

    fn export_layers(&mut self, doc: &mut IdmlDocument) {
        let dd = &mut doc.designmap.document;
        dd.children.retain(|c| !matches!(c, m::DocChild::Layer(_)));
        let mut layers = Vec::new();
        for l in &self.p.layers {
            let id = format!("ul{}", l.id.0);
            layers.push(m::DocChild::Layer(m::Layer {
                self_id: Some(id.clone()),
                name: Some(l.name.clone()),
                visible: Some(l.visible),
                locked: Some(l.locked),
                printable: Some(true),
                ..m::Layer::default()
            }));
            if self.first_layer.is_empty() {
                self.first_layer.clone_from(&id);
            }
            self.layers.insert(l.id, id);
        }
        if self.first_layer.is_empty() {
            self.first_layer = "ua".into();
            return;
        }
        dd.active_layer = Some(self.first_layer.clone());
        dd.children.splice(0..0, layers);
    }

    // --- styles -----------------------------------------------------------

    fn text_out(&self, pa: Option<&d::ParaAttrs>, ca: Option<&d::CharAttrs>) -> TextOut {
        let mut t = m::TextAttrs::default();
        if let Some(pa) = pa {
            t.justification = pa.alignment.map(|a| {
                match a {
                    d::Alignment::Left => "LeftAlign",
                    d::Alignment::Center => "CenterAlign",
                    d::Alignment::Right => "RightAlign",
                    d::Alignment::Justify => "LeftJustified",
                    d::Alignment::ForceJustify => "FullyJustified",
                }
                .to_string()
            });
            t.left_indent = pa.left_indent;
            t.right_indent = pa.right_indent;
            t.first_line_indent = pa.first_indent;
            t.space_before = pa.space_before;
            t.space_after = pa.space_after;
            t.hyphenation = pa.hyphenation.as_ref().map(|h| h.enabled);
            t.keep_with_next = pa.keep_with_next.map(i32::from);
            t.keep_lines_together = pa.keep_together;
            match &pa.drop_cap {
                Some(Some(dc)) => {
                    t.drop_cap_characters = Some(i32::from(dc.chars));
                    t.drop_cap_lines = Some(i32::from(dc.lines));
                }
                Some(None) => {
                    t.drop_cap_characters = Some(0);
                    t.drop_cap_lines = Some(0);
                }
                None => {}
            }
            t.composer = pa.composer.and_then(|c| match c {
                d::Composer::Default => None,
                d::Composer::SingleLine => Some(m::Composer {
                    kind: m::ComposerKind::AdobeSingleLine,
                    id_prefix: false,
                }),
                d::Composer::Paragraph => Some(m::Composer {
                    kind: m::ComposerKind::AdobeParagraph,
                    id_prefix: false,
                }),
                d::Composer::WorldReady => Some(m::Composer::WORLD_READY_PARAGRAPH),
            });
        }
        let mut out = TextOut {
            attrs: t,
            font: None,
            auto_leading: false,
        };
        if let Some(ca) = ca {
            let t = &mut out.attrs;
            t.point_size = ca.size;
            match ca.leading {
                Some(d::Leading::Fixed(v)) => t.leading = Some(v),
                Some(d::Leading::Auto) => out.auto_leading = true,
                None => {}
            }
            t.tracking = ca.tracking.map(|tr| match tr {
                d::Tracking::NoTrack | d::Tracking::Normal => 0.0,
                d::Tracking::VeryLoose => 50.0,
                d::Tracking::Loose => 25.0,
                d::Tracking::Tight => -25.0,
                d::Tracking::VeryTight => -50.0,
                d::Tracking::Custom(v) => v,
            });
            t.fill_color = ca.color.map(|c| self.color_str(c));
            t.fill_tint = ca.tint;
            t.capitalization = ca.case.map(|c| {
                match c {
                    d::Case::Normal => "Normal",
                    d::Case::AllCaps => "AllCaps",
                    d::Case::SmallCaps => "SmallCaps",
                }
                .to_string()
            });
            t.position = ca.position.map(|c| {
                match c {
                    d::Position::Normal => "Normal",
                    d::Position::Superscript => "Superscript",
                    d::Position::Subscript => "Subscript",
                }
                .to_string()
            });
            t.underline = ca.underline;
            t.strike_thru = ca.strikethrough;
            t.horizontal_scale = ca.horizontal_scale;
            t.baseline_shift = ca.baseline_shift;
            t.applied_language = ca
                .language
                .as_ref()
                .and_then(|l| l.as_deref())
                .map(language_name);
            let font = ca.font.and_then(|f| f).and_then(|f| self.p.font(f));
            t.font_style = font_style_out(ca.bold, ca.italic, font.map(|f| f.style.as_str()));
            out.font = font.map(|f| f.family.clone());
        }
        out
    }

    fn style_props(&self, out: &TextOut, based_on: Option<(&str, &str)>) -> Vec<m::StyleChildNode> {
        let mut props = m::Properties::default();
        if let Some((ty, id)) = based_on {
            props.set_text("BasedOn", ty, id);
        }
        if let Some(f) = &out.font {
            props.set_text("AppliedFont", "string", f);
        }
        if out.auto_leading {
            props.set_text("Leading", "enumeration", "Auto");
        }
        if props.children.is_empty() {
            Vec::new()
        } else {
            vec![m::StyleChildNode::Properties(props)]
        }
    }

    fn export_styles(&mut self, doc: &mut IdmlDocument) {
        let p = self.p;
        let mut used: HashSet<String> = HashSet::new();
        for s in &p.para_styles {
            let name = unique_name(&s.name, &mut used);
            self.para_ids
                .insert(s.id, format!("ParagraphStyle/{}", encode_id(&name)));
        }
        let mut used_c: HashSet<String> = HashSet::new();
        for s in &p.char_styles {
            let name = unique_name(&s.name, &mut used_c);
            self.char_ids
                .insert(s.id, format!("CharacterStyle/{}", encode_id(&name)));
        }
        let mut pnodes = Vec::new();
        for s in &p.para_styles {
            let Some(id) = self.para_ids.get(&s.id).cloned() else {
                continue;
            };
            let out = self.text_out(Some(&s.para), Some(&s.char));
            let based = s
                .based_on
                .and_then(|b| self.para_ids.get(&b).cloned())
                .unwrap_or_else(|| format!("ParagraphStyle/{}", "$ID/[No paragraph style]"));
            let next = s
                .next_style
                .and_then(|n| self.para_ids.get(&n).cloned())
                .unwrap_or_else(|| id.clone());
            let name = id.trim_start_matches("ParagraphStyle/").to_string();
            let children = self.style_props(&out, Some(("object", &based)));
            pnodes.push(m::StyleChild::ParagraphStyle(m::ParagraphStyle {
                self_id: Some(id),
                name: Some(name),
                next_style: Some(next),
                imported: Some(false),
                text: out.attrs,
                children,
                ..m::ParagraphStyle::default()
            }));
        }
        let mut cnodes = Vec::new();
        for s in &p.char_styles {
            let Some(id) = self.char_ids.get(&s.id).cloned() else {
                continue;
            };
            let out = self.text_out(None, Some(&s.char));
            let based = s
                .based_on
                .and_then(|b| self.char_ids.get(&b).cloned())
                .unwrap_or_else(|| "CharacterStyle/$ID/[No character style]".into());
            let name = id.trim_start_matches("CharacterStyle/").to_string();
            let children = self.style_props(&out, Some(("object", &based)));
            cnodes.push(m::StyleChild::CharacterStyle(m::CharacterStyle {
                self_id: Some(id),
                name: Some(name),
                imported: Some(false),
                text: out.attrs,
                children,
                ..m::CharacterStyle::default()
            }));
        }
        let defaults = self.text_out(
            None,
            Some(&d::CharAttrs::from_format(&p.prefs.default_char)),
        );
        let Some(styles) = doc.styles.as_mut() else {
            return;
        };
        for c in &mut styles.children {
            let m::StylesChild::Group(g) = c else {
                continue;
            };
            match g.tag.as_str() {
                "RootParagraphStyleGroup" => {
                    for child in &mut g.children {
                        let m::StyleChild::ParagraphStyle(root) = child else {
                            continue;
                        };
                        if root.self_id.as_deref() != Some(NO_PARAGRAPH_STYLE) {
                            continue;
                        }
                        root.text.point_size = defaults.attrs.point_size;
                        root.text.fill_color = defaults.attrs.fill_color.clone();
                        if let Some(f) = &defaults.font {
                            if let Some(m::StyleChildNode::Properties(pr)) =
                                root.children.first_mut()
                            {
                                pr.set_text("AppliedFont", "string", f);
                            }
                        }
                    }
                    g.children.retain(|c| {
                        !matches!(c, m::StyleChild::ParagraphStyle(s)
                            if s.self_id.as_deref() == Some(NORMAL_PARAGRAPH_STYLE))
                    });
                    g.children.append(&mut pnodes);
                }
                "RootCharacterStyleGroup" => g.children.append(&mut cnodes),
                _ => {}
            }
        }
    }

    // --- stories ----------------------------------------------------------

    fn export_stories(&mut self, doc: &mut IdmlDocument) {
        let p = self.p;
        for s in &p.stories {
            self.story_ids.insert(s.id, format!("ust{}", s.id.0));
        }
        for s in &p.stories {
            let sid = format!("ust{}", s.id.0);
            let story = self.export_story(s, &sid);
            let path = format!("Stories/Story_{sid}.xml");
            doc.stories.push(m::StoryPart {
                header: part_header(&path, "idPkg:Story"),
                children: vec![m::StoryPartChild::Story(story)],
            });
            let dd = &mut doc.designmap.document;
            dd.story_list.get_or_insert_with(Vec::new).push(sid);
            dd.children.push(package_ref("idPkg:Story", &path));
        }
    }

    fn export_story(&self, s: &d::Story, sid: &str) -> m::Story {
        let mut out = m::Story::new(sid);
        if let Some(n) = &s.name {
            out.story_title = Some(n.clone());
        }
        let total = s.text.len();
        for pr in s.paragraphs() {
            let ends_nl = s.text[pr.clone()].ends_with('\n');
            let content_end = if ends_nl { pr.end - 1 } else { pr.end };
            let br = ends_nl && pr.end < total;
            let run = s.para_run_at(pr.start);
            let style = run
                .and_then(|r| r.style)
                .and_then(|id| self.para_ids.get(&id).cloned())
                .unwrap_or_else(|| NO_PARAGRAPH_STYLE.into());
            let mut psr = m::ParagraphStyleRange {
                applied_paragraph_style: Some(style),
                text: self.text_out(run.map(|r| &r.overrides), None).attrs,
                ..m::ParagraphStyleRange::default()
            };
            let mut segs: Vec<(usize, usize, Option<&d::Run<d::CharAttrs>>)> = Vec::new();
            let mut cursor = pr.start;
            for r in s
                .char_runs
                .iter()
                .filter(|r| r.end() > pr.start && r.start < content_end)
            {
                let a = r.start.max(cursor);
                let b = r.end().min(content_end);
                if a > cursor {
                    segs.push((cursor, a, None));
                }
                if b > a {
                    segs.push((a, b, Some(r)));
                    cursor = b;
                }
            }
            if cursor < content_end {
                segs.push((cursor, content_end, None));
            }
            let mut csrs: Vec<m::CharacterStyleRange> = Vec::new();
            for (a, b, r) in segs {
                let to = self.text_out(None, r.map(|r| &r.overrides));
                let style = r
                    .and_then(|r| r.style)
                    .and_then(|id| self.char_ids.get(&id).cloned())
                    .unwrap_or_else(|| NO_CHARACTER_STYLE.into());
                let mut csr = m::CharacterStyleRange {
                    applied_character_style: Some(style),
                    text: to.attrs.clone(),
                    ..m::CharacterStyleRange::default()
                };
                let mut props = m::Properties::default();
                if let Some(f) = &to.font {
                    props.set_text("AppliedFont", "string", f);
                }
                if to.auto_leading {
                    props.set_text("Leading", "enumeration", "Auto");
                }
                if !props.children.is_empty() {
                    csr.children.push(m::TextNode::Properties(props));
                }
                csr.children.extend(content_nodes(&s.text[a..b]));
                csrs.push(csr);
            }
            if br {
                if csrs.is_empty() {
                    csrs.push(m::CharacterStyleRange {
                        applied_character_style: Some(NO_CHARACTER_STYLE.into()),
                        ..m::CharacterStyleRange::default()
                    });
                }
                if let Some(last) = csrs.last_mut() {
                    last.children.push(m::TextNode::Br(m::Br::default()));
                }
            } else if csrs.is_empty() {
                csrs.push(m::CharacterStyleRange {
                    applied_character_style: Some(NO_CHARACTER_STYLE.into()),
                    ..m::CharacterStyleRange::default()
                });
            }
            psr.children = csrs
                .into_iter()
                .map(m::TextNode::CharacterStyleRange)
                .collect();
            psr.apply_world_ready_default();
            out.children.push(m::TextNode::ParagraphStyleRange(psr));
        }
        out
    }

    // --- items ------------------------------------------------------------

    fn shape_attrs(&self, fill: Option<&d::Fill>, stroke: Option<&d::Stroke>) -> ShapeAttrs {
        let mut extra = Vec::new();
        let fill_color = match fill {
            Some(f) if f.pattern != d::FillPattern::None => {
                if f.tint < 100.0 {
                    extra.push(("FillTint".into(), f.tint.to_string()));
                }
                Some(if f.pattern == d::FillPattern::Paper {
                    "Color/Paper".to_string()
                } else {
                    self.color_str(f.color)
                })
            }
            _ => Some("Swatch/None".into()),
        };
        let (stroke_color, weight) = match stroke {
            Some(s) if s.style != d::StrokeStyle::None => {
                if s.tint < 100.0 {
                    extra.push(("StrokeTint".into(), s.tint.to_string()));
                }
                let ty = match s.style {
                    d::StrokeStyle::Dashed => Some("StrokeStyle/$ID/Dashed"),
                    d::StrokeStyle::Dotted => Some("StrokeStyle/$ID/Dotted"),
                    d::StrokeStyle::ThickThin => Some("StrokeStyle/$ID/ThickThin"),
                    d::StrokeStyle::ThinThick => Some("StrokeStyle/$ID/ThinThick"),
                    d::StrokeStyle::Triple => Some("StrokeStyle/$ID/ThinThickThin"),
                    d::StrokeStyle::Double => Some("StrokeStyle/$ID/ThickThick"),
                    _ => None,
                };
                if let Some(ty) = ty {
                    extra.push(("StrokeType".into(), ty.into()));
                }
                (Some(self.color_str(s.color)), Some(s.width))
            }
            Some(s) => (Some("Swatch/None".into()), Some(s.width)),
            None => (Some("Swatch/None".into()), None),
        };
        ShapeAttrs {
            fill_color,
            stroke_color,
            stroke_weight: weight,
            extra,
        }
    }

    fn frame_id(&self, id: d::ItemId) -> String {
        format!("uit{}", id.0)
    }

    fn link_id(&self, id: Option<d::ItemId>) -> String {
        id.filter(|i| self.p.find_item(*i).is_some())
            .map_or_else(|| "n".into(), |i| self.frame_id(i))
    }

    fn image_child(&self, item: &d::Item, r: &d::ImageRef) -> m::ItemChild {
        let tag = match r.format.to_ascii_lowercase().as_str() {
            "pdf" => "PDF",
            "eps" => "EPS",
            "wmf" => "WMF",
            "pict" => "PICT",
            _ => "Image",
        };
        let mut img = m::Image {
            tag: tag.into(),
            self_id: Some(format!("{}_img", self.frame_id(item.id))),
            item_transform: Some(m::IDENTITY),
            ..m::Image::default()
        };
        if let Some(uri) = &r.link {
            img.children.push(m::ImageChild::Link(m::Link {
                self_id: Some(format!("{}_lnk", self.frame_id(item.id))),
                link_resource_uri: Some(uri.clone()),
                link_resource_format: (!r.format.is_empty())
                    .then(|| format!("$ID/{}", r.format.to_ascii_uppercase())),
                ..m::Link::default()
            }));
        }
        m::ItemChild::Image(img)
    }

    fn export_item(&self, item: &d::Item, xf: m::Transform) -> Option<m::PageItem> {
        let aff = item.transform.to_affine(&item.bounds);
        let layer = self
            .layers
            .get(&item.layer)
            .cloned()
            .unwrap_or_else(|| self.first_layer.clone());
        let id = self.frame_id(item.id);
        let name = item.name.clone();
        let locked = item.locked.then_some(true);
        let visible = item.non_printing.then_some(false);
        let tp = |p: &d::Point| {
            let q = aff.apply(*p);
            (q.x, q.y)
        };
        let rect_path = |r: &d::Rect| {
            let pts: Vec<(f64, f64)> = r.corners().iter().map(&tp).collect();
            poly_path(&pts, false)
        };
        let shape = |tag: &str,
                     path: m::GeometryPath,
                     fill: Option<&d::Fill>,
                     stroke: Option<&d::Stroke>,
                     child: Option<m::ItemChild>| {
            let ShapeAttrs {
                fill_color,
                stroke_color,
                stroke_weight,
                extra,
            } = self.shape_attrs(fill, stroke);
            let mut props = m::Properties::default();
            props.set_path_geometry(&[path]);
            let mut children = vec![m::ItemChild::Properties(props)];
            children.extend(child);
            m::PageItem::Shape(m::Shape {
                tag: tag.into(),
                self_id: Some(id.clone()),
                name: name.clone(),
                content_type: Some(
                    if matches!(tag, "GraphicLine") {
                        "Unassigned"
                    } else {
                        "GraphicType"
                    }
                    .into(),
                ),
                item_layer: Some(layer.clone()),
                item_transform: Some(xf),
                fill_color,
                stroke_color,
                stroke_weight,
                visible,
                locked,
                extra,
                children,
                ..m::Shape::default()
            })
        };
        let text_frame = |tb: &d::TextBlock,
                          path: m::GeometryPath,
                          fill: Option<&d::Fill>,
                          stroke: Option<&d::Stroke>| {
            let ShapeAttrs {
                fill_color,
                stroke_color,
                stroke_weight,
                extra,
            } = self.shape_attrs(fill, stroke);
            let mut props = m::Properties::default();
            props.set_path_geometry(&[path]);
            let pref = m::TextFramePreference {
                text_column_count: Some(tb.columns.count.max(1)),
                text_column_gutter: Some(tb.columns.gutter),
                inset_spacing: Some(vec![
                    tb.inset.top,
                    tb.inset.left,
                    tb.inset.bottom,
                    tb.inset.right,
                ]),
                vertical_justification: Some(
                    match tb.vertical_alignment {
                        d::VerticalAlignment::Top => "TopAlign",
                        d::VerticalAlignment::Center => "CenterAlign",
                        d::VerticalAlignment::Bottom => "BottomAlign",
                        d::VerticalAlignment::Justify => "JustifyAlign",
                    }
                    .into(),
                ),
                ..m::TextFramePreference::default()
            };
            m::PageItem::TextFrame(m::TextFrame {
                self_id: Some(id.clone()),
                name: name.clone(),
                parent_story: self.story_ids.get(&tb.story).cloned(),
                previous_text_frame: Some(self.link_id(tb.prev)),
                next_text_frame: Some(self.link_id(tb.next)),
                content_type: Some("TextType".into()),
                item_layer: Some(layer.clone()),
                item_transform: Some(xf),
                fill_color,
                stroke_color,
                stroke_weight,
                visible,
                locked,
                extra,
                children: vec![
                    m::ItemChild::Properties(props),
                    m::ItemChild::TextFramePreference(pref),
                ],
                ..m::TextFrame::default()
            })
        };
        match &item.kind {
            d::ItemKind::TextBlock(tb) => Some(text_frame(tb, rect_path(&item.bounds), None, None)),
            d::ItemKind::Rect(r) => Some(shape(
                "Rectangle",
                rect_path(&item.bounds),
                Some(&r.fill),
                Some(&r.stroke),
                None,
            )),
            d::ItemKind::Ellipse(e) => Some(shape(
                "Oval",
                ellipse_path(&item.bounds, &aff),
                Some(&e.fill),
                Some(&e.stroke),
                None,
            )),
            d::ItemKind::Polygon(pg) => {
                let pts: Vec<(f64, f64)> = pg.points.iter().map(&tp).collect();
                if pts.is_empty() {
                    return None;
                }
                Some(shape(
                    "Polygon",
                    poly_path(&pts, !pg.closed),
                    Some(&pg.fill),
                    Some(&pg.stroke),
                    None,
                ))
            }
            d::ItemKind::Line(l) => Some(shape(
                "GraphicLine",
                poly_path(&[tp(&l.start), tp(&l.end)], true),
                None,
                Some(&l.stroke),
                None,
            )),
            d::ItemKind::Frame(f) => {
                let path = match &f.shape {
                    d::FrameShape::Rect => rect_path(&item.bounds),
                    d::FrameShape::Ellipse => ellipse_path(&item.bounds, &aff),
                    d::FrameShape::Polygon(pts) => {
                        let pts: Vec<(f64, f64)> = pts.iter().map(&tp).collect();
                        poly_path(&pts, false)
                    }
                };
                match &f.content {
                    Some(d::FrameContent::Text(tb)) => {
                        Some(text_frame(tb, path, Some(&f.fill), Some(&f.stroke)))
                    }
                    Some(d::FrameContent::Image(r)) => {
                        let tag = if matches!(f.shape, d::FrameShape::Ellipse) {
                            "Oval"
                        } else {
                            "Rectangle"
                        };
                        Some(shape(
                            tag,
                            path,
                            Some(&f.fill),
                            Some(&f.stroke),
                            Some(self.image_child(item, r)),
                        ))
                    }
                    None => {
                        let tag = match f.shape {
                            d::FrameShape::Ellipse => "Oval",
                            d::FrameShape::Polygon(_) => "Polygon",
                            d::FrameShape::Rect => "Rectangle",
                        };
                        Some(shape(tag, path, Some(&f.fill), Some(&f.stroke), None))
                    }
                }
            }
            d::ItemKind::Image(r) => Some(shape(
                "Rectangle",
                rect_path(&item.bounds),
                None,
                None,
                Some(self.image_child(item, r)),
            )),
            d::ItemKind::Group(kids) => {
                let children: Vec<m::ItemChild> = kids
                    .iter()
                    .filter_map(|k| self.export_item(k, m::IDENTITY))
                    .map(m::ItemChild::Item)
                    .collect();
                Some(m::PageItem::Group(m::Group {
                    self_id: Some(id),
                    name,
                    item_layer: Some(layer),
                    item_transform: Some(xf),
                    visible,
                    locked,
                    children,
                    ..m::Group::default()
                }))
            }
        }
    }

    fn export_guides(&mut self, guides: &[d::Guide], page_index: i32) -> Vec<m::SpreadChild> {
        guides
            .iter()
            .map(|g| {
                self.guide_counter += 1;
                m::SpreadChild::Guide(m::Guide {
                    self_id: Some(format!("ugd{}", self.guide_counter)),
                    orientation: Some(
                        match g.axis {
                            d::Axis::Horizontal => "Horizontal",
                            d::Axis::Vertical => "Vertical",
                        }
                        .into(),
                    ),
                    location: Some(g.position_pt),
                    fit_to_page: Some(true),
                    item_layer: Some(self.first_layer.clone()),
                    page_index: Some(page_index),
                    locked: Some(g.locked),
                    ..m::Guide::default()
                })
            })
            .collect()
    }

    // --- masters, pages, preferences --------------------------------------

    fn export_masters(&mut self, doc: &mut IdmlDocument) {
        let p = self.p;
        let (w, h) = (p.setup.width_pt, p.setup.height_pt);
        for mp in &p.masters {
            self.master_ids.insert(mp.id, format!("um{}", mp.id.0));
        }
        let insert_at = doc
            .designmap
            .document
            .children
            .iter()
            .position(|c| matches!(c, m::DocChild::PackageRef(r) if r.kind == "idPkg:Spread"))
            .unwrap_or(doc.designmap.document.children.len());
        for (offset, mp) in p.masters.iter().enumerate() {
            let id = self.master_ids.get(&mp.id).cloned().unwrap_or_default();
            let sides: Vec<(&d::MasterSide, f64)> = match &mp.left {
                Some(l) => vec![(l, -w), (&mp.right, 0.0)],
                None => vec![(&mp.right, 0.0)],
            };
            let (prefix, base) = mp
                .name
                .split_once('-')
                .map_or(("A", mp.name.as_str()), |(a, b)| (a, b));
            let mut children = Vec::new();
            let mut items = Vec::new();
            let mut guides = Vec::new();
            for (i, (side, tx)) in sides.iter().enumerate() {
                let page_t: m::Transform = [1.0, 0.0, 0.0, 1.0, *tx, -h / 2.0];
                children.push(m::SpreadChild::Page(m::Page {
                    self_id: Some(format!("ump{}_{i}", mp.id.0)),
                    name: Some(prefix.to_string()),
                    applied_master: Some("n".into()),
                    item_transform: Some(page_t),
                    geometric_bounds: Some([0.0, 0.0, h, w]),
                    ..m::Page::default()
                }));
                guides.extend(self.export_guides(&side.guides, i32::try_from(i + 1).unwrap_or(1)));
                items.extend(
                    side.items
                        .iter()
                        .filter_map(|it| self.export_item(it, page_t))
                        .map(m::SpreadChild::Item),
                );
            }
            children.extend(guides);
            children.extend(items);
            let based = mp
                .based_on
                .and_then(|b| self.master_ids.get(&b).cloned())
                .unwrap_or_else(|| "n".into());
            let ms = m::MasterSpread {
                self_id: Some(id.clone()),
                name: Some(format!("{prefix}-{base}")),
                name_prefix: Some(prefix.to_string()),
                base_name: Some(base.to_string()),
                based_on: Some(based),
                page_count: Some(u32::try_from(sides.len()).unwrap_or(1)),
                item_transform: Some(m::IDENTITY),
                show_master_items: Some(true),
                children,
                ..m::MasterSpread::default()
            };
            let path = format!("MasterSpreads/MasterSpread_{id}.xml");
            doc.master_spreads.push(m::MasterSpreadPart {
                header: part_header(&path, "idPkg:MasterSpread"),
                children: vec![m::MasterSpreadPartChild::MasterSpread(ms)],
            });
            doc.designmap
                .document
                .children
                .insert(insert_at + offset, package_ref("idPkg:MasterSpread", &path));
        }
    }

    fn export_pages(&mut self, doc: &mut IdmlDocument) {
        let p = self.p;
        let (w, h) = (p.setup.width_pt, p.setup.height_pt);
        let page_t: m::Transform = [1.0, 0.0, 0.0, 1.0, 0.0, -h / 2.0];
        for (i, page) in p.pages.iter().enumerate() {
            let guides = self.export_guides(&page.guides, 1);
            let items: Vec<m::SpreadChild> = page
                .items
                .iter()
                .filter_map(|it| self.export_item(it, page_t))
                .map(m::SpreadChild::Item)
                .collect();
            let master = page
                .master
                .and_then(|mid| self.master_ids.get(&mid).cloned())
                .unwrap_or_else(|| "n".into());
            let r = p.setup.margin_rect(page.number);
            let Some(spread) = doc.spreads.get_mut(i).and_then(|sp| {
                sp.children.iter_mut().find_map(|c| match c {
                    m::SpreadPartChild::Spread(s) => Some(s),
                    _ => None,
                })
            }) else {
                continue;
            };
            spread.show_master_items = Some(!page.hide_master_items);
            for c in &mut spread.children {
                if let m::SpreadChild::Page(pg) = c {
                    pg.name = Some(page.number.to_string());
                    pg.applied_master = Some(master.clone());
                    pg.children
                        .push(m::PageChild::MarginPreference(m::MarginPreference {
                            column_count: Some(p.setup.columns.count.max(1)),
                            column_gutter: Some(p.setup.columns.gutter),
                            top: Some(r.top()),
                            bottom: Some(h - r.bottom()),
                            left: Some(r.left()),
                            right: Some(w - r.right()),
                            ..m::MarginPreference::default()
                        }));
                }
            }
            spread.children.extend(guides);
            spread.children.extend(items);
        }
    }

    fn export_preferences(&self, doc: &mut IdmlDocument) {
        let p = self.p;
        if let Some(prefs) = doc.preferences.as_mut() {
            for c in &mut prefs.children {
                let m::PreferencesChild::DocumentPreference(dp) = c else {
                    continue;
                };
                dp.document_bleed_top_offset = Some(p.setup.bleed.top);
                dp.document_bleed_bottom_offset = Some(p.setup.bleed.bottom);
                dp.document_bleed_inside_or_left_offset = Some(p.setup.bleed.inside);
                dp.document_bleed_outside_or_right_offset = Some(p.setup.bleed.outside);
            }
        }
        if p.setup.start_page_number != 1 && !p.pages.is_empty() {
            doc.designmap
                .document
                .children
                .push(m::DocChild::Section(m::Section {
                    self_id: Some("usec0".into()),
                    name: Some(String::new()),
                    marker: Some(String::new()),
                    page_start: Some("upg0".into()),
                    continue_numbering: Some(false),
                    page_number_start: i32::try_from(p.setup.start_page_number).ok(),
                    ..m::Section::default()
                }));
        }
    }
}

//! PageMaker 7 dialogs: each fills its form from the publication and applies
//! it on OK. Dialogs open on a stack, so Document Setup ▸ Numbers… or
//! Paragraph ▸ Spacing… sit over their parent as in PageMaker.

use egui::{Color32, Context, Pos2, Rect, Stroke, Vec2};
use puta_core::document::*;
use puta_core::page_sizes;
use puta_core::units::{Measurement, Unit};

use super::engine::{self, Event, Form, Layout};
use super::layouts as L;
use crate::app::PutaApp;
use crate::ops;
use crate::state::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pm {
    DocSetup,
    PageNumbering,
    Character,
    Paragraph,
    Spacing,
    Hyphenation,
    ColumnGuides,
    InsertPages,
    RemovePages,
    GoToPage,
    RoundedCorners,
    Polygon,
    FillStroke,
    OtherSize,
    OtherLeading,
    OtherWidth,
    OtherView,
    Pdf,
}

/// Values a dialog carries besides its controls.
#[derive(Clone, Debug, Default)]
pub struct Extra {
    pub setup: Option<PageSetup>,
    pub ch0: Option<CharFormat>,
    pub pa0: Option<ParaFormat>,
    pub spacing: Option<(Spacing, LeadingMethod, f64)>,
    pub pdf_tab: u8,
    pub pdf_docinfo: Option<Form>,
}

pub struct PmDlg {
    pub which: Pm,
    pub form: Form,
    pub extra: Extra,
}

const SIZES: [&str; 18] = [
    "6", "7", "8", "9", "10", "11", "12", "14", "18", "24", "30", "36", "48", "60", "72", "96",
    "120", "144",
];

fn unit_word(u: Unit) -> &'static str {
    match u {
        Unit::Inches => "inches",
        Unit::Millimeters => "millimeters",
        Unit::Picas => "picas",
        Unit::Ciceros => "ciceros",
        Unit::Points => "points",
    }
}

fn fmt_len(pt: f64, u: Unit) -> String {
    match u {
        Unit::Picas | Unit::Ciceros => Measurement::from_points(pt, u).format(),
        _ => {
            let v = u.from_points(pt);
            let d = if u == Unit::Millimeters { 1 } else { 3 };
            let s = format!("{v:.d$}");
            let s = s.trim_end_matches('0').trim_end_matches('.');
            if s == "-0" {
                "0".into()
            } else {
                s.to_string()
            }
        }
    }
}

fn parse_len(s: &str, u: Unit) -> Option<f64> {
    Measurement::parse_with_default(s.trim(), u)
        .ok()
        .map(|m| m.points)
}

fn color_names(publ: &puta_core::Publication) -> Vec<String> {
    publ.colors.iter().map(|c| c.name.clone()).collect()
}

fn color_by_name(publ: &puta_core::Publication, n: &str) -> Option<ColorId> {
    publ.colors.iter().find(|c| c.name == n).map(|c| c.id)
}

const TINTS: [&str; 11] = [
    "0", "10", "20", "30", "40", "50", "60", "70", "80", "90", "100",
];
const FILLS: [&str; 9] = [
    "None",
    "Paper",
    "Solid",
    "Horizontal",
    "Vertical",
    "Diagonal up",
    "Diagonal down",
    "Cross",
    "Diagonal cross",
];
const STROKES: [&str; 12] = [
    "None",
    "Hairline",
    ".5pt",
    "1pt",
    "2pt",
    "4pt",
    "6pt",
    "8pt",
    "12pt",
    "Dashed 1pt",
    "Dotted 1pt",
    "Double 4pt",
];

fn new_form(l: Layout, unit: Unit) -> Form {
    let mut f = Form::new(l);
    for c in l.c {
        if c.1 == "inches" {
            f.label(c.2, unit_word(unit));
        }
    }
    f
}

impl PutaApp {
    fn unit(&self) -> Unit {
        self.doc().map_or(Unit::Inches, |d| d.publ.prefs.units)
    }

    pub fn pm_open(&mut self, which: Pm) {
        let unit = self.unit();
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        let mut extra = Extra::default();
        let form = match which {
            Pm::DocSetup => {
                let s = d.publ.setup.clone();
                let mut f = new_form(L::DOC_SETUP, unit);
                f.title = Some("Document Setup".into());
                let mut sizes: Vec<String> = ["Letter", "Legal", "Tabloid", "A4", "A3", "A5", "B5"]
                    .iter()
                    .map(|x| x.to_string())
                    .collect();
                sizes.extend(page_sizes::all().iter().map(|p| p.name.clone()));
                sizes.dedup();
                sizes.push("Custom".into());
                f.options(19, sizes);
                f.set_s(19, size_name(&s));
                f.set_s(12, fmt_len(s.width_pt, unit));
                f.set_s(13, fmt_len(s.height_pt, unit));
                f.radio(if s.orientation == Orientation::Wide {
                    15
                } else {
                    14
                });
                f.set_b(16, s.double_sided);
                f.set_b(17, s.facing_pages);
                f.set_b(29, false);
                f.set_b(18, false);
                f.set_s(4, d.publ.pages.len().to_string());
                f.set_s(5, s.start_page_number.to_string());
                f.set_s(6, fmt_len(s.margins.inside, unit));
                f.set_s(7, fmt_len(s.margins.outside, unit));
                f.set_s(8, fmt_len(s.margins.top, unit));
                f.set_s(9, fmt_len(s.margins.bottom, unit));
                f.options(
                    10,
                    ["72", "96", "300", "600", "1200", "1270", "2400", "2540"],
                );
                f.editable.insert(10);
                f.set_s(10, s.target_resolution.to_string());
                f.options(11, ["Acrobat Distiller", "PostScript printer"]);
                f.set_s(11, "Acrobat Distiller");
                sync_sides(&mut f);
                extra.setup = Some(s);
                f
            }
            Pm::PageNumbering => {
                let mut f = new_form(L::PAGE_NUMBERING, unit);
                f.title = Some("Page Numbering".into());
                let s = self
                    .pm
                    .last()
                    .and_then(|p| p.extra.setup.clone())
                    .unwrap_or_default();
                f.radio(match s.number_style {
                    NumberStyle::Arabic => 3,
                    NumberStyle::UpperRoman => 4,
                    NumberStyle::LowerRoman => 5,
                    NumberStyle::UpperAlpha => 6,
                    NumberStyle::LowerAlpha => 7,
                });
                f.set_s(8, s.toc_prefix.clone());
                f
            }
            Pm::Character => {
                let ch = ops::current_char(d);
                let mut f = new_form(L::CHARACTER, unit);
                let mut fams = self.engine.families();
                fams.sort();
                f.options(10, fams);
                f.set_s(10, ops::font_family(&d.publ, &ch));
                f.options(4, SIZES);
                f.editable.insert(4);
                f.set_f(4, ch.size, 1);
                let mut lead = vec!["Auto".to_string()];
                lead.extend(SIZES.iter().map(|s| s.to_string()));
                f.options(6, lead);
                f.editable.insert(6);
                match ch.leading {
                    Leading::Auto => f.set_s(6, "Auto"),
                    Leading::Fixed(v) => f.set_f(6, v, 1),
                }
                f.options(8, ["70", "80", "90", "Normal", "110", "120", "130"]);
                f.editable.insert(8);
                if (ch.horizontal_scale - 100.0).abs() < 0.01 {
                    f.set_s(8, "Normal");
                } else {
                    f.set_f(8, ch.horizontal_scale, 1);
                }
                f.options(15, color_names(&d.publ));
                f.set_s(
                    15,
                    d.publ
                        .color(ch.color)
                        .map(|c| c.name.clone())
                        .unwrap_or_default(),
                );
                f.options(26, TINTS);
                f.editable.insert(26);
                f.set_f(26, ch.tint, 0);
                f.options(13, ["Normal", "Superscript", "Subscript"]);
                f.set_s(
                    13,
                    match ch.position {
                        Position::Superscript => "Superscript",
                        Position::Subscript => "Subscript",
                        _ => "Normal",
                    },
                );
                f.options(12, ["Normal", "All caps", "Small caps"]);
                f.set_s(
                    12,
                    match ch.case {
                        Case::AllCaps => "All caps",
                        Case::SmallCaps => "Small caps",
                        _ => "Normal",
                    },
                );
                f.options(
                    14,
                    [
                        "No track",
                        "Very loose",
                        "Loose",
                        "Normal",
                        "Tight",
                        "Very tight",
                    ],
                );
                f.set_s(14, tracking_name(ch.tracking));
                f.options(24, ["Break", "No break"]);
                f.set_s(24, if ch.no_break { "No break" } else { "Break" });
                let normal =
                    !(ch.bold || ch.italic || ch.underline || ch.reverse || ch.strikethrough);
                f.set_b(16, normal);
                f.set_t(17, Some(ch.bold));
                f.set_t(18, Some(ch.italic));
                f.set_t(20, Some(ch.underline));
                f.set_t(23, Some(ch.reverse));
                f.set_t(21, Some(ch.strikethrough));
                f.disabled.insert(3);
                extra.ch0 = Some(ch);
                f
            }
            Pm::Paragraph => {
                let pa = ops::current_para(d);
                let mut f = new_form(L::PARAGRAPH, unit);
                f.set_s(20, fmt_len(pa.left_indent, unit));
                f.set_s(21, fmt_len(pa.first_indent, unit));
                f.set_s(22, fmt_len(pa.right_indent, unit));
                f.set_s(23, fmt_len(pa.space_before, unit));
                f.set_s(24, fmt_len(pa.space_after, unit));
                f.options(5, ["Left", "Center", "Right", "Justify", "Force justify"]);
                f.set_s(5, align_name(pa.alignment));
                f.options(
                    6,
                    [
                        "US English",
                        "UK English",
                        "Kannada",
                        "Hindi",
                        "Sanskrit",
                        "Telugu",
                        "Tamil",
                    ],
                );
                f.set_s(
                    6,
                    pa.dictionary.clone().unwrap_or_else(|| "US English".into()),
                );
                f.set_t(16, Some(pa.keep_together));
                f.set_t(15, Some(pa.column_break_before));
                f.set_t(14, Some(pa.page_break_before));
                f.set_t(19, Some(pa.include_in_toc));
                f.set_t(17, Some(pa.keep_with_next > 0));
                f.set_s(8, pa.keep_with_next.max(1).to_string());
                f.set_t(7, Some(pa.widow_control > 0));
                f.set_s(9, pa.widow_control.max(1).to_string());
                f.set_t(12, Some(pa.orphan_control > 0));
                f.set_s(10, pa.orphan_control.max(1).to_string());
                f.disabled.insert(3);
                extra.spacing = Some((pa.spacing.clone(), pa.leading_method, pa.auto_leading_pct));
                extra.pa0 = Some(pa);
                f
            }
            Pm::Spacing => {
                let (sp, lm, auto) = self
                    .pm
                    .last()
                    .and_then(|p| p.extra.spacing.clone())
                    .unwrap_or_else(|| {
                        let pa = ops::current_para(d);
                        (pa.spacing, pa.leading_method, pa.auto_leading_pct)
                    });
                let mut f = new_form(L::SPACING, unit);
                for (id, v) in [
                    (4, sp.word_min),
                    (5, sp.word_desired),
                    (6, sp.word_max),
                    (7, sp.letter_min),
                    (8, sp.letter_desired),
                    (9, sp.letter_max),
                ] {
                    f.set_f(id, v, 0);
                }
                f.set_b(26, true);
                f.set_f(27, auto, 0);
                f.radio(match lm {
                    LeadingMethod::TopOfCaps => 31,
                    LeadingMethod::Baseline => 32,
                    _ => 30,
                });
                f.set_s(34, "0");
                f
            }
            Pm::Hyphenation => {
                let pa = ops::current_para(d);
                let h = &pa.hyphenation;
                let mut f = new_form(L::HYPHENATION, unit);
                f.radio(if h.enabled { 3 } else { 4 });
                f.radio(if !h.dictionary { 7 } else { 9 });
                f.set_s(
                    5,
                    if h.max_consecutive == 0 {
                        "No limit".into()
                    } else {
                        h.max_consecutive.to_string()
                    },
                );
                f.set_s(6, fmt_len(h.zone, unit));
                f.disabled.insert(15);
                f
            }
            Pm::ColumnGuides => {
                let s = &d.publ.setup;
                let mut f = new_form(L::COLUMN_GUIDES, unit);
                f.set_s(5, s.columns.count.to_string());
                f.set_s(6, s.columns.count.to_string());
                f.set_s(7, fmt_len(s.columns.gutter, unit));
                f.set_s(8, fmt_len(s.columns.gutter, unit));
                f.set_b(9, false);
                f.set_b(13, false);
                f.hidden.extend([3, 4, 6, 8, 11]);
                if s.double_sided {
                    f.disabled.remove(&9);
                } else {
                    f.disabled.insert(9);
                }
                f
            }
            Pm::InsertPages => {
                let mut f = new_form(L::INSERT_PAGES, unit);
                f.set_s(7, "1");
                f.options(5, ["before", "after", "between"]);
                f.set_s(5, "after");
                let masters: Vec<String> = d.publ.masters.iter().map(|m| m.name.clone()).collect();
                f.options(3, masters.clone());
                f.options(4, masters);
                let dm = d
                    .publ
                    .masters
                    .first()
                    .map(|m| m.name.clone())
                    .unwrap_or_default();
                f.set_s(3, dm.clone());
                f.set_s(4, dm);
                f.hidden.extend([15, 16, 4]);
                f
            }
            Pm::RemovePages => {
                let mut f = new_form(L::REMOVE_PAGES, unit);
                let cur = d.publ.pages.get(d.current_page).map_or(1, |p| p.number);
                f.set_s(5, cur.to_string());
                f.set_s(6, cur.to_string());
                f
            }
            Pm::GoToPage => {
                let mut f = new_form(L::GO_TO_PAGE, unit);
                let cur = d.publ.pages.get(d.current_page).map_or(1, |p| p.number);
                f.set_s(6, cur.to_string());
                f.radio(4);
                f.options(10, d.publ.masters.iter().map(|m| m.name.clone()));
                f.set_s(
                    10,
                    d.publ
                        .masters
                        .first()
                        .map(|m| m.name.clone())
                        .unwrap_or_default(),
                );
                f.radio(12);
                f
            }
            Pm::RoundedCorners => {
                let mut f = new_form(L::ROUNDED_CORNERS, unit);
                let cur = d
                    .selected_items()
                    .first()
                    .and_then(|i| match &i.kind {
                        ItemKind::Rect(r) => Some(r.corners),
                        _ => None,
                    })
                    .unwrap_or(CornerStyle::Square);
                let k = match cur {
                    CornerStyle::Rounded(r) => {
                        RADII.iter().position(|x| (x - r).abs() < 0.5).unwrap_or(0) as u16
                    }
                    _ => 0,
                };
                f.set_b(3 + k, true);
                f
            }
            Pm::Polygon => {
                let mut f = new_form(L::POLYGON, unit);
                let (sides, star) = d
                    .selected_items()
                    .first()
                    .and_then(|i| match &i.kind {
                        ItemKind::Polygon(p) => {
                            Some((p.sides.unwrap_or(d.polygon_sides), p.star_inset_pct))
                        }
                        _ => None,
                    })
                    .unwrap_or((d.polygon_sides, 0.0));
                f.set_s(3, sides.to_string());
                f.set_n(4, sides as i32, 3, 100);
                f.set_f(5, star, 0);
                f.set_n(6, star as i32, 0, 100);
                f
            }
            Pm::FillStroke => {
                let mut f = new_form(L::FILL_STROKE, unit);
                let it = d.selected_items().first().map(|i| (*i).clone());
                let fill = it.as_ref().and_then(fill_of).unwrap_or_default();
                let st = it.as_ref().and_then(stroke_of).unwrap_or_default();
                f.options(5, FILLS);
                f.set_s(5, fill_name(fill.pattern));
                f.options(7, color_names(&d.publ));
                f.set_s(
                    7,
                    d.publ
                        .color(fill.color)
                        .map(|c| c.name.clone())
                        .unwrap_or_default(),
                );
                f.options(22, TINTS);
                f.editable.insert(22);
                f.set_f(22, fill.tint, 0);
                f.set_t(12, Some(fill.overprint));
                f.options(9, STROKES);
                f.set_s(9, stroke_name(&st));
                f.options(11, color_names(&d.publ));
                f.set_s(
                    11,
                    d.publ
                        .color(st.color)
                        .map(|c| c.name.clone())
                        .unwrap_or_default(),
                );
                f.options(24, TINTS);
                f.editable.insert(24);
                f.set_f(24, st.tint, 0);
                f.set_t(14, Some(st.overprint));
                f.set_t(19, Some(st.transparent_bg));
                f.set_t(20, Some(st.reverse));
                f
            }
            Pm::OtherSize | Pm::OtherLeading | Pm::OtherWidth | Pm::OtherView => {
                let (l, title, v) = match which {
                    Pm::OtherSize => (L::OTHER_SIZE, "Other Point Size", ops::current_char(d).size),
                    Pm::OtherLeading => (
                        L::OTHER_LEADING,
                        "Other Leading",
                        match ops::current_char(d).leading {
                            Leading::Fixed(v) => v,
                            Leading::Auto => ops::current_char(d).size * 1.2,
                        },
                    ),
                    Pm::OtherWidth => (
                        L::OTHER_WIDTH,
                        "Other Character Width",
                        ops::current_char(d).horizontal_scale,
                    ),
                    _ => (L::OTHER_VIEW, "Other View Size", f64::from(d.zoom * 100.0)),
                };
                let mut f = new_form(l, unit);
                f.title = Some(title.into());
                f.set_f(3, v, 1);
                f
            }
            Pm::Pdf => {
                let mut f = Form::new(L::PDF_OPTIONS);
                f.options(1344, ["[Default]", "Screen", "Print", "Press"]);
                f.set_s(1344, "[Default]");
                f.disabled.extend([1349, 1350, 1351]);
                let mut g = Form::new(L::PDF_GENERAL);
                g.options(1343, ["Print", "Screen", "Press", "eBook"]);
                g.set_s(1343, "Print");
                g.disabled.insert(1134);
                g.disabled.insert(1355);
                g.radio(1356);
                g.set_s(1027, format!("1-{}", d.publ.pages.len().max(1)));
                g.options(1139, ["Same as publication"]);
                g.set_s(1139, "Same as publication");
                g.options(1137, ["Acrobat Distiller"]);
                g.set_s(1137, "Acrobat Distiller");
                g.set_b(1360, false);
                g.set_b(1175, false);
                g.disabled.insert(1360);
                g.disabled.insert(1175);
                let mut i = Form::new(L::PDF_DOCINFO);
                i.set_s(1160, d.publ.title.clone());
                i.set_s(1161, d.publ.metadata.subject.clone());
                i.set_s(1162, d.publ.metadata.author.clone());
                i.set_s(1163, d.publ.metadata.keywords.join(", "));
                i.radio(1021);
                i.disabled.extend([1019, 1021, 1033]);
                extra.pdf_docinfo = Some(i);
                // The General page is the dialog's body; tabs swap it with Doc. Info.
                extra.setup = None;
                self.pm.push(PmDlg {
                    which,
                    form: f,
                    extra,
                });
                self.pm_pdf_general = Some(g);
                return;
            }
        };
        self.pm.push(PmDlg { which, form, extra });
    }

    /// Draws the open dialogs (the top one takes input) and acts on OK/Cancel.
    pub fn pm_ui(&mut self, ctx: &Context) {
        if self.pm.is_empty() {
            return;
        }
        let n = self.pm.len();
        let mut events = Vec::new();
        for (i, dlg) in self.pm.iter_mut().enumerate() {
            let which = dlg.which;
            let poly = (dlg.form.n(4), dlg.form.n(6));
            let mut paint = |p: &egui::Painter, id: u16, r: Rect, on: bool| {
                paint_custom(p, which, id, r, on, poly)
            };
            if which == Pm::Pdf {
                let ev = pdf_ui(ctx, dlg, self.pm_pdf_general.as_mut());
                if i + 1 == n {
                    events = ev;
                }
                continue;
            }
            let ev = engine::show(ctx, &mut dlg.form, &mut paint);
            if i + 1 == n {
                events = ev;
            }
        }
        for e in events {
            self.pm_event(ctx, e);
            if self.pm.len() != n {
                break;
            }
        }
    }

    fn pm_event(&mut self, ctx: &Context, e: Event) {
        let Some(top) = self.pm.last_mut() else {
            return;
        };
        let which = top.which;
        let unit = self
            .docs
            .get(self.active)
            .map_or(Unit::Inches, |d| d.publ.prefs.units);
        match (which, e) {
            (_, Event::Clicked(2)) => {
                self.pm.pop();
                if which == Pm::Pdf {
                    self.pm_pdf_general = None;
                }
            }
            (Pm::DocSetup, Event::Changed(19)) => {
                let f = &mut top.form;
                if let Some((w, h)) = size_by_name(&f.s(19)) {
                    let wide = f.b(15);
                    let (w, h) = if wide {
                        (w.max(h), w.min(h))
                    } else {
                        (w.min(h), w.max(h))
                    };
                    f.set_s(12, fmt_len(w, unit));
                    f.set_s(13, fmt_len(h, unit));
                }
            }
            (Pm::DocSetup, Event::Changed(14 | 15)) => {
                let f = &mut top.form;
                let (a, b) = (f.s(12), f.s(13));
                let (w, h) = (
                    parse_len(&a, unit).unwrap_or(0.0),
                    parse_len(&b, unit).unwrap_or(0.0),
                );
                if (f.b(15) && w < h) || (f.b(14) && w > h) {
                    f.set_s(12, b);
                    f.set_s(13, a);
                }
            }
            (Pm::DocSetup, Event::Changed(16 | 17)) => {
                if !top.form.b(16) {
                    top.form.set_b(17, false);
                }
                sync_sides(&mut top.form);
            }
            (Pm::DocSetup, Event::Changed(12 | 13)) => {
                let f = &mut top.form;
                let (w, h) = (parse_len(&f.s(12), unit), parse_len(&f.s(13), unit));
                if let (Some(w), Some(h)) = (w, h) {
                    if size_by_name(&f.s(19)).is_none_or(|(a, b)| {
                        !((a - w).abs() < 1.0 && (b - h).abs() < 1.0
                            || (a - h).abs() < 1.0 && (b - w).abs() < 1.0)
                    }) {
                        f.set_s(19, "Custom");
                    }
                }
            }
            (Pm::DocSetup, Event::Clicked(3)) => {
                if let Some(s) = top.extra.setup.as_mut() {
                    // Numbers… edits the setup being built here.
                    let _ = s;
                }
                self.pm_open(Pm::PageNumbering);
            }
            (Pm::Paragraph, Event::Clicked(4)) => self.pm_open(Pm::Spacing),
            (Pm::Character, Event::Changed(16)) => {
                if top.form.b(16) {
                    for id in [17, 18, 20, 23, 21] {
                        top.form.set_t(id, Some(false));
                    }
                }
            }
            (Pm::Character, Event::Changed(17 | 18 | 20 | 21 | 23)) => {
                let any = [17, 18, 20, 23, 21]
                    .iter()
                    .any(|i| top.form.t(*i) != Some(false));
                top.form.set_b(16, !any);
            }
            (Pm::Polygon, Event::Changed(4)) => {
                let n = top.form.n(4);
                top.form.set_s(3, n.to_string());
            }
            (Pm::Polygon, Event::Changed(6)) => {
                let n = top.form.n(6);
                top.form.set_s(5, n.to_string());
            }
            (Pm::Polygon, Event::Changed(3)) => {
                if let Some(v) = top.form.f(3) {
                    top.form.set_n(4, v as i32, 3, 100);
                }
            }
            (Pm::Polygon, Event::Changed(5)) => {
                if let Some(v) = top.form.f(5) {
                    top.form.set_n(6, v as i32, 0, 100);
                }
            }
            (Pm::ColumnGuides, Event::Changed(9)) => {
                let both = top.form.b(9);
                for id in [3, 4, 6, 8, 11] {
                    if both {
                        top.form.hidden.remove(&id);
                    } else {
                        top.form.hidden.insert(id);
                    }
                }
                if both {
                    top.form.hidden.insert(12);
                } else {
                    top.form.hidden.remove(&12);
                }
            }
            (Pm::InsertPages, Event::Changed(18)) => {
                let sep = top.form.b(18);
                for id in [15, 16, 4] {
                    if sep {
                        top.form.hidden.remove(&id);
                    } else {
                        top.form.hidden.insert(id);
                    }
                }
                if sep {
                    top.form.hidden.insert(17);
                } else {
                    top.form.hidden.remove(&17);
                }
            }
            (Pm::GoToPage, Event::Changed(3 | 4)) => {}
            (Pm::Pdf, Event::Clicked(1)) => {
                if let Err(e) = self.pm_export_pdf() {
                    if let Some(t) = self.pm.last_mut() {
                        t.form.error = Some(e);
                    }
                }
            }
            (_, Event::Clicked(1)) => match self.pm_apply() {
                Ok(()) => {
                    let done = self.pm.pop();
                    if let (Some(done), Some(parent)) = (done, self.pm.last_mut()) {
                        child_into_parent(&done, parent);
                    }
                }
                Err(e) => {
                    if let Some(t) = self.pm.last_mut() {
                        t.form.error = Some(e);
                    }
                }
            },
            _ => {}
        }
        let _ = ctx;
    }

    /// Applies the top dialog to the publication.
    fn pm_apply(&mut self) -> Result<(), String> {
        let unit = self.unit();
        let a = self.active;
        let Some(top) = self.pm.last() else {
            return Ok(());
        };
        let f = &top.form;
        let len = |id: u16, what: &str| {
            parse_len(&f.s(id), unit).ok_or_else(|| format!("Enter a valid {what}."))
        };
        let num = |id: u16, lo: f64, hi: f64, what: &str| {
            f.f(id)
                .filter(|v| (lo..=hi).contains(v))
                .ok_or_else(|| format!("{what} must be between {lo} and {hi}."))
        };
        match top.which {
            Pm::DocSetup => {
                let mut s = top.extra.setup.clone().unwrap_or_default();
                let w = len(12, "page width")?;
                let h = len(13, "page height")?;
                if !(36.0..=3024.0).contains(&w) || !(36.0..=3024.0).contains(&h) {
                    return Err("Page dimensions must be between 0.5 and 42 inches.".into());
                }
                s.width_pt = w;
                s.height_pt = h;
                s.orientation = if f.b(15) {
                    Orientation::Wide
                } else {
                    Orientation::Tall
                };
                s.double_sided = f.b(16);
                s.facing_pages = f.b(16) && f.b(17);
                s.margins.inside = len(6, "margin")?;
                s.margins.outside = len(7, "margin")?;
                s.margins.top = len(8, "margin")?;
                s.margins.bottom = len(9, "margin")?;
                s.start_page_number = num(5, 1.0, 9999.0, "Start page #")? as u32;
                s.target_resolution = num(10, 72.0, 4800.0, "Target output resolution")? as u32;
                s.page_size_id = page_sizes::all()
                    .iter()
                    .find(|p| p.name == f.s(19))
                    .map(|p| p.id.clone());
                let pages = num(4, 1.0, 999.0, "Number of pages")? as usize;
                let d = &mut self.docs[a];
                d.edit(|p| {
                    p.setup = s;
                    while p.pages.len() < pages {
                        p.add_page();
                    }
                    while p.pages.len() > pages
                        && p.pages.last().is_some_and(|x| x.items.is_empty())
                    {
                        p.pages.pop();
                    }
                    p.renumber_pages();
                    if p.setup.double_sided {
                        for m in &mut p.masters {
                            if m.left.is_none() {
                                m.left = Some(MasterSide::default());
                            }
                        }
                    }
                });
                d.fit_pending = Some(FitMode::Window);
            }
            Pm::PageNumbering => {}
            Pm::Character => {
                let ch0 = top.extra.ch0.clone().unwrap_or_default();
                let d = &self.docs[a];
                let mut ch = ch0.clone();
                let fam = f.s(10);
                ch.size = num(4, 4.0, 650.0, "Size")?;
                ch.leading = match f.s(6).as_str() {
                    "Auto" | "" => Leading::Auto,
                    _ => Leading::Fixed(num(6, 0.0, 1300.0, "Leading")?),
                };
                ch.horizontal_scale = if f.s(8) == "Normal" {
                    100.0
                } else {
                    num(8, 1.0, 250.0, "Horizontal scale")?
                };
                if let Some(c) = color_by_name(&d.publ, &f.s(15)) {
                    ch.color = c;
                }
                ch.tint = num(26, 0.0, 100.0, "Tint")?;
                ch.position = match f.s(13).as_str() {
                    "Superscript" => Position::Superscript,
                    "Subscript" => Position::Subscript,
                    _ => Position::Normal,
                };
                ch.case = match f.s(12).as_str() {
                    "All caps" => Case::AllCaps,
                    "Small caps" => Case::SmallCaps,
                    _ => Case::Normal,
                };
                ch.tracking = tracking_of(&f.s(14));
                ch.no_break = f.s(24) == "No break";
                if let Some(v) = f.t(17) {
                    ch.bold = v;
                }
                if let Some(v) = f.t(18) {
                    ch.italic = v;
                }
                if let Some(v) = f.t(20) {
                    ch.underline = v;
                }
                if let Some(v) = f.t(23) {
                    ch.reverse = v;
                }
                if let Some(v) = f.t(21) {
                    ch.strikethrough = v;
                }
                let attrs = CharAttrs::diff(&ch0, &ch);
                let fam0 = ops::font_family(&d.publ, &ch0);
                let d = &mut self.docs[a];
                if !attrs.is_empty() {
                    ops::apply_char(d, attrs);
                }
                if fam != fam0 && !fam.is_empty() {
                    ops::set_font(d, &fam);
                }
            }
            Pm::Paragraph => {
                let pa0 = top.extra.pa0.clone().unwrap_or_default();
                let mut pa = pa0.clone();
                pa.left_indent = len(20, "indent")?;
                pa.first_indent = len(21, "indent")?;
                pa.right_indent = len(22, "indent")?;
                pa.space_before = len(23, "space")?;
                pa.space_after = len(24, "space")?;
                pa.alignment = align_of(&f.s(5));
                pa.dictionary = Some(f.s(6)).filter(|s| s != "US English");
                if let Some(v) = f.t(16) {
                    pa.keep_together = v;
                }
                if let Some(v) = f.t(15) {
                    pa.column_break_before = v;
                }
                if let Some(v) = f.t(14) {
                    pa.page_break_before = v;
                }
                if let Some(v) = f.t(19) {
                    pa.include_in_toc = v;
                }
                let lines = |on: Option<bool>, id: u16, old: u8| -> Result<u8, String> {
                    Ok(match on {
                        Some(true) => num(id, 1.0, 3.0, "Lines")? as u8,
                        Some(false) => 0,
                        None => old,
                    })
                };
                pa.keep_with_next = lines(f.t(17), 8, pa0.keep_with_next)?;
                pa.widow_control = lines(f.t(7), 9, pa0.widow_control)?;
                pa.orphan_control = lines(f.t(12), 10, pa0.orphan_control)?;
                if let Some((sp, lm, auto)) = &top.extra.spacing {
                    pa.spacing = sp.clone();
                    pa.leading_method = *lm;
                    pa.auto_leading_pct = *auto;
                }
                let attrs = ParaAttrs::diff(&pa0, &pa);
                if !attrs.is_empty() {
                    ops::apply_para(&mut self.docs[a], attrs);
                }
            }
            Pm::Spacing => {
                let wmin = num(4, 0.0, 500.0, "Word space")?;
                let wdes = num(5, 0.0, 500.0, "Word space")?;
                let wmax = num(6, 0.0, 500.0, "Word space")?;
                if !(wmin <= wdes && wdes <= wmax) {
                    return Err("Word space values must run minimum ≤ desired ≤ maximum.".into());
                }
                let _ = (
                    num(7, -200.0, 200.0, "Letter space")?,
                    num(8, -200.0, 200.0, "Letter space")?,
                    num(9, -200.0, 200.0, "Letter space")?,
                );
                num(27, 0.0, 200.0, "Autoleading")?;
            }
            Pm::Hyphenation => {
                let pa0 = ops::current_para(&self.docs[a]);
                let mut h = pa0.hyphenation.clone();
                h.enabled = f.b(3);
                h.dictionary = !f.b(7);
                h.max_consecutive = if f.s(5).eq_ignore_ascii_case("no limit") {
                    0
                } else {
                    num(5, 1.0, 255.0, "Consecutive hyphens")? as u8
                };
                h.zone = len(6, "hyphenation zone")?;
                let attrs = ParaAttrs {
                    hyphenation: Some(h),
                    ..ParaAttrs::default()
                };
                ops::apply_para(&mut self.docs[a], attrs);
            }
            Pm::ColumnGuides => {
                let n = num(5, 1.0, 20.0, "Number of columns")? as u32;
                let g = len(7, "space between columns")?;
                let d = &mut self.docs[a];
                d.edit(|p| {
                    p.setup.columns = Columns {
                        count: n,
                        gutter: g,
                    };
                });
            }
            Pm::InsertPages => {
                let n = num(7, 1.0, 999.0, "Number of pages")? as u32;
                let d = &mut self.docs[a];
                let at = match f.s(5).as_str() {
                    "before" => d.current_page,
                    _ => d.current_page + 1,
                };
                ops::insert_pages(d, n, at);
            }
            Pm::RemovePages => {
                let d = &self.docs[a];
                let last = d.publ.pages.len() as f64;
                let from = num(5, 1.0, last, "Page")? as usize - 1;
                let to = num(6, 1.0, last, "Page")? as usize - 1;
                if to - from + 1 >= d.publ.pages.len() {
                    return Err("A publication must keep at least one page.".into());
                }
                ops::remove_pages(&mut self.docs[a], from.min(to), from.max(to));
            }
            Pm::GoToPage => {
                let d = &mut self.docs[a];
                if f.b(3) {
                    let name = f.s(10);
                    if let Some(m) = d.publ.masters.iter().find(|m| m.name == name) {
                        d.editing_master = Some(m.id);
                        d.fit_pending = Some(FitMode::Window);
                    }
                } else {
                    let n = f.f(6).ok_or("Enter a page number.")? as u32;
                    let Some(i) = d.publ.pages.iter().position(|p| p.number == n) else {
                        return Err(format!("There is no page {n}."));
                    };
                    d.editing_master = None;
                    d.current_page = i;
                    d.fit_pending = Some(FitMode::Window);
                }
            }
            Pm::RoundedCorners => {
                let k = (3..=8).find(|i| f.b(*i)).unwrap_or(3) - 3;
                let style = if k == 0 {
                    CornerStyle::Square
                } else {
                    CornerStyle::Rounded(RADII[k as usize])
                };
                let d = &mut self.docs[a];
                d.push_undo();
                d.touch();
                ops::for_selected(d, |i| {
                    if let ItemKind::Rect(r) = &mut i.kind {
                        r.corners = style;
                    }
                });
            }
            Pm::Polygon => {
                let sides = num(3, 3.0, 100.0, "Number of sides")? as u32;
                let star = num(5, 0.0, 100.0, "Star inset")?;
                let d = &mut self.docs[a];
                d.polygon_sides = sides;
                d.push_undo();
                d.touch();
                ops::for_selected(d, |i| {
                    let b = i.bounds;
                    if let ItemKind::Polygon(p) = &mut i.kind {
                        if p.sides.is_some() {
                            p.sides = Some(sides);
                            p.star_inset_pct = star;
                            p.points = crate::render::regular_polygon(&b, sides, star);
                        }
                    }
                });
            }
            Pm::FillStroke => {
                let d = &self.docs[a];
                let fill_color = color_by_name(&d.publ, &f.s(7));
                let st_color = color_by_name(&d.publ, &f.s(11));
                let pattern = fill_of_name(&f.s(5));
                let ftint = num(22, 0.0, 100.0, "Tint")?;
                let stint = num(24, 0.0, 100.0, "Tint")?;
                let (sw, sstyle) = stroke_of_name(&f.s(9));
                let (fo, so, tb, rv) = (f.t(12), f.t(14), f.t(19), f.t(20));
                let d = &mut self.docs[a];
                d.push_undo();
                d.touch();
                ops::for_selected(d, |i| {
                    if let Some(fl) = ops::fill_mut(i) {
                        fl.pattern = pattern;
                        if let Some(c) = fill_color {
                            fl.color = c;
                        }
                        fl.tint = ftint;
                        if let Some(v) = fo {
                            fl.overprint = v;
                        }
                    }
                    if let Some(s) = ops::stroke_mut(i) {
                        if let Some(w) = sw {
                            s.width = w;
                        }
                        s.style = sstyle.clone();
                        if let Some(c) = st_color {
                            s.color = c;
                        }
                        s.tint = stint;
                        if let Some(v) = so {
                            s.overprint = v;
                        }
                        if let Some(v) = tb {
                            s.transparent_bg = v;
                        }
                        if let Some(v) = rv {
                            s.reverse = v;
                        }
                    }
                });
            }
            Pm::OtherSize => {
                let v = num(3, 4.0, 650.0, "Size")?;
                ops::apply_char(
                    &mut self.docs[a],
                    CharAttrs {
                        size: Some(v),
                        ..Default::default()
                    },
                );
            }
            Pm::OtherLeading => {
                let v = num(3, 0.0, 1300.0, "Leading")?;
                ops::apply_char(
                    &mut self.docs[a],
                    CharAttrs {
                        leading: Some(Leading::Fixed(v)),
                        ..Default::default()
                    },
                );
            }
            Pm::OtherWidth => {
                let v = num(3, 1.0, 250.0, "Character width")?;
                ops::apply_char(
                    &mut self.docs[a],
                    CharAttrs {
                        horizontal_scale: Some(v),
                        ..Default::default()
                    },
                );
            }
            Pm::OtherView => {
                let v = num(3, 25.0, 800.0, "View size")?;
                self.docs[a].zoom = (v / 100.0) as f32;
            }
            Pm::Pdf => {}
        }
        Ok(())
    }

    fn pm_export_pdf(&mut self) -> Result<(), String> {
        let a = self.active;
        let g = self.pm_pdf_general.as_ref().ok_or("")?;
        let top = self.pm.last().ok_or("")?;
        let info = top.extra.pdf_docinfo.as_ref().ok_or("")?;
        let d = &self.docs[a];
        let last = d.publ.pages.iter().map(|p| p.number).max().unwrap_or(1);
        let pages = if g.b(1014) {
            Some(crate::io::parse_ranges(&g.s(1027), last)?)
        } else {
            None
        };
        let style = top.form.s(1344);
        let s = crate::io::PdfSettings {
            pages,
            title: info.s(1160),
            subject: info.s(1161),
            author: info.s(1162),
            keywords: info.s(1163),
            include_non_printing: false,
            compress: style != "Press",
            subset_fonts: true,
        };
        let name = format!("{}.pdf", crate::place::doc_stem(d));
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export PDF file to:")
            .add_filter("PDF Files (*.pdf)", &["pdf"])
            .add_filter("All Files (*.*)", &["*"])
            .set_file_name(name)
            .save_file()
        else {
            return Ok(());
        };
        let path = crate::place::with_ext(path, "pdf");
        let n = crate::io::export_pdf(&d.publ, &path, &self.engine.fonts, &s)?;
        let d = &mut self.docs[a];
        d.publ.metadata.subject = s.subject.clone();
        d.publ.metadata.author = s.author.clone();
        d.publ.metadata.keywords = s
            .keywords
            .split(',')
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .collect();
        self.pm.pop();
        self.pm_pdf_general = None;
        self.toast(format!("Exported {n} page(s) to {}", path.display()));
        Ok(())
    }
}

/// Inside/Outside labels for double-sided setups, Left/Right otherwise.
fn sync_sides(f: &mut Form) {
    let ds = f.b(16);
    for (show, hide) in [((23, 25), (22, 24))] {
        let (s, h) = if ds { (show, hide) } else { (hide, show) };
        for id in [s.0, s.1] {
            f.hidden.remove(&id);
        }
        for id in [h.0, h.1] {
            f.hidden.insert(id);
        }
    }
    if ds {
        f.disabled.remove(&17);
    } else {
        f.disabled.insert(17);
    }
}

fn child_into_parent(child: &PmDlg, parent: &mut PmDlg) {
    match (child.which, parent.which) {
        (Pm::PageNumbering, Pm::DocSetup) => {
            if let Some(s) = parent.extra.setup.as_mut() {
                s.number_style = match child.form.which(&[3, 4, 5, 6, 7]) {
                    Some(4) => NumberStyle::UpperRoman,
                    Some(5) => NumberStyle::LowerRoman,
                    Some(6) => NumberStyle::UpperAlpha,
                    Some(7) => NumberStyle::LowerAlpha,
                    _ => NumberStyle::Arabic,
                };
                s.toc_prefix = child.form.s(8);
            }
        }
        (Pm::Spacing, Pm::Paragraph) => {
            let f = &child.form;
            let g = |id| f.f(id).unwrap_or(0.0);
            let sp = Spacing {
                word_min: g(4),
                word_desired: g(5),
                word_max: g(6),
                letter_min: g(7),
                letter_desired: g(8),
                letter_max: g(9),
            };
            let lm = match f.which(&[30, 31, 32]) {
                Some(31) => LeadingMethod::TopOfCaps,
                Some(32) => LeadingMethod::Baseline,
                _ => LeadingMethod::Proportional,
            };
            parent.extra.spacing = Some((sp, lm, g(27)));
        }
        _ => {}
    }
}

/// PDF Options: the style row and buttons around a General / Doc. Info page.
fn pdf_ui(ctx: &Context, dlg: &mut PmDlg, general: Option<&mut Form>) -> Vec<Event> {
    let mut none = |_: &egui::Painter, _: u16, _: Rect, _: bool| {};
    let mut tab = dlg.extra.pdf_tab;
    let page = if tab == 0 {
        general
    } else {
        dlg.extra.pdf_docinfo.as_mut()
    };
    let ev = match page {
        Some(page) => engine::show_with(
            ctx,
            &mut dlg.form,
            &mut none,
            Some(engine::Embed {
                at: [6, 22, 278, 237],
                tabs: &["General", "Doc. Info"],
                tab: &mut tab,
                page,
            }),
        ),
        None => engine::show(ctx, &mut dlg.form, &mut none),
    };
    dlg.extra.pdf_tab = tab;
    ev.into_iter()
        .filter(|e| matches!(e, Event::Clicked(1 | 2)))
        .collect()
}

// ---- helpers --------------------------------------------------------------------------

const RADII: [f64; 6] = [0.0, 3.0, 6.0, 12.0, 18.0, 27.0];

fn size_name(s: &PageSetup) -> String {
    let (w, h) = (s.width_pt.min(s.height_pt), s.width_pt.max(s.height_pt));
    for (n, a, b) in STD_SIZES {
        if (a - w).abs() < 1.0 && (b - h).abs() < 1.0 {
            return n.to_string();
        }
    }
    if let Some(id) = &s.page_size_id {
        if let Some(p) = page_sizes::by_id(id) {
            return p.name.clone();
        }
    }
    page_sizes::best_match(w, h, 1.0).map_or_else(|| "Custom".into(), |p| p.name.clone())
}

const STD_SIZES: [(&str, f64, f64); 7] = [
    ("Letter", 612.0, 792.0),
    ("Legal", 612.0, 1008.0),
    ("Tabloid", 792.0, 1224.0),
    ("A4", 595.276, 841.89),
    ("A3", 841.89, 1190.551),
    ("A5", 419.528, 595.276),
    ("B5", 498.898, 708.661),
];

fn size_by_name(n: &str) -> Option<(f64, f64)> {
    STD_SIZES
        .iter()
        .find(|s| s.0 == n)
        .map(|s| (s.1, s.2))
        .or_else(|| {
            page_sizes::all()
                .iter()
                .find(|p| p.name == n)
                .map(|p| (p.width_pt, p.height_pt))
        })
}

fn tracking_name(t: Tracking) -> &'static str {
    match t {
        Tracking::VeryLoose => "Very loose",
        Tracking::Loose => "Loose",
        Tracking::Normal => "Normal",
        Tracking::Tight => "Tight",
        Tracking::VeryTight => "Very tight",
        _ => "No track",
    }
}

fn tracking_of(s: &str) -> Tracking {
    match s {
        "Very loose" => Tracking::VeryLoose,
        "Loose" => Tracking::Loose,
        "Normal" => Tracking::Normal,
        "Tight" => Tracking::Tight,
        "Very tight" => Tracking::VeryTight,
        _ => Tracking::NoTrack,
    }
}

fn align_name(a: Alignment) -> &'static str {
    match a {
        Alignment::Center => "Center",
        Alignment::Right => "Right",
        Alignment::Justify => "Justify",
        Alignment::ForceJustify => "Force justify",
        _ => "Left",
    }
}

fn align_of(s: &str) -> Alignment {
    match s {
        "Center" => Alignment::Center,
        "Right" => Alignment::Right,
        "Justify" => Alignment::Justify,
        "Force justify" => Alignment::ForceJustify,
        _ => Alignment::Left,
    }
}

fn fill_of(i: &Item) -> Option<Fill> {
    match &i.kind {
        ItemKind::Rect(r) => Some(r.fill.clone()),
        ItemKind::Ellipse(e) => Some(e.fill.clone()),
        ItemKind::Polygon(p) => Some(p.fill.clone()),
        ItemKind::Frame(f) => Some(f.fill.clone()),
        _ => None,
    }
}

fn stroke_of(i: &Item) -> Option<puta_core::document::Stroke> {
    match &i.kind {
        ItemKind::Rect(r) => Some(r.stroke.clone()),
        ItemKind::Ellipse(e) => Some(e.stroke.clone()),
        ItemKind::Polygon(p) => Some(p.stroke.clone()),
        ItemKind::Frame(f) => Some(f.stroke.clone()),
        ItemKind::Line(l) => Some(l.stroke.clone()),
        _ => None,
    }
}

fn fill_name(p: FillPattern) -> &'static str {
    match p {
        FillPattern::None => "None",
        FillPattern::Paper => "Paper",
        FillPattern::Solid => "Solid",
        FillPattern::Horizontal => "Horizontal",
        FillPattern::Vertical => "Vertical",
        FillPattern::DiagonalUp => "Diagonal up",
        FillPattern::DiagonalDown => "Diagonal down",
        FillPattern::Cross => "Cross",
        FillPattern::DiagonalCross => "Diagonal cross",
        FillPattern::Other(_) => "Solid",
    }
}

fn fill_of_name(s: &str) -> FillPattern {
    match s {
        "Paper" => FillPattern::Paper,
        "Solid" => FillPattern::Solid,
        "Horizontal" => FillPattern::Horizontal,
        "Vertical" => FillPattern::Vertical,
        "Diagonal up" => FillPattern::DiagonalUp,
        "Diagonal down" => FillPattern::DiagonalDown,
        "Cross" => FillPattern::Cross,
        "Diagonal cross" => FillPattern::DiagonalCross,
        _ => FillPattern::None,
    }
}

fn stroke_name(s: &puta_core::document::Stroke) -> String {
    match &s.style {
        StrokeStyle::None => "None".into(),
        StrokeStyle::Dashed => "Dashed 1pt".into(),
        StrokeStyle::Dotted => "Dotted 1pt".into(),
        StrokeStyle::Double => "Double 4pt".into(),
        _ if s.width <= 0.1 => "Hairline".into(),
        _ if (s.width - 0.5).abs() < 0.01 => ".5pt".into(),
        _ => format!("{}pt", s.width),
    }
}

fn stroke_of_name(s: &str) -> (Option<f64>, StrokeStyle) {
    match s {
        "None" => (None, StrokeStyle::None),
        "Hairline" => (Some(0.1), StrokeStyle::Solid),
        "Dashed 1pt" => (Some(1.0), StrokeStyle::Dashed),
        "Dotted 1pt" => (Some(1.0), StrokeStyle::Dotted),
        "Double 4pt" => (Some(4.0), StrokeStyle::Double),
        _ => (s.trim_end_matches("pt").parse().ok(), StrokeStyle::Solid),
    }
}

/// Our own drawings for icon buttons and previews.
fn paint_custom(p: &egui::Painter, which: Pm, id: u16, r: Rect, on: bool, poly: (i32, i32)) {
    let ink = Stroke::new(1.5, Color32::BLACK);
    match (which, id) {
        (Pm::RoundedCorners, 3..=8) => {
            let k = [0.0, 2.0, 3.5, 5.0, 7.0, 9.0][(id - 3) as usize];
            let q = r.shrink(2.0);
            p.rect_stroke(q, k, ink, egui::StrokeKind::Middle);
            let _ = on;
        }
        (Pm::Polygon, 7) => {
            p.rect_filled(r, 0.0, Color32::WHITE);
            let q = r.shrink(5.0);
            let pr = puta_core::document::Rect::new(
                f64::from(q.left()),
                f64::from(q.top()),
                f64::from(q.width()),
                f64::from(q.height()),
            );
            let pts: Vec<Pos2> =
                crate::render::regular_polygon(&pr, poly.0.max(3) as u32, f64::from(poly.1))
                    .into_iter()
                    .map(|pt| Pos2::new(pt.x as f32, pt.y as f32))
                    .collect();
            p.add(egui::Shape::closed_line(
                pts,
                Stroke::new(1.0, Color32::BLACK),
            ));
        }
        (Pm::InsertPages, 13 | 14) => {
            let q = r.shrink2(Vec2::new(2.0, 1.0));
            p.rect_filled(q, 0.0, Color32::WHITE);
            p.rect_stroke(
                q,
                0.0,
                Stroke::new(1.0, Color32::BLACK),
                egui::StrokeKind::Inside,
            );
            p.text(
                q.center(),
                egui::Align2::CENTER_CENTER,
                if id == 13 { "L" } else { "R" },
                egui::FontId::proportional(9.0),
                Color32::BLACK,
            );
        }
        _ => {}
    }
}

//! Headless screenshot tour, enabled by `PUTA_SCREENSHOT_DIR`: builds a demo
//! publication, walks through the main screens, saves PNGs and exits.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use egui::{Context, ViewportCommand};
use puta_core::document::*;
use puta_core::Publication;

use crate::app::PutaApp;
use crate::commands::Dlg;
use crate::ops::{self, PageSpec};
use crate::panels::CtlMode;
use crate::state::*;

pub struct Shot {
    dir: PathBuf,
    step: usize,
    wait: u32,
    done: Arc<AtomicBool>,
    requested: bool,
    name: Option<&'static str>,
}

const KANNADA: [&str; 3] = [
    "ಕನ್ನಡ ಭಾಷೆಯು ದ್ರಾವಿಡ ಭಾಷಾ ಕುಟುಂಬಕ್ಕೆ ಸೇರಿದ ಪ್ರಾಚೀನ ಭಾಷೆಯಾಗಿದ್ದು, ಕರ್ನಾಟಕ ರಾಜ್ಯದ ಆಡಳಿತ ಭಾಷೆಯಾಗಿದೆ. ಈ ಪ್ರಕಟಣೆಯ ವಿನ್ಯಾಸವು ಪೇಜ್‌ಮೇಕರ್ ಮಾದರಿಯಲ್ಲಿದ್ದು, ಪುಟ ತಂತ್ರಾಂಶದಲ್ಲಿ ರೂಪುಗೊಂಡಿದೆ.",
    "ಮುದ್ರಣ ವಿನ್ಯಾಸದಲ್ಲಿ ಅಕ್ಷರಗಳ ಜೋಡಣೆ, ಸಾಲುಗಳ ಅಂತರ, ಕಾಲಂಗಳು ಮತ್ತು ಪುಟದ ಅಂಚುಗಳು ಬಹಳ ಮುಖ್ಯ. ಸಂಯುಕ್ತಾಕ್ಷರಗಳು ಸರಿಯಾಗಿ ಮೂಡಿಬರಬೇಕು: ಕ್ಷ, ಜ್ಞ, ಶ್ರೀ, ಸ್ತ್ರೀ, ಕ್ರಿಯಾಪದ.",
    "ಪತ್ರಿಕೆಗಳು, ಪುಸ್ತಕಗಳು ಮತ್ತು ಕರಪತ್ರಗಳನ್ನು ಒಂದೇ ತಂತ್ರಾಂಶದಲ್ಲಿ ಸಿದ್ಧಪಡಿಸಬಹುದು. ಪಠ್ಯವು ಒಂದು ಪೆಟ್ಟಿಗೆಯಿಂದ ಮತ್ತೊಂದು ಪೆಟ್ಟಿಗೆಗೆ ಹರಿಯುತ್ತದೆ.",
];

/// Letter publication with a rectangle, an ellipse and a two-block threaded story.
pub fn demo_publication() -> Publication {
    let mut p = ops::new_publication(&PageSpec {
        setup: PageSetup::default(),
        pages: 3,
    });
    let mut text = String::from("ಪುಟ — ಮುದ್ರಣ ವಿನ್ಯಾಸ\n");
    for k in 0..9 {
        text.push_str(KANNADA[k % 3]);
        text.push('\n');
        if k == 1 {
            text.push_str(
                "Puta typesets Kannada, Devanagari, Tamil and Telugu with proper conjuncts.\n",
            );
            text.push_str("यह पृष्ठ देवनागरी पाठ का नमूना है। தமிழ் எழுத்து மாதிரி. తెలుగు వచనం నమూనా.\n");
        }
    }
    let story = p.add_story(text);
    let head = p
        .para_styles
        .iter()
        .find(|s| s.name == "Headline")
        .map(|s| s.id);
    let body = p
        .para_styles
        .iter()
        .find(|s| s.name == "Body text")
        .map(|s| s.id);
    let len = p.story(story).map_or(0, |s| s.text.len());
    let first_end = p.story(story).map_or(0, |s| s.paragraph_range(0).end);
    let _ = p.apply_style(story, 0..len, StyleKind::Paragraph, body);
    let _ = p.apply_style(story, 0..first_end, StyleKind::Paragraph, head);
    let pages: Vec<PageId> = p.pages.iter().map(|x| x.id).collect();
    let mk = |p: &mut Publication, page: PageId, kind: ItemKind, r: Rect| {
        let id: ItemId = p.alloc_id();
        let _ = p.add_item(page, Item::new(id, Publication::DEFAULT_LAYER, kind, r));
        p.pages
            .iter()
            .find(|pg| pg.id == page)
            .and_then(|pg| pg.items.last())
            .map_or(id, |i| i.id)
    };
    let mut ta = TextBlock::new(story);
    ta.columns = Columns {
        count: 2,
        gutter: 14.0,
    };
    ta.inset = Insets::uniform(4.0);
    let a = mk(
        &mut p,
        pages[1],
        ItemKind::TextBlock(ta),
        Rect::new(54.0, 54.0, 486.0, 210.0),
    );
    let mut tb = TextBlock::new(story);
    tb.inset = Insets::uniform(4.0);
    let b = mk(
        &mut p,
        pages[2],
        ItemKind::TextBlock(tb),
        Rect::new(72.0, 54.0, 486.0, 120.0),
    );
    let _ = p.thread_blocks(&[a, b]);
    let tint = p.add_color(Color {
        id: ColorId(0),
        name: "Pale blue".into(),
        kind: ColorKind::Process,
        value: ColorValue::Cmyk {
            c: 0.35,
            m: 0.12,
            y: 0.0,
            k: 0.0,
        },
        overprint: false,
        library: None,
    });
    let rect = RectShape {
        stroke: Stroke {
            width: 2.0,
            ..Stroke::default()
        },
        fill: Fill {
            pattern: FillPattern::Solid,
            color: tint,
            tint: 100.0,
            overprint: false,
        },
        corners: CornerStyle::Square,
    };
    mk(
        &mut p,
        pages[2],
        ItemKind::Rect(rect),
        Rect::new(72.0, 240.0, 220.0, 150.0),
    );
    let ell = EllipseShape {
        stroke: Stroke {
            width: 1.5,
            ..Stroke::default()
        },
        fill: Fill {
            pattern: FillPattern::Solid,
            color: Color::BLACK,
            tint: 20.0,
            overprint: false,
        },
    };
    mk(
        &mut p,
        pages[2],
        ItemKind::Ellipse(ell),
        Rect::new(330.0, 250.0, 200.0, 130.0),
    );
    mk(
        &mut p,
        pages[2],
        ItemKind::Line(LineShape {
            start: Point::new(72.0, 420.0),
            end: Point::new(540.0, 420.0),
            stroke: Stroke {
                width: 3.0,
                ..Stroke::default()
            },
        }),
        Rect::new(72.0, 420.0, 468.0, 0.0),
    );
    p.title = "Demo".into();
    p
}

impl Shot {
    pub fn from_env() -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("PUTA_SCREENSHOT_DIR")?);
        let _ = std::fs::create_dir_all(&dir);
        Some(Self {
            dir,
            step: 0,
            wait: 0,
            done: Arc::new(AtomicBool::new(false)),
            requested: false,
            name: None,
        })
    }
}

impl PutaApp {
    fn shot_setup(&mut self, step: usize) -> Option<&'static str> {
        match step {
            0 => return Some("01-namaste-start"),
            1 => {
                self.form.search = "a4".into();
                return Some("02-new-publication-size-search");
            }
            2 => {
                self.form.search.clear();
                self.add_doc(demo_publication(), None);
                if let Some(d) = self.docs.last_mut() {
                    d.current_page = 1;
                    d.fit_pending = Some(FitMode::Window);
                }
                return Some("03-publication-spread");
            }
            15..=20 => return self.shot_place(step),
            21..=28 => return self.shot_pm(step),
            _ => {}
        }
        let d = self.docs.get_mut(self.active)?;
        let story = d.publ.stories.first().map(|s| s.id)?;
        let blocks = d.publ.story_blocks(story);
        let rect = d
            .publ
            .pages
            .get(2)
            .and_then(|p| p.items.iter().find(|i| matches!(i.kind, ItemKind::Rect(_))))
            .map(|i| i.id);
        match step {
            3 => {
                d.selection = vec![blocks[0]];
                Some("04-text-block-selected")
            }
            4 => {
                d.selection = vec![blocks[1]];
                Some("05-text-block-overset")
            }
            5 => {
                d.tool = Tool::Text;
                d.selection = vec![blocks[0]];
                d.caret = Some(Caret {
                    item: blocks[0],
                    story,
                    pos: 0,
                    anchor: 0,
                });
                let end = d
                    .publ
                    .story(story)
                    .map_or(0, |s| s.paragraph_range(0).end - 1);
                d.caret = Some(Caret {
                    item: blocks[0],
                    story,
                    pos: end,
                    anchor: 0,
                });
                self.ctl_mode = CtlMode::Character;
                Some("06-control-character")
            }
            6 => {
                self.ctl_mode = CtlMode::Paragraph;
                Some("07-control-paragraph")
            }
            7 => {
                d.caret = None;
                d.tool = Tool::Pointer;
                d.selection = rect.into_iter().collect();
                self.ctl_mode = CtlMode::Object;
                Some("08-control-object")
            }
            8 => {
                d.selection = vec![blocks[0]];
                d.story_editor = Some(story);
                Some("09-story-editor")
            }
            9 => {
                d.story_editor = None;
                self.pal.colors = true;
                self.pal.styles = true;
                self.pal.layers = true;
                self.pal.masters = true;
                Some("10-palettes")
            }
            10 => {
                self.pal.colors = false;
                self.pal.styles = false;
                self.pal.layers = false;
                self.pal.masters = false;
                self.pm_open(crate::pm::dialogs::Pm::DocSetup);
                Some("11-document-setup")
            }
            11 => {
                self.pm.clear();
                self.open_dialog(Dlg::DefineStyles);
                Some("12-define-styles")
            }
            12 => {
                self.dlg = None;
                if let Some(d) = self.docs.get_mut(self.active) {
                    d.caret = Some(Caret {
                        item: blocks[0],
                        story,
                        pos: 40,
                        anchor: 0,
                    });
                }
                self.pm_open(crate::pm::dialogs::Pm::Character);
                Some("13-character-dialog")
            }
            13 => {
                self.pm.clear();
                self.dlg = None;
                let d = &mut self.docs[self.active];
                d.caret = None;
                d.selection.clear();
                d.editing_master = Some(Publication::DOCUMENT_MASTER);
                d.fit(FitMode::Window);
                Some("14-master-pages")
            }
            14 => {
                d.editing_master = None;
                d.current_page = 1;
                d.fit(FitMode::Window);
                d.zoom = 2.0;
                d.scroll = d.spread_origin() + egui::vec2(40.0, 40.0);
                d.selection.clear();
                Some("15-text-zoomed-200")
            }
            _ => None,
        }
    }

    /// Place, autoflow, graphics, PDF options and Open of a PageMaker file.
    fn shot_place(&mut self, step: usize) -> Option<&'static str> {
        use crate::place::{PlaceAs, PlaceDlg};
        let dir = std::env::var_os("PUTA_SCREENSHOT_DIR")
            .map(PathBuf::from)
            .unwrap_or_default();
        let rtf = dir.join("nudi-article.rtf");
        let png = dir.join("photo.png");
        match step {
            15 => {
                write_nudi_rtf(&rtf);
                write_photo(&png);
                let setup = PageSetup {
                    columns: Columns {
                        count: 2,
                        gutter: 18.0,
                    },
                    ..PageSetup::default()
                };
                let mut p = ops::new_publication(&PageSpec { setup, pages: 1 });
                p.title = "Place demo".into();
                self.add_doc(p, None);
                self.place_form = Some(self.place_form_for(&rtf.display().to_string()));
                Some("16-place-dialog")
            }
            16 => {
                self.place_form = None;
                let dlg = PlaceDlg {
                    path: rtf.display().to_string(),
                    mode: PlaceAs::NewItem,
                    text: Default::default(),
                };
                if let Err(e) = self.do_place(&dlg) {
                    log::error!("place failed: {e}");
                }
                let a = self.active;
                let Self { docs, engine, .. } = self;
                let d = &mut docs[a];
                let sl = d.slots().first().copied()?;
                let mut out = crate::canvas::CanvasOut::default();
                let at = Point::new(60.0, 160.0);
                let ctrl = egui::Modifiers::COMMAND;
                crate::place::drop_loaded(d, engine, sl, 0, at, at, ctrl, &mut out);
                d.current_page = 0;
                d.selection.clear();
                d.fit(FitMode::Pasteboard);
                if let Some(t) = out.toast {
                    self.toast(t);
                }
                Some("17-autoflow-placed")
            }
            17 => {
                let dlg = PlaceDlg {
                    path: png.display().to_string(),
                    mode: PlaceAs::NewItem,
                    text: Default::default(),
                };
                let _ = self.do_place(&dlg);
                let a = self.active;
                let Self { docs, engine, .. } = self;
                let d = &mut docs[a];
                let sl = d.slots().first().copied()?;
                let mut out = crate::canvas::CanvasOut::default();
                let (s, e) = (Point::new(320.0, 60.0), Point::new(540.0, 150.0));
                crate::place::drop_loaded(d, engine, sl, 0, s, e, egui::Modifiers::SHIFT, &mut out);
                d.fit(FitMode::Window);
                let pdf = dir.join("placed.pdf");
                let st = crate::io::PdfSettings {
                    pages: None,
                    title: d.publ.title.clone(),
                    author: String::new(),
                    subject: String::new(),
                    keywords: String::new(),
                    include_non_printing: false,
                    compress: true,
                    subset_fonts: true,
                };
                if let Err(e) = crate::io::export_pdf(&d.publ, &pdf, &engine.fonts, &st) {
                    log::error!("pdf export failed: {e}");
                }
                Some("18-graphic-placed")
            }
            18 => {
                self.pm_open(crate::pm::dialogs::Pm::Pdf);
                Some("19-pdf-options")
            }
            19 => {
                self.pm.clear();
                self.pm_pdf_general = None;
                let pmd = PathBuf::from(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../fixtures/pagemaker/shapes.pmd"
                ));
                self.open_path(pmd);
                self.font_report = None;
                Some("20-open-pagemaker")
            }
            20 => {
                self.open_path(rtf);
                Some("21-font-matching-results")
            }
            _ => None,
        }
    }

    /// PageMaker dialogs over the demo publication.
    fn shot_pm(&mut self, step: usize) -> Option<&'static str> {
        use crate::pm::dialogs::Pm;
        self.font_report = None;
        self.pm.clear();
        self.pm_pdf_general = None;
        self.active = 0;
        let d = self.docs.get_mut(0)?;
        let story = d.publ.stories.first().map(|s| s.id)?;
        let blocks = d.publ.story_blocks(story);
        let shape = |d: &Doc, f: fn(&ItemKind) -> bool| {
            d.publ
                .pages
                .iter()
                .flat_map(|p| &p.items)
                .find(|i| f(&i.kind))
                .map(|i| i.id)
        };
        match step {
            21 => {
                d.current_page = 1;
                d.caret = Some(Caret {
                    item: blocks[0],
                    story,
                    pos: 30,
                    anchor: 0,
                });
                self.pm_open(Pm::Paragraph);
                Some("22-paragraph-specifications")
            }
            22 => {
                self.pm_open(Pm::Paragraph);
                self.pm_open(Pm::Spacing);
                Some("23-spacing-attributes")
            }
            23 => {
                d.caret = None;
                d.current_page = 2;
                d.selection = shape(d, |k| matches!(k, ItemKind::Rect(_)))
                    .into_iter()
                    .collect();
                self.pm_open(Pm::FillStroke);
                Some("24-fill-and-stroke")
            }
            24 => {
                self.pm_open(Pm::RoundedCorners);
                Some("25-rounded-corners")
            }
            25 => {
                self.pm_open(Pm::Polygon);
                Some("26-polygon-settings")
            }
            26 => {
                self.pm_open(Pm::InsertPages);
                Some("27-insert-pages")
            }
            27 => {
                self.pm_open(Pm::DocSetup);
                self.pm_open(Pm::PageNumbering);
                Some("28-page-numbering")
            }
            28 => {
                self.pm_open(Pm::Pdf);
                if let Some(t) = self.pm.last_mut() {
                    t.extra.pdf_tab = 1;
                }
                Some("29-pdf-doc-info")
            }
            _ => None,
        }
    }

    pub fn shot_tick(&mut self, ctx: &Context) {
        let Some(mut s) = self.shot.take() else {
            return;
        };
        ctx.request_repaint();
        if s.requested {
            if s.done.load(Ordering::SeqCst) {
                s.requested = false;
                s.step += 1;
                s.wait = 0;
            } else {
                self.shot = Some(s);
                return;
            }
        }
        s.wait += 1;
        if s.wait == 1 {
            s.name = self.shot_setup(s.step);
            if s.name.is_none() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
        }
        if s.wait >= 12 {
            if let Some(name) = s.name {
                let path = s.dir.join(format!("{name}.png"));
                let done = s.done.clone();
                done.store(false, Ordering::SeqCst);
                s.requested = true;
                ctx.send_viewport_cmd(ViewportCommand::Screenshot(screenshot_cb(path, done)));
            }
        }
        self.shot = Some(s);
    }
}

/// An RTF "Word file" whose Kannada is typed in the legacy Nudi font.
fn write_nudi_rtf(path: &std::path::Path) {
    let nudi = puta_legacy_fonts::detect_encoding("Nudi 01 e");
    let mut rtf = String::from(
        "{\\rtf1\\ansi\\deff1{\\fonttbl{\\f0 Nudi 01 e;}{\\f1 Times New Roman;}}\n\\pard\\f1\\fs32\\b Placed from a Word file typed in Nudi\\b0\\par\n",
    );
    for k in 0..36 {
        let bytes = nudi
            .map(|n| puta_legacy_fonts::encode(n, KANNADA[k % 3]).text)
            .unwrap_or_default();
        rtf.push_str("\\pard\\f0\\fs26 ");
        for b in bytes {
            rtf.push_str(&format!("\\'{b:02x}"));
        }
        rtf.push_str("\\par\n");
    }
    rtf.push('}');
    let _ = std::fs::write(path, rtf);
}

fn write_photo(path: &std::path::Path) {
    let img = image::RgbImage::from_fn(440, 180, |x, y| {
        let sky = y < 110;
        if sky {
            image::Rgb([90 + (y / 2) as u8, 150 + (y / 3) as u8, 230])
        } else {
            let g = 110 + ((x * 7 + y * 3) % 40) as u8;
            image::Rgb([60, g, 50])
        }
    });
    let _ = img.save(path);
}

fn screenshot_cb(path: PathBuf, done: Arc<AtomicBool>) -> egui::ScreenshotCallback {
    egui::ScreenshotCallback::new(move |img| {
        let (w, h) = (img.size[0] as u32, img.size[1] as u32);
        let mut buf = Vec::with_capacity(img.pixels.len() * 4);
        for p in &img.pixels {
            buf.extend_from_slice(&p.to_array());
        }
        if let Some(im) = image::RgbaImage::from_raw(w, h, buf) {
            if let Err(e) = im.save(&path) {
                log::error!("screenshot save failed: {e}");
            }
        }
        done.store(true, Ordering::SeqCst);
    })
}

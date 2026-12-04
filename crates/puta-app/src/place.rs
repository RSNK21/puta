//! PageMaker's File ▸ Place, Export Adobe PDF and font matching results.
//!
//! Place works as in PageMaker 7: the Place dialog picks the file and how it
//! goes in (as a new item, replacing the selected story or graphic, inserted
//! at the insertion point, or within a selected frame). A new item loads the
//! pointer; a click drops it. Loaded text flows manually by default, Shift
//! gives semi-automatic flow, Ctrl (or Layout ▸ Autoflow) automatic flow,
//! which fills the columns and adds pages as needed.

use std::path::PathBuf;
use std::rc::Rc;

use egui::{Align2, Color32, Context, Pos2, Stroke, Vec2};
use puta_core::document::*;

use crate::app::PutaApp;
use crate::canvas::CanvasOut;
use crate::engine::TextEngine;
use crate::io::{self, OpenReport, PdfSettings, TextOptions};
use crate::state::*;

fn win(title: &str) -> egui::Window<'_> {
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
}

// ---- dropping a loaded icon -----------------------------------------------------------

/// A click (or drag) with the loaded text icon, the loaded graphic icon, or
/// the icon picked up from a windowshade handle.
#[allow(clippy::too_many_arguments)]
pub fn drop_loaded(
    doc: &mut Doc,
    engine: &TextEngine,
    sl: Slot,
    si: usize,
    start: Point,
    cur: Point,
    mods: egui::Modifiers,
    out: &mut CanvasOut,
) {
    let r = Rect::from_ltrb(start.x, start.y, cur.x, cur.y);
    let drag = (r.width >= 6.0 && r.height >= 6.0).then_some(r);
    let mode = FlowMode::from(doc.publ.prefs.autoflow, mods);
    match doc.loaded.take() {
        Some(Loaded::Graphic(g)) => place_graphic(doc, sl, start, drag, mods.shift, &g),
        Some(Loaded::Text(t)) => {
            doc.push_undo();
            doc.touch();
            let story = io::merge_story(&mut doc.publ, &t.src, t.story, t.retain);
            flow_story(doc, engine, sl, si, start, drag, story, None, mode, out);
        }
        None => {
            let Some(src) = doc.threading.take() else {
                return;
            };
            let Some(story) = doc
                .publ
                .find_item(src)
                .and_then(|i| i.text_block())
                .map(|t| t.story)
            else {
                return;
            };
            doc.push_undo();
            doc.touch();
            flow_story(
                doc,
                engine,
                sl,
                si,
                start,
                drag,
                story,
                Some(src),
                mode,
                out,
            );
        }
    }
}

/// The text block a click makes: as wide as the column under the pointer and
/// running from the click down to the bottom margin.
pub fn column_block(publ: &puta_core::Publication, number: u32, at: Point) -> Rect {
    let cols = publ.setup.column_rects(number.max(1));
    let col = cols
        .iter()
        .find(|c| at.x >= c.left() && at.x <= c.right())
        .or_else(|| {
            cols.iter().min_by(|a, b| {
                let d = |c: &&Rect| (c.center().x - at.x).abs();
                d(a).total_cmp(&d(b))
            })
        })
        .copied()
        .unwrap_or(Rect::new(54.0, 54.0, 400.0, 600.0));
    let top = at.y.max(0.0);
    let bottom = if top < col.bottom() - 12.0 {
        col.bottom()
    } else {
        publ.setup.height_pt
    };
    Rect::new(col.x, top, col.width, (bottom - top).max(24.0))
}

fn add_block(
    doc: &mut Doc,
    target: Target,
    story: StoryId,
    after: Option<ItemId>,
    r: Rect,
) -> ItemId {
    let id: ItemId = doc.publ.alloc_id();
    let item = Item::new(
        id,
        puta_core::Publication::DEFAULT_LAYER,
        ItemKind::TextBlock(TextBlock::new(story)),
        r,
    );
    if let Some(v) = items_of_mut(&mut doc.publ, target) {
        v.push(item);
    }
    let mut chain = doc.publ.story_blocks(story);
    chain.retain(|x| *x != id);
    let at = after
        .and_then(|a| chain.iter().position(|x| *x == a))
        .map_or(chain.len(), |i| i + 1);
    chain.insert(at, id);
    if chain.len() > 1 {
        if let Err(e) = doc.publ.thread_blocks(&chain) {
            log::warn!("thread failed: {e}");
        }
    }
    doc.touch();
    id
}

fn flow_of(doc: &mut Doc, engine: &TextEngine, id: ItemId) -> Option<(bool, usize, usize)> {
    let rev = doc.rev;
    doc.flows
        .block(engine, &doc.publ, rev, id)
        .map(|b| (b.overset, b.start, b.flow.end_offset))
}

#[allow(clippy::too_many_arguments)]
fn flow_story(
    doc: &mut Doc,
    engine: &TextEngine,
    sl: Slot,
    si: usize,
    start: Point,
    drag: Option<Rect>,
    story: StoryId,
    after: Option<ItemId>,
    mode: FlowMode,
    out: &mut CanvasOut,
) {
    let number = if sl.is_master { 1 } else { sl.number };
    let first = drag.unwrap_or_else(|| column_block(&doc.publ, number, start));
    let mut last = add_block(doc, sl.target, story, after, first);
    let mut blocks = 1;
    let mut added_pages = 0;
    if mode == FlowMode::Auto && !sl.is_master {
        let mut page = si;
        let mut col_x = first.x;
        let mut stalled = 0;
        while let Some((true, s, e)) = flow_of(doc, engine, last) {
            if blocks > 1 && e <= s {
                stalled += 1;
                if stalled > 2 {
                    break;
                }
            } else {
                stalled = 0;
            }
            if blocks >= 2000 {
                break;
            }
            // Next column on this page, else the first column of the next page.
            let n = doc.publ.pages.get(page).map_or(1, |p| p.number);
            let next = doc
                .publ
                .setup
                .column_rects(n)
                .into_iter()
                .find(|c| c.x > col_x + 1.0);
            let r = match next {
                Some(c) => c,
                None => {
                    page += 1;
                    if page >= doc.publ.pages.len() {
                        doc.publ.add_page();
                        doc.publ.renumber_pages();
                        added_pages += 1;
                    }
                    let n = doc.publ.pages[page].number;
                    match doc.publ.setup.column_rects(n).first() {
                        Some(c) => *c,
                        None => break,
                    }
                }
            };
            col_x = r.x;
            let target = Target::Page(doc.publ.pages[page].id);
            last = add_block(doc, target, story, Some(last), r);
            blocks += 1;
        }
        if added_pages > 0 || blocks > 1 {
            out.toast = Some(format!(
                "Autoflow: {blocks} text blocks{}",
                if added_pages > 0 {
                    format!(", {added_pages} page(s) added")
                } else {
                    String::new()
                }
            ));
        }
        if let Some(p) = doc
            .publ
            .pages
            .iter()
            .position(|p| p.items.iter().any(|i| i.id == last))
        {
            doc.current_page = p;
        }
    }
    let overset = flow_of(doc, engine, last).is_some_and(|f| f.0);
    if mode == FlowMode::Semi && overset {
        doc.threading = Some(last);
    }
    doc.caret = None;
    doc.selection = vec![last];
    doc.tool = Tool::Pointer;
}

fn place_graphic(
    doc: &mut Doc,
    sl: Slot,
    start: Point,
    drag: Option<Rect>,
    proportional: bool,
    g: &io::PlacedGraphic,
) {
    let (aw, ah) = g.actual_size();
    let r = match drag {
        Some(d) if proportional => {
            let k = (d.width / aw).min(d.height / ah);
            Rect::new(d.x, d.y, aw * k, ah * k)
        }
        Some(d) => d,
        None => Rect::new(start.x, start.y, aw, ah),
    };
    doc.push_undo();
    doc.touch();
    let img = io::embed_graphic(&mut doc.publ, g, r);
    let id: ItemId = doc.publ.alloc_id();
    let item = Item::new(
        id,
        puta_core::Publication::DEFAULT_LAYER,
        ItemKind::Image(img),
        r,
    );
    if let Some(v) = items_of_mut(&mut doc.publ, sl.target) {
        v.push(item);
    }
    doc.selection = vec![id];
    doc.caret = None;
    doc.tool = Tool::Pointer;
}

/// PageMaker draws the loaded icon in place of the pointer.
pub fn paint_loaded_icon(ctx: &Context, doc: &Doc, pos: Pos2) {
    if doc.loaded.is_none() && doc.threading.is_none() {
        return;
    }
    ctx.set_cursor_icon(egui::CursorIcon::None);
    let mods = ctx.input(|i| i.modifiers);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::unique("loaded-icon"),
    ));
    let ink = Stroke::new(1.2, Color32::BLACK);
    let page = egui::Rect::from_min_size(pos + Vec2::new(1.0, 1.0), Vec2::new(15.0, 19.0));
    if let Some(Loaded::Graphic(_)) = &doc.loaded {
        painter.rect_filled(page, 0.0, Color32::WHITE);
        painter.rect_stroke(page, 0.0, ink, egui::StrokeKind::Inside);
        let b = page.shrink(3.0);
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(b.left(), b.bottom()),
                Pos2::new(b.left() + b.width() * 0.4, b.top() + b.height() * 0.45),
                Pos2::new(b.left() + b.width() * 0.65, b.top() + b.height() * 0.7),
                Pos2::new(b.right(), b.top() + b.height() * 0.35),
                Pos2::new(b.right(), b.bottom()),
            ],
            Color32::from_gray(90),
            Stroke::NONE,
        ));
        painter.circle_filled(b.left_top() + Vec2::new(3.0, 3.0), 1.8, Color32::BLACK);
        return;
    }
    let mode = FlowMode::from(doc.publ.prefs.autoflow, mods);
    painter.rect_filled(page, 0.0, Color32::WHITE);
    painter.rect_stroke(page, 0.0, ink, egui::StrokeKind::Inside);
    let l = page.left() + 3.0;
    let r = page.right() - 3.0;
    match mode {
        FlowMode::Manual => {
            for k in 0..5 {
                let y = page.top() + 4.0 + k as f32 * 2.8;
                painter.line_segment([Pos2::new(l, y), Pos2::new(r, y)], ink);
            }
        }
        FlowMode::Semi => {
            for k in 0..5 {
                let y = page.top() + 4.0 + k as f32 * 2.8;
                let mut x = l;
                while x < r {
                    painter.line_segment([Pos2::new(x, y), Pos2::new((x + 1.5).min(r), y)], ink);
                    x += 3.0;
                }
            }
        }
        FlowMode::Auto => {
            let pts = vec![
                Pos2::new(l, page.top() + 4.0),
                Pos2::new(r, page.top() + 4.0),
                Pos2::new(r, page.top() + 8.5),
                Pos2::new(l, page.top() + 8.5),
                Pos2::new(l, page.top() + 13.0),
                Pos2::new(r, page.top() + 13.0),
                Pos2::new(r, page.bottom() - 2.0),
            ];
            painter.add(egui::Shape::line(pts, ink));
            let tip = Pos2::new(r, page.bottom() - 1.0);
            painter.line_segment([tip, tip + Vec2::new(-2.5, -3.0)], ink);
            painter.line_segment([tip, tip + Vec2::new(2.5, -3.0)], ink);
        }
    }
}

// ---- the Place dialog -----------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlaceAs {
    NewItem,
    Replacing,
    Inserting,
    WithinFrame,
}

#[derive(Clone, Debug)]
pub struct PlaceDlg {
    pub path: String,
    pub mode: PlaceAs,
    pub text: TextOptions,
    pub error: Option<String>,
}

impl PlaceDlg {
    pub fn new(doc: &Doc) -> Self {
        let mut d = Self {
            path: String::new(),
            mode: PlaceAs::NewItem,
            text: TextOptions::default(),
            error: None,
        };
        d.mode = d.default_mode(doc);
        d
    }

    fn graphic(&self) -> bool {
        io::is_graphic(&PathBuf::from(&self.path))
    }

    /// What the selection allows, as PageMaker greys out the options.
    fn allowed(&self, doc: &Doc, m: PlaceAs) -> bool {
        let one = (doc.selection.len() == 1)
            .then(|| doc.publ.find_item(doc.selection[0]))
            .flatten();
        match (m, self.graphic()) {
            (PlaceAs::NewItem, _) => true,
            (PlaceAs::Replacing, false) => {
                doc.caret.is_some() || one.is_some_and(|i| i.text_block().is_some())
            }
            (PlaceAs::Inserting, false) => doc.caret.is_some(),
            (PlaceAs::Replacing, true) => one.is_some_and(|i| matches!(i.kind, ItemKind::Image(_))),
            (PlaceAs::WithinFrame, true) => {
                one.is_some_and(|i| matches!(i.kind, ItemKind::Frame(_)))
            }
            _ => false,
        }
    }

    fn default_mode(&self, doc: &Doc) -> PlaceAs {
        for m in [PlaceAs::Inserting, PlaceAs::WithinFrame, PlaceAs::Replacing] {
            if m != PlaceAs::Replacing && self.allowed(doc, m) {
                return m;
            }
        }
        if !self.graphic() && doc.caret.is_none() && self.allowed(doc, PlaceAs::Replacing) {
            return PlaceAs::Replacing;
        }
        PlaceAs::NewItem
    }
}

#[derive(Clone, Debug)]
pub struct PdfDlg {
    pub tab: u8,
    pub all: bool,
    pub ranges: String,
    pub s: PdfSettings,
    pub error: Option<String>,
}

impl PdfDlg {
    pub fn new(doc: &Doc) -> Self {
        let m = &doc.publ.metadata;
        Self {
            tab: 0,
            all: true,
            ranges: format!("1-{}", doc.publ.pages.len().max(1)),
            s: PdfSettings {
                pages: None,
                title: doc.publ.title.clone(),
                author: m.author.clone(),
                subject: m.subject.clone(),
                keywords: m.keywords.join(", "),
                include_non_printing: false,
                compress: true,
                subset_fonts: true,
            },
            error: None,
        }
    }
}

impl PutaApp {
    pub fn open_place(&mut self) {
        if let Some(d) = self.docs.get(self.active) {
            let mut dlg = PlaceDlg::new(d);
            let Some(p) = pick_place_file() else { return };
            dlg.path = p.display().to_string();
            dlg.mode = dlg.default_mode(d);
            self.place_dlg = Some(dlg);
        }
    }

    pub fn place_ui(&mut self, ctx: &Context) {
        let Some(mut dlg) = self.place_dlg.take() else {
            return;
        };
        let Some(doc) = self.docs.get(self.active) else {
            return;
        };
        let mut ok = false;
        let mut cancel = false;
        win("Place document").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("File name:");
                let r = ui.add(egui::TextEdit::singleline(&mut dlg.path).desired_width(340.0));
                if ui.button("Browse…").clicked() {
                    if let Some(p) = pick_place_file() {
                        dlg.path = p.display().to_string();
                        dlg.mode = dlg.default_mode(doc);
                    }
                }
                if r.changed() {
                    dlg.mode = dlg.default_mode(doc);
                }
            });
            ui.add_space(6.0);
            let graphic = dlg.graphic();
            ui.columns(2, |cols| {
                cols[0].group(|ui| {
                    ui.label("Place:");
                    let opts: &[(PlaceAs, &str)] = if graphic {
                        &[
                            (PlaceAs::NewItem, "As independent graphic"),
                            (PlaceAs::Replacing, "Replacing entire graphic"),
                            (PlaceAs::WithinFrame, "Within frame"),
                        ]
                    } else {
                        &[
                            (PlaceAs::NewItem, "As new story"),
                            (PlaceAs::Replacing, "Replacing entire story"),
                            (PlaceAs::Inserting, "Inserting text"),
                        ]
                    };
                    for (m, label) in opts {
                        ui.add_enabled_ui(dlg.allowed(doc, *m), |ui| {
                            ui.radio_value(&mut dlg.mode, *m, *label);
                        });
                    }
                });
                cols[1].group(|ui| {
                    ui.label("Options:");
                    if graphic {
                        ui.add_enabled_ui(false, |ui| {
                            let mut keep = false;
                            ui.checkbox(&mut keep, "Retain cropping data");
                        });
                    } else {
                        ui.checkbox(&mut dlg.text.retain_format, "Retain format");
                        ui.checkbox(&mut dlg.text.convert_quotes, "Convert quotes");
                        ui.checkbox(&mut dlg.text.read_tags, "Read tags");
                    }
                });
            });
            if let Some(e) = &dlg.error {
                ui.colored_label(Color32::from_rgb(0xb0, 0, 0), e);
            }
            ui.separator();
            ui.horizontal(|ui| {
                ok = ui
                    .add_enabled(!dlg.path.trim().is_empty(), egui::Button::new("    OK    "))
                    .clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        if ok {
            if !dlg.allowed(doc, dlg.mode) {
                dlg.mode = PlaceAs::NewItem;
            }
            match self.do_place(&dlg) {
                Ok(msg) => {
                    if let Some(m) = msg {
                        self.toast(m);
                    }
                    return;
                }
                Err(e) => dlg.error = Some(e),
            }
        }
        self.place_dlg = Some(dlg);
    }

    pub(crate) fn do_place(&mut self, dlg: &PlaceDlg) -> Result<Option<String>, String> {
        let path = PathBuf::from(dlg.path.trim());
        if !path.is_file() {
            return Err(format!("Cannot find “{}”.", path.display()));
        }
        let a = self.active;
        if io::is_graphic(&path) {
            let g = io::read_place_graphic(&path)?;
            let d = &mut self.docs[a];
            match dlg.mode {
                PlaceAs::Replacing | PlaceAs::WithinFrame => {
                    let Some(&target) = d.selection.first() else {
                        return Err("Select the graphic or frame first.".into());
                    };
                    d.edit(|p| {
                        let Some(b) = p.find_item(target).map(|i| i.bounds) else {
                            return;
                        };
                        let (aw, ah) = g.actual_size();
                        let k = (b.width / aw).min(b.height / ah);
                        let fit = Rect::new(
                            b.x + (b.width - aw * k) / 2.0,
                            b.y + (b.height - ah * k) / 2.0,
                            aw * k,
                            ah * k,
                        );
                        let within = matches!(dlg.mode, PlaceAs::WithinFrame);
                        let img = io::embed_graphic(p, &g, if within { fit } else { b });
                        if let Some(it) = p.find_item_mut(target) {
                            match &mut it.kind {
                                ItemKind::Image(r) => *r = img,
                                ItemKind::Frame(f) => f.content = Some(FrameContent::Image(img)),
                                _ => {}
                            }
                        }
                    });
                    Ok(None)
                }
                _ => {
                    d.threading = None;
                    d.loaded = Some(Loaded::Graphic(Rc::new(g)));
                    Ok(None)
                }
            }
        } else {
            let t = io::read_place_text(&path, dlg.text, &self.engine.fonts)?;
            let legacy = t
                .smart
                .fonts
                .iter()
                .map(|f| format!("{} → {}", f.legacy_name, f.suggested_font))
                .collect::<Vec<_>>();
            let note = (!legacy.is_empty())
                .then(|| format!("Converted to Unicode: {}", legacy.join(", ")));
            let d = &mut self.docs[a];
            match dlg.mode {
                PlaceAs::Replacing => {
                    let story = d.caret.map(|c| c.story).or_else(|| {
                        d.selection
                            .first()
                            .and_then(|i| d.publ.find_item(*i))
                            .and_then(|i| i.text_block())
                            .map(|t| t.story)
                    });
                    let Some(story) = story else {
                        return Err("Select a text block first.".into());
                    };
                    d.edit(|p| io::replace_story(p, story, &t.src, t.story, t.retain));
                    d.caret = None;
                    Ok(note)
                }
                PlaceAs::Inserting => {
                    let Some(c) = d.caret else {
                        return Err("Click an insertion point with the text tool first.".into());
                    };
                    let at = c.range().start;
                    let n = d.edit(|p| {
                        if let Some(s) = p.story_mut(c.story) {
                            let _ = s.delete(c.range());
                        }
                        io::insert_story(p, c.story, at, &t.src, t.story, t.retain)
                    });
                    d.caret = Some(Caret {
                        pos: at + n,
                        anchor: at + n,
                        ..c
                    });
                    Ok(note)
                }
                _ => {
                    d.threading = None;
                    d.caret = None;
                    d.loaded = Some(Loaded::Text(Rc::new(t)));
                    Ok(note)
                }
            }
        }
    }

    // ---- Export Adobe PDF -----------------------------------------------------------

    pub fn pdf_ui(&mut self, ctx: &Context) {
        let Some(mut dlg) = self.pdf_dlg.take() else {
            return;
        };
        let Some(doc) = self.docs.get(self.active) else {
            return;
        };
        let mut export = false;
        let mut cancel = false;
        win("PDF Options").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut dlg.tab, 0, "General");
                ui.selectable_value(&mut dlg.tab, 1, "Doc. Info");
            });
            ui.separator();
            if dlg.tab == 0 {
                ui.group(|ui| {
                    ui.label("Pages:");
                    ui.radio_value(&mut dlg.all, true, "All");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut dlg.all, false, "Ranges:");
                        let r = ui
                            .add(egui::TextEdit::singleline(&mut dlg.ranges).desired_width(140.0));
                        if r.gained_focus() {
                            dlg.all = false;
                        }
                    });
                });
                ui.group(|ui| {
                    ui.label("Options:");
                    ui.checkbox(&mut dlg.s.compress, "Compress text and line art");
                    ui.checkbox(&mut dlg.s.subset_fonts, "Embed fonts as subsets");
                    ui.checkbox(
                        &mut dlg.s.include_non_printing,
                        "Include non-printing items",
                    );
                });
            } else {
                egui::Grid::new("pdfinfo").num_columns(2).show(ui, |ui| {
                    for (label, v) in [
                        ("Title:", &mut dlg.s.title),
                        ("Subject:", &mut dlg.s.subject),
                        ("Author:", &mut dlg.s.author),
                        ("Keywords:", &mut dlg.s.keywords),
                    ] {
                        ui.label(label);
                        ui.add(egui::TextEdit::singleline(v).desired_width(300.0));
                        ui.end_row();
                    }
                });
            }
            if let Some(e) = &dlg.error {
                ui.colored_label(Color32::from_rgb(0xb0, 0, 0), e);
            }
            ui.separator();
            ui.horizontal(|ui| {
                export = ui.button("  Export…  ").clicked();
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        if export {
            let last = doc.publ.pages.iter().map(|p| p.number).max().unwrap_or(1);
            dlg.s.pages = if dlg.all {
                None
            } else {
                match io::parse_ranges(&dlg.ranges, last) {
                    Ok(v) => Some(v),
                    Err(e) => {
                        dlg.error = Some(e);
                        self.pdf_dlg = Some(dlg);
                        return;
                    }
                }
            };
            let name = format!("{}.pdf", doc_stem(doc));
            let Some(path) = rfd::FileDialog::new()
                .add_filter("Adobe PDF", &["pdf"])
                .set_file_name(name)
                .save_file()
            else {
                self.pdf_dlg = Some(dlg);
                return;
            };
            let path = with_ext(path, "pdf");
            match io::export_pdf(&doc.publ, &path, &self.engine.fonts, &dlg.s) {
                Ok(n) => {
                    let d = &mut self.docs[self.active];
                    d.publ.metadata.author = dlg.s.author.clone();
                    d.publ.metadata.subject = dlg.s.subject.clone();
                    d.publ.metadata.keywords = dlg
                        .s
                        .keywords
                        .split(',')
                        .map(|k| k.trim().to_string())
                        .filter(|k| !k.is_empty())
                        .collect();
                    self.toast(format!("Exported {n} page(s) to {}", path.display()));
                    return;
                }
                Err(e) => dlg.error = Some(format!("Export failed: {e}")),
            }
        }
        self.pdf_dlg = Some(dlg);
    }

    // ---- font matching results --------------------------------------------------------

    pub fn font_report_ui(&mut self, ctx: &Context) {
        let Some(rep) = self.font_report.as_ref() else {
            return;
        };
        let mut ok = false;
        win("Font Matching Results").show(ctx, |ui| {
            ui.label(format!("{}  ({})", rep.file, rep.format));
            if rep.smart.has_legacy() {
                ui.add_space(4.0);
                ui.strong("Legacy (ASCII) fonts converted to Unicode");
                egui::Grid::new("legacy").striped(true).num_columns(4).show(ui, |ui| {
                    ui.label("Font in publication");
                    ui.label("Layout");
                    ui.label("Now set in");
                    ui.label("Size");
                    ui.end_row();
                    for f in &rep.smart.fonts {
                        ui.label(&f.legacy_name);
                        ui.label(&f.encoding);
                        ui.label(&f.suggested_font);
                        ui.label(format!("{:.0}%", f.suggested_size_ratio * 100.0));
                        ui.end_row();
                    }
                });
                let unknown: usize = rep.smart.unknown_codes.iter().map(|u| u.count).sum();
                if unknown > 0 {
                    ui.colored_label(
                        Color32::from_rgb(0xb0, 0x40, 0),
                        format!("{unknown} character(s) had no Unicode equivalent and were kept as they were."),
                    );
                }
            }
            if !rep.missing.is_empty() {
                ui.add_space(4.0);
                ui.strong("Missing fonts");
                egui::Grid::new("missing").striped(true).num_columns(2).show(ui, |ui| {
                    ui.label("Missing font");
                    ui.label("Substituted font");
                    ui.end_row();
                    for (m, s) in &rep.missing {
                        ui.label(m);
                        ui.label(s);
                        ui.end_row();
                    }
                });
            }
            if !rep.warnings.is_empty() {
                ui.add_space(4.0);
                ui.collapsing(format!("Conversion notes ({})", rep.warnings.len()), |ui| {
                    egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                        for w in &rep.warnings {
                            ui.label(w);
                        }
                    });
                });
            }
            ui.separator();
            ok = ui.button("    OK    ").clicked();
        });
        if ok || ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.font_report = None;
        }
    }

    pub fn show_open_report(&mut self, rep: OpenReport) {
        if rep.worth_showing() {
            self.font_report = Some(rep);
        }
    }
}

fn pick_place_file() -> Option<PathBuf> {
    let mut all: Vec<&str> = io::TEXT_EXTS.to_vec();
    all.extend_from_slice(io::GRAPHIC_EXTS);
    rfd::FileDialog::new()
        .set_title("Place document")
        .add_filter("All importable files", &all)
        .add_filter("Text", io::TEXT_EXTS)
        .add_filter("Graphics", io::GRAPHIC_EXTS)
        .pick_file()
}

pub fn doc_stem(doc: &Doc) -> String {
    doc.path
        .as_ref()
        .and_then(|p| p.file_stem())
        .map(|s| s.to_string_lossy().into_owned())
        .or_else(|| (!doc.publ.title.is_empty()).then(|| doc.publ.title.clone()))
        .unwrap_or_else(|| "Untitled".into())
}

pub fn with_ext(mut p: PathBuf, ext: &str) -> PathBuf {
    if p.extension().is_none() {
        p.set_extension(ext);
    }
    p
}

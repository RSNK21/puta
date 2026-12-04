//! A small dialog engine that lays out controls in Windows dialog units and
//! paints them the way PageMaker 7 looks on Windows: grey 3-D buttons,
//! sunken fields, etched group boxes, mnemonic underlines and a navy
//! caption bar. Each dialog is a [`Layout`] table plus a [`Form`] holding the
//! control values by id.

use std::collections::{HashMap, HashSet};

use egui::{Align2, Color32, Context, FontId, Pos2, Rect, Sense, Stroke, Vec2};

/// Control kinds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum K {
    /// Static text.
    St,
    /// Etched separator line.
    Line,
    /// Group box.
    Gr,
    /// Edit field.
    Ed,
    /// Combo box (drop-down list, optionally editable).
    Cb,
    /// List box.
    #[allow(dead_code)]
    Lb,
    /// Check box.
    Ck,
    /// Three-state check box (mixed selection).
    Tri,
    /// Radio button.
    Ra,
    /// Push button.
    Pb,
    /// Default push button.
    Def,
    /// Icon toggle button (drawn by the dialog).
    Icon,
    /// Horizontal slider.
    Sb,
    /// Owner-drawn preview area.
    Own,
    /// Picture static (drawn by the dialog).
    Pic,
}

/// One control: kind, label, id, x, y, width, height (dialog units), starts a group.
#[derive(Clone, Copy, Debug)]
pub struct C(
    pub K,
    pub &'static str,
    pub u16,
    pub i16,
    pub i16,
    pub i16,
    pub i16,
    pub bool,
);

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub title: &'static str,
    pub w: i16,
    pub h: i16,
    pub c: &'static [C],
}

/// Dialog-unit scale for an 8-point dialog font.
pub const DX: f32 = 1.5;
pub const DY: f32 = 1.625;

pub const FACE: Color32 = Color32::from_rgb(0xc0, 0xc0, 0xc0);
pub const LIGHT: Color32 = Color32::from_rgb(0xdf, 0xdf, 0xdf);
pub const SHADOW: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);
pub const DARK: Color32 = Color32::BLACK;
pub const HILITE: Color32 = Color32::WHITE;
pub const NAVY: Color32 = Color32::from_rgb(0x00, 0x00, 0x80);
pub const TEXT_PX: f32 = 11.0;
const CAPTION: f32 = 18.0;

/// A control's value.
#[derive(Clone, Debug, PartialEq)]
pub enum V {
    /// Edit and combo text.
    S(String),
    /// Check box, radio button, icon toggle.
    B(bool),
    /// Three-state: `None` = mixed.
    T(Option<bool>),
    /// Slider position and range.
    N(i32, i32, i32),
    /// List box selection.
    I(usize),
}

/// Values and per-control state of an open dialog.
#[derive(Clone, Debug)]
pub struct Form {
    pub layout: Layout,
    pub title: Option<String>,
    pub v: HashMap<u16, V>,
    /// Choices of combo and list boxes.
    pub opts: HashMap<u16, Vec<String>>,
    /// Combos that accept typed values (size, leading…); others are lists.
    pub editable: HashSet<u16>,
    pub disabled: HashSet<u16>,
    pub hidden: HashSet<u16>,
    /// Labels set at run time (units, "#507" pictures…).
    pub labels: HashMap<u16, String>,
    pub open_combo: Option<u16>,
    pub error: Option<String>,
    first_frame: bool,
}

impl Form {
    pub fn new(layout: Layout) -> Self {
        let mut f = Self {
            layout,
            title: None,
            v: HashMap::new(),
            opts: HashMap::new(),
            editable: HashSet::new(),
            disabled: HashSet::new(),
            hidden: HashSet::new(),
            labels: HashMap::new(),
            open_combo: None,
            error: None,
            first_frame: true,
        };
        for c in layout.c {
            let v = match c.0 {
                K::Ed | K::Cb => V::S(String::new()),
                K::Ck | K::Ra | K::Icon => V::B(false),
                K::Tri => V::T(Some(false)),
                K::Sb => V::N(0, 0, 100),
                K::Lb => V::I(0),
                _ => continue,
            };
            f.v.entry(c.2).or_insert(v);
        }
        f
    }

    // ---- typed access ----------------------------------------------------------------

    pub fn s(&self, id: u16) -> String {
        match self.v.get(&id) {
            Some(V::S(s)) => s.trim().to_string(),
            _ => String::new(),
        }
    }
    pub fn set_s(&mut self, id: u16, s: impl Into<String>) {
        self.v.insert(id, V::S(s.into()));
    }
    pub fn b(&self, id: u16) -> bool {
        match self.v.get(&id) {
            Some(V::B(b)) => *b,
            Some(V::T(t)) => t.unwrap_or(false),
            _ => false,
        }
    }
    pub fn set_b(&mut self, id: u16, b: bool) {
        match self.v.get(&id) {
            Some(V::T(_)) => self.v.insert(id, V::T(Some(b))),
            _ => self.v.insert(id, V::B(b)),
        };
    }
    /// Three-state value; `None` when mixed.
    pub fn t(&self, id: u16) -> Option<bool> {
        match self.v.get(&id) {
            Some(V::T(t)) => *t,
            Some(V::B(b)) => Some(*b),
            _ => None,
        }
    }
    pub fn set_t(&mut self, id: u16, t: Option<bool>) {
        self.v.insert(id, V::T(t));
    }
    pub fn n(&self, id: u16) -> i32 {
        match self.v.get(&id) {
            Some(V::N(n, ..)) => *n,
            _ => 0,
        }
    }
    pub fn set_n(&mut self, id: u16, n: i32, lo: i32, hi: i32) {
        self.v.insert(id, V::N(n.clamp(lo, hi), lo, hi));
    }
    pub fn f(&self, id: u16) -> Option<f64> {
        let s = self.s(id);
        let t = s
            .trim_end_matches(|c: char| c.is_alphabetic() || c == '"' || c == '%')
            .trim();
        t.parse().ok()
    }
    pub fn set_f(&mut self, id: u16, v: f64, decimals: usize) {
        let mut s = format!("{v:.decimals$}");
        if s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        }
        self.set_s(id, s);
    }
    pub fn options(&mut self, id: u16, opts: impl IntoIterator<Item = impl Into<String>>) {
        self.opts
            .insert(id, opts.into_iter().map(Into::into).collect());
    }
    /// Selects radio `id`, clearing the rest of its group.
    pub fn radio(&mut self, id: u16) {
        for g in groups(&self.layout) {
            if g.contains(&id) {
                for r in g {
                    self.v.insert(r, V::B(r == id));
                }
            }
        }
    }
    /// The selected radio among `ids`.
    pub fn which(&self, ids: &[u16]) -> Option<u16> {
        ids.iter().copied().find(|i| self.b(*i))
    }
    pub fn label(&mut self, id: u16, s: impl Into<String>) {
        self.labels.insert(id, s.into());
    }

    pub fn size(&self) -> Vec2 {
        Vec2::new(f32::from(self.layout.w) * DX, f32::from(self.layout.h) * DY)
    }
}

/// Radio groups: runs of radio buttons, a new run at each group-start flag.
fn groups(l: &Layout) -> Vec<Vec<u16>> {
    let mut out: Vec<Vec<u16>> = Vec::new();
    let mut cur: Vec<u16> = Vec::new();
    for c in l.c {
        if c.0 == K::Ra {
            if c.7 && !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            cur.push(c.2);
        } else if c.7 && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// What happened in a frame of the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A push or icon button.
    Clicked(u16),
    /// A value changed (edit, check, radio, combo, slider).
    Changed(u16),
}

/// Strips `&` mnemonics; returns the text and the char index to underline.
fn mnemonic(s: &str) -> (String, Option<usize>) {
    let mut out = String::new();
    let mut under = None;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '&' {
            if it.peek() == Some(&'&') {
                out.push('&');
                it.next();
            } else if under.is_none() {
                under = Some(out.chars().count());
            }
            continue;
        }
        out.push(c);
    }
    (out, under)
}

pub fn bevel(p: &egui::Painter, r: Rect, raised: bool, deep: bool) {
    let (tl, br, tl2, br2) = if raised {
        (HILITE, DARK, LIGHT, SHADOW)
    } else {
        (SHADOW, HILITE, DARK, LIGHT)
    };
    let line = |a: Pos2, b: Pos2, c: Color32| p.line_segment([a, b], Stroke::new(1.0, c));
    let r = r.shrink(0.5);
    line(r.left_bottom(), r.left_top(), tl);
    line(r.left_top(), r.right_top(), tl);
    line(r.right_top(), r.right_bottom(), br);
    line(r.right_bottom(), r.left_bottom() - Vec2::new(0.0, 0.0), br);
    if deep {
        let q = r.shrink(1.0);
        line(q.left_bottom(), q.left_top(), tl2);
        line(q.left_top(), q.right_top(), tl2);
        line(q.right_top(), q.right_bottom(), br2);
        line(q.right_bottom(), q.left_bottom(), br2);
    }
}

fn etched(p: &egui::Painter, r: Rect) {
    p.rect_stroke(
        r.translate(Vec2::new(1.0, 1.0)),
        0.0,
        Stroke::new(1.0, HILITE),
        egui::StrokeKind::Inside,
    );
    p.rect_stroke(r, 0.0, Stroke::new(1.0, SHADOW), egui::StrokeKind::Inside);
}

pub fn label(p: &egui::Painter, at: Pos2, text: &str, enabled: bool, align: Align2) -> Rect {
    let (t, u) = mnemonic(text);
    let font = FontId::proportional(TEXT_PX);
    let color = if enabled { DARK } else { SHADOW };
    if !enabled {
        p.text(at + Vec2::new(1.0, 1.0), align, &t, font.clone(), HILITE);
    }
    let r = p.text(at, align, &t, font.clone(), color);
    if let Some(i) = u {
        let before: String = t.chars().take(i).collect();
        let ch: String = t.chars().skip(i).take(1).collect();
        let w0 = p.layout_no_wrap(before, font.clone(), color).size().x;
        let w1 = p.layout_no_wrap(ch, font, color).size().x;
        let y = r.bottom() - 1.0;
        p.line_segment(
            [
                Pos2::new(r.left() + w0, y),
                Pos2::new(r.left() + w0 + w1, y),
            ],
            Stroke::new(1.0, color),
        );
    }
    r
}

/// Paints a custom area (icon button face, preview); called with the
/// control id, its rectangle and whether it is selected.
pub type Paint<'a> = &'a mut dyn FnMut(&egui::Painter, u16, Rect, bool);

/// A tabbed page shown inside a dialog's body (PDF Options' General, Doc. Info…).
pub struct Embed<'a> {
    /// Where the page sits, in the frame dialog's units.
    pub at: [i16; 4],
    pub tabs: &'a [&'a str],
    pub tab: &'a mut u8,
    pub page: &'a mut Form,
}

/// Shows the dialog centred on the screen and returns the events of this frame.
pub fn show(ctx: &Context, form: &mut Form, paint: Paint<'_>) -> Vec<Event> {
    show_with(ctx, form, paint, None)
}

/// [`show`] with an embedded tab page.
pub fn show_with(
    ctx: &Context,
    form: &mut Form,
    paint: Paint<'_>,
    mut embed: Option<Embed<'_>>,
) -> Vec<Event> {
    let mut ev = Vec::new();
    let size = form.size();
    let title = form
        .title
        .clone()
        .unwrap_or_else(|| form.layout.title.to_string());
    let id = egui::Id::unique(("pmdlg", form.layout.title, form.layout.w, form.layout.h));
    egui::Window::new(&title)
        .id(id)
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .frame(egui::Frame::NONE.fill(FACE))
        .fixed_size(size + Vec2::new(8.0, CAPTION + 8.0))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (outer, _) =
                ui.allocate_exact_size(size + Vec2::new(8.0, CAPTION + 8.0), Sense::hover());
            let p = ui.painter().clone();
            p.rect_filled(outer, 0.0, FACE);
            bevel(&p, outer, true, true);
            let cap = Rect::from_min_size(
                outer.min + Vec2::splat(3.0),
                Vec2::new(outer.width() - 6.0, CAPTION),
            );
            let mesh = gradient(cap, NAVY, Color32::from_rgb(0x10, 0x84, 0xd0));
            p.add(mesh);
            p.text(
                cap.left_center() + Vec2::new(4.0, 0.0),
                Align2::LEFT_CENTER,
                &title,
                FontId::proportional(TEXT_PX + 0.5),
                HILITE,
            );
            p.text(
                cap.left_center() + Vec2::new(4.6, 0.0),
                Align2::LEFT_CENTER,
                &title,
                FontId::proportional(TEXT_PX + 0.5),
                HILITE,
            );
            // Close box.
            let cb = Rect::from_min_size(
                cap.right_top() + Vec2::new(-16.0, 2.0),
                Vec2::new(14.0, 13.0),
            );
            p.rect_filled(cb, 0.0, FACE);
            bevel(&p, cb, true, true);
            p.text(
                cb.center(),
                Align2::CENTER_CENTER,
                "×",
                FontId::proportional(12.0),
                DARK,
            );
            if ui.interact(cb, id.with("close"), Sense::click()).clicked() {
                ev.push(Event::Clicked(2));
            }
            let origin = Pos2::new(outer.left() + 4.0, cap.bottom() + 3.0);
            body(ui, form, origin, &mut ev, paint);
            if let Some(e) = embed.as_mut() {
                let r = Rect::from_min_size(
                    origin + Vec2::new(f32::from(e.at[0]) * DX, f32::from(e.at[1]) * DY),
                    Vec2::new(f32::from(e.at[2]) * DX, f32::from(e.at[3]) * DY),
                );
                let mut x = r.left() + 2.0;
                for (i, t) in e.tabs.iter().enumerate() {
                    let sel = i as u8 == *e.tab;
                    let (tt, _) = mnemonic(t);
                    let w = p
                        .layout_no_wrap(tt, FontId::proportional(TEXT_PX), DARK)
                        .size()
                        .x
                        + 16.0;
                    let tr = Rect::from_min_size(
                        Pos2::new(
                            x - if sel { 2.0 } else { 0.0 },
                            r.top() - if sel { 2.0 } else { 0.0 },
                        ),
                        Vec2::new(
                            w + if sel { 4.0 } else { 0.0 },
                            18.0 + if sel { 3.0 } else { 0.0 },
                        ),
                    );
                    p.rect_filled(tr, 0.0, FACE);
                    let l =
                        |a: Pos2, b: Pos2, c: Color32| p.line_segment([a, b], Stroke::new(1.0, c));
                    l(tr.left_bottom(), tr.left_top(), HILITE);
                    l(tr.left_top(), tr.right_top(), HILITE);
                    l(tr.right_top(), tr.right_bottom(), DARK);
                    label(&p, tr.center(), t, true, Align2::CENTER_CENTER);
                    if ui
                        .interact(tr, id.with(("tab", i)), Sense::click())
                        .clicked()
                    {
                        *e.tab = i as u8;
                    }
                    x += w;
                }
                let pr = Rect::from_min_max(Pos2::new(r.left(), r.top() + 18.0), r.max);
                let l = |a: Pos2, b: Pos2, c: Color32| p.line_segment([a, b], Stroke::new(1.0, c));
                l(pr.left_bottom(), pr.left_top(), HILITE);
                l(pr.right_top(), pr.right_bottom(), DARK);
                l(pr.right_bottom(), pr.left_bottom(), DARK);
                let page_origin = Pos2::new(
                    pr.left() + (pr.width() - e.page.size().x) / 2.0,
                    pr.top() + 6.0,
                );
                let mut none = |_: &egui::Painter, _: u16, _: Rect, _: bool| {};
                body(ui, e.page, page_origin, &mut ev, &mut none);
                e.page.first_frame = false;
            }
            if let Some(e) = &form.error {
                p.text(
                    Pos2::new(outer.left() + 8.0, outer.bottom() - 4.0),
                    Align2::LEFT_BOTTOM,
                    e,
                    FontId::proportional(TEXT_PX),
                    Color32::from_rgb(0xa0, 0, 0),
                );
            }
        });
    form.first_frame = false;
    // Enter = default button, Esc = Cancel.
    if form.open_combo.is_none() {
        let (enter, esc) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if enter {
            ev.push(Event::Clicked(1));
        }
        if esc {
            ev.push(Event::Clicked(2));
        }
    } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        form.open_combo = None;
    }
    ev
}

fn gradient(r: Rect, a: Color32, b: Color32) -> egui::Shape {
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.left_top(), a);
    m.colored_vertex(r.right_top(), b);
    m.colored_vertex(r.right_bottom(), b);
    m.colored_vertex(r.left_bottom(), a);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    egui::Shape::mesh(m)
}

fn body(ui: &mut egui::Ui, form: &mut Form, o: Pos2, ev: &mut Vec<Event>, paint: Paint<'_>) {
    let p = ui.painter().clone();
    let base = egui::Id::unique(("pmdlg-body", form.layout.title, form.layout.w));
    let rect_of = |c: &C| {
        Rect::from_min_size(
            o + Vec2::new(f32::from(c.3) * DX, f32::from(c.4) * DY),
            Vec2::new(f32::from(c.5) * DX, f32::from(c.6) * DY),
        )
    };
    let mut combo_popup: Option<(u16, Rect)> = None;
    let first_edit = form
        .layout
        .c
        .iter()
        .find(|c| {
            matches!(c.0, K::Ed) && !form.disabled.contains(&c.2) && !form.hidden.contains(&c.2)
        })
        .map(|c| c.2);
    for c in form.layout.c {
        let id = c.2;
        if form.hidden.contains(&id) {
            continue;
        }
        let r = rect_of(c);
        let enabled = !form.disabled.contains(&id);
        let text = form
            .labels
            .get(&id)
            .cloned()
            .unwrap_or_else(|| c.1.to_string());
        let wid = base.with(id).with(c.3).with(c.4);
        match c.0 {
            K::St => {
                label(
                    &p,
                    r.left_top() + Vec2::new(0.0, 1.0),
                    &text,
                    enabled,
                    Align2::LEFT_TOP,
                );
            }
            K::Line => {
                let y = r.top().round() + 0.5;
                p.line_segment(
                    [Pos2::new(r.left(), y), Pos2::new(r.right(), y)],
                    Stroke::new(1.0, SHADOW),
                );
                p.line_segment(
                    [Pos2::new(r.left(), y + 1.0), Pos2::new(r.right(), y + 1.0)],
                    Stroke::new(1.0, HILITE),
                );
            }
            K::Gr => {
                let gr = Rect::from_min_max(r.min + Vec2::new(0.0, 6.0), r.max);
                etched(&p, gr);
                if !text.is_empty() {
                    let (t, _) = mnemonic(&text);
                    let w = p
                        .layout_no_wrap(t, FontId::proportional(TEXT_PX), DARK)
                        .size()
                        .x;
                    p.rect_filled(
                        Rect::from_min_size(r.min + Vec2::new(6.0, 0.0), Vec2::new(w + 4.0, 13.0)),
                        0.0,
                        FACE,
                    );
                    label(
                        &p,
                        r.min + Vec2::new(8.0, 0.0),
                        &text,
                        enabled,
                        Align2::LEFT_TOP,
                    );
                }
            }
            K::Pic => {
                paint(&p, id, r, false);
            }
            K::Own => {
                paint(&p, id, r, false);
            }
            K::Ed => {
                p.rect_filled(r, 0.0, if enabled { HILITE } else { FACE });
                bevel(&p, r, false, true);
                if let Some(V::S(s)) = form.v.get_mut(&id) {
                    let inner = r.shrink2(Vec2::new(3.0, 2.0));
                    let te = egui::TextEdit::singleline(s)
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::ZERO)
                        .font(FontId::proportional(TEXT_PX))
                        .text_color(DARK)
                        .id(wid);
                    let resp = ui.add_enabled_ui(enabled, |ui| ui.put(inner, te)).inner;
                    if form.first_frame && Some(id) == first_edit {
                        resp.request_focus();
                    }
                    if resp.changed() {
                        ev.push(Event::Changed(id));
                    }
                }
            }
            K::Cb => {
                let box_r =
                    Rect::from_min_size(r.min, Vec2::new(r.width(), 21.0_f32.min(r.height())));
                p.rect_filled(box_r, 0.0, if enabled { HILITE } else { FACE });
                bevel(&p, box_r, false, true);
                let btn = Rect::from_min_max(
                    Pos2::new(box_r.right() - 17.0, box_r.top() + 2.0),
                    box_r.right_bottom() - Vec2::new(2.0, 2.0),
                );
                p.rect_filled(btn, 0.0, FACE);
                bevel(&p, btn, true, true);
                let c0 = btn.center();
                p.add(egui::Shape::convex_polygon(
                    vec![
                        c0 + Vec2::new(-3.5, -1.5),
                        c0 + Vec2::new(3.5, -1.5),
                        c0 + Vec2::new(0.0, 2.0),
                    ],
                    if enabled { DARK } else { SHADOW },
                    Stroke::NONE,
                ));
                let field = Rect::from_min_max(
                    box_r.min + Vec2::new(3.0, 2.0),
                    Pos2::new(btn.left() - 2.0, box_r.bottom() - 2.0),
                );
                if form.editable.contains(&id) {
                    if let Some(V::S(s)) = form.v.get_mut(&id) {
                        let te = egui::TextEdit::singleline(s)
                            .frame(egui::Frame::NONE)
                            .margin(egui::Margin::ZERO)
                            .font(FontId::proportional(TEXT_PX))
                            .text_color(DARK)
                            .id(wid);
                        if ui
                            .add_enabled_ui(enabled, |ui| ui.put(field, te))
                            .inner
                            .changed()
                        {
                            ev.push(Event::Changed(id));
                        }
                    }
                    if enabled && ui.interact(btn, wid.with("btn"), Sense::click()).clicked() {
                        form.open_combo = if form.open_combo == Some(id) {
                            None
                        } else {
                            Some(id)
                        };
                    }
                } else {
                    let s = form.s(id);
                    p.text(
                        field.left_center(),
                        Align2::LEFT_CENTER,
                        &s,
                        FontId::proportional(TEXT_PX),
                        if enabled { DARK } else { SHADOW },
                    );
                    if enabled
                        && ui
                            .interact(box_r, wid.with("box"), Sense::click())
                            .clicked()
                    {
                        form.open_combo = if form.open_combo == Some(id) {
                            None
                        } else {
                            Some(id)
                        };
                    }
                }
                if form.open_combo == Some(id) {
                    combo_popup = Some((id, box_r));
                }
            }
            K::Lb => {
                p.rect_filled(r, 0.0, HILITE);
                bevel(&p, r, false, true);
                let sel = match form.v.get(&id) {
                    Some(V::I(i)) => *i,
                    _ => 0,
                };
                let opts = form.opts.get(&id).cloned().unwrap_or_default();
                let mut clicked = None;
                ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink(2.0)), |ui| {
                    egui::ScrollArea::vertical().id_salt(wid).show(ui, |ui| {
                        for (i, o) in opts.iter().enumerate() {
                            let (row, resp) = ui.allocate_exact_size(
                                Vec2::new(r.width() - 6.0, 14.0),
                                Sense::click(),
                            );
                            if i == sel {
                                ui.painter().rect_filled(row, 0.0, NAVY);
                            }
                            ui.painter().text(
                                row.left_center() + Vec2::new(2.0, 0.0),
                                Align2::LEFT_CENTER,
                                o,
                                FontId::proportional(TEXT_PX),
                                if i == sel { HILITE } else { DARK },
                            );
                            if resp.clicked() {
                                clicked = Some(i);
                            }
                        }
                    });
                });
                if let Some(i) = clicked {
                    form.v.insert(id, V::I(i));
                    ev.push(Event::Changed(id));
                }
            }
            K::Ck | K::Tri | K::Ra => {
                let bx =
                    Rect::from_min_size(Pos2::new(r.left(), r.center().y - 6.5), Vec2::splat(13.0));
                let val = form.t(id);
                if c.0 == K::Ra {
                    p.circle_filled(bx.center(), 6.0, HILITE);
                    p.circle_stroke(bx.center(), 6.0, Stroke::new(1.0, SHADOW));
                    p.line_segment(
                        [
                            bx.center() + Vec2::new(-4.0, 4.0),
                            bx.center() + Vec2::new(4.0, 4.0),
                        ],
                        Stroke::new(1.0, LIGHT),
                    );
                    if val == Some(true) {
                        p.circle_filled(bx.center(), 2.5, if enabled { DARK } else { SHADOW });
                    }
                } else {
                    p.rect_filled(bx, 0.0, if val.is_none() { LIGHT } else { HILITE });
                    bevel(&p, bx, false, true);
                    if val != Some(false) {
                        let col = if val.is_none() || !enabled {
                            SHADOW
                        } else {
                            DARK
                        };
                        let a = bx.min + Vec2::new(3.0, 6.0);
                        let pts = [a, a + Vec2::new(2.0, 3.0), a + Vec2::new(7.0, -2.5)];
                        p.line_segment([pts[0], pts[1]], Stroke::new(2.0, col));
                        p.line_segment([pts[1], pts[2]], Stroke::new(2.0, col));
                    }
                }
                let lr = label(
                    &p,
                    Pos2::new(bx.right() + 4.0, r.center().y),
                    &text,
                    enabled,
                    Align2::LEFT_CENTER,
                );
                let hit = Rect::from_min_max(r.min, Pos2::new(r.right().max(lr.right()), r.max.y));
                if enabled && ui.interact(hit, wid, Sense::click()).clicked() {
                    match c.0 {
                        K::Ra => form.radio(id),
                        K::Tri => form.set_t(id, Some(!val.unwrap_or(false))),
                        _ => form.set_b(id, !form.b(id)),
                    }
                    ev.push(Event::Changed(id));
                }
            }
            K::Pb | K::Def => {
                let resp = ui.interact(
                    r,
                    wid,
                    if enabled {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                let down = resp.is_pointer_button_down_on();
                p.rect_filled(r, 0.0, FACE);
                let mut br = r;
                if c.0 == K::Def {
                    p.rect_stroke(r, 0.0, Stroke::new(1.0, DARK), egui::StrokeKind::Inside);
                    br = r.shrink(1.0);
                }
                bevel(&p, br, !down, true);
                let off = if down {
                    Vec2::new(1.0, 1.0)
                } else {
                    Vec2::ZERO
                };
                label(&p, r.center() + off, &text, enabled, Align2::CENTER_CENTER);
                if resp.clicked() {
                    ev.push(Event::Clicked(id));
                }
            }
            K::Icon => {
                let on = form.b(id);
                let resp = ui.interact(r, wid, Sense::click());
                p.rect_filled(r, 0.0, if on { LIGHT } else { FACE });
                bevel(&p, r, !on, true);
                paint(&p, id, r.shrink(3.0), on);
                if enabled && resp.clicked() {
                    // Icon buttons in a row act as one choice.
                    for g in icon_groups(&form.layout) {
                        if g.contains(&id) {
                            for x in g {
                                form.v.insert(x, V::B(x == id));
                            }
                        }
                    }
                    ev.push(Event::Clicked(id));
                }
            }
            K::Sb => {
                p.rect_filled(r, 0.0, LIGHT);
                let (n, lo, hi) = match form.v.get(&id) {
                    Some(V::N(n, lo, hi)) => (*n, *lo, *hi),
                    _ => (0, 0, 100),
                };
                let a = Rect::from_min_size(r.min, Vec2::new(r.height(), r.height()));
                let b = Rect::from_min_size(
                    Pos2::new(r.right() - r.height(), r.top()),
                    Vec2::new(r.height(), r.height()),
                );
                for (q, s) in [(a, "◀"), (b, "▶")] {
                    p.rect_filled(q, 0.0, FACE);
                    bevel(&p, q, true, true);
                    p.text(
                        q.center(),
                        Align2::CENTER_CENTER,
                        s,
                        FontId::proportional(7.0),
                        DARK,
                    );
                }
                let track = Rect::from_min_max(
                    Pos2::new(a.right(), r.top()),
                    Pos2::new(b.left(), r.bottom()),
                );
                let span = (hi - lo).max(1) as f32;
                let tw = r.height();
                let x = track.left() + (track.width() - tw) * (n - lo) as f32 / span;
                let thumb = Rect::from_min_size(Pos2::new(x, r.top()), Vec2::new(tw, r.height()));
                p.rect_filled(thumb, 0.0, FACE);
                bevel(&p, thumb, true, true);
                let mut nn = n;
                if ui.interact(a, wid.with("a"), Sense::click()).clicked() {
                    nn -= 1;
                }
                if ui.interact(b, wid.with("b"), Sense::click()).clicked() {
                    nn += 1;
                }
                let tr = ui.interact(track, wid.with("t"), Sense::click_and_drag());
                if let Some(pp) = tr.interact_pointer_pos() {
                    if tr.dragged() || tr.clicked() {
                        let f = ((pp.x - track.left() - tw / 2.0) / (track.width() - tw))
                            .clamp(0.0, 1.0);
                        nn = lo + (f * span).round() as i32;
                    }
                }
                let nn = nn.clamp(lo, hi);
                if nn != n {
                    form.v.insert(id, V::N(nn, lo, hi));
                    ev.push(Event::Changed(id));
                }
            }
        }
    }
    // The open drop-down list sits above everything else.
    if let Some((id, r)) = combo_popup {
        let opts = form.opts.get(&id).cloned().unwrap_or_default();
        let cur = form.s(id);
        let h = (opts.len().min(12) as f32) * 14.0 + 4.0;
        let mut picked = None;
        egui::Area::new(base.with("popup").with(id))
            .order(egui::Order::Foreground)
            .fixed_pos(r.left_bottom())
            .show(ui.ctx(), |ui| {
                let (lr, _) = ui.allocate_exact_size(Vec2::new(r.width(), h), Sense::hover());
                ui.painter().rect_filled(lr, 0.0, HILITE);
                ui.painter()
                    .rect_stroke(lr, 0.0, Stroke::new(1.0, DARK), egui::StrokeKind::Inside);
                ui.scope_builder(egui::UiBuilder::new().max_rect(lr.shrink(2.0)), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(h - 4.0)
                        .show(ui, |ui| {
                            for o in &opts {
                                let (row, resp) = ui.allocate_exact_size(
                                    Vec2::new(r.width() - 6.0, 14.0),
                                    Sense::click(),
                                );
                                let hot = resp.hovered()
                                    || (o.trim() == cur && !ui.ui_contains_pointer());
                                if hot {
                                    ui.painter().rect_filled(row, 0.0, NAVY);
                                }
                                ui.painter().text(
                                    row.left_center() + Vec2::new(2.0, 0.0),
                                    Align2::LEFT_CENTER,
                                    o,
                                    FontId::proportional(TEXT_PX),
                                    if hot { HILITE } else { DARK },
                                );
                                if resp.clicked() {
                                    picked = Some(o.clone());
                                }
                            }
                        });
                });
            });
        if let Some(o) = picked {
            form.set_s(id, o.trim());
            form.open_combo = None;
            ev.push(Event::Changed(id));
        } else if ui.ctx().input(|i| i.pointer.any_click()) && !ui.ctx().is_pointer_over_egui() {
            form.open_combo = None;
        }
    }
}

fn icon_groups(l: &Layout) -> Vec<Vec<u16>> {
    let mut out: Vec<Vec<u16>> = Vec::new();
    for c in l.c {
        if c.0 == K::Icon {
            match out.last_mut() {
                Some(g) if !c.7 => g.push(c.2),
                _ => out.push(vec![c.2]),
            }
        }
    }
    // Rounded Corners: all six icons are one choice even though they wrap.
    if out.len() > 1 && out.iter().all(|g| g.len() <= 3) {
        return vec![out.concat()];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mnemonics() {
        assert_eq!(mnemonic("&Font:"), ("Font:".into(), Some(0)));
        assert_eq!(mnemonic("Si&ze:"), ("Size:".into(), Some(2)));
        assert_eq!(mnemonic("A && B"), ("A & B".into(), None));
    }

    #[test]
    fn radio_groups_follow_group_flags() {
        const L: Layout = Layout {
            title: "t",
            w: 10,
            h: 10,
            c: &[
                C(K::Ra, "a", 1, 0, 0, 1, 1, true),
                C(K::Ra, "b", 2, 0, 0, 1, 1, false),
                C(K::Ra, "c", 3, 0, 0, 1, 1, true),
                C(K::Ra, "d", 4, 0, 0, 1, 1, false),
            ],
        };
        let mut f = Form::new(L);
        f.radio(2);
        f.radio(3);
        assert!(f.b(2) && f.b(3) && !f.b(1) && !f.b(4));
        f.radio(1);
        assert!(f.b(1) && !f.b(2) && f.b(3));
    }
}

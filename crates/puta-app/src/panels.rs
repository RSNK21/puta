//! Toolbox, control palette, page-icon strip and the Colors / Styles / Layers /
//! Master Pages / Hyperlinks palettes.

use egui::{Color32, Response, RichText, Sense, Stroke, Ui, Vec2};
use puta_core::document::*;
use puta_core::units::Unit;

use crate::engine::{color_rgb, TextEngine};
use crate::ops;
use crate::render::c32;
use crate::state::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CtlMode {
    #[default]
    Object,
    Character,
    Paragraph,
}

fn settle(doc: &mut Doc, r: &Response) {
    if r.drag_stopped() || r.lost_focus() {
        doc.typing = false;
    }
}

/// Edits the story under the control palette, coalescing a drag into one undo step.
fn char_edit(doc: &mut Doc, r: &Response, attrs: CharAttrs) {
    if r.changed() {
        let Some((s, range)) = ops::target_range(doc) else {
            return;
        };
        if !doc.typing {
            doc.push_undo();
            doc.typing = true;
        }
        doc.mutate(|p| {
            if let Some(st) = p.story_mut(s) {
                let _ = st.set_char_overrides(range, &attrs);
            }
        });
    }
    settle(doc, r);
}

fn para_edit(doc: &mut Doc, r: &Response, attrs: ParaAttrs) {
    if r.changed() {
        let Some((s, range)) = ops::target_range(doc) else {
            return;
        };
        if !doc.typing {
            doc.push_undo();
            doc.typing = true;
        }
        doc.mutate(|p| {
            if let Some(st) = p.story_mut(s) {
                let _ = st.set_para_overrides(range, &attrs);
            }
        });
    }
    settle(doc, r);
}

pub fn tools_palette(ui: &mut Ui, doc: &mut Doc) {
    egui::Grid::new("tools")
        .spacing(Vec2::splat(2.0))
        .show(ui, |ui| {
            for (i, t) in Tool::ALL.iter().enumerate() {
                let sel = doc.tool == *t;
                let text = RichText::new(t.glyph()).size(15.0);
                let b = egui::Button::new(text)
                    .selected(sel)
                    .min_size(Vec2::splat(30.0));
                let mut r = ui.add(b);
                r = r.on_hover_text(format!(
                    "{}{}",
                    t.name(),
                    t.shortcut_text()
                        .map(|s| format!("  ({s})"))
                        .unwrap_or_default()
                ));
                if r.clicked() {
                    doc.tool = *t;
                    doc.threading = None;
                    doc.loaded = None;
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
}

fn unit_drag(ui: &mut Ui, pts: &mut f64, unit: Unit, speed: f64) -> Response {
    let mut v = unit.from_points(*pts);
    let r = ui.add(
        egui::DragValue::new(&mut v)
            .speed(speed)
            .fixed_decimals(3)
            .suffix(format!(" {}", unit.suffix().trim())),
    );
    if r.changed() {
        *pts = unit.to_points(v);
    }
    r
}

pub fn control_palette(ui: &mut Ui, doc: &mut Doc, engine: &TextEngine, mode: &mut CtlMode) {
    ui.horizontal(|ui| {
        for (m, glyph, tip) in [
            (CtlMode::Character, "A", "Character view"),
            (CtlMode::Paragraph, "¶", "Paragraph view"),
            (CtlMode::Object, "▭", "Object view"),
        ] {
            if ui
                .add(
                    egui::Button::new(glyph)
                        .selected(*mode == m)
                        .min_size(Vec2::new(24.0, 22.0)),
                )
                .on_hover_text(tip)
                .clicked()
            {
                *mode = m;
            }
        }
        ui.separator();
        match *mode {
            CtlMode::Object => object_mode(ui, doc),
            CtlMode::Character => character_mode(ui, doc, engine),
            CtlMode::Paragraph => paragraph_mode(ui, doc),
        }
    });
}

fn object_mode(ui: &mut Ui, doc: &mut Doc) {
    // Proxy reference point.
    let proxy = doc.proxy;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::hover());
    let pts = [
        ReferencePoint::TopLeft,
        ReferencePoint::Top,
        ReferencePoint::TopRight,
        ReferencePoint::Left,
        ReferencePoint::Center,
        ReferencePoint::Right,
        ReferencePoint::BottomLeft,
        ReferencePoint::Bottom,
        ReferencePoint::BottomRight,
    ];
    ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
    ui.painter().rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, Color32::BLACK),
        egui::StrokeKind::Inside,
    );
    for (i, rp) in pts.iter().enumerate() {
        let c = rect.min + Vec2::new(5.0 + (i % 3) as f32 * 10.0, 5.0 + (i / 3) as f32 * 10.0);
        let r = egui::Rect::from_center_size(c, Vec2::splat(8.0));
        let resp = ui.interact(r, ui.scope_id().with(("proxy", i)), Sense::click());
        let on = *rp == proxy;
        ui.painter().rect_filled(
            r.shrink(1.0),
            0.0,
            if on {
                Color32::BLACK
            } else {
                Color32::from_gray(0xb0)
            },
        );
        if resp.clicked() {
            doc.proxy = *rp;
        }
    }
    let unit = doc.publ.prefs.units;
    let sel: Vec<Item> = doc.selected_items().into_iter().cloned().collect();
    let Some(item) = sel.first().filter(|_| sel.len() == 1).cloned() else {
        ui.add_enabled(false, egui::Label::new("No object selected"));
        return;
    };
    let vb = item.bounds;
    let rp = doc.proxy.on(&vb);
    let fx = if vb.width > 0.0 {
        (rp.x - vb.x) / vb.width
    } else {
        0.0
    };
    let fy = if vb.height > 0.0 {
        (rp.y - vb.y) / vb.height
    } else {
        0.0
    };
    let (mut x, mut y, mut w, mut h) = (rp.x, rp.y, vb.width, vb.height);
    let id = item.id;
    let mut new_rect: Option<Rect> = None;
    let mut resps = Vec::new();
    ui.label("X");
    let rx = unit_drag(ui, &mut x, unit, 0.01);
    ui.label("Y");
    let ry = unit_drag(ui, &mut y, unit, 0.01);
    ui.label("W");
    let rw = unit_drag(ui, &mut w, unit, 0.01);
    ui.label("H");
    let rh = unit_drag(ui, &mut h, unit, 0.01);
    if rx.changed() || ry.changed() || rw.changed() || rh.changed() {
        let (w, h) = (w.max(1.0), h.max(1.0));
        new_rect = Some(Rect::new(x - fx * w, y - fy * h, w, h));
    }
    resps.extend([rx, ry, rw, rh]);
    ui.separator();
    // Scaling (percent of current size, applied on change).
    let mut sx = 100.0f64;
    let mut sy = 100.0f64;
    ui.label("↔");
    let r1 = ui.add(
        egui::DragValue::new(&mut sx)
            .speed(0.5)
            .suffix("%")
            .range(1.0..=1000.0),
    );
    ui.label("↕");
    let r2 = ui.add(
        egui::DragValue::new(&mut sy)
            .speed(0.5)
            .suffix("%")
            .range(1.0..=1000.0),
    );
    if r1.changed() || r2.changed() {
        let (nw, nh) = (
            (vb.width * sx / 100.0).max(1.0),
            (vb.height * sy / 100.0).max(1.0),
        );
        new_rect = Some(Rect::new(rp.x - fx * nw, rp.y - fy * nh, nw, nh));
    }
    resps.extend([r1, r2]);
    if let Some(nr) = new_rect {
        if !doc.typing {
            doc.push_undo();
            doc.typing = true;
        }
        doc.mutate(|p| {
            if let Some(it) = p.find_item_mut(id) {
                set_bounds(it, nr);
            }
        });
    }
    ui.separator();
    let mut rot = item.transform.rotation_deg;
    let mut skew = item.transform.skew_deg;
    ui.label("⟳");
    let rr = ui.add(
        egui::DragValue::new(&mut rot)
            .speed(0.5)
            .suffix("°")
            .fixed_decimals(1),
    );
    ui.label("◢");
    let rs = ui.add(
        egui::DragValue::new(&mut skew)
            .speed(0.5)
            .suffix("°")
            .fixed_decimals(1)
            .range(-85.0..=85.0),
    );
    if rr.changed() || rs.changed() {
        if !doc.typing {
            doc.push_undo();
            doc.typing = true;
        }
        doc.mutate(|p| {
            if let Some(it) = p.find_item_mut(id) {
                it.transform.rotation_deg = rot;
                it.transform.skew_deg = skew;
            }
        });
    }
    resps.extend([rr, rs]);
    for r in &resps {
        settle(doc, r);
    }
    ui.separator();
    for (label, horiz) in [("⇆", true), ("⇅", false)] {
        let on = if horiz {
            item.transform.flip_h
        } else {
            item.transform.flip_v
        };
        if ui
            .add(egui::Button::new(label).selected(on))
            .on_hover_text(if horiz {
                "Reflect horizontally"
            } else {
                "Reflect vertically"
            })
            .clicked()
        {
            doc.edit(|p| {
                if let Some(it) = p.find_item_mut(id) {
                    if horiz {
                        it.transform.flip_h = !on
                    } else {
                        it.transform.flip_v = !on
                    }
                }
            });
        }
    }
}

fn character_mode(ui: &mut Ui, doc: &mut Doc, engine: &TextEngine) {
    if ops::target_range(doc).is_none() {
        ui.add_enabled(
            false,
            egui::Label::new("Select a text block or place the text cursor"),
        );
        return;
    }
    let cur = ops::current_char(doc);
    let fam = ops::font_family(&doc.publ, &cur);
    let mut chosen: Option<String> = None;
    egui::ComboBox::from_id_salt("ctl_font")
        .selected_text(fam.clone())
        .width(150.0)
        .show_ui(ui, |ui| {
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    for f in engine.families() {
                        if ui.selectable_label(f == fam, &f).clicked() {
                            chosen = Some(f);
                        }
                    }
                });
        });
    if let Some(f) = chosen {
        ops::set_font(doc, &f);
    }
    let mut size = cur.size;
    let r = ui.add(
        egui::DragValue::new(&mut size)
            .speed(0.25)
            .range(1.0..=999.0)
            .suffix(" pt")
            .fixed_decimals(1),
    );
    char_edit(
        doc,
        &r,
        CharAttrs {
            size: Some(size),
            ..Default::default()
        },
    );
    let mut lead = match cur.leading {
        Leading::Auto => 0.0,
        Leading::Fixed(v) => v,
    };
    ui.label("↕");
    let r = ui.add(
        egui::DragValue::new(&mut lead)
            .speed(0.25)
            .range(0.0..=999.0)
            .fixed_decimals(1)
            .custom_formatter(|n, _| {
                if n == 0.0 {
                    "Auto".into()
                } else {
                    format!("{n:.1} pt")
                }
            }),
    );
    char_edit(
        doc,
        &r,
        CharAttrs {
            leading: Some(if lead <= 0.0 {
                Leading::Auto
            } else {
                Leading::Fixed(lead)
            }),
            ..Default::default()
        },
    );
    ui.separator();
    let mut toggles = [
        ("B", cur.bold, "Bold"),
        ("I", cur.italic, "Italic"),
        ("U", cur.underline, "Underline"),
        ("S", cur.strikethrough, "Strikethru"),
    ];
    let mut a = CharAttrs::default();
    let mut any = false;
    for (i, (l, on, tip)) in toggles.iter_mut().enumerate() {
        let txt = match i {
            0 => RichText::new(*l).strong(),
            1 => RichText::new(*l).italics(),
            2 => RichText::new(*l).underline(),
            _ => RichText::new(*l).strikethrough(),
        };
        if ui
            .add(
                egui::Button::new(txt)
                    .selected(*on)
                    .min_size(Vec2::new(22.0, 20.0)),
            )
            .on_hover_text(*tip)
            .clicked()
        {
            any = true;
            match i {
                0 => a.bold = Some(!*on),
                1 => a.italic = Some(!*on),
                2 => a.underline = Some(!*on),
                _ => a.strikethrough = Some(!*on),
            }
        }
    }
    if any {
        ops::apply_char(doc, a);
    }
    ui.separator();
    let tracks = [
        ("No Track", Tracking::NoTrack),
        ("Very Loose", Tracking::VeryLoose),
        ("Loose", Tracking::Loose),
        ("Normal", Tracking::Normal),
        ("Tight", Tracking::Tight),
        ("Very Tight", Tracking::VeryTight),
    ];
    let cur_name = tracks
        .iter()
        .find(|t| t.1 == cur.tracking)
        .map_or("Custom", |t| t.0);
    ui.label("Track");
    egui::ComboBox::from_id_salt("ctl_track")
        .selected_text(cur_name)
        .width(86.0)
        .show_ui(ui, |ui| {
            for (n, t) in tracks {
                if ui.selectable_label(t == cur.tracking, n).clicked() {
                    ops::apply_char(
                        doc,
                        CharAttrs {
                            tracking: Some(t),
                            ..Default::default()
                        },
                    );
                }
            }
        });
    let mut kern = cur.kerning;
    ui.label("Kern");
    let r = ui.add(egui::DragValue::new(&mut kern).speed(0.5).fixed_decimals(1));
    char_edit(
        doc,
        &r,
        CharAttrs {
            kerning: Some(kern),
            ..Default::default()
        },
    );
    let mut base = cur.baseline_shift;
    ui.label("Base");
    let r = ui.add(
        egui::DragValue::new(&mut base)
            .speed(0.25)
            .fixed_decimals(1),
    );
    char_edit(
        doc,
        &r,
        CharAttrs {
            baseline_shift: Some(base),
            ..Default::default()
        },
    );
    let mut hs = cur.horizontal_scale;
    ui.label("↔");
    let r = ui.add(
        egui::DragValue::new(&mut hs)
            .speed(0.5)
            .range(5.0..=400.0)
            .suffix("%")
            .fixed_decimals(0),
    );
    char_edit(
        doc,
        &r,
        CharAttrs {
            horizontal_scale: Some(hs),
            ..Default::default()
        },
    );
}

fn paragraph_mode(ui: &mut Ui, doc: &mut Doc) {
    if ops::target_range(doc).is_none() {
        ui.add_enabled(
            false,
            egui::Label::new("Select a text block or place the text cursor"),
        );
        return;
    }
    let cur = ops::current_para(doc);
    for (a, glyph, tip) in [
        (Alignment::Left, "⯇", "Align left"),
        (Alignment::Center, "≡", "Center"),
        (Alignment::Right, "⯈", "Align right"),
        (Alignment::Justify, "☰", "Justify"),
        (Alignment::ForceJustify, "▤", "Force justify"),
    ] {
        if ui
            .add(
                egui::Button::new(glyph)
                    .selected(cur.alignment == a)
                    .min_size(Vec2::new(24.0, 20.0)),
            )
            .on_hover_text(tip)
            .clicked()
        {
            ops::apply_para(
                doc,
                ParaAttrs {
                    alignment: Some(a),
                    ..Default::default()
                },
            );
        }
    }
    ui.separator();
    let story = doc.story_of_selection();
    let off = doc.caret.map_or(0, |c| c.pos);
    let cur_style = story
        .and_then(|s| doc.publ.story(s))
        .and_then(|s| s.para_run_at(off))
        .and_then(|r| r.style);
    let name = cur_style
        .and_then(|id| doc.publ.para_style(id))
        .map_or("No style".to_string(), |s| s.name.clone());
    let styles: Vec<(StyleId, String)> = doc
        .publ
        .para_styles
        .iter()
        .map(|s| (s.id, s.name.clone()))
        .collect();
    egui::ComboBox::from_id_salt("ctl_style")
        .selected_text(name)
        .width(110.0)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(cur_style.is_none(), "No style")
                .clicked()
            {
                ops::apply_para_style(doc, None);
            }
            for (id, n) in &styles {
                if ui.selectable_label(cur_style == Some(*id), n).clicked() {
                    ops::apply_para_style(doc, Some(*id));
                }
            }
        });
    ui.separator();
    let unit = doc.publ.prefs.units;
    let mut li = cur.left_indent;
    let mut fi = cur.first_indent;
    let mut ri = cur.right_indent;
    let mut sb = cur.space_before;
    let mut sa = cur.space_after;
    ui.label("Left");
    let r = unit_drag(ui, &mut li, unit, 0.01);
    para_edit(
        doc,
        &r,
        ParaAttrs {
            left_indent: Some(li),
            ..Default::default()
        },
    );
    ui.label("First");
    let r = unit_drag(ui, &mut fi, unit, 0.01);
    para_edit(
        doc,
        &r,
        ParaAttrs {
            first_indent: Some(fi),
            ..Default::default()
        },
    );
    ui.label("Right");
    let r = unit_drag(ui, &mut ri, unit, 0.01);
    para_edit(
        doc,
        &r,
        ParaAttrs {
            right_indent: Some(ri),
            ..Default::default()
        },
    );
    ui.label("Before");
    let r = unit_drag(ui, &mut sb, unit, 0.01);
    para_edit(
        doc,
        &r,
        ParaAttrs {
            space_before: Some(sb),
            ..Default::default()
        },
    );
    ui.label("After");
    let r = unit_drag(ui, &mut sa, unit, 0.01);
    para_edit(
        doc,
        &r,
        ParaAttrs {
            space_after: Some(sa),
            ..Default::default()
        },
    );
}

/// Page icons (master L/R, numbered pages) at the bottom-left of the window.
pub fn page_strip(ui: &mut Ui, doc: &mut Doc) {
    ui.horizontal(|ui| {
        let editing = doc.editing_master.is_some();
        let double = doc.publ.setup.double_sided;
        let master_id = doc
            .publ
            .pages
            .get(doc.current_page)
            .and_then(|p| p.master)
            .unwrap_or(Publication::DOCUMENT_MASTER);
        let labels: &[(&str, bool)] = if double {
            &[("L", true), ("R", false)]
        } else {
            &[("R", false)]
        };
        for (l, _) in labels {
            let r = ui.add(
                egui::Button::new(RichText::new(*l).small())
                    .selected(editing)
                    .min_size(Vec2::new(22.0, 22.0)),
            );
            if r.on_hover_text("Master page").clicked() {
                doc.editing_master = Some(master_id);
                doc.selection.clear();
                doc.fit(FitMode::Window);
            }
        }
        ui.separator();
        let setup = doc.publ.setup.clone();
        let nums: Vec<(usize, u32)> = doc
            .publ
            .pages
            .iter()
            .enumerate()
            .map(|(i, p)| (i, p.number))
            .collect();
        for (i, n) in nums {
            if double && setup.is_left_page(n) {
                ui.add_space(6.0);
            }
            let sel = !editing && doc.current_page == i;
            let r = ui.add(
                egui::Button::new(RichText::new(n.to_string()).small())
                    .selected(sel)
                    .min_size(Vec2::new(22.0, 22.0)),
            );
            if r.clicked() {
                doc.editing_master = None;
                doc.goto_page(i, true);
            }
        }
    });
}

pub fn colors_palette(ui: &mut Ui, doc: &mut Doc) {
    ui.label("Click: fill   Shift+click: stroke");
    let colors: Vec<(ColorId, String, Color32)> = doc
        .publ
        .colors
        .iter()
        .map(|c| (c.id, c.name.clone(), c32(color_rgb(&doc.publ, c.id, 100.0))))
        .collect();
    egui::ScrollArea::vertical()
        .max_height(260.0)
        .show(ui, |ui| {
            for (id, name, col) in colors {
                ui.horizontal(|ui| {
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(18.0, 14.0), Sense::click());
                    ui.painter().rect_filled(
                        r,
                        0.0,
                        if id == Color::NONE {
                            Color32::WHITE
                        } else {
                            col
                        },
                    );
                    ui.painter().rect_stroke(
                        r,
                        0.0,
                        Stroke::new(1.0, Color32::BLACK),
                        egui::StrokeKind::Inside,
                    );
                    if id == Color::NONE {
                        ui.painter().line_segment(
                            [r.left_bottom(), r.right_top()],
                            Stroke::new(1.0, Color32::RED),
                        );
                    }
                    let resp2 = ui.add(egui::Label::new(&name).sense(Sense::click()));
                    if resp.clicked() || resp2.clicked() {
                        let stroke = ui.input(|i| i.modifiers.shift);
                        ops::apply_color(doc, id, stroke);
                    }
                });
            }
        });
}

pub fn styles_palette(ui: &mut Ui, doc: &mut Doc) -> bool {
    let mut define = false;
    let cur = doc.story_of_selection().and_then(|s| {
        let off = doc.caret.map_or(0, |c| c.pos);
        doc.publ
            .story(s)
            .and_then(|st| st.para_run_at(off))
            .and_then(|r| r.style)
    });
    if ui.selectable_label(cur.is_none(), "No style").clicked() {
        ops::apply_para_style(doc, None);
    }
    let styles: Vec<(StyleId, String)> = doc
        .publ
        .para_styles
        .iter()
        .map(|s| (s.id, s.name.clone()))
        .collect();
    for (id, name) in styles {
        if ui.selectable_label(cur == Some(id), name).clicked() {
            ops::apply_para_style(doc, Some(id));
        }
    }
    ui.separator();
    if ui.button("Define styles…").clicked() {
        define = true;
    }
    define
}

pub fn layers_palette(ui: &mut Ui, doc: &mut Doc) {
    let layers: Vec<Layer> = doc.publ.layers.to_vec();
    let mut changed: Option<Layer> = None;
    for l in layers.iter().rev() {
        ui.horizontal(|ui| {
            let mut n = l.clone();
            let eye = ui
                .selectable_label(l.visible, if l.visible { "👁" } else { "–" })
                .on_hover_text("Visible");
            let lock = ui
                .selectable_label(l.locked, if l.locked { "🔒" } else { "·" })
                .on_hover_text("Locked");
            if eye.clicked() {
                n.visible = !n.visible;
                changed = Some(n.clone());
            }
            if lock.clicked() {
                n.locked = !n.locked;
                changed = Some(n.clone());
            }
            let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 10.0), Sense::hover());
            ui.painter().rect_filled(
                r,
                0.0,
                Color32::from_rgb(l.color[0], l.color[1], l.color[2]),
            );
            ui.label(&l.name);
        });
    }
    if let Some(n) = changed {
        doc.edit(|p| {
            if let Some(l) = p.layers.iter_mut().find(|x| x.id == n.id) {
                *l = n;
            }
        });
    }
    ui.separator();
    if ui.button("New layer").clicked() {
        doc.edit(|p| {
            let id: LayerId = p.alloc_id();
            let name = format!("Layer {}", p.layers.len() + 1);
            p.layers.push(Layer {
                id,
                name,
                visible: true,
                locked: false,
                color: [0xd0, 0x40, 0x40],
            });
        });
    }
}

pub fn masters_palette(ui: &mut Ui, doc: &mut Doc) {
    let masters: Vec<(MasterId, String)> = doc
        .publ
        .masters
        .iter()
        .map(|m| (m.id, m.name.clone()))
        .collect();
    if doc.editing_master.is_some() && ui.button("◀ Back to publication pages").clicked() {
        doc.editing_master = None;
        doc.selection.clear();
        doc.fit(FitMode::Window);
    }
    for (id, name) in masters {
        let applied = doc.publ.pages.get(doc.current_page).and_then(|p| p.master) == Some(id);
        ui.horizontal(|ui| {
            if ui
                .selectable_label(
                    doc.editing_master == Some(id),
                    format!("{}{}", name, if applied { "  (current page)" } else { "" }),
                )
                .clicked()
            {
                doc.editing_master = Some(id);
                doc.selection.clear();
                doc.fit(FitMode::Window);
            }
            if !applied && ui.small_button("Apply").clicked() {
                let cp = doc.current_page;
                doc.edit(|p| {
                    if let Some(pg) = p.pages.get_mut(cp) {
                        pg.master = Some(id);
                    }
                });
            }
        });
    }
    ui.separator();
    if ui.button("New master page").clicked() {
        doc.edit(|p| {
            let id: MasterId = p.alloc_id();
            let n = p.masters.len() + 1;
            let left = p.setup.double_sided.then(MasterSide::default);
            p.masters.push(MasterPage {
                id,
                name: format!("Master {n}"),
                based_on: None,
                left,
                right: MasterSide::default(),
            });
        });
    }
}

pub fn hyperlinks_palette(ui: &mut Ui) {
    ui.label("No hyperlinks defined.");
    ui.add_enabled(false, egui::Button::new("New hyperlink…"));
}

pub fn status_text(doc: &Doc) -> String {
    let n = doc.publ.pages.len();
    format!(
        "Page {} of {}   {}%   {}",
        doc.publ.pages.get(doc.current_page).map_or(0, |p| p.number),
        n,
        (doc.zoom * 100.0).round(),
        if doc.editing_master.is_some() {
            "Master page"
        } else {
            ""
        }
    )
}

//! The publication window: pasteboard, pages, guides, rulers, scrollbars and
//! all pointer/keyboard interaction on the model.

use egui::{Align2, Color32, FontId, Key, Pos2, Rect as ERect, Sense, Shape, Stroke, Vec2};
use puta_core::document::*;
use puta_core::units::Unit;
use unicode_segmentation::UnicodeSegmentation;

use crate::engine::{column_boxes, BlockFlow, TextEngine};
use crate::render::{EguiRenderer, PageRenderer};
use crate::state::*;
use crate::view::ViewTx;

const RULER: f32 = 18.0;
const SB: f32 = 15.0;
const MARGIN_COLOR: Color32 = Color32::from_rgb(0xe0, 0x30, 0xc0);
const COLUMN_COLOR: Color32 = Color32::from_rgb(0x30, 0x70, 0xe0);
const GUIDE_COLOR: Color32 = Color32::from_rgb(0x00, 0xa8, 0xc0);
const SEL: Color32 = Color32::from_rgb(0x20, 0x20, 0x20);

#[derive(Default)]
pub struct CanvasOut {
    pub toast: Option<String>,
    pub rect: Option<ERect>,
}

fn pt(v: Vec2) -> Point {
    Point::new(v.x as f64, v.y as f64)
}

fn slot_at(slots: &[Slot], size: Vec2, w: Vec2) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for (i, s) in slots.iter().enumerate() {
        let r = ERect::from_min_size(s.origin.to_pos2(), size);
        let d = r.distance_to_pos(w.to_pos2());
        if best.is_none_or(|b| d < b.1) {
            best = Some((i, d));
        }
    }
    best.map(|b| b.0)
}

fn nice_step(zoom: f32, ppu: f32) -> (f64, usize) {
    let steps: [(f64, usize); 14] = [
        (0.125, 4),
        (0.25, 4),
        (0.5, 4),
        (1.0, 10),
        (2.0, 4),
        (5.0, 5),
        (10.0, 10),
        (20.0, 4),
        (50.0, 5),
        (100.0, 10),
        (200.0, 4),
        (500.0, 5),
        (1000.0, 10),
        (5000.0, 5),
    ];
    for (s, d) in steps {
        if s as f32 * ppu * zoom >= 56.0 {
            return (s, d);
        }
    }
    (5000.0, 5)
}

fn snap(doc: &Doc, slot: &Slot, v: f64, horizontal: bool, thresh_pt: f64) -> f64 {
    let mut cands: Vec<f64> = Vec::new();
    let setup = &doc.publ.setup;
    if doc.snap_guides {
        for g in guides_of(&doc.publ, slot.target) {
            if (g.axis == Axis::Vertical) == horizontal {
                cands.push(g.position_pt);
            }
        }
        let n = if slot.is_master {
            if slot.left {
                2
            } else {
                1
            }
        } else {
            slot.number
        };
        let m = setup.margin_rect(n);
        if horizontal {
            cands.extend([m.left(), m.right()]);
            for c in setup.column_rects(n) {
                cands.extend([c.left(), c.right()]);
            }
            cands.extend([0.0, setup.width_pt]);
        } else {
            cands.extend([m.top(), m.bottom(), 0.0, setup.height_pt]);
        }
    }
    if doc.snap_rulers {
        let ppu = doc.publ.prefs.units.to_points(1.0);
        let (step, div) = nice_step(doc.zoom, ppu as f32);
        let minor = step / div as f64 * ppu;
        let origin = if horizontal {
            slot.origin.x - doc.zero_point.x
        } else {
            slot.origin.y - doc.zero_point.y
        } as f64;
        let k = ((v + origin) / minor).round();
        cands.push(k * minor - origin);
    }
    cands
        .into_iter()
        .filter(|c| (c - v).abs() <= thresh_pt)
        .min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))
        .unwrap_or(v)
}

pub fn show(ui: &mut egui::Ui, doc: &mut Doc, engine: &TextEngine, area: ERect) -> CanvasOut {
    let mut out = CanvasOut::default();
    let ctx = ui.ctx().clone();
    let ruler = if doc.show_rulers { RULER } else { 0.0 };
    let sb = if doc.show_scrollbars { SB } else { 0.0 };
    let canvas = ERect::from_min_max(area.min + Vec2::splat(ruler), area.max - Vec2::splat(sb));
    out.rect = Some(canvas);
    doc.canvas_size = canvas.size();
    if let Some(mode) = doc.fit_pending.take() {
        doc.fit(mode);
    }

    if doc.zero_auto {
        doc.zero_point = doc.spread_origin();
    }
    let resp = ui.interact(
        canvas,
        ui.scope_id().with(("canvas", doc.id)),
        Sense::click_and_drag(),
    );
    let slots = doc.slots();
    let size = Vec2::new(
        doc.publ.setup.width_pt as f32,
        doc.publ.setup.height_pt as f32,
    );

    // Wheel: scroll, ctrl+wheel zooms.
    if resp.hovered() {
        let (scroll, zoom_d, ctrl) =
            ctx.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.command));
        if ctrl && scroll.y != 0.0 {
            let f = if scroll.y > 0.0 { 1.12 } else { 1.0 / 1.12 };
            let a = ctx
                .pointer_hover_pos()
                .map_or(Vec2::ZERO, |p| p - canvas.min);
            doc.zoom_about(doc.zoom * f, a);
        } else if zoom_d != 1.0 {
            let a = ctx
                .pointer_hover_pos()
                .map_or(Vec2::ZERO, |p| p - canvas.min);
            doc.zoom_about(doc.zoom * zoom_d, a);
        } else {
            doc.scroll -= scroll / doc.zoom;
        }
    }

    let tx = ViewTx {
        origin: canvas.min,
        scroll: doc.scroll,
        zoom: doc.zoom,
    };
    let painter = ui.painter_at(canvas);
    painter.rect_filled(canvas, 0.0, Color32::from_rgb(0xf2, 0xf2, 0xf2));

    // Pages.
    let dark = Color32::from_gray(0x30);
    for (idx, sl) in slots.iter().enumerate() {
        let pr = ERect::from_min_size(tx.to_screen(sl.origin), size * tx.zoom);
        if !pr.intersects(canvas) {
            continue;
        }
        painter.rect_filled(
            pr.translate(Vec2::splat(3.0)),
            0.0,
            Color32::from_gray(0x70),
        );
        painter.rect_filled(pr, 0.0, Color32::WHITE);
        let _ = idx;
        let n = if sl.is_master {
            if sl.left {
                2
            } else {
                1
            }
        } else {
            sl.number
        };
        if doc.show_guides {
            let m = doc.publ.setup.margin_rect(n);
            painter.rect_stroke(
                tx.rect_to_screen(&m, sl.origin),
                0.0,
                Stroke::new(1.0, MARGIN_COLOR),
                egui::StrokeKind::Inside,
            );
            if doc.publ.setup.columns.count > 1 {
                for c in doc.publ.setup.column_rects(n) {
                    let r = tx.rect_to_screen(&c, sl.origin);
                    for x in [r.left(), r.right()] {
                        painter.line_segment(
                            [Pos2::new(x, r.top()), Pos2::new(x, r.bottom())],
                            Stroke::new(1.0, COLUMN_COLOR),
                        );
                    }
                }
            }
        }
        painter.rect_stroke(pr, 0.0, Stroke::new(1.0, dark), egui::StrokeKind::Outside);
    }

    // Items.
    {
        let Doc {
            publ,
            flows,
            tex,
            img_tex,
            rev,
            display_master_items,
            display_nonprinting,
            ..
        } = &mut *doc;
        let mut rend = EguiRenderer {
            ctx: &ctx,
            engine,
            flows,
            tex,
            images: img_tex,
            rev: *rev,
            show_nonprinting: *display_nonprinting,
        };
        for sl in &slots {
            let pr = ERect::from_min_size(tx.to_screen(sl.origin), size * tx.zoom);
            if !pr.intersects(canvas) {
                continue;
            }
            let pp = ui.painter_at(
                canvas
                    .intersect(pr.expand(1.0))
                    .union(ERect::from_min_size(pr.min, Vec2::ZERO)),
            );
            let mut list: Vec<Item> = Vec::new();
            if let Target::Page(pid) = sl.target {
                if let Some(page) = publ.page(pid) {
                    if *display_master_items && !page.hide_master_items {
                        if let Some(m) = page.master.and_then(|m| publ.master(m)) {
                            list.extend(m.side(sl.left).items.iter().cloned());
                        }
                    }
                }
            }
            if let Some(v) = items_of(publ, sl.target) {
                list.extend(v.iter().cloned());
            }
            // Items may overhang the page onto the pasteboard.
            let pp = if pp.clip_rect().width() > 0.0 {
                ui.painter_at(canvas)
            } else {
                pp
            };
            for it in &list {
                rend.paint_item(&pp, &tx, publ, it, sl.origin);
            }
        }
    }

    // Ruler guides.
    if doc.show_guides {
        for sl in &slots {
            for g in guides_of(&doc.publ, sl.target) {
                match g.axis {
                    Axis::Horizontal => {
                        let y = tx
                            .to_screen(sl.origin + Vec2::new(0.0, g.position_pt as f32))
                            .y;
                        painter.line_segment(
                            [Pos2::new(canvas.left(), y), Pos2::new(canvas.right(), y)],
                            Stroke::new(1.0, GUIDE_COLOR),
                        );
                    }
                    Axis::Vertical => {
                        let x = tx
                            .to_screen(sl.origin + Vec2::new(g.position_pt as f32, 0.0))
                            .x;
                        painter.line_segment(
                            [Pos2::new(x, canvas.top()), Pos2::new(x, canvas.bottom())],
                            Stroke::new(1.0, GUIDE_COLOR),
                        );
                    }
                }
            }
        }
    }

    // Selection overlay + text caret.
    overlay(&painter, doc, engine, &tx, &slots);

    // Interaction.
    interact(ui, doc, engine, &resp, canvas, &tx, &slots, size, &mut out);
    if doc.caret.is_some() {
        text_input(&ctx, doc, engine, &mut out);
    }
    paint_drag(&painter, doc, &tx, &slots);

    if doc.show_rulers {
        rulers(ui, doc, area, canvas, &tx, &slots, size);
    }
    if doc.show_scrollbars {
        scrollbars(ui, doc, area, canvas);
    }
    out
}

// ---- overlay -----------------------------------------------------------------

fn item_slot<'a>(doc: &Doc, slots: &'a [Slot], id: ItemId) -> Option<&'a Slot> {
    let t = doc.find_target_of(id)?;
    slots.iter().find(|s| s.target == t)
}

fn handle_rects(tb: bool, r: &Rect, origin: Vec2, tx: &ViewTx) -> Vec<(Handle, ERect)> {
    Handle::ALL
        .iter()
        .filter(|h| !(tb && matches!(h, Handle::Top | Handle::Bottom)))
        .map(|h| {
            let p = h.pos(r);
            let c = tx.to_screen(origin + Vec2::new(p.x as f32, p.y as f32));
            (*h, ERect::from_center_size(c, Vec2::splat(7.0)))
        })
        .collect()
}

/// Windowshade loops: (top, bottom) rectangles in screen space.
fn shade_rects(r: &Rect, origin: Vec2, tx: &ViewTx) -> (ERect, ERect) {
    let top = tx.to_screen(origin + Vec2::new((r.x + r.width / 2.0) as f32, r.y as f32));
    let bot = tx.to_screen(origin + Vec2::new((r.x + r.width / 2.0) as f32, r.bottom() as f32));
    (
        ERect::from_center_size(top, Vec2::new(13.0, 9.0)),
        ERect::from_center_size(bot, Vec2::new(13.0, 9.0)),
    )
}

fn overlay(
    painter: &egui::Painter,
    doc: &mut Doc,
    engine: &TextEngine,
    tx: &ViewTx,
    slots: &[Slot],
) {
    let sel = doc.selection.clone();
    for id in &sel {
        let Some(item) = doc.publ.find_item(*id).cloned() else {
            continue;
        };
        let Some(sl) = item_slot(doc, slots, *id).copied() else {
            continue;
        };
        let aff = item.transform.to_affine(&item.bounds);
        let pts: Vec<Pos2> = item
            .bounds
            .corners()
            .iter()
            .map(|p| tx.affine_point(&aff, *p, sl.origin))
            .collect();
        let mut closed = pts.clone();
        closed.push(pts[0]);
        painter.add(Shape::line(closed, Stroke::new(1.0, SEL)));
        if sel.len() == 1 && item.transform.is_identity() && !item.locked {
            let is_tb = item.text_block().is_some();
            for (_, r) in handle_rects(is_tb, &item.bounds, sl.origin, tx) {
                painter.rect_filled(r, 0.0, Color32::BLACK);
            }
            if is_tb {
                let (top, bot) = shade_rects(&item.bounds, sl.origin, tx);
                for r in [top, bot] {
                    painter.rect_filled(r, 0.0, Color32::WHITE);
                    painter.rect_stroke(
                        r,
                        0.0,
                        Stroke::new(1.0, Color32::BLACK),
                        egui::StrokeKind::Inside,
                    );
                }
                let (rev, id) = (doc.rev, item.id);
                if let Some(bf) = doc.flows.block(engine, &doc.publ, rev, id) {
                    if bf.overset {
                        painter.text(
                            bot.center(),
                            Align2::CENTER_CENTER,
                            "▼",
                            FontId::proportional(10.0),
                            Color32::from_rgb(0xd0, 0, 0),
                        );
                    } else if bf.has_next {
                        painter.text(
                            bot.center(),
                            Align2::CENTER_CENTER,
                            "+",
                            FontId::proportional(10.0),
                            Color32::BLACK,
                        );
                    }
                }
            }
        } else if item.locked {
            painter.text(
                pts[0] + Vec2::new(-2.0, -2.0),
                Align2::RIGHT_BOTTOM,
                "🔒",
                FontId::proportional(10.0),
                SEL,
            );
        }
    }
    if let Some(c) = doc.caret {
        let (rev, _) = (doc.rev, ());
        let Some(item) = doc.publ.find_item(c.item).cloned() else {
            return;
        };
        let Some(sl) = item_slot(doc, slots, c.item).copied() else {
            return;
        };
        let Some(bf) = doc.flows.block(engine, &doc.publ, rev, c.item).cloned() else {
            return;
        };
        let aff = item.transform.to_affine(&item.bounds);
        let to_s = |x: f64, y: f64| {
            tx.affine_point(
                &aff,
                Point::new(item.bounds.x + x, item.bounds.y + y),
                sl.origin,
            )
        };
        let range = c.range();
        if !range.is_empty() {
            for pl in &bf.flow.lines {
                let (a, b) = (range.start.max(pl.line.start), range.end.min(pl.line.end));
                if a < b {
                    let (x0, x1) = (pl.line.x_for_offset(a), pl.line.x_for_offset(b));
                    let top = pl.top;
                    let bottom = pl.top + pl.line.leading;
                    let pts = vec![
                        to_s(x0, top),
                        to_s(x1, top),
                        to_s(x1, bottom),
                        to_s(x0, bottom),
                    ];
                    painter.add(Shape::convex_polygon(
                        pts,
                        Color32::from_rgba_unmultiplied(0x30, 0x60, 0xff, 70),
                        Stroke::NONE,
                    ));
                }
            }
        }
        if let Some((x, top, bot)) = caret_geometry(&bf, c.pos) {
            painter.line_segment(
                [to_s(x, top), to_s(x, bot)],
                Stroke::new(1.5, Color32::BLACK),
            );
        }
    }
}

fn caret_geometry(bf: &BlockFlow, pos: usize) -> Option<(f64, f64, f64)> {
    let lines = &bf.flow.lines;
    let l = lines
        .iter()
        .find(|l| pos >= l.line.start && pos < l.line.end)
        .or_else(|| {
            lines
                .iter()
                .rev()
                .find(|l| pos >= l.line.start && pos <= l.line.end)
        })
        .or(lines.last())?;
    Some((l.line.x_for_offset(pos), l.top, l.top + l.line.leading))
}

// ---- hit testing ---------------------------------------------------------------

fn hit_item(doc: &Doc, slot: &Slot, local: Point) -> Option<ItemId> {
    let items = items_of(&doc.publ, slot.target)?;
    items
        .iter()
        .rev()
        .find(|i| {
            item_hit(i, local)
                && !doc
                    .publ
                    .layers
                    .iter()
                    .any(|l| l.id == i.layer && (!l.visible || l.locked))
        })
        .map(|i| i.id)
}

fn to_item_local(item: &Item, page_pt: Point) -> Point {
    let p = if item.transform.is_identity() {
        page_pt
    } else {
        item.transform
            .to_affine(&item.bounds)
            .inverse()
            .map_or(page_pt, |inv| inv.apply(page_pt))
    };
    Point::new(p.x - item.bounds.x, p.y - item.bounds.y)
}

fn offset_at(
    doc: &mut Doc,
    engine: &TextEngine,
    id: ItemId,
    page_pt: Point,
) -> Option<(StoryId, usize)> {
    let item = doc.publ.find_item(id)?.clone();
    let tb = item.text_block()?.clone();
    let l = to_item_local(&item, page_pt);
    let rev = doc.rev;
    let bf = doc.flows.block(engine, &doc.publ, rev, id)?.clone();
    let boxes = column_boxes(&item, &tb);
    let col = boxes
        .iter()
        .position(|b| l.x <= b.x + b.width + 6.0)
        .unwrap_or(boxes.len().saturating_sub(1));
    let in_col: Vec<_> = bf.flow.lines.iter().filter(|p| p.column == col).collect();
    let cand = if in_col.is_empty() {
        bf.flow.lines.iter().collect()
    } else {
        in_col
    };
    let best = cand.into_iter().min_by(|a, b| {
        let da = if l.y < a.top {
            a.top - l.y
        } else if l.y > a.top + a.line.leading {
            l.y - a.top - a.line.leading
        } else {
            0.0
        };
        let db = if l.y < b.top {
            b.top - l.y
        } else if l.y > b.top + b.line.leading {
            l.y - b.top - b.line.leading
        } else {
            0.0
        };
        da.total_cmp(&db)
    });
    let mut off = best.map_or(bf.start, |p| p.line.offset_for_x(l.x));
    if let Some(s) = doc.publ.story(tb.story) {
        off = off.min(s.text.len());
        if off > 0 && s.text.as_bytes().get(off - 1) == Some(&b'\n') {
            off = prev_boundary(&s.text, off);
        }
    }
    Some((tb.story, off))
}

fn prev_boundary(text: &str, pos: usize) -> usize {
    text[..pos]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(i, _)| i)
}

fn next_boundary(text: &str, pos: usize) -> usize {
    text[pos..]
        .graphemes(true)
        .next()
        .map_or(pos, |g| pos + g.len())
}

// ---- pointer interaction ---------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn interact(
    ui: &mut egui::Ui,
    doc: &mut Doc,
    engine: &TextEngine,
    resp: &egui::Response,
    canvas: ERect,
    tx: &ViewTx,
    slots: &[Slot],
    size: Vec2,
    out: &mut CanvasOut,
) {
    let ctx = ui.ctx().clone();
    let (pressed, down, released, pos, mods, dbl, secondary) = ctx.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.primary_down(),
            i.pointer.primary_released(),
            i.pointer.latest_pos(),
            i.modifiers,
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary),
            i.pointer.secondary_pressed(),
        )
    });
    let Some(pos) = pos else { return };
    let w = tx.to_world(pos);
    let sidx = slot_at(slots, size, w);
    let slot = sidx.map(|i| slots[i]);
    let local = slot.map(|s| pt(w - s.origin));
    let in_canvas = canvas.contains(pos) && resp.hovered();

    if resp.hovered() && ctx.input(|i| i.key_pressed(Key::Escape)) {
        doc.threading = None;
        doc.loaded = None;
        doc.drag = None;
    }
    cursor_icon(&ctx, doc, in_canvas);
    if in_canvas {
        crate::place::paint_loaded_icon(&ctx, doc, pos);
    }

    // Space-drag pans, middle button pans.
    let middle = ctx.input(|i| i.pointer.middle_down());
    if in_canvas
        && (middle || (ctx.input(|i| i.key_down(Key::Space)) && doc.caret.is_none()))
        && pressed.max(middle)
        && doc.drag.is_none()
    {
        doc.drag = Some(Drag::Pan {
            scroll0: doc.scroll,
            mouse0: pos,
        });
    }
    if secondary && in_canvas {
        doc.fit(FitMode::Window);
    }

    if pressed && in_canvas && doc.drag.is_none() {
        if let (Some(sl), Some(l), Some(si)) = (slot, local, sidx) {
            begin_press(doc, engine, &ctx, sl, si, l, w, pos, tx, mods, dbl, out);
        }
    }

    if down && doc.drag.is_some() {
        update_drag(doc, engine, slots, size, w, pos, mods, tx);
    }
    if released {
        end_drag(doc, Some(engine), slots, canvas, pos, w, mods, out);
    }
}

fn cursor_icon(ctx: &egui::Context, doc: &Doc, hovered: bool) {
    if !hovered {
        return;
    }
    let icon = match (&doc.drag, doc.tool) {
        (Some(Drag::Pan { .. }), _) | (_, Tool::Hand) => egui::CursorIcon::Grab,
        _ if doc.threading.is_some() => egui::CursorIcon::Copy,
        (_, Tool::Text) => egui::CursorIcon::Text,
        (_, Tool::Zoom) => egui::CursorIcon::ZoomIn,
        (_, Tool::Pointer) => egui::CursorIcon::Default,
        _ => egui::CursorIcon::Crosshair,
    };
    ctx.set_cursor_icon(icon);
}

#[allow(clippy::too_many_arguments)]
fn begin_press(
    doc: &mut Doc,
    engine: &TextEngine,
    ctx: &egui::Context,
    sl: Slot,
    si: usize,
    l: Point,
    w: Vec2,
    pos: Pos2,
    tx: &ViewTx,
    mods: egui::Modifiers,
    dbl: bool,
    out: &mut CanvasOut,
) {
    doc.current_page = if doc.editing_master.is_some() {
        doc.current_page
    } else {
        si
    };
    let _ = ctx;

    // Loaded icon: from File ▸ Place, or picked up from a windowshade handle.
    if doc.loaded.is_some() {
        doc.drag = Some(Drag::Place {
            slot: si,
            start: l,
            cur: l,
        });
        return;
    }
    if let Some(src) = doc.threading {
        if let Some(hit) = hit_item(doc, &sl, l).filter(|h| {
            doc.publ
                .find_item(*h)
                .is_some_and(|i| i.text_block().is_some())
                && *h != src
        }) {
            thread_into(doc, src, hit, out);
            doc.threading = None;
        } else {
            doc.drag = Some(Drag::Place {
                slot: si,
                start: l,
                cur: l,
            });
        }
        return;
    }

    match doc.tool {
        Tool::Hand => {
            doc.drag = Some(Drag::Pan {
                scroll0: doc.scroll,
                mouse0: pos,
            })
        }
        Tool::Zoom => {
            if mods.alt || mods.shift {
                let a = pos - tx.origin;
                doc.zoom_about(crate::view::next_zoom(doc.zoom, false), a);
            } else {
                doc.drag = Some(Drag::Marquee {
                    slot: si,
                    start: l,
                    cur: l,
                });
            }
        }
        Tool::Text => {
            if let Some(hit) = hit_item(doc, &sl, l).filter(|h| {
                doc.publ
                    .find_item(*h)
                    .is_some_and(|i| i.text_block().is_some())
            }) {
                if let Some((story, off)) = offset_at(doc, engine, hit, l) {
                    let anchor = if mods.shift {
                        doc.caret.map_or(off, |c| c.anchor)
                    } else {
                        off
                    };
                    doc.caret = Some(Caret {
                        item: hit,
                        story,
                        pos: off,
                        anchor,
                    });
                    doc.selection = vec![hit];
                    doc.typing = false;
                    doc.drag = Some(Drag::TextSelect);
                }
            } else {
                doc.caret = None;
                doc.selection.clear();
                doc.drag = Some(Drag::Create {
                    tool: Tool::Text,
                    slot: si,
                    start: l,
                    cur: l,
                });
            }
        }
        Tool::Rotate => {
            if let Some(hit) = hit_item(doc, &sl, l) {
                doc.selection = vec![hit];
                if let Some(it) = doc.publ.find_item(hit) {
                    let c = it.visual_bounds().center();
                    let center = sl.origin + Vec2::new(c.x as f32, c.y as f32);
                    let a0 = (w - center).angle();
                    let rot0 = it.transform.rotation_deg;
                    doc.push_undo();
                    doc.drag = Some(Drag::Rotate {
                        item: hit,
                        center,
                        angle0: a0,
                        rot0,
                    });
                }
            } else {
                doc.selection.clear();
            }
        }
        Tool::Pointer | Tool::Crop => pointer_press(doc, engine, sl, si, l, w, tx, mods, dbl, out),
        t => {
            doc.caret = None;
            doc.drag = Some(Drag::Create {
                tool: t,
                slot: si,
                start: l,
                cur: l,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn pointer_press(
    doc: &mut Doc,
    engine: &TextEngine,
    sl: Slot,
    si: usize,
    l: Point,
    w: Vec2,
    tx: &ViewTx,
    mods: egui::Modifiers,
    dbl: bool,
    out: &mut CanvasOut,
) {
    let _ = w;
    // Guide pick-up.
    if doc.show_guides && !doc.lock_guides {
        let tol = 3.0 / doc.zoom as f64;
        for (i, g) in guides_of(&doc.publ, sl.target).iter().enumerate() {
            let d = match g.axis {
                Axis::Horizontal => (g.position_pt - l.y).abs(),
                Axis::Vertical => (g.position_pt - l.x).abs(),
            };
            if d < tol && hit_item(doc, &sl, l).is_none() {
                doc.push_undo();
                doc.drag = Some(Drag::Guide {
                    axis: g.axis,
                    index: Some(i),
                    slot: si,
                    pos: g.position_pt,
                });
                return;
            }
        }
    }
    // Handles of the single selected item.
    if doc.selection.len() == 1 {
        let id = doc.selection[0];
        if let Some(item) = doc.publ.find_item(id).cloned() {
            if !item.locked
                && item.transform.is_identity()
                && doc.find_target_of(id) == Some(sl.target)
            {
                let is_tb = item.text_block().is_some();
                let ps = tx.to_screen(sl.origin + Vec2::new(l.x as f32, l.y as f32));
                if is_tb {
                    let (top, bot) = shade_rects(&item.bounds, sl.origin, tx);
                    if bot.contains(ps) || top.contains(ps) {
                        doc.drag = Some(Drag::Shade {
                            item: id,
                            top: top.contains(ps),
                            orig: item.bounds,
                            moved: false,
                        });
                        return;
                    }
                }
                for (h, r) in handle_rects(is_tb, &item.bounds, sl.origin, tx) {
                    if r.expand(2.0).contains(ps) {
                        doc.push_undo();
                        doc.drag = Some(Drag::Resize {
                            item: id,
                            handle: h,
                            orig: item.bounds,
                        });
                        return;
                    }
                }
            }
        }
    }
    if let Some(hit) = hit_item(doc, &sl, l) {
        if dbl
            && doc
                .publ
                .find_item(hit)
                .is_some_and(|i| i.text_block().is_some())
        {
            doc.tool = Tool::Text;
            if let Some((story, off)) = offset_at(doc, engine, hit, l) {
                doc.caret = Some(Caret {
                    item: hit,
                    story,
                    pos: off,
                    anchor: off,
                });
                doc.selection = vec![hit];
            }
            return;
        }
        if mods.shift {
            if let Some(i) = doc.selection.iter().position(|x| *x == hit) {
                doc.selection.remove(i);
            } else {
                doc.selection.push(hit);
            }
        } else if !doc.selection.contains(&hit) {
            doc.selection = vec![hit];
        }
        doc.caret = None;
        let orig: Vec<(ItemId, Rect)> = doc
            .selection
            .iter()
            .filter_map(|id| {
                doc.publ
                    .find_item(*id)
                    .filter(|i| !i.locked)
                    .map(|i| (i.id, i.bounds))
            })
            .collect();
        if !orig.is_empty() {
            doc.drag = Some(Drag::Move {
                start: l,
                orig,
                moved: false,
            });
        }
    } else {
        if !mods.shift {
            doc.selection.clear();
        }
        doc.caret = None;
        doc.drag = Some(Drag::Marquee {
            slot: si,
            start: l,
            cur: l,
        });
    }
    let _ = out;
}

fn thread_into(doc: &mut Doc, src: ItemId, target: ItemId, out: &mut CanvasOut) {
    let Some(story) = doc
        .publ
        .find_item(src)
        .and_then(|i| i.text_block())
        .map(|t| t.story)
    else {
        return;
    };
    let tstory = doc
        .publ
        .find_item(target)
        .and_then(|i| i.text_block())
        .map(|t| t.story);
    let empty = tstory
        .and_then(|s| doc.publ.story(s))
        .is_none_or(|s| s.text.is_empty());
    if tstory != Some(story) && !empty {
        out.toast = Some("That text block already holds a different story.".into());
        return;
    }
    doc.edit(|p| {
        if let Some(tb) = p.find_item_mut(target).and_then(|i| i.text_block_mut()) {
            tb.story = story;
        }
        let mut chain = p.story_blocks(story);
        chain.retain(|x| *x != target);
        let at = chain
            .iter()
            .position(|x| *x == src)
            .map_or(chain.len(), |i| i + 1);
        chain.insert(at, target);
        if let Err(e) = p.thread_blocks(&chain) {
            log::warn!("thread failed: {e}");
        }
    });
    doc.selection = vec![target];
}

#[allow(clippy::too_many_arguments)]
fn update_drag(
    doc: &mut Doc,
    engine: &TextEngine,
    slots: &[Slot],
    size: Vec2,
    w: Vec2,
    pos: Pos2,
    mods: egui::Modifiers,
    tx: &ViewTx,
) {
    let Some(drag) = doc.drag.clone() else { return };
    let thresh = 6.0 / doc.zoom as f64;
    match drag {
        Drag::Pan { scroll0, mouse0 } => {
            doc.scroll = scroll0 - (pos - mouse0) / doc.zoom;
        }
        Drag::Move { start, orig, moved } => {
            let Some(first) = orig.first().map(|o| o.0) else {
                return;
            };
            let Some(sl) = item_slot(doc, slots, first).copied() else {
                return;
            };
            let cur = pt(w - sl.origin);
            let (mut dx, mut dy) = (cur.x - start.x, cur.y - start.y);
            if !moved && dx.hypot(dy) * (doc.zoom as f64) < 3.0 {
                return;
            }
            if mods.shift {
                if dx.abs() > dy.abs() {
                    dy = 0.0
                } else {
                    dx = 0.0
                }
            }
            if let Some((_, r)) = orig.first() {
                let sx = snap(doc, &sl, r.x + dx, true, thresh);
                let sx2 = snap(doc, &sl, r.right() + dx, true, thresh);
                if sx != r.x + dx {
                    dx = sx - r.x
                } else if sx2 != r.right() + dx {
                    dx = sx2 - r.right()
                }
                let sy = snap(doc, &sl, r.y + dy, false, thresh);
                let sy2 = snap(doc, &sl, r.bottom() + dy, false, thresh);
                if sy != r.y + dy {
                    dy = sy - r.y
                } else if sy2 != r.bottom() + dy {
                    dy = sy2 - r.bottom()
                }
            }
            if !moved {
                doc.push_undo();
                doc.drag = Some(Drag::Move {
                    start,
                    orig: orig.clone(),
                    moved: true,
                });
            }
            doc.mutate(|p| {
                for (id, r) in &orig {
                    if let Some(it) = p.find_item_mut(*id) {
                        set_bounds(it, r.translate(dx, dy));
                    }
                }
            });
        }
        Drag::Resize { item, handle, orig } => {
            let Some(sl) = item_slot(doc, slots, item).copied() else {
                return;
            };
            let cur = pt(w - sl.origin);
            let x = snap(doc, &sl, cur.x, true, thresh);
            let y = snap(doc, &sl, cur.y, false, thresh);
            let (mut l, mut t, mut r, mut b) =
                (orig.left(), orig.top(), orig.right(), orig.bottom());
            match handle {
                Handle::TopLeft => {
                    l = x;
                    t = y
                }
                Handle::Top => t = y,
                Handle::TopRight => {
                    r = x;
                    t = y
                }
                Handle::Left => l = x,
                Handle::Right => r = x,
                Handle::BottomLeft => {
                    l = x;
                    b = y
                }
                Handle::Bottom => b = y,
                Handle::BottomRight => {
                    r = x;
                    b = y
                }
            }
            if mods.shift && orig.height > 0.0 {
                let ar = orig.width / orig.height;
                let nw = (r - l).abs();
                let nh = (b - t).abs();
                if nw / nh.max(0.001) > ar {
                    r = l + (nh * ar).copysign(r - l)
                } else {
                    b = t + (nw / ar).copysign(b - t)
                }
            }
            let nr = clamp_size(Rect::from_ltrb(l, t, r, b));
            doc.mutate(|p| {
                if let Some(it) = p.find_item_mut(item) {
                    set_bounds(it, nr);
                }
            });
        }
        Drag::Shade {
            item,
            top,
            orig,
            moved,
        } => {
            let Some(sl) = item_slot(doc, slots, item).copied() else {
                return;
            };
            let cur = pt(w - sl.origin);
            if !moved
                && (cur.y - if top { orig.top() } else { orig.bottom() }).abs() * (doc.zoom as f64)
                    < 3.0
            {
                return;
            }
            if !moved {
                doc.push_undo();
                doc.drag = Some(Drag::Shade {
                    item,
                    top,
                    orig,
                    moved: true,
                });
            }
            let y = snap(doc, &sl, cur.y, false, thresh);
            let nr = if top {
                clamp_size(Rect::from_ltrb(
                    orig.left(),
                    y.min(orig.bottom() - 6.0),
                    orig.right(),
                    orig.bottom(),
                ))
            } else {
                clamp_size(Rect::from_ltrb(
                    orig.left(),
                    orig.top(),
                    orig.right(),
                    y.max(orig.top() + 6.0),
                ))
            };
            doc.mutate(|p| {
                if let Some(it) = p.find_item_mut(item) {
                    set_bounds(it, nr);
                }
            });
        }
        Drag::Rotate {
            item,
            center,
            angle0,
            rot0,
        } => {
            let a = (w - center).angle();
            let mut deg = rot0 + (a - angle0).to_degrees() as f64;
            if mods.shift {
                deg = (deg / 15.0).round() * 15.0;
            }
            doc.mutate(|p| {
                if let Some(it) = p.find_item_mut(item) {
                    it.transform.rotation_deg = deg;
                }
            });
        }
        Drag::Create {
            tool, slot, start, ..
        } => {
            let Some(sl) = slots.get(slot) else { return };
            let mut cur = pt(w - sl.origin);
            cur.x = snap(doc, sl, cur.x, true, thresh);
            cur.y = snap(doc, sl, cur.y, false, thresh);
            if mods.shift || tool == Tool::ConstrainedLine {
                let (dx, dy) = (cur.x - start.x, cur.y - start.y);
                if matches!(tool, Tool::Line | Tool::ConstrainedLine) {
                    if dx.abs() > dy.abs() * 2.0 {
                        cur.y = start.y
                    } else if dy.abs() > dx.abs() * 2.0 {
                        cur.x = start.x
                    } else {
                        let m = dx.abs().max(dy.abs());
                        cur.x = start.x + m.copysign(dx);
                        cur.y = start.y + m.copysign(dy);
                    }
                } else {
                    let m = dx.abs().max(dy.abs());
                    cur.x = start.x + m.copysign(dx);
                    cur.y = start.y + m.copysign(dy);
                }
            }
            doc.drag = Some(Drag::Create {
                tool,
                slot,
                start,
                cur,
            });
        }
        Drag::Place { slot, start, .. } => {
            let Some(sl) = slots.get(slot) else { return };
            let mut cur = pt(w - sl.origin);
            cur.x = snap(doc, sl, cur.x, true, thresh);
            cur.y = snap(doc, sl, cur.y, false, thresh);
            doc.drag = Some(Drag::Place { slot, start, cur });
        }
        Drag::Marquee { slot, start, .. } => {
            let Some(sl) = slots.get(slot) else { return };
            doc.drag = Some(Drag::Marquee {
                slot,
                start,
                cur: pt(w - sl.origin),
            });
        }
        Drag::Guide {
            axis, index, slot, ..
        } => {
            let Some(si) = slot_at(slots, size, w) else {
                return;
            };
            let _ = slot;
            let sl = slots[si];
            let raw = match axis {
                Axis::Horizontal => (w.y - sl.origin.y) as f64,
                Axis::Vertical => (w.x - sl.origin.x) as f64,
            };
            let pos = snap_ruler_only(doc, &sl, raw, axis == Axis::Vertical);
            doc.drag = Some(Drag::Guide {
                axis,
                index,
                slot: si,
                pos,
            });
        }
        Drag::ZeroPoint => {
            doc.zero_point = w;
            let _ = tx;
        }
        Drag::TextSelect => {
            if let (Some(c), Some(si)) = (doc.caret, slot_at(slots, size, w)) {
                let sl = slots[si];
                if let Some(t) = doc.find_target_of(c.item) {
                    if t == sl.target {
                        if let Some((_, off)) = offset_at(doc, engine, c.item, pt(w - sl.origin)) {
                            doc.caret = Some(Caret { pos: off, ..c });
                        }
                    }
                }
            }
        }
    }
}

fn snap_ruler_only(doc: &Doc, sl: &Slot, v: f64, horizontal: bool) -> f64 {
    if !doc.snap_rulers {
        return v;
    }
    let ppu = doc.publ.prefs.units.to_points(1.0);
    let (step, div) = nice_step(doc.zoom, ppu as f32);
    let minor = step / div as f64 * ppu;
    let origin = if horizontal {
        sl.origin.x - doc.zero_point.x
    } else {
        sl.origin.y - doc.zero_point.y
    } as f64;
    ((v + origin) / minor).round() * minor - origin
}

#[allow(clippy::too_many_arguments)]
fn end_drag(
    doc: &mut Doc,
    engine: Option<&TextEngine>,
    slots: &[Slot],
    canvas: ERect,
    pos: Pos2,
    w: Vec2,
    mods: egui::Modifiers,
    out: &mut CanvasOut,
) {
    let Some(drag) = doc.drag.take() else { return };
    match drag {
        Drag::Create {
            tool,
            slot,
            start,
            cur,
        } => {
            let Some(sl) = slots.get(slot).copied() else {
                return;
            };
            finish_create(doc, tool, sl, start, cur, out);
        }
        Drag::Place { slot, start, cur } => {
            let (Some(sl), Some(engine)) = (slots.get(slot).copied(), engine) else {
                return;
            };
            crate::place::drop_loaded(doc, engine, sl, slot, start, cur, mods, out);
        }
        Drag::Marquee { slot, start, cur } => {
            let Some(sl) = slots.get(slot) else { return };
            let r = Rect::from_ltrb(start.x, start.y, cur.x, cur.y);
            if doc.tool == Tool::Zoom {
                if r.width * doc.zoom as f64 > 6.0 {
                    let rr = ERect::from_min_size(
                        Pos2::new((r.x as f32) + sl.origin.x, r.y as f32 + sl.origin.y),
                        Vec2::new(r.width as f32, r.height as f32),
                    );
                    let z = (doc.canvas_size.x / rr.width())
                        .min(doc.canvas_size.y / rr.height())
                        .clamp(0.05, 8.0);
                    doc.zoom = z;
                    doc.scroll = rr.center().to_vec2() - doc.canvas_size / z / 2.0;
                } else {
                    let a = pos - canvas.min;
                    doc.zoom_about(crate::view::next_zoom(doc.zoom, true), a);
                }
            } else if r.width > 1.0 || r.height > 1.0 {
                let hit: Vec<ItemId> = items_of(&doc.publ, sl.target)
                    .map(|v| {
                        v.iter()
                            .filter(|i| i.visual_bounds().intersects(&r) && !i.locked)
                            .map(|i| i.id)
                            .collect()
                    })
                    .unwrap_or_default();
                if mods.shift {
                    for h in hit {
                        if !doc.selection.contains(&h) {
                            doc.selection.push(h);
                        }
                    }
                } else {
                    doc.selection = hit;
                }
            }
        }
        Drag::Guide {
            axis,
            index,
            slot,
            pos: gp,
        } => {
            let inside = canvas.contains(pos);
            let Some(sl) = slots.get(slot).copied() else {
                return;
            };
            let _ = w;
            doc.touch();
            let owner = match sl.target {
                Target::Page(p) => GuideOwner::Page(p),
                Target::Master(m, _) => GuideOwner::Master(m),
            };
            if index.is_none() {
                if inside {
                    doc.push_undo();
                    if let Some(g) = guides_of_mut(&mut doc.publ, sl.target) {
                        g.push(Guide {
                            axis,
                            position_pt: gp,
                            page_or_master: owner,
                            locked: false,
                        });
                    }
                }
            } else if let Some(i) = index {
                if let Some(g) = guides_of_mut(&mut doc.publ, sl.target) {
                    if i < g.len() {
                        if inside {
                            g[i].position_pt = gp;
                        } else {
                            g.remove(i);
                        }
                    }
                }
            }
        }
        Drag::Shade { item, moved, .. } => {
            if !moved {
                let rev = doc.rev;
                let overset = engine.is_some_and(|e| {
                    doc.flows
                        .block(e, &doc.publ, rev, item)
                        .is_some_and(|b| b.overset)
                });
                if overset {
                    doc.threading = Some(item);
                    out.toast = Some(
                        "Text loaded: click a text block or drag a new one to continue the story."
                            .into(),
                    );
                } else if doc
                    .publ
                    .find_item(item)
                    .and_then(|i| i.text_block())
                    .is_some_and(|t| t.next.is_some())
                {
                    out.toast = Some("This block continues in a linked block.".into());
                }
            }
        }
        Drag::Move { .. }
        | Drag::Resize { .. }
        | Drag::Rotate { .. }
        | Drag::ZeroPoint
        | Drag::Pan { .. }
        | Drag::TextSelect => {}
    }
}

fn default_stroke() -> puta_core::document::Stroke {
    puta_core::document::Stroke {
        width: 1.0,
        ..Default::default()
    }
}

fn finish_create(
    doc: &mut Doc,
    tool: Tool,
    sl: Slot,
    start: Point,
    cur: Point,
    out: &mut CanvasOut,
) {
    let mut r = Rect::from_ltrb(start.x, start.y, cur.x, cur.y);
    let tiny = r.width < 3.0 && r.height < 3.0;
    let is_line = matches!(tool, Tool::Line | Tool::ConstrainedLine);
    let pending = doc.threading.take();
    if tiny {
        if tool != Tool::Text {
            return;
        }
        // Click with the text tool: a block as wide as the column under the click.
        let n = if sl.is_master { 1 } else { sl.number };
        let cols = doc.publ.setup.column_rects(n);
        let col = cols
            .iter()
            .find(|c| start.x <= c.right())
            .or(cols.last())
            .copied()
            .unwrap_or(Rect::new(54.0, 54.0, 400.0, 600.0));
        r = Rect::new(
            col.x,
            start.y.max(0.0),
            col.width,
            120.0f64.min(doc.publ.setup.height_pt - start.y),
        );
    }
    if r.width < 4.0 && !is_line {
        r.width = 4.0;
    }
    let fill_none = Fill::default();
    let kind = match tool {
        Tool::Line | Tool::ConstrainedLine => ItemKind::Line(LineShape {
            start,
            end: cur,
            stroke: default_stroke(),
        }),
        Tool::Rect => ItemKind::Rect(RectShape {
            stroke: default_stroke(),
            fill: fill_none,
            corners: CornerStyle::Square,
        }),
        Tool::Ellipse => ItemKind::Ellipse(EllipseShape {
            stroke: default_stroke(),
            fill: fill_none,
        }),
        Tool::Polygon => ItemKind::Polygon(PolygonShape {
            points: crate::render::regular_polygon(&r, doc.polygon_sides, 0.0),
            closed: true,
            sides: Some(doc.polygon_sides),
            star_inset_pct: 0.0,
            stroke: default_stroke(),
            fill: fill_none,
        }),
        Tool::RectFrame => ItemKind::Frame(FrameItem {
            shape: FrameShape::Rect,
            content: None,
            stroke: default_stroke(),
            fill: fill_none,
        }),
        Tool::EllipseFrame => ItemKind::Frame(FrameItem {
            shape: FrameShape::Ellipse,
            content: None,
            stroke: default_stroke(),
            fill: fill_none,
        }),
        Tool::PolygonFrame => ItemKind::Frame(FrameItem {
            shape: FrameShape::Polygon(crate::render::regular_polygon(&r, doc.polygon_sides, 0.0)),
            content: None,
            stroke: default_stroke(),
            fill: fill_none,
        }),
        Tool::Text => {
            doc.push_undo();
            let story = match pending.and_then(|src| {
                doc.publ
                    .find_item(src)
                    .and_then(|i| i.text_block())
                    .map(|t| t.story)
            }) {
                Some(s) => s,
                None => doc.publ.add_story(""),
            };
            ItemKind::TextBlock(TextBlock::new(story))
        }
        _ => return,
    };
    if is_line {
        r = Rect::from_ltrb(start.x, start.y, cur.x, cur.y);
    }
    let id = doc.add_item(sl.target, kind, r);
    if tool == Tool::Text {
        let story = doc
            .publ
            .find_item(id)
            .and_then(|i| i.text_block())
            .map(|t| t.story);
        if let (Some(story), Some(src)) = (story, pending) {
            let mut chain = doc.publ.story_blocks(story);
            chain.retain(|x| *x != id);
            let at = chain
                .iter()
                .position(|x| *x == src)
                .map_or(chain.len(), |i| i + 1);
            chain.insert(at, id);
            let _ = doc.publ.thread_blocks(&chain);
            doc.touch();
        }
        if let Some(story) = story {
            doc.caret = Some(Caret {
                item: id,
                story,
                pos: doc.publ.story(story).map_or(0, |s| s.text.len()),
                anchor: doc.publ.story(story).map_or(0, |s| s.text.len()),
            });
        }
        doc.selection = vec![id];
    } else {
        doc.selection = vec![id];
        doc.tool = Tool::Pointer;
    }
    let _ = out;
}

fn paint_drag(painter: &egui::Painter, doc: &Doc, tx: &ViewTx, slots: &[Slot]) {
    let dash = Stroke::new(1.0, Color32::from_rgb(0x20, 0x20, 0x20));
    match &doc.drag {
        Some(Drag::Create {
            tool,
            slot,
            start,
            cur,
        }) => {
            let Some(sl) = slots.get(*slot) else { return };
            let a = tx.to_screen(sl.origin + Vec2::new(start.x as f32, start.y as f32));
            let b = tx.to_screen(sl.origin + Vec2::new(cur.x as f32, cur.y as f32));
            if matches!(tool, Tool::Line | Tool::ConstrainedLine) {
                painter.line_segment([a, b], dash);
            } else if matches!(tool, Tool::Ellipse | Tool::EllipseFrame) {
                let r = ERect::from_two_pos(a, b);
                painter.add(Shape::closed_line(
                    (0..48)
                        .map(|i| {
                            let t = i as f32 / 48.0 * std::f32::consts::TAU;
                            r.center()
                                + Vec2::new(t.cos() * r.width() / 2.0, t.sin() * r.height() / 2.0)
                        })
                        .collect(),
                    dash,
                ));
            } else {
                painter.rect_stroke(
                    ERect::from_two_pos(a, b),
                    0.0,
                    dash,
                    egui::StrokeKind::Middle,
                );
            }
        }
        Some(Drag::Place { slot, start, cur }) => {
            let Some(sl) = slots.get(*slot) else { return };
            if (cur.x - start.x).abs() < 3.0 && (cur.y - start.y).abs() < 3.0 {
                return;
            }
            let a = tx.to_screen(sl.origin + Vec2::new(start.x as f32, start.y as f32));
            let b = tx.to_screen(sl.origin + Vec2::new(cur.x as f32, cur.y as f32));
            painter.rect_stroke(
                ERect::from_two_pos(a, b),
                0.0,
                dash,
                egui::StrokeKind::Middle,
            );
        }
        Some(Drag::Marquee { slot, start, cur }) => {
            let Some(sl) = slots.get(*slot) else { return };
            let a = tx.to_screen(sl.origin + Vec2::new(start.x as f32, start.y as f32));
            let b = tx.to_screen(sl.origin + Vec2::new(cur.x as f32, cur.y as f32));
            painter.rect_stroke(
                ERect::from_two_pos(a, b),
                0.0,
                dash,
                egui::StrokeKind::Middle,
            );
        }
        Some(Drag::Guide {
            axis, slot, pos, ..
        }) => {
            let Some(sl) = slots.get(*slot) else { return };
            let c = painter.clip_rect();
            match axis {
                Axis::Horizontal => {
                    let y = tx.to_screen(sl.origin + Vec2::new(0.0, *pos as f32)).y;
                    painter.line_segment(
                        [Pos2::new(c.left(), y), Pos2::new(c.right(), y)],
                        Stroke::new(1.0, GUIDE_COLOR),
                    );
                }
                Axis::Vertical => {
                    let x = tx.to_screen(sl.origin + Vec2::new(*pos as f32, 0.0)).x;
                    painter.line_segment(
                        [Pos2::new(x, c.top()), Pos2::new(x, c.bottom())],
                        Stroke::new(1.0, GUIDE_COLOR),
                    );
                }
            }
        }
        _ => {}
    }
}

// ---- text input ------------------------------------------------------------------

pub fn replace_selection(doc: &mut Doc, s: &str) {
    let Some(c) = doc.caret else { return };
    if !doc.typing {
        doc.push_undo();
        doc.typing = true;
    }
    let range = c.range();
    let new_pos = doc.mutate(|p| {
        let Some(st) = p.story_mut(c.story) else {
            return c.pos;
        };
        if !range.is_empty() {
            let _ = st.delete(range.clone());
        }
        let at = range.start.min(st.text.len());
        if !s.is_empty() {
            let _ = st.insert_text(at, s);
        }
        at + s.len()
    });
    doc.caret = Some(Caret {
        pos: new_pos,
        anchor: new_pos,
        ..c
    });
}

/// The special characters on PageMaker 7's keyboard card.
fn pm_special_char(key: Key, m: egui::Modifiers) -> Option<&'static str> {
    let (a, c, sh) = (m.alt, m.command, m.shift);
    Some(match (key, a, c, sh) {
        (Key::Num8, true, false, false) => "•",
        (Key::R, true, false, false) => "®",
        (Key::G, true, false, false) => "©",
        (Key::Num7, true, false, false) => "¶",
        (Key::Num6, true, false, false) => "§",
        (Key::OpenBracket, true, false, false) => "‘",
        (Key::CloseBracket, true, false, false) => "’",
        (Key::OpenBracket, true, false, true) => "“",
        (Key::CloseBracket, true, false, true) => "”",
        (Key::Minus, true, false, false) => "–",
        (Key::Minus, true, false, true) => "—",
        (Key::N, false, true, true) => "\u{2002}",
        (Key::M, false, true, true) => "\u{2003}",
        (Key::T, false, true, true) => "\u{2009}",
        (Key::Space, true, true, false) => "\u{00A0}",
        (Key::Minus, true, true, false) => "\u{2011}",
        (Key::Slash, true, true, false) => "\u{2044}",
        (Key::Quote, true, true, false) => "'",
        (Key::Quote, true, true, true) => "\"",
        _ => return None,
    })
}

fn text_input(ctx: &egui::Context, doc: &mut Doc, engine: &TextEngine, out: &mut CanvasOut) {
    if ctx.egui_wants_keyboard_input() {
        return;
    }
    let events = ctx.input(|i| i.events.clone());
    for ev in events {
        let Some(c) = doc.caret else { return };
        // PageMaker 7's special-character keys.
        if let egui::Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = &ev
        {
            if let Some(ch) = pm_special_char(*key, *modifiers) {
                replace_selection(doc, ch);
                continue;
            }
        }
        match ev {
            egui::Event::Text(t) => {
                let t: String = t.chars().filter(|ch| !ch.is_control()).collect();
                if !t.is_empty() {
                    replace_selection(doc, &t);
                }
            }
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } if !modifiers.command && !modifiers.alt => {
                let text = doc
                    .publ
                    .story(c.story)
                    .map(|s| s.text.clone())
                    .unwrap_or_default();
                let mv = |doc: &mut Doc, pos: usize| {
                    let anchor = if modifiers.shift { c.anchor } else { pos };
                    doc.caret = Some(Caret { pos, anchor, ..c });
                    doc.typing = false;
                };
                match key {
                    Key::Enter => replace_selection(doc, "\n"),
                    Key::Tab => replace_selection(doc, "\t"),
                    Key::Backspace => {
                        if c.range().is_empty() {
                            if c.pos > 0 {
                                doc.caret = Some(Caret {
                                    anchor: prev_boundary(&text, c.pos),
                                    ..c
                                });
                                replace_selection(doc, "");
                            }
                        } else {
                            replace_selection(doc, "");
                        }
                    }
                    Key::Delete => {
                        if c.range().is_empty() {
                            if c.pos < text.len() {
                                doc.caret = Some(Caret {
                                    anchor: next_boundary(&text, c.pos),
                                    ..c
                                });
                                replace_selection(doc, "");
                            }
                        } else {
                            replace_selection(doc, "");
                        }
                    }
                    Key::ArrowLeft => mv(doc, prev_boundary(&text, c.pos)),
                    Key::ArrowRight => mv(doc, next_boundary(&text, c.pos)),
                    Key::Home => {
                        let rev = doc.rev;
                        if let Some(bf) = doc.flows.block(engine, &doc.publ, rev, c.item) {
                            if let Some(l) = bf
                                .flow
                                .lines
                                .iter()
                                .find(|l| c.pos >= l.line.start && c.pos <= l.line.end)
                            {
                                let p = l.line.start;
                                mv(doc, p);
                            }
                        }
                    }
                    Key::End => {
                        let rev = doc.rev;
                        if let Some(bf) = doc.flows.block(engine, &doc.publ, rev, c.item) {
                            if let Some(l) = bf
                                .flow
                                .lines
                                .iter()
                                .find(|l| c.pos >= l.line.start && c.pos < l.line.end)
                                .or(bf.flow.lines.last())
                            {
                                let mut p = l.line.end;
                                if p > l.line.start && text.as_bytes().get(p - 1) == Some(&b'\n') {
                                    p = prev_boundary(&text, p);
                                }
                                mv(doc, p);
                            }
                        }
                    }
                    Key::ArrowUp | Key::ArrowDown => {
                        let rev = doc.rev;
                        if let Some(bf) = doc.flows.block(engine, &doc.publ, rev, c.item) {
                            let lines = &bf.flow.lines;
                            let idx = lines
                                .iter()
                                .position(|l| c.pos >= l.line.start && c.pos < l.line.end)
                                .or(lines.len().checked_sub(1));
                            if let Some(i) = idx {
                                let x = lines[i].line.x_for_offset(c.pos);
                                let j = if key == Key::ArrowUp {
                                    i.saturating_sub(1)
                                } else {
                                    (i + 1).min(lines.len() - 1)
                                };
                                let mut p = lines[j].line.offset_for_x(x);
                                if p > 0 && text.as_bytes().get(p - 1) == Some(&b'\n') {
                                    p = prev_boundary(&text, p);
                                }
                                mv(doc, p);
                            }
                        }
                    }
                    Key::Escape => {
                        doc.caret = None;
                    }
                    _ => {}
                }
            }
            egui::Event::Paste(t) => {
                replace_selection(doc, &t);
            }
            egui::Event::Copy | egui::Event::Cut => {
                if let Some(s) = doc.publ.story(c.story) {
                    let r = c.range();
                    if !r.is_empty() && r.end <= s.text.len() {
                        ctx.copy_text(s.text[r].to_string());
                        if matches!(ev, egui::Event::Cut) {
                            replace_selection(doc, "");
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let _ = out;
}

// ---- rulers & scrollbars ------------------------------------------------------------

fn rulers(
    ui: &mut egui::Ui,
    doc: &mut Doc,
    area: ERect,
    canvas: ERect,
    tx: &ViewTx,
    slots: &[Slot],
    size: Vec2,
) {
    let p = ui.painter();
    let bg = Color32::from_rgb(0xd8, 0xd8, 0xd8);
    let fg = Color32::from_gray(0x20);
    let top = ERect::from_min_max(
        Pos2::new(canvas.left(), area.top()),
        Pos2::new(canvas.right(), canvas.top()),
    );
    let left = ERect::from_min_max(
        Pos2::new(area.left(), canvas.top()),
        Pos2::new(canvas.left(), canvas.bottom()),
    );
    let corner = ERect::from_min_max(area.min, canvas.min);
    p.rect_filled(top, 0.0, bg);
    p.rect_filled(left, 0.0, bg);
    p.rect_filled(corner, 0.0, Color32::from_gray(0xc0));
    p.rect_stroke(corner, 0.0, Stroke::new(1.0, fg), egui::StrokeKind::Inside);
    p.line_segment(
        [top.left_bottom(), top.right_bottom()],
        Stroke::new(1.0, fg),
    );
    p.line_segment(
        [left.right_top(), left.right_bottom()],
        Stroke::new(1.0, fg),
    );
    let unit: Unit = doc.publ.prefs.units;
    let ppu = unit.to_points(1.0) as f32;
    let (step, div) = nice_step(doc.zoom, ppu);
    let step_pt = step as f32 * ppu;
    let minor_pt = step_pt / div as f32;
    let font = FontId::proportional(9.0);
    let zero = doc.zero_point;
    for horizontal in [true, false] {
        let (w0, w1) = if horizontal {
            (
                tx.to_world(top.left_top()).x,
                tx.to_world(top.right_top()).x,
            )
        } else {
            (
                tx.to_world(left.left_top()).y,
                tx.to_world(left.left_bottom()).y,
            )
        };
        let z = if horizontal { zero.x } else { zero.y };
        let k0 = ((w0 - z) / minor_pt).floor() as i32;
        let k1 = ((w1 - z) / minor_pt).ceil() as i32;
        for k in k0..=k1 {
            let wv = z + k as f32 * minor_pt;
            let major = k % div as i32 == 0;
            let sv = if horizontal {
                tx.to_screen(Vec2::new(wv, 0.0)).x
            } else {
                tx.to_screen(Vec2::new(0.0, wv)).y
            };
            let len = if major {
                RULER
            } else if k % (div as i32 / 2).max(1) == 0 {
                8.0
            } else {
                4.0
            };
            if horizontal {
                p.line_segment(
                    [
                        Pos2::new(sv, top.bottom() - len),
                        Pos2::new(sv, top.bottom()),
                    ],
                    Stroke::new(1.0, fg),
                );
                if major {
                    let val = (k / div as i32) as f64 * step;
                    p.text(
                        Pos2::new(sv + 2.0, top.top() + 1.0),
                        Align2::LEFT_TOP,
                        fmt_num(val),
                        font.clone(),
                        fg,
                    );
                }
            } else {
                p.line_segment(
                    [
                        Pos2::new(left.right() - len, sv),
                        Pos2::new(left.right(), sv),
                    ],
                    Stroke::new(1.0, fg),
                );
                if major {
                    let val = (k / div as i32) as f64 * step;
                    p.text(
                        Pos2::new(left.left() + 1.0, sv + 2.0),
                        Align2::LEFT_TOP,
                        fmt_num(val),
                        font.clone(),
                        fg,
                    );
                }
            }
        }
    }
    // Pointer position markers.
    if let Some(m) = ui.ctx().pointer_hover_pos() {
        if canvas.contains(m) {
            p.line_segment(
                [Pos2::new(m.x, top.top()), Pos2::new(m.x, top.bottom())],
                Stroke::new(1.0, Color32::RED),
            );
            p.line_segment(
                [Pos2::new(left.left(), m.y), Pos2::new(left.right(), m.y)],
                Stroke::new(1.0, Color32::RED),
            );
        }
    }

    // Guide creation from rulers, zero point from the corner.
    let id = ui.scope_id().with(("rulers", doc.id));
    let rt = ui.interact(top, id.with("t"), Sense::drag());
    let rl = ui.interact(left, id.with("l"), Sense::drag());
    let rc = ui.interact(corner, id.with("c"), Sense::drag());
    let ctx = ui.ctx().clone();
    let pos = ctx.pointer_latest_pos();
    for (r, axis) in [(&rt, Axis::Horizontal), (&rl, Axis::Vertical)] {
        if r.drag_started() && doc.drag.is_none() && !doc.lock_guides {
            doc.drag = Some(Drag::Guide {
                axis,
                index: None,
                slot: doc.current_page.min(slots.len().saturating_sub(1)),
                pos: 0.0,
            });
        }
    }
    if rc.drag_started() && !doc.zero_lock {
        doc.zero_auto = false;
        doc.drag = Some(Drag::ZeroPoint);
    }
    if rc.double_clicked() && !doc.zero_lock {
        doc.zero_auto = true;
    }
    if (rt.dragged() || rl.dragged() || rc.dragged()) && doc.drag.is_some() {
        if let Some(pos) = pos {
            let w = tx.to_world(pos);
            update_drag_ruler(doc, slots, size, w);
        }
    }
    if rt.drag_stopped() || rl.drag_stopped() || rc.drag_stopped() {
        if let Some(pos) = pos {
            let mut out = CanvasOut::default();
            let w = tx.to_world(pos);
            end_drag(
                doc,
                None,
                slots,
                canvas,
                pos,
                w,
                egui::Modifiers::NONE,
                &mut out,
            );
        }
    }
}

fn update_drag_ruler(doc: &mut Doc, slots: &[Slot], size: Vec2, w: Vec2) {
    match doc.drag.clone() {
        Some(Drag::Guide { axis, index, .. }) => {
            if let Some(si) = slot_at(slots, size, w) {
                let sl = slots[si];
                let raw = if axis == Axis::Horizontal {
                    (w.y - sl.origin.y) as f64
                } else {
                    (w.x - sl.origin.x) as f64
                };
                let pos = snap_ruler_only(doc, &sl, raw, axis == Axis::Vertical);
                doc.drag = Some(Drag::Guide {
                    axis,
                    index,
                    slot: si,
                    pos,
                });
            }
        }
        Some(Drag::ZeroPoint) => doc.zero_point = w,
        _ => {}
    }
}

fn fmt_num(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v}")
    }
}

fn scrollbars(ui: &mut egui::Ui, doc: &mut Doc, area: ERect, canvas: ERect) {
    let wb = doc.world_bounds().expand(PASTEBOARD_PAD);
    let view = canvas.size() / doc.zoom;
    let p = ui.painter().clone();
    let track = Color32::from_rgb(0xd0, 0xd0, 0xd0);
    let thumb_c = Color32::from_rgb(0xa0, 0xa0, 0xa0);
    let id = ui.scope_id().with(("sb", doc.id));
    // Horizontal.
    let h = ERect::from_min_max(
        Pos2::new(canvas.left(), canvas.bottom()),
        Pos2::new(canvas.right(), area.bottom()),
    );
    p.rect_filled(h, 0.0, track);
    let (lo, hi) = (
        wb.left().min(doc.scroll.x),
        wb.right().max(doc.scroll.x + view.x),
    );
    let span = (hi - lo).max(1.0);
    let tw = (view.x / span * h.width()).clamp(20.0, h.width());
    let tx0 = h.left() + (doc.scroll.x - lo) / span * h.width();
    let th = ERect::from_min_size(Pos2::new(tx0, h.top()), Vec2::new(tw, h.height()));
    let r = ui.interact(th, id.with("h"), Sense::drag());
    p.rect_filled(th.shrink(1.0), 2.0, thumb_c);
    if r.dragged() {
        doc.scroll.x += r.drag_delta().x / h.width() * span;
    }
    // Vertical.
    let v = ERect::from_min_max(
        Pos2::new(canvas.right(), canvas.top()),
        Pos2::new(area.right(), canvas.bottom()),
    );
    p.rect_filled(v, 0.0, track);
    let (lo, hi) = (
        wb.top().min(doc.scroll.y),
        wb.bottom().max(doc.scroll.y + view.y),
    );
    let span = (hi - lo).max(1.0);
    let tl = (view.y / span * v.height()).clamp(20.0, v.height());
    let ty0 = v.top() + (doc.scroll.y - lo) / span * v.height();
    let tv = ERect::from_min_size(Pos2::new(v.left(), ty0), Vec2::new(v.width(), tl));
    let r = ui.interact(tv, id.with("v"), Sense::drag());
    p.rect_filled(tv.shrink(1.0), 2.0, thumb_c);
    if r.dragged() {
        doc.scroll.y += r.drag_delta().y / v.height() * span;
    }
    p.rect_filled(
        ERect::from_min_max(canvas.right_bottom(), area.right_bottom()),
        0.0,
        Color32::from_gray(0xc0),
    );
}

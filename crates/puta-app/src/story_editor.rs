//! Story Editor: paragraph-by-paragraph text editing with the paragraph style
//! name in a left column. Paragraphs not being edited are drawn shaped by
//! puta-text so Indic scripts look right; the focused one is an egui text field.

use egui::{Color32, Context, Id, RichText, Sense, TextureOptions, Vec2};
use puta_core::document::*;
use puta_text::flow::{flow_story, ColumnBox, VerticalAlign};
use puta_text::input::{story_paragraphs, FontMap, LayoutContext};

use crate::engine::{raster_block, TextEngine};
use crate::state::Doc;

const STYLE_COL: f32 = 110.0;

/// Replaces `old` with `new` in `story` at `base`, touching only the differing middle.
fn apply_diff(doc: &mut Doc, story: StoryId, base: usize, old: &str, new: &str) {
    let pre = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    let (o, n) = (&old[pre..], &new[pre..]);
    let suf = o
        .chars()
        .rev()
        .zip(n.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    let (o, n) = (&o[..o.len() - suf], &n[..n.len() - suf]);
    if !doc.typing {
        doc.push_undo();
        doc.typing = true;
    }
    doc.mutate(|p| {
        if let Some(st) = p.story_mut(story) {
            if !o.is_empty() {
                let _ = st.delete(base + pre..base + pre + o.len());
            }
            if !n.is_empty() {
                let _ = st.insert_text(base + pre, n);
            }
        }
    });
}

fn shaped_image(
    engine: &TextEngine,
    doc: &Doc,
    story: StoryId,
    idx: usize,
    width: f32,
    ppp: f32,
) -> Option<(egui::ColorImage, Vec2)> {
    let paras = story_paragraphs(&doc.publ, story);
    let p = paras.get(idx)?.clone();
    let map = FontMap::from_publication(&doc.publ);
    let ctx = LayoutContext::new(&engine.fonts, &map);
    let boxes = [ColumnBox {
        x: 0.0,
        y: 0.0,
        width: f64::from(width),
        height: 1.0e6,
    }];
    let flow = flow_story(
        &ctx,
        std::slice::from_ref(&p),
        &boxes,
        p.start,
        VerticalAlign::Top,
    )
    .ok()?;
    let h = flow
        .lines
        .last()
        .map_or(16.0, |l| l.top + l.line.leading)
        .max(16.0);
    let img = raster_block(engine, &doc.publ, (f64::from(width), h), &flow, ppp)?;
    Some((img, Vec2::new(width, h as f32)))
}

/// Returns false when the window was closed.
pub fn show(ctx: &Context, doc: &mut Doc, engine: &TextEngine) -> bool {
    let Some(story) = doc.story_editor else {
        return false;
    };
    let mut open = true;
    let name = doc
        .publ
        .story(story)
        .and_then(|s| s.name.clone())
        .unwrap_or_else(|| format!("Story {story}"));
    egui::Window::new(format!("Story Editor — {name}"))
        .id(Id::unique("story_editor"))
        .default_size([560.0, 360.0])
        .default_pos([180.0, 120.0])
        .resizable(true)
        .open(&mut open)
        .show(ctx, |ui| {
            let ranges: Vec<std::ops::Range<usize>> = match doc.publ.story(story) {
                Some(s) => {
                    let r = s.paragraphs();
                    if r.is_empty() {
                        std::iter::once(0..0).collect()
                    } else {
                        r
                    }
                }
                None => return,
            };
            let ppp = ctx.pixels_per_point();
            let width = (ui.available_width() - STYLE_COL - 24.0).max(120.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (i, range) in ranges.iter().enumerate() {
                        let (text, style_name) = {
                            let s = doc.publ.story(story).unwrap();
                            let end = if s.text[range.clone()].ends_with('\n') {
                                range.end - 1
                            } else {
                                range.end
                            };
                            let st = s
                                .para_run_at(range.start)
                                .and_then(|r| r.style)
                                .and_then(|id| doc.publ.para_style(id))
                                .map_or("No style".to_string(), |x| x.name.clone());
                            (s.text[range.start..end].to_string(), st)
                        };
                        ui.horizontal_top(|ui| {
                            ui.add_sized(
                                [STYLE_COL, 18.0],
                                egui::Label::new(
                                    RichText::new(style_name)
                                        .small()
                                        .color(Color32::from_rgb(0x30, 0x30, 0x90)),
                                ),
                            );
                            let id = Id::unique(("se", story.0, i));
                            let editing = doc.se_focus == Some(i);
                            if editing {
                                let mut buf = text.clone();
                                let r = ui.add(
                                    egui::TextEdit::multiline(&mut buf)
                                        .id(id)
                                        .desired_rows(1)
                                        .desired_width(width)
                                        .frame(egui::Frame::NONE.fill(Color32::WHITE)),
                                );
                                if r.changed() && buf != text {
                                    apply_diff(doc, story, range.start, &text, &buf);
                                    if buf.matches('\n').count() > text.matches('\n').count() {
                                        doc.se_focus = Some(i + 1);
                                        ctx.memory_mut(|m| {
                                            m.request_focus(Id::unique(("se", story.0, i + 1)))
                                        });
                                    }
                                }
                                if r.lost_focus() && doc.se_focus == Some(i) {
                                    doc.se_focus = None;
                                }
                            } else {
                                let key = (story, i);
                                let sig = doc.rev ^ (width as u64) << 40 ^ (ppp * 8.0) as u64;
                                let stale = doc.se_tex.get(&key).is_none_or(|e| e.0 != sig);
                                if stale {
                                    if let Some((img, sz)) =
                                        shaped_image(engine, doc, story, i, width, ppp)
                                    {
                                        let tex = ctx.load_texture(
                                            format!("se{}-{i}", story.0),
                                            img,
                                            TextureOptions::LINEAR,
                                        );
                                        doc.se_tex.insert(key, (sig, tex, sz));
                                    }
                                }
                                if let Some((_, tex, sz)) = doc.se_tex.get(&key) {
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(width, sz.y),
                                        Sense::click(),
                                    );
                                    ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
                                    ui.painter().image(
                                        tex.id(),
                                        egui::Rect::from_min_size(rect.min, *sz),
                                        egui::Rect::from_min_max(
                                            egui::Pos2::ZERO,
                                            egui::Pos2::new(1.0, 1.0),
                                        ),
                                        Color32::WHITE,
                                    );
                                    if resp.clicked() {
                                        doc.se_focus = Some(i);
                                        ctx.memory_mut(|m| m.request_focus(id));
                                    }
                                }
                            }
                        });
                        ui.add_space(2.0);
                    }
                });
        });
    if !open {
        doc.story_editor = None;
        doc.se_focus = None;
    }
    open
}

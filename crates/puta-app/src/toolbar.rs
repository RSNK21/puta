//! Toolbars and toolbox drawn with Material Symbols icons (Apache 2.0, via
//! the MIT-licensed egui_material_icons crate).
//!
//! * The **toolbar** carries PageMaker 7's 30 buttons in PageMaker's order.
//! * The **Indic toolbar** carries BV Mudrana's script tools: transliterate the
//!   selection to Devanagari, Kannada or IAST, and insert the characters
//!   Indic typesetting needs (danda, avagraha, Om, ZWNJ…).
//! * The **toolbox** is PageMaker's 14 tools in two columns.

use egui::{Color32, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2};
use egui_material_icons::icons::*;
use egui_material_icons::MaterialIcon;

use crate::commands::{Cmd, Dlg, Translit};
use crate::state::{Doc, Tool};

pub const FACE: Color32 = Color32::from_rgb(0xc0, 0xc0, 0xc0);
const INK: Color32 = Color32::from_rgb(0x10, 0x10, 0x10);
const GREY: Color32 = Color32::from_rgb(0x80, 0x80, 0x80);

enum Face {
    Icon(MaterialIcon),
    Text(&'static str),
}

/// One toolbar entry: face, tooltip, command (`None` = not available yet).
struct B(Face, &'static str, Option<Cmd>);

const SEP: Option<B> = None;

fn b(icon: MaterialIcon, tip: &'static str, cmd: Cmd) -> Option<B> {
    Some(B(Face::Icon(icon), tip, Some(cmd)))
}
fn todo(icon: MaterialIcon, tip: &'static str) -> Option<B> {
    Some(B(Face::Icon(icon), tip, None))
}
fn t(text: &'static str, tip: &'static str, cmd: Cmd) -> Option<B> {
    Some(B(Face::Text(text), tip, Some(cmd)))
}

/// PageMaker 7's toolbar, button for button.
fn main_buttons() -> Vec<Option<B>> {
    vec![
        b(ICON_NOTE_ADD, "New", Cmd::New),
        b(ICON_FOLDER_OPEN, "Open", Cmd::Open),
        b(ICON_SAVE, "Save", Cmd::Save),
        todo(ICON_PRINT, "Print"),
        SEP,
        b(ICON_SEARCH, "Find", Cmd::Dialog(Dlg::Find)),
        SEP,
        b(
            ICON_TEXT_FORMAT,
            "Character Specs",
            Cmd::Dialog(Dlg::Character),
        ),
        b(ICON_TEXT_INCREASE, "Increase Font Size", Cmd::SizeStep(1)),
        b(ICON_TEXT_DECREASE, "Decrease Font Size", Cmd::SizeStep(-1)),
        todo(ICON_SPELLCHECK, "Spelling"),
        SEP,
        b(
            ICON_FORMAT_COLOR_FILL,
            "Fill and Stroke",
            Cmd::Dialog(Dlg::FillStroke),
        ),
        SEP,
        b(
            ICON_FORMAT_PARAGRAPH,
            "Paragraph Specs",
            Cmd::Dialog(Dlg::Paragraph),
        ),
        b(ICON_KEYBOARD_TAB, "Indents/Tabs", Cmd::Dialog(Dlg::Indents)),
        todo(ICON_FORMAT_LIST_BULLETED, "Bullets and Numbering"),
        b(ICON_FORMAT_INDENT_DECREASE, "Outdent", Cmd::IndentStep(-1)),
        b(ICON_FORMAT_INDENT_INCREASE, "Indent", Cmd::IndentStep(1)),
        SEP,
        b(
            ICON_NOTE_STACK_ADD,
            "Insert Pages",
            Cmd::Dialog(Dlg::InsertPages),
        ),
        b(
            ICON_DELETE_SWEEP,
            "Remove Pages",
            Cmd::Dialog(Dlg::RemovePages),
        ),
        SEP,
        todo(ICON_FRAME_SOURCE, "Frame Options"),
        todo(ICON_WRAP_TEXT, "Text Wrap"),
        SEP,
        todo(ICON_SYNC, "Update Links"),
        todo(ICON_PHOTO_LIBRARY, "Picture Palette"),
        b(ICON_INPUT, "Place", Cmd::Place),
        todo(ICON_PHOTO_FILTER, "Photoshop"),
        SEP,
        b(ICON_HTML, "HTML Export", Cmd::ExportHtml),
        b(ICON_PICTURE_AS_PDF, "Export Adobe PDF", Cmd::ExportPdf),
        SEP,
        b(ICON_ZOOM_IN, "Zoom In", Cmd::ZoomIn),
        b(ICON_ZOOM_OUT, "Zoom Out", Cmd::ZoomOut),
        b(ICON_CROP_FREE, "Actual Size", Cmd::ZoomPct(100)),
        b(ICON_FIT_SCREEN, "Fit in Window", Cmd::FitWindow),
        SEP,
        b(ICON_HELP, "Help", Cmd::Dialog(Dlg::Shortcuts)),
    ]
}

/// BV Mudrana's script tools.
fn indic_buttons() -> Vec<Option<B>> {
    vec![
        t(
            "देव",
            "Transliterate selection to Devanagari",
            Cmd::Translit(Translit::Devanagari),
        ),
        t(
            "ಕನ್ನ",
            "Transliterate selection to Kannada",
            Cmd::Translit(Translit::Kannada),
        ),
        t(
            "IAST",
            "Transliterate selection to IAST",
            Cmd::Translit(Translit::Iast),
        ),
        SEP,
        t("।", "Danda", Cmd::InsertText("।")),
        t("॥", "Double danda", Cmd::InsertText("॥")),
        t("ಽ", "Avagraha (Kannada)", Cmd::InsertText("ಽ")),
        t("ऽ", "Avagraha (Devanagari)", Cmd::InsertText("ऽ")),
        t("ॐ", "Om", Cmd::InsertText("ॐ")),
        t(
            "ZWNJ",
            "Zero-width non-joiner: shows the halant, as in ಷಟ್‌ಶ",
            Cmd::InsertText("\u{200C}"),
        ),
        t("ZWJ", "Zero-width joiner", Cmd::InsertText("\u{200D}")),
        t("₹", "Rupee", Cmd::InsertText("₹")),
    ]
}

/// Draws a toolbar row; returns the command of a clicked button.
fn row(ui: &mut Ui, buttons: Vec<Option<B>>, enabled: &dyn Fn(&Cmd) -> bool) -> Option<Cmd> {
    let mut out = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(1.0, 0.0);
        ui.add_space(4.0);
        for x in buttons {
            let Some(B(face, tip, cmd)) = x else {
                let (r, _) = ui.allocate_exact_size(Vec2::new(9.0, 24.0), Sense::hover());
                let x = r.center().x;
                let p = ui.painter();
                p.line_segment(
                    [Pos2::new(x, r.top() + 3.0), Pos2::new(x, r.bottom() - 3.0)],
                    Stroke::new(1.0, GREY),
                );
                p.line_segment(
                    [
                        Pos2::new(x + 1.0, r.top() + 3.0),
                        Pos2::new(x + 1.0, r.bottom() - 3.0),
                    ],
                    Stroke::new(1.0, Color32::WHITE),
                );
                continue;
            };
            let on = cmd.as_ref().is_some_and(enabled);
            let w = match &face {
                Face::Icon(_) => 25.0,
                Face::Text(s) => 12.0 + 7.5 * s.chars().count().min(4) as f32,
            };
            let (r, resp) = ui.allocate_exact_size(
                Vec2::new(w, 24.0),
                if on { Sense::click() } else { Sense::hover() },
            );
            let p = ui.painter();
            if on && resp.hovered() {
                let down = resp.is_pointer_button_down_on();
                bevel(p, r, !down);
            }
            let col = if on {
                INK
            } else {
                Color32::from_rgb(0x9a, 0x9a, 0x9a)
            };
            match face {
                Face::Icon(ic) => {
                    p.text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        ic.codepoint,
                        egui::FontId::new(18.0, ic.font_family()),
                        col,
                    );
                }
                Face::Text(s) => {
                    p.text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        s,
                        egui::FontId::proportional(13.0),
                        col,
                    );
                }
            }
            let tip = if on {
                tip.to_string()
            } else {
                format!("{tip} (not available yet)")
            };
            let resp = resp.on_hover_text(tip);
            if on && resp.clicked() {
                out = cmd;
            }
        }
    });
    out
}

fn bevel(p: &egui::Painter, r: Rect, raised: bool) {
    let (a, b) = if raised {
        (Color32::WHITE, GREY)
    } else {
        (GREY, Color32::WHITE)
    };
    let r = r.shrink(0.5);
    p.line_segment([r.left_bottom(), r.left_top()], Stroke::new(1.0, a));
    p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, a));
    p.line_segment([r.right_top(), r.right_bottom()], Stroke::new(1.0, b));
    p.line_segment([r.right_bottom(), r.left_bottom()], Stroke::new(1.0, b));
}

pub fn main_toolbar(ui: &mut Ui, enabled: &dyn Fn(&Cmd) -> bool) -> Option<Cmd> {
    row(ui, main_buttons(), enabled)
}

pub fn indic_toolbar(ui: &mut Ui, enabled: &dyn Fn(&Cmd) -> bool) -> Option<Cmd> {
    row(ui, indic_buttons(), enabled)
}

/// PageMaker's toolbox: two columns of seven tools, the current one pressed in.
pub fn toolbox(ui: &mut Ui, doc: &mut Doc) {
    let size = Vec2::new(36.0, 30.0);
    let origin = ui.cursor().min + Vec2::new(4.0, 2.0);
    let (_, _) = ui.allocate_exact_size(
        Vec2::new(size.x * 2.0 + 8.0, size.y * 7.0 + 6.0),
        Sense::hover(),
    );
    for (i, tool) in Tool::ALL.iter().enumerate() {
        let r = Rect::from_min_size(
            origin + Vec2::new((i % 2) as f32 * size.x, (i / 2) as f32 * size.y),
            size,
        );
        let resp = ui.interact(r, ui.scope_id().with(("tool", i)), Sense::click());
        let sel = doc.tool == *tool;
        let p = ui.painter();
        p.rect_filled(
            r,
            0.0,
            if sel {
                Color32::from_rgb(0xe0, 0xe0, 0xe0)
            } else {
                FACE
            },
        );
        bevel(p, r, !sel);
        let ic = tool.icon();
        let c = r.center();
        p.text(
            c,
            egui::Align2::CENTER_CENTER,
            ic.codepoint,
            egui::FontId::new(20.0, ic.font_family()),
            INK,
        );
        if tool.is_frame() {
            let q = Rect::from_center_size(c, Vec2::splat(9.0));
            let s = Stroke::new(1.2, INK);
            p.line_segment([q.left_top(), q.right_bottom()], s);
            p.line_segment([q.right_top(), q.left_bottom()], s);
        }
        let tip = format!(
            "{}{}",
            tool.name(),
            tool.shortcut_text()
                .map(|s| format!("  ({s})"))
                .unwrap_or_default()
        );
        if resp.on_hover_text(tip).clicked() {
            doc.tool = *tool;
            doc.threading = None;
            doc.loaded = None;
        }
    }
}

/// The text a Material icon is drawn with, for menus and buttons elsewhere.
#[allow(dead_code)]
pub fn icon_text(ic: MaterialIcon, size: f32) -> RichText {
    ic.rich_text().size(size)
}

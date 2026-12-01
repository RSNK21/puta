//! "Classic PageMaker 7" grey look and Indic UI font fallbacks.

use egui::{
    Color32, Context, CornerRadius, FontData, FontFamily, FontInsert, FontPriority,
    InsertFontFamily, Stroke,
};

const UI_FONTS: [(&str, &[u8]); 4] = [
    (
        "noto-kannada",
        include_bytes!("../assets/fonts/NotoSansKannada-Regular.ttf"),
    ),
    (
        "noto-devanagari",
        include_bytes!("../assets/fonts/NotoSansDevanagari-Regular.ttf"),
    ),
    (
        "noto-tamil",
        include_bytes!("../assets/fonts/NotoSansTamil-Regular.ttf"),
    ),
    (
        "noto-telugu",
        include_bytes!("../assets/fonts/NotoSansTelugu-Regular.ttf"),
    ),
];

pub fn apply(ctx: &Context) {
    for (name, bytes) in UI_FONTS {
        ctx.add_font(FontInsert::new(
            name,
            FontData::from_static(bytes),
            vec![
                InsertFontFamily {
                    family: FontFamily::Proportional,
                    priority: FontPriority::Lowest,
                },
                InsertFontFamily {
                    family: FontFamily::Monospace,
                    priority: FontPriority::Lowest,
                },
            ],
        ));
    }
    let grey = Color32::from_rgb(0xc0, 0xc0, 0xc0);
    let mut v = egui::Visuals::light();
    v.panel_fill = grey;
    v.window_fill = grey;
    v.extreme_bg_color = Color32::WHITE;
    v.faint_bg_color = Color32::from_rgb(0xb4, 0xb4, 0xb4);
    v.window_corner_radius = CornerRadius::ZERO;
    v.menu_corner_radius = CornerRadius::ZERO;
    v.window_stroke = Stroke::new(1.0, Color32::BLACK);
    v.window_shadow = egui::epaint::Shadow {
        offset: [2, 2],
        blur: 0,
        spread: 0,
        color: Color32::from_black_alpha(120),
    };
    v.popup_shadow = v.window_shadow;
    v.selection.bg_fill = Color32::from_rgb(0x00, 0x00, 0x80);
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::ZERO;
    }
    v.widgets.noninteractive.bg_fill = grey;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_gray(0x80));
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, Color32::BLACK);
    v.widgets.inactive.bg_fill = Color32::from_rgb(0xd4, 0xd0, 0xc8);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0xd4, 0xd0, 0xc8);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_gray(0x60));
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, Color32::BLACK);
    v.widgets.hovered.bg_fill = Color32::from_rgb(0xe4, 0xe0, 0xd8);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xe4, 0xe0, 0xd8);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::BLACK);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::BLACK);
    v.widgets.active.bg_fill = Color32::from_rgb(0x9c, 0x9c, 0xa8);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0x9c, 0x9c, 0xa8);
    v.widgets.active.fg_stroke = Stroke::new(1.0, Color32::BLACK);
    v.widgets.open.bg_fill = Color32::from_rgb(0xa0, 0xa8, 0xd0);
    v.widgets.open.weak_bg_fill = Color32::from_rgb(0xa0, 0xa8, 0xd0);
    v.widgets.open.fg_stroke = Stroke::new(1.0, Color32::BLACK);
    ctx.set_visuals(v);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(5.0, 3.0);
        s.spacing.button_padding = egui::vec2(5.0, 1.0);
        s.spacing.interact_size.y = 20.0;
    });
}

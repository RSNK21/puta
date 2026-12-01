//! Modal dialogs: Document Setup, Preferences, Define Styles, Character,
//! Paragraph, Indents/Tabs, Hyphenation and the smaller helpers.

use egui::{Align2, Context, Ui, Vec2};
use puta_core::document::*;
use puta_core::page_sizes;
use puta_core::units::Unit;

use crate::app::PutaApp;
use crate::commands::{all_shortcut_cmds, shortcut, Dlg};
use crate::ops;
use crate::state::*;

#[derive(Clone)]
pub struct DlgState {
    pub kind: Dlg,
    pub setup: PageSetup,
    pub ch: CharFormat,
    pub ch0: CharFormat,
    pub pa: ParaFormat,
    pub pa0: ParaFormat,
    pub n: [i64; 4],
    pub f: [f64; 4],
    pub s: String,
    pub s2: String,
    pub styles: Vec<ParaStyle>,
    pub sel: usize,
    pub color: [f32; 4],
    pub tint: f64,
    pub pattern: u8,
    pub stroke_w: f64,
    pub fam: String,
}

impl DlgState {
    pub fn new(kind: Dlg, doc: Option<&Doc>) -> Self {
        let mut st = Self {
            kind,
            setup: PageSetup::default(),
            ch: CharFormat::default(),
            ch0: CharFormat::default(),
            pa: ParaFormat::default(),
            pa0: ParaFormat::default(),
            n: [1, 1, 1, 0],
            f: [0.0; 4],
            s: String::new(),
            s2: String::new(),
            styles: Vec::new(),
            sel: 0,
            color: [0.0, 0.0, 0.0, 1.0],
            tint: 100.0,
            pattern: 2,
            stroke_w: 1.0,
            fam: String::new(),
        };
        let Some(d) = doc else { return st };
        st.setup = d.publ.setup.clone();
        st.ch = ops::current_char(d);
        st.ch0 = st.ch.clone();
        st.pa = ops::current_para(d);
        st.pa0 = st.pa.clone();
        st.styles = d.publ.para_styles.clone();
        let cur = d.publ.pages.get(d.current_page).map_or(1, |p| p.number) as i64;
        st.n = [cur, 1, cur, cur];
        st.f = [100.0, 5.0, 0.0, 0.0];
        if let Some(Item {
            kind: ItemKind::Polygon(p),
            ..
        }) = d.selected_items().first().map(|i| (*i).clone()).as_ref()
        {
            st.n[0] = i64::from(p.sides.unwrap_or(5));
            st.f[0] = p.star_inset_pct;
        } else {
            st.n[0] = i64::from(d.polygon_sides);
        }
        st.f[1] = (d.zoom * 100.0).round().into();
        st
    }
}

fn unit_field(ui: &mut Ui, label: &str, pts: &mut f64, unit: Unit) {
    ui.label(label);
    let mut v = unit.from_points(*pts);
    if ui
        .add(
            egui::DragValue::new(&mut v)
                .speed(0.01)
                .fixed_decimals(3)
                .suffix(format!(" {}", unit.suffix())),
        )
        .changed()
    {
        *pts = unit.to_points(v).max(0.0);
    }
}

fn buttons(ui: &mut Ui) -> (bool, bool) {
    ui.separator();
    let mut r = (false, false);
    ui.horizontal(|ui| {
        if ui.button("   OK   ").clicked() {
            r.0 = true;
        }
        if ui.button("Cancel").clicked() {
            r.1 = true;
        }
    });
    r
}

fn win<'a>(title: &'a str) -> egui::Window<'a> {
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
}

pub fn setup_form(ui: &mut Ui, setup: &mut PageSetup, unit: Unit, size_combo: bool) {
    if size_combo {
        ui.horizontal(|ui| {
            ui.label("Page size:");
            let cur = setup
                .page_size_id
                .clone()
                .and_then(|id| page_sizes::by_id(&id));
            let fam = cur.map_or("Custom", |s| s.family.as_str()).to_string();
            let mut fam_sel = fam.clone();
            egui::ComboBox::from_id_salt("dsu_fam")
                .selected_text(&fam)
                .width(150.0)
                .show_ui(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for f in page_sizes::families() {
                                if ui.selectable_label(f == fam, f).clicked() {
                                    fam_sel = f.to_string();
                                }
                            }
                        });
                });
            if fam_sel != fam {
                if let Some(first) = page_sizes::by_family(&fam_sel).first() {
                    *setup = PageSetup {
                        ..PageSetup::from_page_size(first, setup.orientation)
                    }
                    .keep(setup);
                }
            }
            let cur = setup
                .page_size_id
                .clone()
                .and_then(|id| page_sizes::by_id(&id));
            egui::ComboBox::from_id_salt("dsu_size")
                .selected_text(cur.map_or("Custom".to_string(), |s| s.name.clone()))
                .width(220.0)
                .show_ui(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for s in page_sizes::by_family(&fam) {
                                if ui
                                    .selectable_label(cur.is_some_and(|c| c.id == s.id), &s.name)
                                    .clicked()
                                {
                                    *setup =
                                        PageSetup::from_page_size(s, setup.orientation).keep(setup);
                                }
                            }
                        });
                });
        });
    }
    ui.horizontal(|ui| {
        unit_field(ui, "Width", &mut setup.width_pt, unit);
        unit_field(ui, "Height", &mut setup.height_pt, unit);
        ui.label("Orientation:");
        let tall = setup.orientation == Orientation::Tall;
        if ui.selectable_label(tall, "Tall").clicked() && !tall {
            setup.orientation = Orientation::Tall;
            std::mem::swap(&mut setup.width_pt, &mut setup.height_pt);
        }
        if ui.selectable_label(!tall, "Wide").clicked() && tall {
            setup.orientation = Orientation::Wide;
            std::mem::swap(&mut setup.width_pt, &mut setup.height_pt);
        }
    });
    ui.horizontal(|ui| {
        ui.checkbox(&mut setup.double_sided, "Double-sided");
        ui.add_enabled(
            setup.double_sided,
            egui::Checkbox::new(&mut setup.facing_pages, "Facing pages"),
        );
        ui.label("Start page #:");
        ui.add(egui::DragValue::new(&mut setup.start_page_number).range(1..=9999));
    });
    ui.label("Margins:");
    ui.horizontal(|ui| {
        unit_field(
            ui,
            if setup.double_sided { "Inside" } else { "Left" },
            &mut setup.margins.inside,
            unit,
        );
        unit_field(
            ui,
            if setup.double_sided {
                "Outside"
            } else {
                "Right"
            },
            &mut setup.margins.outside,
            unit,
        );
    });
    ui.horizontal(|ui| {
        unit_field(ui, "Top", &mut setup.margins.top, unit);
        unit_field(ui, "Bottom", &mut setup.margins.bottom, unit);
    });
    ui.horizontal(|ui| {
        ui.label("Columns:");
        ui.add(egui::DragValue::new(&mut setup.columns.count).range(1..=20));
        unit_field(ui, "Gutter", &mut setup.columns.gutter, unit);
    });
}

trait KeepSetup {
    fn keep(self, old: &PageSetup) -> PageSetup;
}
impl KeepSetup for PageSetup {
    /// Carries margins, columns and numbering over when only the page size changes.
    fn keep(mut self, old: &PageSetup) -> PageSetup {
        self.double_sided = old.double_sided;
        self.facing_pages = old.facing_pages;
        self.start_page_number = old.start_page_number;
        self.margins = old.margins;
        self.columns = old.columns;
        self.bleed = old.bleed;
        self.target_resolution = old.target_resolution;
        self
    }
}

impl PutaApp {
    pub fn open_dialog(&mut self, kind: Dlg) {
        let st = DlgState::new(kind, self.docs.get(self.active));
        self.dlg = Some(st);
    }

    pub fn show_dialog(&mut self, ctx: &Context) {
        let Some(mut st) = self.dlg.take() else {
            return;
        };
        let unit = self
            .docs
            .get(self.active)
            .map_or(Unit::Inches, |d| d.publ.prefs.units);
        let has_doc = !self.docs.is_empty();
        let mut close = false;
        let mut apply = false;
        match st.kind {
            Dlg::DocSetup | Dlg::ColumnGuides => {
                let col_only = st.kind == Dlg::ColumnGuides;
                win(if col_only {
                    "Column Guides"
                } else {
                    "Document Setup"
                })
                .show(ctx, |ui| {
                    if col_only {
                        ui.horizontal(|ui| {
                            ui.label("Number of columns:");
                            ui.add(egui::DragValue::new(&mut st.setup.columns.count).range(1..=20));
                            unit_field(ui, "Space between", &mut st.setup.columns.gutter, unit);
                        });
                    } else {
                        setup_form(ui, &mut st.setup, unit, true);
                    }
                    (apply, close) = buttons(ui);
                });
                if apply && has_doc {
                    let setup = st.setup.clone();
                    let d = &mut self.docs[self.active];
                    d.edit(|p| {
                        p.setup = setup;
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
            }
            Dlg::Preferences => {
                win("Preferences").show(ui_ctx(ctx), |ui| {
                    let d = &mut self.docs.get_mut(self.active);
                    let Some(d) = d else {
                        ui.label("Open a publication to edit its preferences.");
                        close = buttons(ui).1;
                        return;
                    };
                    let p = &mut d.publ.prefs;
                    ui.horizontal(|ui| {
                        ui.label("Measurements in:");
                        egui::ComboBox::from_id_salt("pref_units")
                            .selected_text(format!("{:?}", p.units))
                            .show_ui(ui, |ui| {
                                for u in [
                                    Unit::Inches,
                                    Unit::Millimeters,
                                    Unit::Picas,
                                    Unit::Points,
                                    Unit::Ciceros,
                                ] {
                                    ui.selectable_value(&mut p.units, u, format!("{u:?}"));
                                }
                            });
                    });
                    ui.checkbox(&mut p.autoflow, "Autoflow");
                    ui.checkbox(&mut p.typographers_quotes, "Use typographer's quotes");
                    ui.checkbox(&mut p.snap_to_guides, "Snap to guides");
                    ui.checkbox(&mut p.snap_to_rulers, "Snap to rulers");
                    ui.checkbox(&mut p.guides_in_front, "Guides in front");
                    ui.horizontal(|ui| {
                        ui.label("Hyphenation language:");
                        ui.text_edit_singleline(&mut p.hyphenation_language);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Greek text below");
                        ui.add(
                            egui::DragValue::new(&mut p.greek_below_px)
                                .range(0.0..=30.0)
                                .suffix(" px"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Superscript size/position %");
                        ui.add(
                            egui::DragValue::new(&mut p.superscript_size_pct).range(10.0..=100.0),
                        );
                        ui.add(
                            egui::DragValue::new(&mut p.superscript_position_pct)
                                .range(0.0..=100.0),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Subscript position %");
                        ui.add(
                            egui::DragValue::new(&mut p.subscript_position_pct).range(0.0..=100.0),
                        );
                    });
                    let (ok, _) = buttons(ui);
                    close = ok;
                    if ok {
                        d.snap_guides = d.publ.prefs.snap_to_guides;
                        d.snap_rulers = d.publ.prefs.snap_to_rulers;
                        d.touch();
                    }
                });
            }
            Dlg::DefineStyles => {
                win("Define Styles").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_min_width(150.0);
                            egui::ScrollArea::vertical()
                                .min_scrolled_height(200.0)
                                .max_height(260.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for (i, s) in st.styles.iter().enumerate() {
                                        if ui.selectable_label(st.sel == i, &s.name).clicked() {
                                            st.sel = i;
                                        }
                                    }
                                });
                            ui.horizontal(|ui| {
                                if ui.button("New").clicked() {
                                    st.styles.push(ParaStyle {
                                        id: StyleId(0),
                                        name: format!("Style {}", st.styles.len() + 1),
                                        based_on: None,
                                        next_style: None,
                                        para: ParaAttrs::default(),
                                        char: CharAttrs::default(),
                                    });
                                    st.sel = st.styles.len() - 1;
                                }
                                if ui.button("Remove").clicked() && st.sel < st.styles.len() {
                                    st.styles.remove(st.sel);
                                    st.sel = st.sel.saturating_sub(1);
                                }
                            });
                        });
                        ui.separator();
                        ui.vertical(|ui| {
                            if let Some(s) = st.styles.get_mut(st.sel) {
                                ui.horizontal(|ui| {
                                    ui.label("Name:");
                                    ui.text_edit_singleline(&mut s.name);
                                });
                                let mut size = s.char.size.unwrap_or(12.0);
                                ui.horizontal(|ui| {
                                    ui.label("Size:");
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut size)
                                                .range(1.0..=999.0)
                                                .suffix(" pt"),
                                        )
                                        .changed()
                                    {
                                        s.char.size = Some(size);
                                    }
                                });
                                let mut b = s.char.bold.unwrap_or(false);
                                let mut i = s.char.italic.unwrap_or(false);
                                ui.horizontal(|ui| {
                                    if ui.checkbox(&mut b, "Bold").changed() {
                                        s.char.bold = Some(b);
                                    }
                                    if ui.checkbox(&mut i, "Italic").changed() {
                                        s.char.italic = Some(i);
                                    }
                                });
                                let mut al = s.para.alignment.unwrap_or_default();
                                ui.horizontal(|ui| {
                                    ui.label("Align:");
                                    for (a, n) in [
                                        (Alignment::Left, "Left"),
                                        (Alignment::Center, "Center"),
                                        (Alignment::Right, "Right"),
                                        (Alignment::Justify, "Justify"),
                                    ] {
                                        if ui.selectable_value(&mut al, a, n).clicked() {
                                            s.para.alignment = Some(a);
                                        }
                                    }
                                });
                                for (label, get) in [
                                    ("Space before", 0),
                                    ("Space after", 1),
                                    ("Left indent", 2),
                                    ("First indent", 3),
                                ] {
                                    let cur = match get {
                                        0 => s.para.space_before,
                                        1 => s.para.space_after,
                                        2 => s.para.left_indent,
                                        _ => s.para.first_indent,
                                    }
                                    .unwrap_or(0.0);
                                    let mut v = cur;
                                    ui.horizontal(|ui| {
                                        ui.label(label);
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut v)
                                                    .speed(0.5)
                                                    .suffix(" pt"),
                                            )
                                            .changed()
                                        {
                                            match get {
                                                0 => s.para.space_before = Some(v),
                                                1 => s.para.space_after = Some(v),
                                                2 => s.para.left_indent = Some(v),
                                                _ => s.para.first_indent = Some(v),
                                            }
                                        }
                                    });
                                }
                            } else {
                                ui.label("No style selected.");
                            }
                        });
                    });
                    (apply, close) = buttons(ui);
                });
                if apply && has_doc {
                    let styles = st.styles.clone();
                    let d = &mut self.docs[self.active];
                    d.edit(|p| {
                        let old: Vec<StyleId> = p.para_styles.iter().map(|s| s.id).collect();
                        let keep: Vec<StyleId> = styles.iter().map(|s| s.id).collect();
                        p.para_styles.clear();
                        for s in styles {
                            if s.id == StyleId(0) {
                                p.add_para_style(s);
                            } else {
                                p.para_styles.push(s);
                            }
                        }
                        for st in &mut p.stories {
                            for r in &mut st.para_runs {
                                if r.style
                                    .is_some_and(|id| old.contains(&id) && !keep.contains(&id))
                                {
                                    r.style = None;
                                }
                            }
                        }
                    });
                }
            }
            Dlg::Character => {
                win("Character Specifications").show(ctx, |ui| {
                    let engine_fams = self.engine.families();
                    let fam = ops::font_family(
                        &self
                            .docs
                            .get(self.active)
                            .map(|d| d.publ.clone())
                            .unwrap_or_default(),
                        &st.ch,
                    );
                    if st.fam.is_empty() {
                        st.fam = fam;
                    }
                    ui.horizontal(|ui| {
                        ui.label("Font:");
                        egui::ComboBox::from_id_salt("chdlg_font")
                            .selected_text(st.fam.clone())
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(240.0)
                                    .show(ui, |ui| {
                                        for f in &engine_fams {
                                            ui.selectable_value(&mut st.fam, f.clone(), f);
                                        }
                                    });
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.label("Size:");
                        ui.add(
                            egui::DragValue::new(&mut st.ch.size)
                                .range(1.0..=999.0)
                                .suffix(" pt"),
                        );
                        ui.label("Leading:");
                        let mut l = match st.ch.leading {
                            Leading::Auto => 0.0,
                            Leading::Fixed(v) => v,
                        };
                        if ui
                            .add(
                                egui::DragValue::new(&mut l)
                                    .range(0.0..=999.0)
                                    .custom_formatter(|n, _| {
                                        if n == 0.0 {
                                            "Auto".into()
                                        } else {
                                            format!("{n} pt")
                                        }
                                    }),
                            )
                            .changed()
                        {
                            st.ch.leading = if l <= 0.0 {
                                Leading::Auto
                            } else {
                                Leading::Fixed(l)
                            };
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Style:");
                        ui.checkbox(&mut st.ch.bold, "Bold");
                        ui.checkbox(&mut st.ch.italic, "Italic");
                        ui.checkbox(&mut st.ch.underline, "Underline");
                        ui.checkbox(&mut st.ch.strikethrough, "Strikethru");
                        ui.checkbox(&mut st.ch.reverse, "Reverse");
                    });
                    ui.horizontal(|ui| {
                        ui.label("Case:");
                        ui.selectable_value(&mut st.ch.case, Case::Normal, "Normal");
                        ui.selectable_value(&mut st.ch.case, Case::AllCaps, "All caps");
                        ui.selectable_value(&mut st.ch.case, Case::SmallCaps, "Small caps");
                        ui.label("Position:");
                        ui.selectable_value(&mut st.ch.position, Position::Normal, "Normal");
                        ui.selectable_value(&mut st.ch.position, Position::Superscript, "Super");
                        ui.selectable_value(&mut st.ch.position, Position::Subscript, "Sub");
                    });
                    ui.horizontal(|ui| {
                        ui.label("Horizontal scale:");
                        ui.add(
                            egui::DragValue::new(&mut st.ch.horizontal_scale)
                                .range(5.0..=400.0)
                                .suffix("%"),
                        );
                        ui.label("Baseline shift:");
                        ui.add(
                            egui::DragValue::new(&mut st.ch.baseline_shift)
                                .speed(0.25)
                                .suffix(" pt"),
                        );
                        ui.label("Kerning:");
                        ui.add(egui::DragValue::new(&mut st.ch.kerning).speed(0.5));
                    });
                    (apply, close) = buttons(ui);
                });
                if apply && has_doc {
                    let d = &mut self.docs[self.active];
                    let fam = st.fam.clone();
                    let font = d.publ.intern_font(&fam, "Regular");
                    st.ch.font = Some(font);
                    let mut a = CharAttrs::diff(&st.ch0, &st.ch);
                    if st.ch0.font != st.ch.font && ops::font_family(&d.publ, &st.ch0) == fam {
                        a.font = None;
                    }
                    ops::apply_char(d, a);
                }
            }
            Dlg::Paragraph | Dlg::Indents | Dlg::Hyphenation => {
                let title = match st.kind {
                    Dlg::Paragraph => "Paragraph Specifications",
                    Dlg::Indents => "Indents/Tabs",
                    _ => "Hyphenation",
                };
                win(title).show(ctx, |ui| {
                    match st.kind {
                        Dlg::Paragraph => {
                            ui.horizontal(|ui| {
                                ui.label("Alignment:");
                                for (a, n) in [
                                    (Alignment::Left, "Left"),
                                    (Alignment::Center, "Center"),
                                    (Alignment::Right, "Right"),
                                    (Alignment::Justify, "Justify"),
                                    (Alignment::ForceJustify, "Force"),
                                ] {
                                    ui.selectable_value(&mut st.pa.alignment, a, n);
                                }
                            });
                            unit_field(ui, "Space before", &mut st.pa.space_before, unit);
                            unit_field(ui, "Space after", &mut st.pa.space_after, unit);
                            ui.checkbox(&mut st.pa.keep_together, "Keep lines together");
                            ui.checkbox(&mut st.pa.page_break_before, "Page break before");
                            ui.checkbox(&mut st.pa.column_break_before, "Column break before");
                            ui.horizontal(|ui| {
                                ui.label("Widow control");
                                ui.add(egui::DragValue::new(&mut st.pa.widow_control).range(0..=5));
                                ui.label("Orphan control");
                                ui.add(
                                    egui::DragValue::new(&mut st.pa.orphan_control).range(0..=5),
                                );
                            });
                        }
                        Dlg::Indents => {
                            unit_field(ui, "Left indent", &mut st.pa.left_indent, unit);
                            unit_field(ui, "First line", &mut st.pa.first_indent, unit);
                            unit_field(ui, "Right indent", &mut st.pa.right_indent, unit);
                            ui.separator();
                            ui.label("Tab stops");
                            let mut remove = None;
                            for (i, t) in st.pa.tabs.iter_mut().enumerate() {
                                ui.horizontal(|ui| {
                                    unit_field(ui, "at", &mut t.position, unit);
                                    egui::ComboBox::from_id_salt(("tab", i))
                                        .selected_text(format!("{:?}", t.align))
                                        .width(70.0)
                                        .show_ui(ui, |ui| {
                                            for a in [
                                                TabAlign::Left,
                                                TabAlign::Center,
                                                TabAlign::Right,
                                                TabAlign::Decimal,
                                            ] {
                                                ui.selectable_value(
                                                    &mut t.align,
                                                    a,
                                                    format!("{a:?}"),
                                                );
                                            }
                                        });
                                    ui.label("leader");
                                    ui.add(
                                        egui::TextEdit::singleline(&mut t.leader)
                                            .desired_width(30.0),
                                    );
                                    if ui.small_button("✕").clicked() {
                                        remove = Some(i);
                                    }
                                });
                            }
                            if let Some(i) = remove {
                                st.pa.tabs.remove(i);
                            }
                            if ui.button("Add tab").clicked() {
                                let next = st.pa.tabs.last().map_or(36.0, |t| t.position + 36.0);
                                st.pa.tabs.push(TabStop {
                                    position: next,
                                    align: TabAlign::Left,
                                    leader: String::new(),
                                });
                            }
                        }
                        _ => {
                            let h = &mut st.pa.hyphenation;
                            ui.checkbox(&mut h.enabled, "Hyphenation on");
                            ui.checkbox(&mut h.dictionary, "Use dictionary");
                            ui.horizontal(|ui| {
                                ui.label("Smallest word");
                                ui.add(egui::DragValue::new(&mut h.min_word).range(3..=20));
                                ui.label("Before");
                                ui.add(egui::DragValue::new(&mut h.min_before).range(1..=9));
                                ui.label("After");
                                ui.add(egui::DragValue::new(&mut h.min_after).range(1..=9));
                            });
                            ui.horizontal(|ui| {
                                ui.label("Limit consecutive hyphens to");
                                ui.add(egui::DragValue::new(&mut h.max_consecutive).range(0..=9));
                            });
                            unit_field(ui, "Hyphenation zone", &mut h.zone, unit);
                        }
                    }
                    (apply, close) = buttons(ui);
                });
                if apply && has_doc {
                    let a = ParaAttrs::diff(&st.pa0, &st.pa);
                    ops::apply_para(&mut self.docs[self.active], a);
                }
            }
            Dlg::GoToPage => {
                win("Go to Page").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Page number:");
                        ui.add(egui::DragValue::new(&mut st.n[0]).range(0..=9999));
                    });
                    (apply, close) = buttons(ui);
                });
                if apply && has_doc {
                    let d = &mut self.docs[self.active];
                    if let Some(i) = d
                        .publ
                        .pages
                        .iter()
                        .position(|p| i64::from(p.number) == st.n[0])
                    {
                        d.editing_master = None;
                        d.goto_page(i, true);
                    }
                }
            }
            Dlg::InsertPages => {
                win("Insert Pages").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Insert");
                        ui.add(egui::DragValue::new(&mut st.n[1]).range(1..=999));
                        ui.label("page(s)");
                        egui::ComboBox::from_id_salt("ins_where")
                            .selected_text(
                                ["before page", "after page", "at end"][st.n[3] as usize % 3],
                            )
                            .show_ui(ui, |ui| {
                                for (i, n) in
                                    ["before page", "after page", "at end"].iter().enumerate()
                                {
                                    ui.selectable_value(&mut st.n[3], i as i64, *n);
                                }
                            });
                    });
                    (apply, close) = buttons(ui);
                });
                if apply && has_doc {
                    let d = &mut self.docs[self.active];
                    let cur = d.current_page;
                    let at = match st.n[3] % 3 {
                        0 => cur,
                        1 => cur + 1,
                        _ => d.publ.pages.len(),
                    };
                    ops::insert_pages(d, st.n[1].max(1) as u32, at);
                }
            }
            Dlg::RemovePages => {
                win("Remove Pages").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Remove pages");
                        ui.add(egui::DragValue::new(&mut st.n[0]).range(1..=9999));
                        ui.label("through");
                        ui.add(egui::DragValue::new(&mut st.n[2]).range(1..=9999));
                    });
                    (apply, close) = buttons(ui);
                });
                if apply && has_doc {
                    let d = &mut self.docs[self.active];
                    let a = d
                        .publ
                        .pages
                        .iter()
                        .position(|p| i64::from(p.number) == st.n[0]);
                    let b = d
                        .publ
                        .pages
                        .iter()
                        .position(|p| i64::from(p.number) == st.n[2]);
                    if let (Some(a), Some(b)) = (a, b) {
                        ops::remove_pages(d, a.min(b), a.max(b));
                    }
                }
            }
            Dlg::FillStroke => {
                win("Fill and Stroke").show(ctx, |ui| {
                    let colors: Vec<(ColorId, String)> = self
                        .docs
                        .get(self.active)
                        .map(|d| {
                            d.publ
                                .colors
                                .iter()
                                .map(|c| (c.id, c.name.clone()))
                                .collect()
                        })
                        .unwrap_or_default();
                    let pats = [
                        "None",
                        "Paper",
                        "Solid",
                        "Horizontal lines",
                        "Vertical lines",
                        "Diagonal up",
                        "Diagonal down",
                        "Cross",
                        "Diagonal cross",
                    ];
                    ui.horizontal(|ui| {
                        ui.label("Fill:");
                        egui::ComboBox::from_id_salt("fs_pat")
                            .selected_text(pats[st.pattern as usize % 9])
                            .show_ui(ui, |ui| {
                                for (i, n) in pats.iter().enumerate() {
                                    ui.selectable_value(&mut st.pattern, i as u8, *n);
                                }
                            });
                        ui.label("Color:");
                        let cur = colors
                            .iter()
                            .find(|c| c.0 == ColorId(st.n[1] as u32))
                            .map_or("Black".to_string(), |c| c.1.clone());
                        egui::ComboBox::from_id_salt("fs_col")
                            .selected_text(cur)
                            .show_ui(ui, |ui| {
                                for (id, n) in &colors {
                                    if ui.selectable_label(st.n[1] == i64::from(id.0), n).clicked()
                                    {
                                        st.n[1] = i64::from(id.0);
                                    }
                                }
                            });
                        ui.label("Tint:");
                        ui.add(
                            egui::DragValue::new(&mut st.tint)
                                .range(0.0..=100.0)
                                .suffix("%"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Stroke weight:");
                        ui.add(
                            egui::DragValue::new(&mut st.stroke_w)
                                .speed(0.25)
                                .range(0.0..=200.0)
                                .suffix(" pt"),
                        );
                    });
                    (apply, close) = buttons(ui);
                });
                if apply && has_doc {
                    let d = &mut self.docs[self.active];
                    let (pat, col, tint, w) =
                        (st.pattern, ColorId(st.n[1] as u32), st.tint, st.stroke_w);
                    ops::set_fill_pattern(d, pat);
                    ops::for_selected(d, |i| {
                        if let Some(f) = ops::fill_mut(i) {
                            f.color = col;
                            f.tint = tint;
                        }
                        if let Some(s) = ops::stroke_mut(i) {
                            s.width = w;
                            if w <= 0.0 {
                                s.style = StrokeStyle::None;
                            }
                        }
                    });
                }
            }
            Dlg::AlignObjects => {
                win("Align Objects").show(ctx, |ui| {
                    let mut h = None;
                    let mut v = None;
                    ui.horizontal(|ui| {
                        ui.label("Horizontal:");
                        for (i, n) in ["Left", "Center", "Right"].iter().enumerate() {
                            if ui.button(*n).clicked() {
                                h = Some(i as u8);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Vertical:  ");
                        for (i, n) in ["Top", "Middle", "Bottom"].iter().enumerate() {
                            if ui.button(*n).clicked() {
                                v = Some(i as u8);
                            }
                        }
                    });
                    if (h.is_some() || v.is_some()) && has_doc {
                        ops::align_selection(&mut self.docs[self.active], h, v);
                    }
                    close = ui.button("Close").clicked();
                });
            }
            Dlg::PolygonSettings => {
                win("Polygon Settings").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Number of sides:");
                        ui.add(egui::DragValue::new(&mut st.n[0]).range(3..=100));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Star inset:");
                        ui.add(
                            egui::DragValue::new(&mut st.f[0])
                                .range(0.0..=100.0)
                                .suffix("%"),
                        );
                    });
                    (apply, close) = buttons(ui);
                });
                if apply && has_doc {
                    let d = &mut self.docs[self.active];
                    let (n, inset) = (st.n[0].clamp(3, 100) as u32, st.f[0]);
                    d.polygon_sides = n;
                    ops::for_selected(d, |i| {
                        let b = i.bounds;
                        if let ItemKind::Polygon(p) = &mut i.kind {
                            p.sides = Some(n);
                            p.star_inset_pct = inset;
                            p.points = crate::render::regular_polygon(&b, n, inset);
                        }
                    });
                }
            }
            Dlg::RoundedCorners => {
                win("Rounded Corners").show(ctx, |ui| {
                    ui.label("Corner radius:");
                    ui.horizontal(|ui| {
                        for r in [0.0, 4.0, 8.0, 12.0, 18.0, 24.0] {
                            if ui
                                .selectable_label(st.f[0] == r, format!("{r} pt"))
                                .clicked()
                            {
                                st.f[0] = r;
                            }
                        }
                    });
                    ui.add(
                        egui::DragValue::new(&mut st.f[0])
                            .range(0.0..=200.0)
                            .suffix(" pt"),
                    );
                    (apply, close) = buttons(ui);
                });
                if apply && has_doc {
                    let r = st.f[0];
                    ops::for_selected(&mut self.docs[self.active], |i| {
                        if let ItemKind::Rect(rs) = &mut i.kind {
                            rs.corners = if r > 0.0 {
                                CornerStyle::Rounded(r)
                            } else {
                                CornerStyle::Square
                            };
                        }
                    });
                }
            }
            Dlg::Find => {
                win("Find / Change").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Find what:  ");
                        ui.text_edit_singleline(&mut st.s);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Change to:  ");
                        ui.text_edit_singleline(&mut st.s2);
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Find next").clicked() {
                            apply = true;
                            st.n[3] = 1;
                        }
                        if ui.button("Change").clicked() {
                            apply = true;
                            st.n[3] = 2;
                        }
                        if ui.button("Change all").clicked() {
                            apply = true;
                            st.n[3] = 3;
                        }
                        close = ui.button("Close").clicked();
                    });
                });
                if apply && has_doc {
                    let msg = find_change(&mut self.docs[self.active], &st.s, &st.s2, st.n[3]);
                    self.toast(msg);
                }
            }
            Dlg::DefineColors => {
                win("Define Colors").show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        ui.text_edit_singleline(&mut st.s);
                    });
                    ui.horizontal(|ui| {
                        for (i, l) in ["C", "M", "Y", "K"].iter().enumerate() {
                            ui.label(*l);
                            let mut v = f64::from(st.color[i]) * 100.0;
                            if ui
                                .add(egui::DragValue::new(&mut v).range(0.0..=100.0).suffix("%"))
                                .changed()
                            {
                                st.color[i] = (v / 100.0) as f32;
                            }
                        }
                    });
                    (apply, close) = buttons(ui);
                });
                if apply && has_doc {
                    let c = st.color;
                    let name = if st.s.trim().is_empty() {
                        "New color".to_string()
                    } else {
                        st.s.clone()
                    };
                    self.docs[self.active].edit(|p| {
                        p.add_color(Color {
                            id: ColorId(0),
                            name,
                            kind: ColorKind::Process,
                            value: ColorValue::Cmyk {
                                c: c[0].into(),
                                m: c[1].into(),
                                y: c[2].into(),
                                k: c[3].into(),
                            },
                            overprint: false,
                            library: None,
                        });
                    });
                }
            }
            Dlg::About => {
                win("About Puta").show(ctx, |ui| {
                    ui.heading("Puta — ಪುಟ");
                    ui.label("A PageMaker-style typesetting application.");
                    ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                    close = ui.button("OK").clicked();
                });
            }
            Dlg::Shortcuts => {
                win("Keyboard Shortcuts").resizable(true).show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .show(ui, |ui| {
                            egui::Grid::new("sc").striped(true).show(ui, |ui| {
                                for t in Tool::ALL {
                                    if let Some(s) = t.shortcut_text() {
                                        ui.label(t.name());
                                        ui.monospace(s);
                                        ui.end_row();
                                    }
                                }
                                for c in all_shortcut_cmds() {
                                    if let Some(s) = shortcut(&c) {
                                        ui.label(format!("{c:?}"));
                                        ui.monospace(ctx.format_shortcut(&s));
                                        ui.end_row();
                                    }
                                }
                            });
                        });
                    close = ui.button("Close").clicked();
                });
            }
        }
        if !close {
            self.dlg = Some(st);
        }
    }
}

fn ui_ctx(ctx: &Context) -> &Context {
    ctx
}

/// Find / change across all stories; returns a status message.
fn find_change(doc: &mut Doc, find: &str, repl: &str, mode: i64) -> String {
    if find.is_empty() {
        return "Enter text to find.".into();
    }
    let mut hits: Vec<(StoryId, usize)> = Vec::new();
    for s in &doc.publ.stories {
        for (i, _) in s.text.match_indices(find) {
            hits.push((s.id, i));
        }
    }
    if hits.is_empty() {
        return format!("Not found: {find}");
    }
    let cur = doc.caret;
    let next = |from: Option<Caret>| -> (StoryId, usize) {
        match from {
            Some(c) => hits
                .iter()
                .copied()
                .find(|h| {
                    (h.0, h.1) > (c.story, c.range().end.saturating_sub(1))
                        || (h.0 == c.story && h.1 >= c.range().end)
                })
                .unwrap_or(hits[0]),
            None => hits[0],
        }
    };
    let place = |doc: &mut Doc, (story, off): (StoryId, usize)| {
        let blocks = doc.publ.story_blocks(story);
        if let Some(b) = blocks.first().copied().or_else(|| {
            doc.publ
                .pages
                .iter()
                .flat_map(|p| p.items.iter())
                .find(|i| i.text_block().is_some_and(|t| t.story == story))
                .map(|i| i.id)
        }) {
            doc.caret = Some(Caret {
                item: b,
                story,
                pos: off + find.len(),
                anchor: off,
            });
            doc.selection = vec![b];
        }
    };
    match mode {
        1 => {
            let h = next(cur);
            place(doc, h);
            format!("Found {} match(es).", hits.len())
        }
        2 => {
            if let Some(c) = cur.filter(|c| {
                doc.publ
                    .story(c.story)
                    .is_some_and(|s| s.text.get(c.range()) == Some(find))
            }) {
                crate::canvas::replace_selection(doc, repl);
                let _ = c;
            }
            let h = next(doc.caret);
            place(doc, h);
            "Changed.".into()
        }
        _ => {
            let n = hits.len();
            doc.edit(|p| {
                for s in &mut p.stories {
                    let offs: Vec<usize> = s.text.match_indices(find).map(|m| m.0).collect();
                    for o in offs.into_iter().rev() {
                        let _ = s.delete(o..o + find.len());
                        let _ = s.insert_text(o, repl);
                    }
                }
            });
            format!("Changed {n} occurrence(s).")
        }
    }
}

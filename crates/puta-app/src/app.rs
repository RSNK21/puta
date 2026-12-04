//! Application shell: menus, tabs, start screen, command dispatch, palettes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use egui::{
    Align2, Color32, Context, Key, KeyboardShortcut, Modifiers, RichText, TextureHandle, Ui, Vec2,
};
use puta_core::document::*;
use puta_core::page_sizes;
use puta_core::units::Unit;
use puta_core::Publication;
use puta_text::flow::{flow_story, ColumnBox, VerticalAlign};
use puta_text::input::{FontMap, LayoutContext, Paragraph};

use crate::canvas;
use crate::commands::*;
use crate::dialogs::{setup_form, DlgState};
use crate::engine::{raster_block, TextEngine};
use crate::io;
use crate::ops::{self, Clip, PageSpec};
use crate::panels::{self, CtlMode};
use crate::place;
use crate::pm::dialogs::{Pm, PmDlg};
use crate::shot::Shot;
use crate::state::*;
use crate::story_editor;

pub struct StartForm {
    pub search: String,
    pub setup: PageSetup,
    pub pages: u32,
}

impl Default for StartForm {
    fn default() -> Self {
        Self {
            search: String::new(),
            setup: PageSetup::default(),
            pages: 1,
        }
    }
}

pub struct Palettes {
    pub toolbar: bool,
    pub indic_bar: bool,
    pub tools: bool,
    pub control: bool,
    pub colors: bool,
    pub styles: bool,
    pub layers: bool,
    pub masters: bool,
    pub hyperlinks: bool,
}

pub struct PutaApp {
    pub docs: Vec<Doc>,
    pub active: usize,
    pub next_id: u64,
    pub engine: TextEngine,
    pub form: StartForm,
    pub show_new: bool,
    pub closed: Vec<(Option<PathBuf>, Publication)>,
    pub recent: Vec<PathBuf>,
    pub clip: Clip,
    pub toasts: Vec<(String, Instant)>,
    pub dlg: Option<DlgState>,
    pub pal: Palettes,
    pub ctl_mode: CtlMode,
    pub pending: Vec<Cmd>,
    pub menu_defs: Rc<Vec<(&'static str, Vec<Entry>)>>,
    pub shortcuts: Vec<(Cmd, KeyboardShortcut)>,
    pub shot: Option<Shot>,
    pub confirm_close: Option<usize>,
    pub shaped: HashMap<String, (TextureHandle, Vec2)>,
    pub place_form: Option<crate::pm::engine::Form>,
    pub pm: Vec<PmDlg>,
    pub pm_pdf_general: Option<crate::pm::engine::Form>,
    pub font_report: Option<io::OpenReport>,
    last_title: String,
}

/// A menu label with its access key underlined (`&File` → File with F underlined)
/// and room for a check mark.
pub fn menu_text(label: &str, checked: Option<bool>, enabled: bool) -> egui::WidgetText {
    use egui::text::{LayoutJob, TextFormat};
    let color = if enabled {
        Color32::BLACK
    } else {
        Color32::from_gray(0x80)
    };
    let font = egui::FontId::proportional(13.0);
    let plain = TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    let under = TextFormat {
        underline: egui::Stroke::new(1.0, color),
        ..plain.clone()
    };
    let mut job = LayoutJob::default();
    match checked {
        Some(true) => job.append("✓  ", 0.0, plain.clone()),
        Some(false) => job.append("    ", 0.0, plain.clone()),
        None => {}
    }
    let mut chars = label.chars().peekable();
    let mut buf = String::new();
    let mut done = false;
    while let Some(c) = chars.next() {
        if c == '&' && !done {
            if let Some(n) = chars.next() {
                if !buf.is_empty() {
                    job.append(&std::mem::take(&mut buf), 0.0, plain.clone());
                }
                job.append(&n.to_string(), 0.0, under.clone());
                done = true;
            }
            continue;
        }
        buf.push(c);
    }
    if !buf.is_empty() {
        job.append(&buf, 0.0, plain);
    }
    job.into()
}

fn recent_file() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("puta").join("recent.txt"))
}

impl PutaApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::apply(&cc.egui_ctx);
        egui_material_icons::initialize(&cc.egui_ctx);
        let mut shortcuts: Vec<(Cmd, KeyboardShortcut)> = Vec::new();
        for c in all_shortcut_cmds() {
            if let Some(s) = shortcut(&c) {
                if !shortcuts.iter().any(|(_, o)| *o == s) {
                    shortcuts.push((c, s));
                }
            }
        }
        for t in Tool::ALL {
            if let Some((m, k)) = t.keys() {
                shortcuts.push((Cmd::Tool(t), KeyboardShortcut::new(m, k)));
            }
        }
        let weight = |m: &Modifiers| {
            usize::from(m.ctrl || m.command) + usize::from(m.shift) + usize::from(m.alt)
        };
        shortcuts.sort_by_key(|(_, s)| std::cmp::Reverse(weight(&s.modifiers)));
        let recent = recent_file()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| {
                t.lines()
                    .map(PathBuf::from)
                    .filter(|p| p.exists())
                    .take(10)
                    .collect()
            })
            .unwrap_or_default();
        Self {
            docs: Vec::new(),
            active: 0,
            next_id: 1,
            engine: TextEngine::new(),
            form: StartForm::default(),
            show_new: false,
            closed: Vec::new(),
            recent,
            clip: Vec::new(),
            toasts: Vec::new(),
            dlg: None,
            pal: Palettes {
                toolbar: true,
                indic_bar: true,
                tools: true,
                control: true,
                colors: false,
                styles: false,
                layers: false,
                masters: false,
                hyperlinks: false,
            },
            ctl_mode: CtlMode::Object,
            pending: Vec::new(),
            menu_defs: Rc::new(menus()),
            shortcuts,
            shot: Shot::from_env(),
            confirm_close: None,
            shaped: HashMap::new(),
            place_form: None,
            pm: Vec::new(),
            pm_pdf_general: None,
            font_report: None,
            last_title: String::new(),
        }
    }

    pub fn toast(&mut self, s: impl Into<String>) {
        self.toasts.push((s.into(), Instant::now()));
    }

    pub fn doc(&self) -> Option<&Doc> {
        self.docs.get(self.active)
    }

    pub fn add_doc(&mut self, publ: Publication, path: Option<PathBuf>) {
        if let Some(p) = &path {
            self.remember(p);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.docs.push(Doc::new(id, publ, path));
        self.active = self.docs.len() - 1;
        self.show_new = false;
    }

    fn remember(&mut self, p: &Path) {
        self.recent.retain(|x| x != p);
        self.recent.insert(0, p.to_path_buf());
        self.recent.truncate(10);
        if let Some(f) = recent_file() {
            if let Some(dir) = f.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let text: Vec<String> = self
                .recent
                .iter()
                .map(|p| p.display().to_string())
                .collect();
            let _ = std::fs::write(f, text.join("\n"));
        }
    }

    pub fn open_path(&mut self, path: PathBuf) {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        if ext == "puta" {
            match Publication::load(&path) {
                Ok(p) => self.add_doc(p, Some(path)),
                Err(e) => self.toast(format!("Could not open: {e}")),
            }
        } else {
            // PageMaker converts publications from other versions and
            // applications and opens them as untitled copies.
            match io::open_foreign(&path, &self.engine.fonts) {
                Ok((p, report)) => {
                    self.remember(&path);
                    self.add_doc(p, None);
                    if let Some(d) = self.docs.last_mut() {
                        d.dirty = true;
                    }
                    self.show_open_report(report);
                }
                Err(e) => self.toast(e),
            }
        }
    }

    fn save_as(&mut self) {
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        let start = d.path.clone();
        let mut dlg = rfd::FileDialog::new().add_filter("Puta publication", &["puta"]);
        if let Some(n) = start.as_ref().and_then(|p| p.file_name()) {
            dlg = dlg.set_file_name(n.to_string_lossy());
        } else {
            // A converted PageMaker or InDesign file offers its own name.
            dlg = dlg.set_file_name(format!("{}.puta", place::doc_stem(d)));
        }
        if let Some(mut p) = dlg.save_file() {
            if p.extension().is_none() {
                p.set_extension("puta");
            }
            self.save_to(p);
        }
    }

    fn save_to(&mut self, path: PathBuf) {
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        match d.publ.save(&path) {
            Ok(()) => {
                d.path = Some(path.clone());
                d.dirty = false;
                self.remember(&path);
                self.toast(format!("Saved {}", path.display()));
            }
            Err(e) => self.toast(format!("Save failed: {e}")),
        }
    }

    fn save(&mut self) {
        match self.doc().map(|d| d.path.clone()) {
            Some(Some(p)) => self.save_to(p),
            Some(None) => self.save_as(),
            None => {}
        }
    }

    fn close_doc(&mut self, i: usize) {
        if i >= self.docs.len() {
            return;
        }
        let d = self.docs.remove(i);
        self.closed.push((d.path, d.publ));
        self.active = self.active.min(self.docs.len().saturating_sub(1));
    }

    // ---- state queries for menus ------------------------------------------------------

    fn checked(&self, c: &Cmd) -> Option<bool> {
        let d = self.doc();
        Some(match c {
            Cmd::DisplayMaster => d?.display_master_items,
            Cmd::DisplayNonPrinting => d?.display_nonprinting,
            Cmd::Rulers => d?.show_rulers,
            Cmd::SnapRulers => d?.snap_rulers,
            Cmd::ZeroLock => d?.zero_lock,
            Cmd::Guides => d?.show_guides,
            Cmd::SnapGuides => d?.snap_guides,
            Cmd::LockGuides => d?.lock_guides,
            Cmd::ScrollBars => d?.show_scrollbars,
            Cmd::Autoflow => d?.publ.prefs.autoflow,
            Cmd::EditStory => d?.story_editor.is_some(),
            Cmd::Palette(p) => match p {
                Pal::Tools => self.pal.tools,
                Pal::Control => self.pal.control,
                Pal::Colors => self.pal.colors,
                Pal::Styles => self.pal.styles,
                Pal::Layers => self.pal.layers,
                Pal::Toolbar => self.pal.toolbar,
                Pal::IndicBar => self.pal.indic_bar,
                Pal::Masters => self.pal.masters,
                Pal::Hyperlinks => self.pal.hyperlinks,
            },
            Cmd::NonPrinting => d?.selected_items().first().is_some_and(|i| i.non_printing),
            Cmd::Style(s) => {
                let f = ops::current_char(d?);
                match s {
                    StyleCmd::Bold => f.bold,
                    StyleCmd::Italic => f.italic,
                    StyleCmd::Underline => f.underline,
                    StyleCmd::Strike => f.strikethrough,
                    StyleCmd::Reverse => f.reverse,
                    StyleCmd::AllCaps => f.case == Case::AllCaps,
                    StyleCmd::Superscript => f.position == Position::Superscript,
                    StyleCmd::Subscript => f.position == Position::Subscript,
                    StyleCmd::Normal => return None,
                }
            }
            Cmd::SetAlign(a) => ops::current_para(d?).alignment == *a,
            Cmd::Tool(t) => d?.tool == *t,
            _ => return None,
        })
    }

    fn enabled(&self, c: &Cmd) -> bool {
        let has = !self.docs.is_empty();
        match c {
            Cmd::New
            | Cmd::Open
            | Cmd::OpenRecent(_)
            | Cmd::ClearRecent
            | Cmd::Exit
            | Cmd::Stub(_)
            | Cmd::Palette(_) => true,
            Cmd::Dialog(Dlg::About | Dlg::Shortcuts | Dlg::Preferences) => true,
            Cmd::ReopenClosed => !self.closed.is_empty(),
            Cmd::InsertText(_) => self.doc().is_some_and(|d| d.caret.is_some()),
            Cmd::Undo => self.doc().is_some_and(|d| !d.undo.is_empty()),
            Cmd::Redo => self.doc().is_some_and(|d| !d.redo.is_empty()),
            Cmd::Paste => has && !self.clip.is_empty(),
            Cmd::Cut
            | Cmd::Copy
            | Cmd::Clear
            | Cmd::Group
            | Cmd::Lock
            | Cmd::Unlock
            | Cmd::Arrange(_)
            | Cmd::RemoveTransform
            | Cmd::NonPrinting
            | Cmd::FillPattern(_)
            | Cmd::StrokeWidth(_) => self.doc().is_some_and(|d| !d.selection.is_empty()),
            Cmd::Ungroup => self.doc().is_some_and(|d| {
                d.selected_items()
                    .iter()
                    .any(|i| matches!(i.kind, ItemKind::Group(_)))
            }),
            Cmd::SetFont(_)
            | Cmd::SizeStep(_)
            | Cmd::IndentStep(_)
            | Cmd::Translit(_)
            | Cmd::SetWidth(_)
            | Cmd::SetSize(_)
            | Cmd::SetLeading(_)
            | Cmd::Style(_)
            | Cmd::SetTracking(_)
            | Cmd::SetAlign(_)
            | Cmd::SetParaStyle(_) => self.doc().is_some_and(|d| ops::target_range(d).is_some()),
            _ => has,
        }
    }

    // ---- command dispatch ---------------------------------------------------------------

    pub fn run(&mut self, ctx: &Context, cmd: Cmd) {
        let a = self.active;
        match cmd {
            Cmd::New => self.show_new = true,
            Cmd::Open => {
                let mut all = vec!["puta"];
                all.extend_from_slice(io::OPEN_EXTS);
                if let Some(p) = rfd::FileDialog::new()
                    .set_title("Open publication")
                    .add_filter("All publications and templates", &all)
                    .add_filter("Puta", &["puta"])
                    .add_filter(
                        "PageMaker 4–7",
                        &[
                            "pmd", "pm7", "p65", "t65", "pmt", "pm6", "pt6", "pm5", "pt5", "pm4",
                            "pt4",
                        ],
                    )
                    .add_filter("InDesign", &["idml", "indd", "indt", "inx"])
                    .pick_file()
                {
                    self.open_path(p);
                }
            }
            Cmd::OpenRecent(i) => {
                if let Some(p) = self.recent.get(i).cloned() {
                    self.open_path(p);
                }
            }
            Cmd::ClearRecent => self.recent.clear(),
            Cmd::Close => {
                if self.doc().is_some_and(|d| d.dirty) {
                    self.confirm_close = Some(a);
                } else {
                    self.close_doc(a);
                }
            }
            Cmd::Save => self.save(),
            Cmd::SaveAs => self.save_as(),
            Cmd::Revert => {
                if let Some(Some(p)) = self.doc().map(|d| d.path.clone()) {
                    match Publication::load(&p) {
                        Ok(publ) => {
                            let d = &mut self.docs[a];
                            d.publ = publ;
                            d.undo.clear();
                            d.redo.clear();
                            d.selection.clear();
                            d.caret = None;
                            d.dirty = false;
                            d.touch();
                            d.dirty = false;
                            self.toast("Reverted to last saved version");
                        }
                        Err(e) => self.toast(format!("Revert failed: {e}")),
                    }
                } else {
                    self.toast("Nothing to revert: the publication has not been saved");
                }
            }
            Cmd::Place => self.open_place(),
            Cmd::Acquire => self.toast(
                "No TWAIN scanner source is available. Scan to a file, then use File ▸ Place.",
            ),
            Cmd::ExportPdf => self.pm_open(Pm::Pdf),
            Cmd::PmDialog(w) => self.pm_open(w),
            Cmd::ExportHtml | Cmd::ExportIdml => {
                let (ext, label) = match cmd {
                    Cmd::ExportHtml => ("html", "HTML"),
                    _ => ("idml", "InDesign Markup (IDML)"),
                };
                let Some(d) = self.docs.get(a) else { return };
                let name = format!("{}.{ext}", place::doc_stem(d));
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter(label, &[ext])
                    .set_file_name(name)
                    .save_file()
                {
                    let p = place::with_ext(p, ext);
                    let r = match cmd {
                        Cmd::ExportHtml => io::export_html(&d.publ, &p),
                        _ => io::export_idml(&d.publ, &p),
                    };
                    match r {
                        Ok(()) => self.toast(format!("Exported {}", p.display())),
                        Err(e) => self.toast(format!("Export failed: {e}")),
                    }
                }
            }
            Cmd::ExportText => {
                let Some(d) = self.docs.get(a) else { return };
                // With an insertion point or a selected text block, the story; else everything.
                let story = d.caret.map(|c| c.story).or_else(|| {
                    d.selection
                        .first()
                        .and_then(|i| d.publ.find_item(*i))
                        .and_then(|i| i.text_block())
                        .map(|t| t.story)
                });
                let name = format!("{}.txt", place::doc_stem(d));
                if let Some(p) = rfd::FileDialog::new()
                    .set_title(if story.is_some() {
                        "Export story"
                    } else {
                        "Export publication text"
                    })
                    .add_filter("Text only", &["txt"])
                    .add_filter("PageMaker tagged text", &["tag"])
                    .set_file_name(name)
                    .save_file()
                {
                    let p = place::with_ext(p, "txt");
                    let tagged = io::ext_of(&p) == "tag";
                    match io::export_text(&d.publ, story, tagged, &p) {
                        Ok(()) => self.toast(format!("Exported {}", p.display())),
                        Err(e) => self.toast(format!("Export failed: {e}")),
                    }
                }
            }
            Cmd::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::Stub(n) => self.toast(format!("{}: not yet wired", n.trim_end_matches('…'))),
            Cmd::Dialog(k) => match k {
                Dlg::DocSetup => self.pm_open(Pm::DocSetup),
                Dlg::Character => self.pm_open(Pm::Character),
                Dlg::Paragraph => self.pm_open(Pm::Paragraph),
                Dlg::Hyphenation => self.pm_open(Pm::Hyphenation),
                Dlg::ColumnGuides => self.pm_open(Pm::ColumnGuides),
                Dlg::InsertPages => self.pm_open(Pm::InsertPages),
                Dlg::RemovePages => self.pm_open(Pm::RemovePages),
                Dlg::GoToPage => self.pm_open(Pm::GoToPage),
                Dlg::RoundedCorners => self.pm_open(Pm::RoundedCorners),
                Dlg::PolygonSettings => self.pm_open(Pm::Polygon),
                Dlg::FillStroke => self.pm_open(Pm::FillStroke),
                k => self.open_dialog(k),
            },
            Cmd::Palette(p) => {
                let flag = match p {
                    Pal::Tools => &mut self.pal.tools,
                    Pal::Control => &mut self.pal.control,
                    Pal::Colors => &mut self.pal.colors,
                    Pal::Styles => &mut self.pal.styles,
                    Pal::Layers => &mut self.pal.layers,
                    Pal::Toolbar => &mut self.pal.toolbar,
                    Pal::IndicBar => &mut self.pal.indic_bar,
                    Pal::Masters => &mut self.pal.masters,
                    Pal::Hyperlinks => &mut self.pal.hyperlinks,
                };
                *flag = !*flag;
            }
            Cmd::ActivateDoc(i) => {
                if i < self.docs.len() {
                    self.active = i;
                    self.show_new = false;
                }
            }
            Cmd::NextDoc => {
                if !self.docs.is_empty() {
                    self.active = (self.active + 1) % self.docs.len();
                }
            }
            Cmd::PrevDoc => {
                if !self.docs.is_empty() {
                    self.active = (self.active + self.docs.len() - 1) % self.docs.len();
                }
            }
            Cmd::ReopenClosed => {
                if let Some((path, publ)) = self.closed.pop() {
                    self.add_doc(publ, path);
                }
            }
            other => self.run_doc_cmd(ctx, other),
        }
    }

    fn run_doc_cmd(&mut self, ctx: &Context, cmd: Cmd) {
        let a = self.active;
        let Some(d) = self.docs.get_mut(a) else {
            return;
        };
        let mut toast: Option<String> = None;
        match cmd {
            Cmd::Undo => d.undo(),
            Cmd::Redo => d.redo(),
            Cmd::Copy => {
                self.clip = ops::copy_selection(d);
                toast = Some(format!("{} object(s) copied", self.clip.len()));
            }
            Cmd::Cut => {
                self.clip = ops::copy_selection(d);
                d.delete_selection();
            }
            Cmd::Paste => ops::paste(d, &self.clip),
            Cmd::Clear => d.delete_selection(),
            Cmd::SelectAll => {
                if let Some(c) = d.caret {
                    let len = d.publ.story(c.story).map_or(0, |s| s.text.len());
                    d.caret = Some(Caret {
                        pos: len,
                        anchor: 0,
                        ..c
                    });
                } else {
                    ops::select_all(d);
                }
            }
            Cmd::DeselectAll => {
                d.selection.clear();
                d.caret = None;
            }
            Cmd::EditStory => {
                if d.story_editor.is_some() {
                    d.story_editor = None;
                } else if let Some(s) = d.story_of_selection() {
                    d.story_editor = Some(s);
                } else {
                    toast = Some("Select a text block first".into());
                }
            }
            Cmd::GoBack => {
                if d.page_history_pos > 0 {
                    d.page_history_pos -= 1;
                    let p = d.page_history[d.page_history_pos];
                    d.goto_page(p, false);
                }
            }
            Cmd::GoForward => {
                if d.page_history_pos + 1 < d.page_history.len() {
                    d.page_history_pos += 1;
                    let p = d.page_history[d.page_history_pos];
                    d.goto_page(p, false);
                }
            }
            Cmd::NextPage => d.goto_page(d.current_page + 1, true),
            Cmd::PrevPage => d.goto_page(d.current_page.saturating_sub(1), true),
            Cmd::Autoflow => d.publ.prefs.autoflow = !d.publ.prefs.autoflow,
            Cmd::SetFont(f) => ops::set_font(d, &f),
            Cmd::SetSize(s) => ops::apply_char(
                d,
                CharAttrs {
                    size: Some(s),
                    ..Default::default()
                },
            ),
            Cmd::SetLeading(l) => ops::apply_char(
                d,
                CharAttrs {
                    leading: Some(l.map_or(Leading::Auto, Leading::Fixed)),
                    ..Default::default()
                },
            ),
            Cmd::SizeStep(dir) => {
                let cur = ops::current_char(d).size;
                let next = if dir > 0 {
                    SIZES
                        .iter()
                        .copied()
                        .find(|s| *s > cur + 0.01)
                        .unwrap_or(cur + 12.0)
                } else {
                    SIZES
                        .iter()
                        .rev()
                        .copied()
                        .find(|s| *s < cur - 0.01)
                        .unwrap_or((cur - 1.0).max(4.0))
                };
                ops::apply_char(
                    d,
                    CharAttrs {
                        size: Some(next),
                        ..Default::default()
                    },
                );
            }
            Cmd::IndentStep(dir) => {
                let cur = ops::current_para(d).left_indent;
                let v = (cur + f64::from(dir) * 18.0).max(0.0);
                ops::apply_para(
                    d,
                    ParaAttrs {
                        left_indent: Some(v),
                        ..Default::default()
                    },
                );
            }
            Cmd::Translit(to) => {
                if let Err(e) = ops::transliterate_selection(d, to) {
                    toast = Some(e);
                }
            }
            Cmd::InsertText(t) => {
                if d.caret.is_some() {
                    canvas::replace_selection(d, t);
                    d.typing = false;
                } else {
                    toast = Some("Click an insertion point with the text tool first.".into());
                }
            }
            Cmd::SetWidth(w) => ops::apply_char(
                d,
                CharAttrs {
                    horizontal_scale: Some(w),
                    ..Default::default()
                },
            ),
            Cmd::Style(s) => ops::apply_style_cmd(d, s),
            Cmd::SetTracking(t) => ops::apply_char(
                d,
                CharAttrs {
                    tracking: Some(t),
                    ..Default::default()
                },
            ),
            Cmd::SetAlign(al) => ops::apply_para(
                d,
                ParaAttrs {
                    alignment: Some(al),
                    ..Default::default()
                },
            ),
            Cmd::SetParaStyle(s) => ops::apply_para_style(d, s.map(StyleId)),
            Cmd::FillPattern(n) => ops::set_fill_pattern(d, n),
            Cmd::StrokeWidth(w) => ops::set_stroke_width(d, w),
            Cmd::Arrange(h) => ops::arrange(d, &h),
            Cmd::Group => {
                if !ops::group(d) {
                    toast = Some("Select two or more objects to group".into());
                }
            }
            Cmd::Ungroup => ops::ungroup(d),
            Cmd::Lock => ops::set_lock(d, true),
            Cmd::Unlock => ops::set_lock(d, false),
            Cmd::NonPrinting => {
                let on = !d.selected_items().first().is_some_and(|i| i.non_printing);
                ops::for_selected(d, |i| i.non_printing = on);
            }
            Cmd::RemoveTransform => ops::for_selected(d, |i| i.transform = Transform::default()),
            Cmd::DisplayMaster => d.display_master_items = !d.display_master_items,
            Cmd::DisplayNonPrinting => d.display_nonprinting = !d.display_nonprinting,
            Cmd::ZoomIn => {
                let c = d.canvas_size / 2.0;
                d.zoom_about(crate::view::next_zoom(d.zoom, true), c);
            }
            Cmd::ZoomOut => {
                let c = d.canvas_size / 2.0;
                d.zoom_about(crate::view::next_zoom(d.zoom, false), c);
            }
            Cmd::ZoomPct(p) => {
                let c = d.canvas_size / 2.0;
                d.zoom_about(p as f32 / 100.0, c);
            }
            Cmd::FitWindow => d.fit(FitMode::Window),
            Cmd::Pasteboard => d.fit(FitMode::Pasteboard),
            Cmd::Rulers => d.show_rulers = !d.show_rulers,
            Cmd::SnapRulers => d.snap_rulers = !d.snap_rulers,
            Cmd::ZeroLock => d.zero_lock = !d.zero_lock,
            Cmd::Guides => d.show_guides = !d.show_guides,
            Cmd::SnapGuides => d.snap_guides = !d.snap_guides,
            Cmd::LockGuides => d.lock_guides = !d.lock_guides,
            Cmd::ScrollBars => d.show_scrollbars = !d.show_scrollbars,
            Cmd::ClearGuides => d.edit(|p| {
                for t in all_targets(p) {
                    if let Some(g) = guides_of_mut(p, t) {
                        g.clear();
                    }
                }
            }),
            Cmd::GuidesToBack => d.show_guides = true,
            Cmd::Tool(t) => {
                d.tool = t;
                d.threading = None;
                d.loaded = None;
                if t != Tool::Text {
                    d.caret = None;
                }
            }
            _ => {}
        }
        if let Some(t) = toast {
            self.toast(t);
        }
        let _ = ctx;
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        let wants = ctx.egui_wants_keyboard_input();
        let mut fired = Vec::new();
        ctx.input_mut(|i| {
            for (c, s) in &self.shortcuts {
                let text_cmd = matches!(
                    c,
                    Cmd::Cut | Cmd::Copy | Cmd::Paste | Cmd::SelectAll | Cmd::Undo | Cmd::Redo
                );
                if wants && text_cmd {
                    continue;
                }
                if i.consume_shortcut(s) {
                    fired.push(c.clone());
                }
            }
            // egui-winit turns Ctrl+C/X/V into dedicated events.
            if !wants {
                let mut keep = Vec::new();
                for ev in i.events.drain(..) {
                    match ev {
                        egui::Event::Copy => fired.push(Cmd::Copy),
                        egui::Event::Cut => fired.push(Cmd::Cut),
                        egui::Event::Paste(_)
                            if self
                                .docs
                                .get(self.active)
                                .is_some_and(|d| d.caret.is_none()) =>
                        {
                            fired.push(Cmd::Paste)
                        }
                        other => keep.push(other),
                    }
                }
                i.events = keep;
            }
        });
        if !wants {
            let del = ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace));
            if del
                && self
                    .docs
                    .get(self.active)
                    .is_some_and(|d| d.caret.is_none() && !d.selection.is_empty())
            {
                fired.push(Cmd::Clear);
            }
        }
        self.pending.extend(fired);
    }

    // ---- UI ---------------------------------------------------------------------------------

    fn render_entries(&mut self, ui: &mut Ui, entries: &[Entry]) {
        for e in entries {
            match e {
                Entry::Sep => {
                    ui.separator();
                }
                Entry::Item(label, cmd) => {
                    let enabled = self.enabled(cmd);
                    let checked = self.checked(cmd);
                    // PageMaker flips "Show X" to "Hide X" instead of a check mark.
                    let (label, checked) = match (label.strip_prefix("Show "), checked) {
                        (Some(rest), Some(true)) => (format!("Hide {rest}"), None),
                        (Some(_), Some(false)) => (label.to_string(), None),
                        _ => (label.to_string(), checked),
                    };
                    let mut b = egui::Button::new(menu_text(&label, checked, enabled));
                    if let Some(s) = shortcut(cmd).or_else(|| match cmd {
                        Cmd::Tool(t) => t.keys().map(|(m, k)| KeyboardShortcut::new(m, k)),
                        _ => None,
                    }) {
                        b = b.shortcut_text(ui.ctx().format_shortcut(&s));
                    }
                    if ui.add_enabled(enabled, b).clicked() {
                        self.pending.push(cmd.clone());
                        ui.close();
                    }
                }
                Entry::Sub(label, v) => {
                    ui.menu_button(menu_text(label, None, true), |ui| {
                        ui.set_min_width(170.0);
                        self.render_entries(ui, v)
                    });
                }
                Entry::Dyn(k) => self.render_dyn(ui, *k),
            }
        }
    }

    fn render_dyn(&mut self, ui: &mut Ui, k: Dyn) {
        match k {
            Dyn::Recent => {
                if self.recent.is_empty() {
                    ui.add_enabled(false, egui::Button::new("(none)"));
                }
                for (i, p) in self.recent.clone().iter().enumerate() {
                    let name = p.file_name().map_or_else(
                        || p.display().to_string(),
                        |n| n.to_string_lossy().into_owned(),
                    );
                    if ui
                        .button(format!("{} {}", i + 1, name))
                        .on_hover_text(p.display().to_string())
                        .clicked()
                    {
                        self.pending.push(Cmd::OpenRecent(i));
                        ui.close();
                    }
                }
                if !self.recent.is_empty() {
                    ui.separator();
                    if ui.button("Clear list").clicked() {
                        self.pending.push(Cmd::ClearRecent);
                        ui.close();
                    }
                }
            }
            Dyn::Fonts => {
                let cur = self
                    .doc()
                    .map(|d| ops::font_family(&d.publ, &ops::current_char(d)));
                let enabled = self.enabled(&Cmd::SetFont(String::new()));
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for f in self.engine.families() {
                            let on = cur.as_deref() == Some(f.as_str());
                            if ui
                                .add_enabled(
                                    enabled,
                                    egui::Button::new(format!(
                                        "{}{}",
                                        if on { "✓ " } else { "   " },
                                        f
                                    )),
                                )
                                .clicked()
                            {
                                self.pending.push(Cmd::SetFont(f));
                                ui.close();
                            }
                        }
                    });
            }
            Dyn::ParaStyles => {
                let enabled = self.enabled(&Cmd::SetParaStyle(None));
                if ui
                    .add_enabled(enabled, egui::Button::new("No style"))
                    .clicked()
                {
                    self.pending.push(Cmd::SetParaStyle(None));
                    ui.close();
                }
                let styles: Vec<(StyleId, String)> = self
                    .doc()
                    .map(|d| {
                        d.publ
                            .para_styles
                            .iter()
                            .map(|s| (s.id, s.name.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                for (id, n) in styles {
                    if ui.add_enabled(enabled, egui::Button::new(n)).clicked() {
                        self.pending.push(Cmd::SetParaStyle(Some(id.0)));
                        ui.close();
                    }
                }
            }
            Dyn::Windows => {
                if self.docs.is_empty() {
                    ui.add_enabled(false, egui::Button::new("(no publications open)"));
                }
                let titles: Vec<String> = self.docs.iter().map(Doc::title).collect();
                for (i, t) in titles.into_iter().enumerate() {
                    let on = i == self.active;
                    if ui
                        .button(format!("{}{} {}", if on { "✓ " } else { "   " }, i + 1, t))
                        .clicked()
                    {
                        self.pending.push(Cmd::ActivateDoc(i));
                        ui.close();
                    }
                }
            }
        }
    }

    fn menu_bar(&mut self, ui: &mut Ui) {
        let defs = self.menu_defs.clone();
        egui::MenuBar::new().ui(ui, |ui| {
            for (name, entries) in defs.iter() {
                ui.menu_button(menu_text(name, None, true), |ui| {
                    ui.set_min_width(210.0);
                    self.render_entries(ui, entries);
                });
            }
        });
    }

    fn tabs(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let titles: Vec<String> = self.docs.iter().map(Doc::title).collect();
            let mut close = None;
            for (i, t) in titles.iter().enumerate() {
                if ui
                    .selectable_label(i == self.active && !self.show_new, t)
                    .clicked()
                {
                    self.active = i;
                    self.show_new = false;
                }
                if ui.small_button("×").on_hover_text("Close").clicked() {
                    close = Some(i);
                }
                ui.add_space(6.0);
            }
            if let Some(i) = close {
                self.active = i;
                self.pending.push(Cmd::Close);
            }
            if ui
                .small_button("+")
                .on_hover_text("New publication")
                .clicked()
            {
                self.show_new = true;
            }
        });
    }

    /// A text shaped by puta-text and shown as an image (correct Indic conjuncts).
    pub fn shaped_label(&mut self, ctx: &Context, ui: &mut Ui, text: &str, size: f64) {
        let key = format!("{size}|{text}");
        if !self.shaped.contains_key(&key) {
            let map = FontMap::from_publication(&Publication::default());
            let lc = LayoutContext::new(&self.engine.fonts, &map);
            let cf = CharFormat {
                size,
                ..CharFormat::default()
            };
            let para = Paragraph::new(0, text, ParaFormat::default(), cf);
            let boxes = [ColumnBox {
                x: 0.0,
                y: 0.0,
                width: 900.0,
                height: 1.0e5,
            }];
            if let Ok(flow) = flow_story(&lc, &[para], &boxes, 0, VerticalAlign::Top) {
                let w = flow
                    .lines
                    .iter()
                    .map(|l| l.line.width + l.line.x)
                    .fold(10.0, f64::max)
                    .ceil();
                let h = flow
                    .lines
                    .last()
                    .map_or(size, |l| l.top + l.line.leading)
                    .ceil();
                if let Some(img) = raster_block(
                    &self.engine,
                    &Publication::default(),
                    (w, h),
                    &flow,
                    ctx.pixels_per_point(),
                ) {
                    let tex = ctx.load_texture("shaped", img, egui::TextureOptions::LINEAR);
                    self.shaped
                        .insert(key.clone(), (tex, Vec2::new(w as f32, h as f32)));
                }
            }
        }
        match self.shaped.get(&key) {
            Some((tex, sz)) => {
                ui.image((tex.id(), *sz));
            }
            None => {
                ui.label(RichText::new(text).size(size as f32));
            }
        }
    }

    fn start_screen(&mut self, ctx: &Context, ui: &mut Ui) {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            self.shaped_label(ctx, ui, "ನಮಸ್ತೆ", 40.0);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.heading("Namaste — welcome to Puta");
                ui.label("ಪುಟ  ·  PageMaker-style typesetting for Indic and Latin scripts");
            });
        });
        ui.separator();
        let unit = Unit::Inches;
        let mut create = false;
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.strong("New publication");
            ui.horizontal(|ui| {
                ui.label("Search sizes:");
                ui.text_edit_singleline(&mut self.form.search);
            });
            let q = self.form.search.to_lowercase();
            egui::ScrollArea::vertical()
                .id_salt("sizes")
                .max_height(ui.available_height().min(300.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for fam in page_sizes::families() {
                        let sizes: Vec<_> = page_sizes::by_family(fam)
                            .into_iter()
                            .filter(|s| {
                                q.is_empty()
                                    || s.name.to_lowercase().contains(&q)
                                    || fam.to_lowercase().contains(&q)
                                    || s.id.contains(&q)
                            })
                            .collect();
                        if sizes.is_empty() {
                            continue;
                        }
                        let sel_fam = self
                            .form
                            .setup
                            .page_size_id
                            .as_deref()
                            .and_then(page_sizes::by_id)
                            .is_some_and(|s| s.family == fam);
                        egui::CollapsingHeader::new(format!("{fam}  ({})", sizes.len()))
                            .id_salt(fam)
                            .default_open(sel_fam)
                            .open(if q.is_empty() { None } else { Some(true) })
                            .show(ui, |ui| {
                                for s in sizes {
                                    let on = self.form.setup.page_size_id.as_deref()
                                        == Some(s.id.as_str());
                                    let label = format!(
                                        "{}   {:.2} × {:.2} in",
                                        s.name,
                                        s.width_pt / 72.0,
                                        s.height_pt / 72.0
                                    );
                                    if ui.selectable_label(on, label).clicked() {
                                        let old = self.form.setup.clone();
                                        self.form.setup =
                                            PageSetup::from_page_size(s, old.orientation);
                                        self.form.setup.margins = old.margins;
                                        self.form.setup.columns = old.columns;
                                        self.form.setup.double_sided = old.double_sided;
                                        self.form.setup.facing_pages = old.facing_pages;
                                        self.form.setup.start_page_number = old.start_page_number;
                                    }
                                }
                            });
                    }
                });
            let ui = &mut cols[1];
            ui.strong("Options");
            setup_form(ui, &mut self.form.setup, unit, false);
            ui.horizontal(|ui| {
                ui.label("Number of pages:");
                ui.add(egui::DragValue::new(&mut self.form.pages).range(1..=999));
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new(
                        RichText::new("  Create publication  ").strong(),
                    ))
                    .clicked()
                {
                    create = true;
                }
                if !self.docs.is_empty() && ui.button("Cancel").clicked() {
                    self.show_new = false;
                }
            });
            ui.add_space(10.0);
            ui.separator();
            ui.strong("Open");
            if ui.button("Open a publication…").clicked() {
                self.pending.push(Cmd::Open);
            }
            ui.add_space(4.0);
            ui.label("Recent:");
            if self.recent.is_empty() {
                ui.weak("No recent publications");
            }
            for (i, p) in self.recent.clone().iter().enumerate() {
                if ui.link(p.display().to_string()).clicked() {
                    self.pending.push(Cmd::OpenRecent(i));
                }
            }
        });
        if create {
            let publ = ops::new_publication(&PageSpec {
                setup: self.form.setup.clone(),
                pages: self.form.pages,
            });
            self.add_doc(publ, None);
        }
    }

    fn palettes_ui(&mut self, ctx: &Context) {
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let mut open_styles = false;
        let right = ctx.viewport_rect().right();
        if self.pal.colors {
            let mut open = true;
            egui::Window::new("Colors")
                .open(&mut open)
                .default_pos([right - 270.0, 90.0])
                .resizable(false)
                .default_width(250.0)
                .show(ctx, |ui| panels::colors_palette(ui, d));
            self.pal.colors = open;
        }
        if self.pal.styles {
            let mut open = true;
            egui::Window::new("Styles")
                .open(&mut open)
                .default_pos([right - 270.0, 290.0])
                .resizable(false)
                .default_width(250.0)
                .show(ctx, |ui| open_styles = panels::styles_palette(ui, d));
            self.pal.styles = open;
        }
        if self.pal.layers {
            let mut open = true;
            egui::Window::new("Layers")
                .open(&mut open)
                .default_pos([right - 270.0, 570.0])
                .resizable(false)
                .default_width(250.0)
                .show(ctx, |ui| panels::layers_palette(ui, d));
            self.pal.layers = open;
        }
        if self.pal.masters {
            let mut open = true;
            egui::Window::new("Master Pages")
                .open(&mut open)
                .default_pos([right - 540.0, 570.0])
                .resizable(false)
                .default_width(250.0)
                .show(ctx, |ui| panels::masters_palette(ui, d));
            self.pal.masters = open;
        }
        if self.pal.hyperlinks {
            let mut open = true;
            egui::Window::new("Hyperlinks")
                .open(&mut open)
                .default_pos([right - 540.0, 290.0])
                .resizable(false)
                .show(ctx, panels::hyperlinks_palette);
            self.pal.hyperlinks = open;
        }
        if open_styles {
            self.open_dialog(Dlg::DefineStyles);
        }
    }

    fn toasts_ui(&mut self, ctx: &Context) {
        self.toasts
            .retain(|(_, t)| t.elapsed() < Duration::from_secs(4));
        if self.toasts.is_empty() {
            return;
        }
        egui::Area::new(egui::Id::unique("toasts"))
            .anchor(Align2::RIGHT_BOTTOM, [-16.0, -60.0])
            .order(egui::Order::Tooltip)
            .show(ctx, |ui| {
                for (t, _) in &self.toasts {
                    egui::Frame::popup(ui.style())
                        .fill(Color32::from_rgb(0xff, 0xff, 0xe0))
                        .show(ui, |ui| {
                            ui.label(t);
                        });
                }
            });
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn confirm_ui(&mut self, ctx: &Context) {
        let Some(i) = self.confirm_close else { return };
        let title = self.docs.get(i).map(Doc::title).unwrap_or_default();
        let mut choice: Option<u8> = None;
        egui::Window::new("Puta")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(format!(
                    "Save changes to \"{}\" before closing?",
                    title.trim_end_matches(" *")
                ));
                ui.horizontal(|ui| {
                    if ui.button("  Save  ").clicked() {
                        choice = Some(0);
                    }
                    if ui.button("Don't save").clicked() {
                        choice = Some(1);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(2);
                    }
                });
            });
        match choice {
            Some(0) => {
                self.active = i;
                self.save();
                if self.docs.get(i).is_some_and(|d| !d.dirty) {
                    self.close_doc(i);
                }
                self.confirm_close = None;
            }
            Some(1) => {
                self.close_doc(i);
                self.confirm_close = None;
            }
            Some(_) => self.confirm_close = None,
            None => {}
        }
    }
}

impl eframe::App for PutaApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_shortcuts(&ctx);

        egui::Panel::top("menubar").show(ui, |ui| self.menu_bar(ui));
        let mut clicked = None;
        if self.pal.toolbar || self.pal.indic_bar {
            let me = &*self;
            let enabled = |c: &Cmd| me.enabled(c);
            egui::Panel::top("toolbars")
                .frame(
                    egui::Frame::NONE
                        .fill(crate::toolbar::FACE)
                        .inner_margin(egui::Margin::symmetric(0, 2)),
                )
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if me.pal.toolbar {
                            clicked = clicked
                                .take()
                                .or(crate::toolbar::main_toolbar(ui, &enabled));
                        }
                        if me.pal.indic_bar {
                            ui.add_space(10.0);
                            clicked = clicked
                                .take()
                                .or(crate::toolbar::indic_toolbar(ui, &enabled));
                        }
                    });
                });
        }
        if let Some(c) = clicked {
            self.pending.push(c);
        }
        if !self.docs.is_empty() {
            egui::Panel::top("tabs").show(ui, |ui| self.tabs(ui));
        }
        let has_doc = !self.docs.is_empty() && !self.show_new;
        if has_doc {
            let a = self.active;
            let Self {
                docs,
                engine,
                pal,
                ctl_mode,
                ..
            } = self;
            let d = &mut docs[a];
            egui::Panel::bottom("status").show(ui, |ui| {
                ui.horizontal(|ui| {
                    panels::page_strip(ui, d);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(panels::status_text(d));
                    });
                });
            });
            if pal.control {
                egui::Panel::bottom("control")
                    .show(ui, |ui| panels::control_palette(ui, d, engine, ctl_mode));
            }
        }
        if has_doc && self.pal.tools {
            let a = self.active;
            egui::Panel::left("tools")
                .resizable(false)
                .exact_size(88.0)
                .show(ui, |ui| {
                    ui.label(RichText::new("Tools").small());
                    crate::toolbar::toolbox(ui, &mut self.docs[a]);
                });
        }
        let mut out = canvas::CanvasOut::default();
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Color32::from_rgb(0xc0, 0xc0, 0xc0)))
            .show(ui, |ui| {
                if has_doc {
                    let area = ui.available_rect_before_wrap();
                    let a = self.active;
                    let Self { docs, engine, .. } = self;
                    out = canvas::show(ui, &mut docs[a], engine, area);
                } else if self.docs.is_empty() {
                    self.start_screen(&ctx, ui);
                } else {
                    ui.label("");
                }
            });
        if self.show_new && !self.docs.is_empty() {
            egui::Window::new("New Publication")
                .collapsible(false)
                .default_size([900.0, 520.0])
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(&ctx, |ui| self.start_screen(&ctx, ui));
        }
        if let Some(t) = out.toast.take() {
            self.toast(t);
        }
        if has_doc {
            self.palettes_ui(&ctx);
            let a = self.active;
            let Self { docs, engine, .. } = self;
            let d = &mut docs[a];
            if d.story_editor.is_some() {
                story_editor::show(&ctx, d, engine);
            }
        }
        self.show_dialog(&ctx);
        self.place_ui(&ctx);
        self.pm_ui(&ctx);
        self.font_report_ui(&ctx);
        self.confirm_ui(&ctx);
        self.toasts_ui(&ctx);

        let cmds = std::mem::take(&mut self.pending);
        for c in cmds {
            self.run(&ctx, c);
        }
        let title = match self.doc() {
            Some(d) => format!("{} - Puta", d.title()),
            None => "Puta".into(),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
        self.shot_tick(&ctx);
    }
}

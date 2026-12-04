//! Commands, PageMaker 7 menu definitions and keyboard shortcuts.

use egui::{Key, KeyboardShortcut, Modifiers};
use puta_core::document::{Alignment, Tracking};

use crate::state::Tool;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dlg {
    DocSetup,
    Preferences,
    DefineStyles,
    Character,
    Paragraph,
    Indents,
    Hyphenation,
    GoToPage,
    InsertPages,
    RemovePages,
    FillStroke,
    AlignObjects,
    PolygonSettings,
    RoundedCorners,
    Find,
    ColumnGuides,
    About,
    Shortcuts,
    DefineColors,
}

/// Target script of Transliterate (BV Mudrana's toolbar buttons).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Translit {
    Devanagari,
    Kannada,
    Iast,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pal {
    Toolbar,
    IndicBar,
    Tools,
    Control,
    Colors,
    Styles,
    Layers,
    Masters,
    Hyperlinks,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Arrange {
    Front,
    Forward,
    Backward,
    Back,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    New,
    Open,
    OpenRecent(usize),
    ClearRecent,
    Close,
    Save,
    SaveAs,
    Revert,
    Place,
    Acquire,
    ExportPdf,
    ExportHtml,
    ExportIdml,
    ExportText,
    Exit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Clear,
    SelectAll,
    DeselectAll,
    EditStory,
    GoBack,
    GoForward,
    NextPage,
    PrevPage,
    Autoflow,
    SetFont(String),
    SetSize(f64),
    SetLeading(Option<f64>),
    SetWidth(f64),
    SizeStep(i8),
    IndentStep(i8),
    Translit(Translit),
    InsertText(&'static str),
    Style(StyleCmd),
    SetTracking(Tracking),
    SetAlign(Alignment),
    SetParaStyle(Option<u32>),
    FillPattern(u8),
    StrokeWidth(f64),
    Arrange(Arrange),
    Group,
    Ungroup,
    Lock,
    Unlock,
    NonPrinting,
    RemoveTransform,
    DisplayMaster,
    DisplayNonPrinting,
    ZoomIn,
    ZoomOut,
    ZoomPct(u32),
    FitWindow,
    Pasteboard,
    Rulers,
    SnapRulers,
    ZeroLock,
    Guides,
    SnapGuides,
    LockGuides,
    ClearGuides,
    GuidesToBack,
    ScrollBars,
    Palette(Pal),
    Tool(Tool),
    ActivateDoc(usize),
    NextDoc,
    PrevDoc,
    ReopenClosed,
    Dialog(Dlg),
    PmDialog(crate::pm::dialogs::Pm),
    Stub(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum StyleCmd {
    Normal,
    Bold,
    Italic,
    Underline,
    Strike,
    Reverse,
    AllCaps,
    Superscript,
    Subscript,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dyn {
    Recent,
    Fonts,
    ParaStyles,
    Windows,
}

pub enum Entry {
    Item(&'static str, Cmd),
    Sep,
    Sub(&'static str, Vec<Entry>),
    Dyn(Dyn),
}

use Entry::{Item, Sep, Sub};

fn it(l: &'static str, c: Cmd) -> Entry {
    Item(l, c)
}
fn stub(l: &'static str) -> Entry {
    Item(l, Cmd::Stub(l))
}
fn dlg(l: &'static str, d: Dlg) -> Entry {
    Item(l, Cmd::Dialog(d))
}

pub const SIZES: [f64; 15] = [
    6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 14.0, 18.0, 24.0, 30.0, 36.0, 48.0, 60.0, 72.0,
];

pub fn menus() -> Vec<(&'static str, Vec<Entry>)> {
    let sizes = || {
        SIZES
            .iter()
            .map(|s| {
                let label: &'static str = Box::leak(format!("{s}").into_boxed_str());
                Item(label, Cmd::SetSize(*s))
            })
            .collect::<Vec<_>>()
    };
    let mut leading = vec![it("Auto", Cmd::SetLeading(None))];
    for s in SIZES {
        let label: &'static str = Box::leak(format!("{s}").into_boxed_str());
        leading.push(Item(label, Cmd::SetLeading(Some(s))));
    }
    let widths = [0.0, 0.25, 0.5, 1.0, 2.0, 4.0, 6.0, 8.0, 12.0]
        .iter()
        .map(|w| {
            let label: &'static str = if *w == 0.0 {
                "None"
            } else {
                Box::leak(format!("{w} pt").into_boxed_str())
            };
            Item(label, Cmd::StrokeWidth(*w))
        })
        .collect::<Vec<_>>();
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
    ]
    .iter()
    .enumerate()
    .map(|(i, l)| Item(l, Cmd::FillPattern(i as u8)))
    .collect::<Vec<_>>();
    let zoom = [25u32, 50, 75, 100, 200, 400]
        .iter()
        .map(|z| {
            let label: &'static str = Box::leak(format!("{z}%").into_boxed_str());
            Item(label, Cmd::ZoomPct(*z))
        })
        .collect::<Vec<_>>();

    let pm = |l: &'static str, w: crate::pm::dialogs::Pm| Item(l, Cmd::PmDialog(w));
    use crate::pm::dialogs::Pm as P;
    let mut size = vec![pm("&Other...", P::OtherSize)];
    size.extend(sizes());
    let mut lead = vec![
        pm("&Other...", P::OtherLeading),
        it("&Auto", Cmd::SetLeading(None)),
    ];
    lead.extend(leading.into_iter().skip(1));
    let mut width = vec![pm("&Other...", P::OtherWidth)];
    for (l, v) in [
        ("&70%", 70.0),
        ("&80%", 80.0),
        ("&90%", 90.0),
        ("&Normal", 100.0),
        ("&110%", 110.0),
        ("1&20%", 120.0),
        ("1&30%", 130.0),
    ] {
        width.push(Item(l, Cmd::SetWidth(v)));
    }
    let mut fill = pats;
    fill.insert(3, Sep);
    let mut stroke = vec![dlg("&Custom...", Dlg::FillStroke)];
    stroke.extend(widths);
    stroke.extend([Sep, stub("&Transparent"), stub("&Reverse")]);
    let _ = zoom;

    vec![
        (
            "&File",
            vec![
                it("&New...", Cmd::New),
                it("&Open...", Cmd::Open),
                Sub("&Recent Publications", vec![Entry::Dyn(Dyn::Recent)]),
                Sep,
                it("&Close", Cmd::Close),
                it("&Save", Cmd::Save),
                it("Save &As...", Cmd::SaveAs),
                it("Re&vert", Cmd::Revert),
                Sep,
                it("P&lace...", Cmd::Place),
                Sep,
                Sub(
                    "Acq&uire",
                    vec![
                        stub("&Select Source..."),
                        it("&Acquire Image...", Cmd::Acquire),
                    ],
                ),
                Sub(
                    "&Export",
                    vec![
                        it("Adobe &PDF...", Cmd::ExportPdf),
                        it("&HTML...", Cmd::ExportHtml),
                        stub("&Graphic..."),
                        it("&Text...", Cmd::ExportText),
                        Sep,
                        it("&IDML (InDesign)...", Cmd::ExportIdml),
                    ],
                ),
                Sep,
                stub("Lin&ks Manager..."),
                Sep,
                dlg("Docu&ment Setup...", Dlg::DocSetup),
                Sub("Printer St&yles", vec![stub("&Define...")]),
                stub("&Print..."),
                Sep,
                Sub(
                    "Pre&ferences",
                    vec![
                        dlg("&General...", Dlg::Preferences),
                        stub("&Online..."),
                        stub("&Layout Adjustment..."),
                        stub("&Trapping..."),
                    ],
                ),
                Sep,
                it("E&xit", Cmd::Exit),
            ],
        ),
        (
            "&Edit",
            vec![
                it("&Undo", Cmd::Undo),
                it("&Redo", Cmd::Redo),
                Sep,
                it("Cu&t", Cmd::Cut),
                it("&Copy", Cmd::Copy),
                it("&Paste", Cmd::Paste),
                it("C&lear", Cmd::Clear),
                Sep,
                it("Select &All", Cmd::SelectAll),
                it("&Deselect All", Cmd::DeselectAll),
                Sep,
                stub("Paste &Multiple..."),
                stub("Paste &Special..."),
                stub("&Insert Object..."),
                Sep,
                it("&Edit Story", Cmd::EditStory),
            ],
        ),
        (
            "&Layout",
            vec![
                dlg("&Go to Page...", Dlg::GoToPage),
                dlg("&Insert Pages...", Dlg::InsertPages),
                dlg("&Remove Pages...", Dlg::RemovePages),
                stub("&Sort Pages..."),
                Sep,
                it("Go &Back", Cmd::GoBack),
                it("Go For&ward", Cmd::GoForward),
                Sep,
                dlg("&Column Guides...", Dlg::ColumnGuides),
                stub("Copy &Master Guides"),
                Sep,
                Item("Auto&flow", Cmd::Autoflow),
            ],
        ),
        (
            "&Type",
            vec![
                Sub("&Font", vec![Entry::Dyn(Dyn::Fonts)]),
                Sub("Si&ze", size),
                Sub("&Leading", lead),
                Sub(
                    "T&ype Style",
                    vec![
                        it("&Normal", Cmd::Style(StyleCmd::Normal)),
                        it("&Bold", Cmd::Style(StyleCmd::Bold)),
                        it("&Italic", Cmd::Style(StyleCmd::Italic)),
                        it("&Underline", Cmd::Style(StyleCmd::Underline)),
                        it("&Strikethru", Cmd::Style(StyleCmd::Strike)),
                        it("&Reverse", Cmd::Style(StyleCmd::Reverse)),
                    ],
                ),
                Sep,
                stub("Expert &Kerning..."),
                Sub(
                    "Expert T&racking",
                    vec![
                        stub("Edit T&racks..."),
                        it("No &Track", Cmd::SetTracking(Tracking::NoTrack)),
                        it("&Very Loose", Cmd::SetTracking(Tracking::VeryLoose)),
                        it("&Loose", Cmd::SetTracking(Tracking::Loose)),
                        it("&Normal", Cmd::SetTracking(Tracking::Normal)),
                        it("T&ight", Cmd::SetTracking(Tracking::Tight)),
                        it("V&ery Tight", Cmd::SetTracking(Tracking::VeryTight)),
                    ],
                ),
                Sub("Horizontal &Scale", width),
                Sep,
                dlg("Charac&ter...", Dlg::Character),
                dlg("&Paragraph...", Dlg::Paragraph),
                dlg("&Indents/Tabs...", Dlg::Indents),
                dlg("&Hyphenation...", Dlg::Hyphenation),
                Sub(
                    "&Alignment",
                    vec![
                        it("Align &Left", Cmd::SetAlign(Alignment::Left)),
                        it("Align &Center", Cmd::SetAlign(Alignment::Center)),
                        it("Align &Right", Cmd::SetAlign(Alignment::Right)),
                        it("&Justify", Cmd::SetAlign(Alignment::Justify)),
                        it("&Force Justify", Cmd::SetAlign(Alignment::ForceJustify)),
                    ],
                ),
                Sub("Styl&e", vec![Entry::Dyn(Dyn::ParaStyles)]),
                Sub(
                    "Insert Special C&haracter",
                    vec![
                        it("Danda  ।", Cmd::InsertText("।")),
                        it("Double danda  ॥", Cmd::InsertText("॥")),
                        it("Avagraha  ಽ", Cmd::InsertText("ಽ")),
                        it("Avagraha (Devanagari)  ऽ", Cmd::InsertText("ऽ")),
                        it("Om  ॐ", Cmd::InsertText("ॐ")),
                        Sep,
                        it(
                            "Zero-width non-joiner (shows the halant)",
                            Cmd::InsertText("\u{200C}"),
                        ),
                        it("Zero-width joiner", Cmd::InsertText("\u{200D}")),
                        Sep,
                        it("Rupee  ₹", Cmd::InsertText("₹")),
                        it("Bullet  •", Cmd::InsertText("•")),
                        it("Copyright  ©", Cmd::InsertText("©")),
                        it("Registered  ®", Cmd::InsertText("®")),
                        it("Trademark  ™", Cmd::InsertText("™")),
                        it("Section  §", Cmd::InsertText("§")),
                        it("Paragraph mark  ¶", Cmd::InsertText("¶")),
                        it("Degree  °", Cmd::InsertText("°")),
                        it("En dash  –", Cmd::InsertText("–")),
                        it("Em dash  —", Cmd::InsertText("—")),
                        it("Ellipsis  …", Cmd::InsertText("…")),
                        it("Multiplication  ×", Cmd::InsertText("×")),
                        it("Division  ÷", Cmd::InsertText("÷")),
                        Sep,
                        it("Nonbreaking space", Cmd::InsertText("\u{00A0}")),
                        it("Thin space", Cmd::InsertText("\u{2009}")),
                        it("En space", Cmd::InsertText("\u{2002}")),
                        it("Em space", Cmd::InsertText("\u{2003}")),
                    ],
                ),
                Sep,
                dlg("&Define Styles...", Dlg::DefineStyles),
            ],
        ),
        (
            "E&lement",
            vec![
                Sub("Fi&ll", fill),
                Sub("Stroke", stroke),
                dlg("Fill &and Stroke...", Dlg::FillStroke),
                Sep,
                Sub(
                    "&Frame",
                    vec![
                        stub("&Attach Content"),
                        stub("Frame &Options..."),
                        stub("Change to &Frame"),
                        Sep,
                        stub("&Next Frame"),
                        stub("&Previous Frame"),
                        Sep,
                        stub("&Remove From Threads"),
                        Sep,
                        stub("&Delete Content"),
                    ],
                ),
                Sep,
                Sub(
                    "Arrange",
                    vec![
                        it("Bring to &Front", Cmd::Arrange(Arrange::Front)),
                        it("Bring Fo&rward", Cmd::Arrange(Arrange::Forward)),
                        it("Send Bac&kward", Cmd::Arrange(Arrange::Backward)),
                        it("Send to &Back", Cmd::Arrange(Arrange::Back)),
                    ],
                ),
                dlg("&Align Objects...", Dlg::AlignObjects),
                stub("Text &Wrap..."),
                Sep,
                it("&Group", Cmd::Group),
                it("&Ungroup", Cmd::Ungroup),
                it("&Lock Position", Cmd::Lock),
                it("U&nlock", Cmd::Unlock),
                Sep,
                stub("&Mask"),
                stub("&Unmask"),
                Sep,
                Sub(
                    "&Image",
                    vec![
                        stub("&Image Control..."),
                        stub("&CMS Source..."),
                        stub("&Photoshop Effects..."),
                    ],
                ),
                Sep,
                dlg("&Polygon Settings...", Dlg::PolygonSettings),
                dlg("Rounded &Corners...", Dlg::RoundedCorners),
                Sep,
                stub("Li&nk Info..."),
                stub("Link &Options..."),
                Sep,
                it("Non-P&rinting", Cmd::NonPrinting),
                it("Remove &Transformation", Cmd::RemoveTransform),
            ],
        ),
        (
            "&Utilities",
            vec![
                Sub(
                    "&Plug-ins",
                    vec![
                        stub("Add cont'd line..."),
                        stub("Balance columns..."),
                        stub("Build booklet..."),
                        stub("Bullets and numbering..."),
                        stub("Change case..."),
                        stub("Create keyline..."),
                        stub("Drop cap..."),
                        stub("EPS font scanner..."),
                        stub("Global link options..."),
                        stub("Grid manager..."),
                        stub("Running headers/footers..."),
                        stub("Save for service provider..."),
                        stub("Word counter..."),
                        Sep,
                        stub("Indic font converter..."),
                        Sub(
                            "Transliterate",
                            vec![
                                it("To Devanagari", Cmd::Translit(Translit::Devanagari)),
                                it("To Kannada", Cmd::Translit(Translit::Kannada)),
                                it("To IAST", Cmd::Translit(Translit::Iast)),
                            ],
                        ),
                    ],
                ),
                Sep,
                dlg("&Find...", Dlg::Find),
                stub("Find Ne&xt"),
                stub("C&hange..."),
                stub("&Spelling..."),
                Sep,
                stub("&Book..."),
                stub("Index &Entry..."),
                stub("Sho&w Index..."),
                stub("Create &Index..."),
                stub("Create &TOC..."),
                Sep,
                dlg("Define &Colors...", Dlg::DefineColors),
            ],
        ),
        (
            "&View",
            vec![
                it("&Display Master Items", Cmd::DisplayMaster),
                it("Display &Non-Printing Items", Cmd::DisplayNonPrinting),
                Sep,
                it("Zoom &In", Cmd::ZoomIn),
                it("Zoom &Out", Cmd::ZoomOut),
                it("&Actual Size", Cmd::ZoomPct(100)),
                it("Fit in &Window", Cmd::FitWindow),
                it("Entire &Pasteboard", Cmd::Pasteboard),
                Sep,
                Sub(
                    "&Zoom To",
                    vec![
                        it("25% &Size", Cmd::ZoomPct(25)),
                        it("&50% Size", Cmd::ZoomPct(50)),
                        it("&75% Size", Cmd::ZoomPct(75)),
                        it("&100% Size", Cmd::ZoomPct(100)),
                        it("&200% Size", Cmd::ZoomPct(200)),
                        it("&400% Size", Cmd::ZoomPct(400)),
                        Sep,
                        pm("&Other...", P::OtherView),
                    ],
                ),
                Sep,
                it("Show &Rulers", Cmd::Rulers),
                it("Snap &to Rulers", Cmd::SnapRulers),
                it("Zero Loc&k", Cmd::ZeroLock),
                Sep,
                it("Show &Guides", Cmd::Guides),
                it("&Snap to Guides", Cmd::SnapGuides),
                it("&Lock Guides", Cmd::LockGuides),
                it("&Clear Ruler Guides", Cmd::ClearGuides),
                it("Bring G&uides to Front", Cmd::GuidesToBack),
                Sep,
                it("Show Scroll &Bars", Cmd::ScrollBars),
            ],
        ),
        (
            "&Window",
            vec![
                stub("&Arrange Icons"),
                stub("T&ile"),
                stub("Casca&de"),
                Sep,
                it("Show &Tools", Cmd::Palette(Pal::Tools)),
                it("Show Control &Palette", Cmd::Palette(Pal::Control)),
                it("Show Tool&bar", Cmd::Palette(Pal::Toolbar)),
                it("Show &Indic Toolbar", Cmd::Palette(Pal::IndicBar)),
                Sep,
                it("Show &Colors", Cmd::Palette(Pal::Colors)),
                it("Show &Styles", Cmd::Palette(Pal::Styles)),
                it("Show &Layers", Cmd::Palette(Pal::Layers)),
                it("Show &Master Pages", Cmd::Palette(Pal::Masters)),
                it("Show &Hyperlinks", Cmd::Palette(Pal::Hyperlinks)),
                Sep,
                Sub(
                    "Plu&g-in Palettes",
                    vec![
                        stub("Show Data Merge"),
                        stub("Show Library"),
                        stub("Show Picture Palette"),
                        stub("Show Scripts"),
                        stub("Show Template Palette"),
                    ],
                ),
                Sep,
                Entry::Dyn(Dyn::Windows),
            ],
        ),
        (
            "&Help",
            vec![
                dlg("&Help Topics...", Dlg::Shortcuts),
                Sep,
                stub("&Registration..."),
                stub("Ado&be Online..."),
                Sep,
                dlg("&About Puta...", Dlg::About),
            ],
        ),
    ]
}

fn sc(m: Modifiers, k: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(m, k))
}

pub fn shortcut(c: &Cmd) -> Option<KeyboardShortcut> {
    use Cmd::*;
    let ctrl = Modifiers::COMMAND;
    let cs = Modifiers::COMMAND | Modifiers::SHIFT;
    let ca = Modifiers::COMMAND | Modifiers::ALT;
    let sa = Modifiers::SHIFT | Modifiers::ALT;
    let csa = Modifiers::COMMAND | Modifiers::SHIFT | Modifiers::ALT;
    let _ = sa;
    match c {
        New => sc(ctrl, Key::N),
        Open => sc(ctrl, Key::O),
        Close => sc(ctrl, Key::W),
        Save => sc(ctrl, Key::S),
        SaveAs => sc(cs, Key::S),
        Place => sc(ctrl, Key::D),
        Exit => sc(ctrl, Key::Q),
        Undo => sc(ctrl, Key::Z),
        Redo => sc(cs, Key::Z),
        Cut => sc(ctrl, Key::X),
        Copy => sc(ctrl, Key::C),
        Paste => sc(ctrl, Key::V),
        Clear => sc(Modifiers::NONE, Key::Delete),
        SelectAll => sc(ctrl, Key::A),
        DeselectAll => sc(cs, Key::A),
        EditStory => sc(ctrl, Key::E),
        GoBack => sc(ctrl, Key::PageUp),
        GoForward => sc(ctrl, Key::PageDown),
        SetLeading(None) => sc(csa, Key::A),
        SetWidth(w) if *w == 100.0 => sc(cs, Key::X),
        SetTracking(Tracking::NoTrack) => sc(cs, Key::Q),
        Style(StyleCmd::Normal) => sc(cs, Key::Space),
        Style(StyleCmd::Bold) => sc(cs, Key::B),
        Style(StyleCmd::Italic) => sc(cs, Key::I),
        Style(StyleCmd::Underline) => sc(cs, Key::U),
        Style(StyleCmd::Strike) => sc(cs, Key::Slash),
        Style(StyleCmd::Reverse) => sc(cs, Key::V),
        SetAlign(Alignment::Left) => sc(cs, Key::L),
        SetAlign(Alignment::Center) => sc(cs, Key::C),
        SetAlign(Alignment::Right) => sc(cs, Key::R),
        SetAlign(Alignment::Justify) => sc(cs, Key::J),
        SetAlign(Alignment::ForceJustify) => sc(cs, Key::F),
        Arrange(self::Arrange::Front) => sc(cs, Key::CloseBracket),
        Arrange(self::Arrange::Forward) => sc(ctrl, Key::CloseBracket),
        Arrange(self::Arrange::Backward) => sc(ctrl, Key::OpenBracket),
        Arrange(self::Arrange::Back) => sc(cs, Key::OpenBracket),
        Group => sc(ctrl, Key::G),
        Ungroup => sc(cs, Key::G),
        Lock => sc(ctrl, Key::L),
        Unlock => sc(ca, Key::L),
        DisplayNonPrinting => sc(ca, Key::N),
        ZoomIn => sc(ctrl, Key::Equals),
        ZoomOut => sc(ctrl, Key::Minus),
        ZoomPct(100) => sc(ctrl, Key::Num1),
        ZoomPct(200) => sc(ctrl, Key::Num2),
        ZoomPct(400) => sc(ctrl, Key::Num4),
        ZoomPct(50) => sc(ctrl, Key::Num5),
        ZoomPct(75) => sc(ctrl, Key::Num7),
        FitWindow => sc(ctrl, Key::Num0),
        Pasteboard => sc(cs, Key::Num0),
        Rulers => sc(ctrl, Key::R),
        SnapRulers => sc(ca, Key::R),
        Guides => sc(ctrl, Key::Semicolon),
        SnapGuides => sc(cs, Key::Semicolon),
        LockGuides => sc(ca, Key::Semicolon),
        Palette(Pal::Control) => sc(ctrl, Key::Quote),
        Palette(Pal::Colors) => sc(ctrl, Key::J),
        Palette(Pal::Styles) => sc(ctrl, Key::B),
        Palette(Pal::Layers) => sc(ctrl, Key::Num8),
        Palette(Pal::Masters) => sc(cs, Key::Num8),
        Palette(Pal::Hyperlinks) => sc(ctrl, Key::Num9),
        NextDoc => sc(ctrl, Key::Tab),
        PrevDoc => sc(cs, Key::Tab),
        SizeStep(1) => sc(cs, Key::Period),
        SizeStep(-1) => sc(cs, Key::Comma),
        Dialog(Dlg::DocSetup) => sc(cs, Key::P),
        Dialog(Dlg::Character) => sc(ctrl, Key::T),
        Dialog(Dlg::Paragraph) => sc(ctrl, Key::M),
        Dialog(Dlg::Indents) => sc(ctrl, Key::I),
        Dialog(Dlg::DefineStyles) => sc(ctrl, Key::Num3),
        Dialog(Dlg::GoToPage) => sc(ca, Key::G),
        Dialog(Dlg::FillStroke) => sc(ctrl, Key::U),
        Dialog(Dlg::AlignObjects) => sc(cs, Key::E),
        Dialog(Dlg::Find) => sc(ctrl, Key::F),
        Dialog(Dlg::Preferences) => sc(ctrl, Key::K),
        Dialog(Dlg::Shortcuts) => sc(Modifiers::NONE, Key::F1),
        _ => None,
    }
}

/// Every command with a shortcut, used for dispatch and the help window.
pub fn all_shortcut_cmds() -> Vec<Cmd> {
    fn walk(e: &[Entry], out: &mut Vec<Cmd>) {
        for x in e {
            match x {
                Item(_, c) => out.push(c.clone()),
                Sub(_, v) => walk(v, out),
                _ => {}
            }
        }
    }
    let mut v = Vec::new();
    for (_, e) in menus() {
        walk(&e, &mut v);
    }
    v.extend([
        Cmd::NextPage,
        Cmd::PrevPage,
        Cmd::ReopenClosed,
        Cmd::NextDoc,
        Cmd::PrevDoc,
    ]);
    v
}

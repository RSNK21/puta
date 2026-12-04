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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pal {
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
    ShowClipboard,
    GoBack,
    GoForward,
    NextPage,
    PrevPage,
    Autoflow,
    SetFont(String),
    SetSize(f64),
    SetLeading(Option<f64>),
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
    Stub(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

    vec![
        (
            "File",
            vec![
                it("New…", Cmd::New),
                it("Open…", Cmd::Open),
                Sub("Open Recent", vec![Entry::Dyn(Dyn::Recent)]),
                it("Close", Cmd::Close),
                Sep,
                it("Save", Cmd::Save),
                it("Save As…", Cmd::SaveAs),
                it("Revert", Cmd::Revert),
                Sep,
                it("Place…", Cmd::Place),
                it("Acquire…", Cmd::Acquire),
                Sub(
                    "Export",
                    vec![
                        it("Adobe PDF…", Cmd::ExportPdf),
                        it("HTML…", Cmd::ExportHtml),
                        it("Text…", Cmd::ExportText),
                        Sep,
                        it("IDML (InDesign)…", Cmd::ExportIdml),
                    ],
                ),
                Sep,
                stub("Links Manager…"),
                dlg("Document Setup…", Dlg::DocSetup),
                stub("Printer Styles"),
                stub("Print…"),
                Sep,
                dlg("Preferences…", Dlg::Preferences),
                Sep,
                it("Exit", Cmd::Exit),
            ],
        ),
        (
            "Edit",
            vec![
                it("Undo", Cmd::Undo),
                it("Redo", Cmd::Redo),
                Sep,
                it("Cut", Cmd::Cut),
                it("Copy", Cmd::Copy),
                it("Paste", Cmd::Paste),
                it("Clear", Cmd::Clear),
                Sep,
                it("Select All", Cmd::SelectAll),
                it("Deselect All", Cmd::DeselectAll),
                Sep,
                Sub(
                    "Editions",
                    vec![
                        stub("Create Publisher…"),
                        stub("Subscribe To…"),
                        stub("Subscriber Options…"),
                    ],
                ),
                stub("Paste Multiple…"),
                stub("Paste Special…"),
                stub("Insert Object…"),
                Sep,
                it("Edit Story / Edit Layout", Cmd::EditStory),
                stub("Edit Original"),
                it("Show Clipboard", Cmd::ShowClipboard),
            ],
        ),
        (
            "Layout",
            vec![
                dlg("Go to Page…", Dlg::GoToPage),
                dlg("Insert Pages…", Dlg::InsertPages),
                dlg("Remove Pages…", Dlg::RemovePages),
                stub("Sort Pages…"),
                Sep,
                it("Go Back", Cmd::GoBack),
                it("Go Forward", Cmd::GoForward),
                Sep,
                dlg("Column Guides…", Dlg::ColumnGuides),
                stub("Copy Master Guides"),
                Item("Autoflow", Cmd::Autoflow),
            ],
        ),
        (
            "Type",
            vec![
                Sub("Font", vec![Entry::Dyn(Dyn::Fonts)]),
                Sub("Size", {
                    let mut v = sizes();
                    v.push(dlg("Other…", Dlg::Character));
                    v
                }),
                Sub("Leading", leading),
                Sub(
                    "Type Style",
                    vec![
                        it("Normal", Cmd::Style(StyleCmd::Normal)),
                        it("Bold", Cmd::Style(StyleCmd::Bold)),
                        it("Italic", Cmd::Style(StyleCmd::Italic)),
                        it("Underline", Cmd::Style(StyleCmd::Underline)),
                        it("Strikethru", Cmd::Style(StyleCmd::Strike)),
                        it("Reverse", Cmd::Style(StyleCmd::Reverse)),
                        it("All Caps", Cmd::Style(StyleCmd::AllCaps)),
                        it("Superscript", Cmd::Style(StyleCmd::Superscript)),
                        it("Subscript", Cmd::Style(StyleCmd::Subscript)),
                    ],
                ),
                Sep,
                Sub(
                    "Expert Kerning",
                    vec![stub("Pair Kerning…"), stub("Edit Tracks…")],
                ),
                Sub(
                    "Expert Tracking",
                    vec![
                        it("No Track", Cmd::SetTracking(Tracking::NoTrack)),
                        it("Very Loose", Cmd::SetTracking(Tracking::VeryLoose)),
                        it("Loose", Cmd::SetTracking(Tracking::Loose)),
                        it("Normal", Cmd::SetTracking(Tracking::Normal)),
                        it("Tight", Cmd::SetTracking(Tracking::Tight)),
                        it("Very Tight", Cmd::SetTracking(Tracking::VeryTight)),
                    ],
                ),
                dlg("Horizontal Scale…", Dlg::Character),
                Sep,
                dlg("Character…", Dlg::Character),
                dlg("Paragraph…", Dlg::Paragraph),
                dlg("Indents/Tabs…", Dlg::Indents),
                dlg("Hyphenation…", Dlg::Hyphenation),
                Sub(
                    "Alignment",
                    vec![
                        it("Left", Cmd::SetAlign(Alignment::Left)),
                        it("Center", Cmd::SetAlign(Alignment::Center)),
                        it("Right", Cmd::SetAlign(Alignment::Right)),
                        it("Justify", Cmd::SetAlign(Alignment::Justify)),
                        it("Force justify", Cmd::SetAlign(Alignment::ForceJustify)),
                    ],
                ),
                Sub("Style", vec![Entry::Dyn(Dyn::ParaStyles)]),
                dlg("Define Styles…", Dlg::DefineStyles),
            ],
        ),
        (
            "Element",
            vec![
                Sub("Fill", pats),
                Sub("Stroke", widths),
                dlg("Fill and Stroke…", Dlg::FillStroke),
                Sub(
                    "Frame",
                    vec![
                        stub("Change to Frame"),
                        stub("Frame Options…"),
                        stub("Attach Content"),
                        stub("Remove From Frame"),
                    ],
                ),
                Sep,
                Sub(
                    "Arrange",
                    vec![
                        it("Bring to Front", Cmd::Arrange(Arrange::Front)),
                        it("Bring Forward", Cmd::Arrange(Arrange::Forward)),
                        it("Send Backward", Cmd::Arrange(Arrange::Backward)),
                        it("Send to Back", Cmd::Arrange(Arrange::Back)),
                    ],
                ),
                dlg("Align Objects…", Dlg::AlignObjects),
                stub("Text Wrap…"),
                Sep,
                it("Group", Cmd::Group),
                it("Ungroup", Cmd::Ungroup),
                it("Lock Position", Cmd::Lock),
                it("Unlock Position", Cmd::Unlock),
                stub("Mask"),
                stub("Unmask"),
                Sep,
                Sub(
                    "Image",
                    vec![
                        stub("Image Control…"),
                        stub("Image Lightness…"),
                        stub("Image Type"),
                    ],
                ),
                dlg("Polygon Settings…", Dlg::PolygonSettings),
                dlg("Rounded Corners…", Dlg::RoundedCorners),
                stub("Link Info…"),
                stub("Link Options…"),
                it("Non-Printing", Cmd::NonPrinting),
                it("Remove Transformation", Cmd::RemoveTransform),
            ],
        ),
        (
            "Utilities",
            vec![
                Sub(
                    "Plug-ins",
                    vec![
                        stub("Add Cont'd Line…"),
                        stub("Balance Columns"),
                        stub("Drop Cap…"),
                        stub("Keyline…"),
                    ],
                ),
                Sep,
                dlg("Find…", Dlg::Find),
                stub("Find Next"),
                stub("Change…"),
                stub("Spelling…"),
                Sep,
                stub("Book…"),
                stub("Index Entry…"),
                stub("Show Index…"),
                stub("Create Index…"),
                stub("Create Table of Contents…"),
                Sep,
                dlg("Define Colors…", Dlg::DefineColors),
                Sep,
                Sub(
                    "Convert Legacy Text to Unicode",
                    vec![
                        stub("Nudi / Praja / Baraha…"),
                        stub("Anu / Shree-Lipi…"),
                        stub("Chanakya / Nalanda…"),
                    ],
                ),
                Sub(
                    "Convert Unicode to Legacy Text",
                    vec![stub("Nudi…"), stub("Baraha…"), stub("Anu…")],
                ),
                Sub(
                    "Transliterate",
                    vec![
                        stub("Kannada ⇄ Devanagari…"),
                        stub("Kannada ⇄ Latin (ISO 15919)…"),
                    ],
                ),
            ],
        ),
        (
            "View",
            vec![
                it("Display Master Items", Cmd::DisplayMaster),
                it("Display Non-Printing Items", Cmd::DisplayNonPrinting),
                Sep,
                it("Zoom In", Cmd::ZoomIn),
                it("Zoom Out", Cmd::ZoomOut),
                it("Actual Size", Cmd::ZoomPct(100)),
                it("Fit in Window", Cmd::FitWindow),
                it("Entire Pasteboard", Cmd::Pasteboard),
                Sub("Zoom To", zoom),
                Sep,
                it("Hide/Show Rulers", Cmd::Rulers),
                it("Snap to Rulers", Cmd::SnapRulers),
                it("Zero Lock", Cmd::ZeroLock),
                Sep,
                it("Hide/Show Guides", Cmd::Guides),
                it("Snap to Guides", Cmd::SnapGuides),
                it("Lock Guides", Cmd::LockGuides),
                it("Clear Ruler Guides", Cmd::ClearGuides),
                it("Send Guides to Back", Cmd::GuidesToBack),
                Sep,
                it("Hide/Show Scroll Bars", Cmd::ScrollBars),
            ],
        ),
        (
            "Window",
            vec![
                stub("Cascade"),
                stub("Tile"),
                Sep,
                it("Hide/Show Tools", Cmd::Palette(Pal::Tools)),
                it("Hide/Show Control Palette", Cmd::Palette(Pal::Control)),
                it("Hide/Show Colors", Cmd::Palette(Pal::Colors)),
                it("Hide/Show Styles", Cmd::Palette(Pal::Styles)),
                it("Hide/Show Layers", Cmd::Palette(Pal::Layers)),
                it("Hide/Show Master Pages", Cmd::Palette(Pal::Masters)),
                it("Hide/Show Hyperlinks", Cmd::Palette(Pal::Hyperlinks)),
                Sub(
                    "Plug-in Palettes",
                    vec![stub("Align Objects"), stub("Attributes")],
                ),
                Sep,
                Entry::Dyn(Dyn::Windows),
            ],
        ),
        (
            "Help",
            vec![
                stub("Contents"),
                dlg("Keyboard Shortcuts", Dlg::Shortcuts),
                Sep,
                dlg("About Puta…", Dlg::About),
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
    match c {
        New => sc(ctrl, Key::N),
        Open => sc(ctrl, Key::O),
        Close => sc(ctrl, Key::F4),
        Save => sc(ctrl, Key::S),
        SaveAs => sc(cs, Key::S),
        Place => sc(ctrl, Key::D),
        Exit => sc(ctrl, Key::Q),
        Undo => sc(ctrl, Key::Z),
        Redo => sc(cs, Key::Z),
        Cut => sc(ctrl, Key::X),
        Copy => sc(ctrl, Key::C),
        Paste => sc(ctrl, Key::V),
        SelectAll => sc(ctrl, Key::A),
        DeselectAll => sc(cs, Key::A),
        EditStory => sc(ctrl, Key::E),
        GoBack => sc(Modifiers::ALT, Key::ArrowLeft),
        GoForward => sc(Modifiers::ALT, Key::ArrowRight),
        Style(StyleCmd::Normal) => sc(cs, Key::Space),
        Style(StyleCmd::Bold) => sc(cs, Key::B),
        Style(StyleCmd::Italic) => sc(cs, Key::I),
        Style(StyleCmd::Underline) => sc(cs, Key::U),
        Style(StyleCmd::Strike) => sc(cs, Key::S).filter(|_| false),
        SetAlign(Alignment::Left) => sc(cs, Key::L),
        SetAlign(Alignment::Center) => sc(cs, Key::C),
        SetAlign(Alignment::Right) => sc(cs, Key::R),
        SetAlign(Alignment::Justify) => sc(cs, Key::J),
        SetAlign(Alignment::ForceJustify) => sc(cs, Key::F),
        Arrange(self::Arrange::Front) => sc(ctrl, Key::F),
        Arrange(self::Arrange::Back) => sc(ctrl, Key::B),
        Group => sc(ctrl, Key::G),
        Ungroup => sc(cs, Key::G),
        Lock => sc(ctrl, Key::L),
        Unlock => sc(ca, Key::L),
        ZoomIn => sc(ctrl, Key::Equals),
        ZoomOut => sc(ctrl, Key::Minus),
        ZoomPct(100) => sc(ctrl, Key::Num1),
        ZoomPct(200) => sc(ctrl, Key::Num2),
        ZoomPct(400) => sc(ctrl, Key::Num4),
        ZoomPct(50) => sc(ctrl, Key::Num5),
        ZoomPct(75) => sc(ctrl, Key::Num7),
        FitWindow => sc(ctrl, Key::W),
        Pasteboard => sc(ca, Key::Num0),
        Rulers => sc(ctrl, Key::R),
        Guides => sc(ctrl, Key::J),
        SnapGuides => sc(ctrl, Key::U),
        LockGuides => sc(ca, Key::Semicolon),
        Palette(Pal::Tools) => sc(ctrl, Key::Num6),
        Palette(Pal::Control) => sc(ctrl, Key::Quote),
        Palette(Pal::Colors) => sc(ctrl, Key::K),
        Palette(Pal::Styles) => sc(ctrl, Key::Y),
        Palette(Pal::Layers) => sc(ctrl, Key::Num8),
        Palette(Pal::Masters) => sc(ca, Key::Num8),
        NextDoc => sc(ctrl, Key::Tab),
        PrevDoc => sc(cs, Key::Tab),
        ReopenClosed => sc(cs, Key::T),
        Dialog(Dlg::Character) => sc(ctrl, Key::T),
        Dialog(Dlg::Paragraph) => sc(ctrl, Key::M),
        Dialog(Dlg::Indents) => sc(ctrl, Key::I),
        Dialog(Dlg::Hyphenation) => sc(ctrl, Key::H),
        Dialog(Dlg::DefineStyles) => sc(ctrl, Key::Num3),
        Dialog(Dlg::GoToPage) => sc(Modifiers::ALT, Key::G),
        Dialog(Dlg::Find) => sc(ca, Key::F),
        Dialog(Dlg::Preferences) => sc(ctrl, Key::Comma),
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

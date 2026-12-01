//! Crate-local output model. A follow-up maps this onto `puta_core::Publication`.
//!
//! Text offsets (`Run::start`, `Run::len`, `FootnoteRef::offset`, `ImageRef::offset`)
//! are UTF-8 byte offsets into `Paragraph::text`. All lengths are PostScript points.

/// Forced line break inside a paragraph (Word `w:br`, RTF `\line`, PageMaker `<r>`).
pub const LINE_BREAK: char = '\u{2028}';
/// Page break inside the text flow.
pub const PAGE_BREAK: char = '\u{000C}';
/// Column break inside the text flow.
pub const COLUMN_BREAK: char = '\u{000B}';
/// Placeholder for an inline image; see `Paragraph::images`.
pub const OBJECT_REPLACEMENT: char = '\u{FFFC}';
/// Automatic page-number marker (PageMaker `<\d>`).
pub const PAGE_NUMBER_MARKER: char = '\u{E000}';

/// Detected source format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceFormat {
    Docx,
    Rtf,
    TaggedText,
    PlainText,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedText {
    pub format: SourceFormat,
    pub paragraphs: Vec<Paragraph>,
    pub styles: Vec<StyleDef>,
    pub footnotes: Vec<Footnote>,
    pub images: Vec<Image>,
    pub tables: Vec<Table>,
    /// How the text bytes were decoded (encoding detection result, fallbacks).
    pub encoding_note: Option<String>,
    /// Non-fatal problems (unknown tags, missing parts, skipped external links).
    pub warnings: Vec<String>,
}

impl ImportedText {
    pub(crate) fn new(format: SourceFormat) -> Self {
        ImportedText {
            format,
            paragraphs: Vec::new(),
            styles: Vec::new(),
            footnotes: Vec::new(),
            images: Vec::new(),
            tables: Vec::new(),
            encoding_note: None,
            warnings: Vec::new(),
        }
    }

    /// Body text with paragraphs joined by `'\n'` (tables and notes excluded).
    pub fn plain_text(&self) -> String {
        let parts: Vec<&str> = self.paragraphs.iter().map(|p| p.text.as_str()).collect();
        parts.join("\n")
    }

    pub fn style(&self, name: &str) -> Option<&StyleDef> {
        self.styles.iter().find(|s| s.name == name)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paragraph {
    pub text: String,
    pub style_name: Option<String>,
    pub para: ParaProps,
    pub runs: Vec<Run>,
    pub footnote_refs: Vec<FootnoteRef>,
    pub images: Vec<ImageRef>,
    /// Set on the (empty) placeholder paragraph that anchors a table in the flow.
    pub table: Option<usize>,
}

impl Paragraph {
    pub fn run_text(&self, run: &Run) -> &str {
        self.text.get(run.start..run.start + run.len).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FootnoteRef {
    pub offset: usize,
    /// Index into `ImportedText::footnotes`.
    pub footnote: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageRef {
    pub offset: usize,
    /// Index into `ImportedText::images`.
    pub image: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment {
    Left,
    Center,
    Right,
    Justify,
    ForceJustify,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineSpacing {
    /// Multiple of single line spacing.
    Multiple(f64),
    Exact(f64),
    AtLeast(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabKind {
    Left,
    Center,
    Right,
    Decimal,
    Bar,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TabStop {
    pub position: f64,
    pub kind: TabKind,
    pub leader: Option<char>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListInfo {
    pub level: u8,
    /// Rendered label (already prefixed to the paragraph text, followed by its separator).
    pub label: String,
}

/// Paragraph properties. `None` means "not specified" (application default).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParaProps {
    pub alignment: Option<Alignment>,
    pub left_indent: Option<f64>,
    pub right_indent: Option<f64>,
    /// Negative for a hanging indent.
    pub first_line_indent: Option<f64>,
    pub space_before: Option<f64>,
    pub space_after: Option<f64>,
    pub line_spacing: Option<LineSpacing>,
    pub tabs: Vec<TabStop>,
    pub keep_with_next: Option<bool>,
    pub keep_together: Option<bool>,
    pub page_break_before: Option<bool>,
    pub column_break_before: Option<bool>,
    pub widow_control: Option<bool>,
    /// 0-based outline level (0 = level 1 heading).
    pub outline_level: Option<u8>,
    pub list: Option<ListInfo>,
}

impl ParaProps {
    /// Overlay `over` onto `self`; set fields in `over` win, tab lists are merged by position.
    pub fn apply(&mut self, over: &ParaProps) {
        macro_rules! take {
            ($($f:ident),*) => { $( if over.$f.is_some() { self.$f = over.$f.clone(); } )* };
        }
        take!(
            alignment,
            left_indent,
            right_indent,
            first_line_indent,
            space_before,
            space_after,
            line_spacing,
            keep_with_next,
            keep_together,
            page_break_before,
            column_break_before,
            widow_control,
            outline_level,
            list
        );
        for t in &over.tabs {
            self.tabs.retain(|e| (e.position - t.position).abs() > 0.01);
            self.tabs.push(t.clone());
        }
        self.tabs.sort_by(|a, b| a.position.total_cmp(&b.position));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Color {
    pub rgb: Option<[u8; 3]>,
    pub name: Option<String>,
}

impl Color {
    pub fn rgb(r: u8, g: u8, b: u8) -> Self {
        Color {
            rgb: Some([r, g, b]),
            name: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tracking {
    /// Absolute extra letter spacing in points (Word, RTF).
    Points(f64),
    /// Extra spacing in thousandths of an em.
    EmThousandths(f64),
    /// PageMaker named track: -2 very tight .. 0 normal .. 2 very loose.
    Level(i8),
}

/// Character properties with "unspecified" states, used for styles and inheritance.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CharProps {
    pub font_name: Option<String>,
    pub complex_font: Option<String>,
    pub size: Option<f64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub superscript: Option<bool>,
    pub subscript: Option<bool>,
    pub all_caps: Option<bool>,
    pub small_caps: Option<bool>,
    pub color: Option<Color>,
    pub tracking: Option<Tracking>,
    pub kern: Option<f64>,
    pub baseline_shift: Option<f64>,
    pub leading: Option<f64>,
    pub language: Option<String>,
}

impl CharProps {
    pub fn apply(&mut self, over: &CharProps) {
        macro_rules! take {
            ($($f:ident),*) => { $( if over.$f.is_some() { self.$f = over.$f.clone(); } )* };
        }
        take!(
            font_name,
            complex_font,
            size,
            bold,
            italic,
            underline,
            strike,
            superscript,
            subscript,
            all_caps,
            small_caps,
            color,
            tracking,
            kern,
            baseline_shift,
            leading,
            language
        );
    }
}

/// A styled span of `Paragraph::text` with fully resolved properties.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Run {
    pub start: usize,
    pub len: usize,
    pub font_name: Option<String>,
    /// Complex-script font (Word `w:cs`), kept so Indic runs can be re-fonted.
    pub complex_font: Option<String>,
    pub size: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub superscript: bool,
    pub subscript: bool,
    pub all_caps: bool,
    pub small_caps: bool,
    pub color: Option<Color>,
    pub tracking: Option<Tracking>,
    /// Manual kerning, in ems as written by PageMaker.
    pub kern: Option<f64>,
    pub baseline_shift: Option<f64>,
    pub leading: Option<f64>,
    pub language: Option<String>,
    /// Original 8-bit codes for runs in a legacy (non-Unicode) Indic font.
    pub raw_bytes: Option<Vec<u8>>,
}

impl Run {
    pub(crate) fn from_props(p: &CharProps) -> Run {
        Run {
            start: 0,
            len: 0,
            font_name: p.font_name.clone(),
            complex_font: p.complex_font.clone(),
            size: p.size,
            bold: p.bold.unwrap_or(false),
            italic: p.italic.unwrap_or(false),
            underline: p.underline.unwrap_or(false),
            strike: p.strike.unwrap_or(false),
            superscript: p.superscript.unwrap_or(false),
            subscript: p.subscript.unwrap_or(false),
            all_caps: p.all_caps.unwrap_or(false),
            small_caps: p.small_caps.unwrap_or(false),
            color: p.color.clone(),
            tracking: p.tracking,
            kern: p.kern,
            baseline_shift: p.baseline_shift,
            leading: p.leading,
            language: p.language.clone(),
            raw_bytes: None,
        }
    }

    pub(crate) fn same_format(&self, o: &Run) -> bool {
        self.font_name == o.font_name
            && self.complex_font == o.complex_font
            && self.size == o.size
            && self.bold == o.bold
            && self.italic == o.italic
            && self.underline == o.underline
            && self.strike == o.strike
            && self.superscript == o.superscript
            && self.subscript == o.subscript
            && self.all_caps == o.all_caps
            && self.small_caps == o.small_caps
            && self.color == o.color
            && self.tracking == o.tracking
            && self.kern == o.kern
            && self.baseline_shift == o.baseline_shift
            && self.leading == o.leading
            && self.language == o.language
            && self.raw_bytes.is_some() == o.raw_bytes.is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleKind {
    Paragraph,
    Character,
    Table,
    Numbering,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StyleDef {
    /// Source identifier (DOCX style id, RTF style number, or the name).
    pub id: String,
    pub name: String,
    pub kind: StyleKind,
    /// Parent style name.
    pub based_on: Option<String>,
    /// Next-paragraph style name.
    pub next: Option<String>,
    pub is_default: bool,
    /// Properties defined by this style itself (not inherited).
    pub para: ParaProps,
    pub chars: CharProps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    Footnote,
    Endnote,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Footnote {
    pub id: String,
    pub kind: NoteKind,
    /// Reference mark as inserted in the body text.
    pub mark: String,
    pub paragraphs: Vec<Paragraph>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub name: Option<String>,
    pub mime: String,
    pub data: Vec<u8>,
    pub width: Option<f64>,
    pub height: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VMerge {
    #[default]
    None,
    Restart,
    Continue,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableCell {
    pub paragraphs: Vec<Paragraph>,
    pub col_span: u32,
    pub v_merge: VMerge,
    pub width: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableRow {
    pub cells: Vec<TableCell>,
    pub is_header: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    pub style_name: Option<String>,
    pub column_widths: Vec<f64>,
    pub rows: Vec<TableRow>,
}

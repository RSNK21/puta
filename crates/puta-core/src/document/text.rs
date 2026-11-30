//! Stories, paragraph/character formats, styles and formatting runs.
//!
//! Story text is a Unicode `String`. Offsets everywhere are **UTF-8 byte
//! offsets** that must fall on character boundaries. Special characters:
//! [`PARAGRAPH_END`] ends a paragraph, [`LINE_BREAK`] is a forced line break,
//! `\t` a tab, [`INLINE_ANCHOR`] marks the position of an inline graphic, and
//! [`PAGE_NUMBER`] is an auto page-number marker. Soft hyphen (U+00AD) and
//! no-break space (U+00A0) are stored as themselves.
//!
//! Formatting is stored as runs of *attributes* ([`ParaAttrs`], [`CharAttrs`]),
//! which set only some fields, on top of named styles. Resolution cascades
//! (later wins): document defaults → paragraph style chain (root first) →
//! paragraph run overrides for paragraph formats; and document defaults →
//! paragraph style's character attributes → character style chain → character
//! run overrides for character formats.

use std::ops::Range;

use serde::{Deserialize, Deserializer, Serialize};

use super::ids::{ColorId, FontId, StoryId, StyleId};
use super::item::Item;
use super::resources::Color;
use crate::error::CoreError;

/// Paragraph terminator.
pub const PARAGRAPH_END: char = '\n';
/// Forced line break within a paragraph.
pub const LINE_BREAK: char = '\u{2028}';
/// Placeholder for an inline graphic (see [`InlineItem`]).
pub const INLINE_ANCHOR: char = '\u{FFFC}';
/// Auto page-number marker (same code point IDML uses).
pub const PAGE_NUMBER: char = '\u{18}';

/// Deserializes a present field as `Some`, so `Option<Option<T>>` keeps `Some(None)`.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

/// Generates a fully specified format struct and a sparse "attributes" twin
/// whose fields are all optional overrides.
macro_rules! formats {
    (
        $(#[$cm:meta])* $concrete:ident;
        $(#[$am:meta])* $attrs:ident;
        { $( $(#[$fm:meta])* $f:ident : $t:ty = $d:expr, )* }
    ) => {
        $(#[$cm])*
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct $concrete {
            $( $(#[$fm])* pub $f: $t, )*
        }

        impl Default for $concrete {
            fn default() -> Self {
                Self { $( $f: $d, )* }
            }
        }

        impl $concrete {
            /// A copy with `attrs` applied on top.
            pub fn with(&self, attrs: &$attrs) -> Self {
                let mut out = self.clone();
                attrs.apply_to(&mut out);
                out
            }
        }

        $(#[$am])*
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        pub struct $attrs {
            $(
                $(#[$fm])*
                #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
                pub $f: Option<$t>,
            )*
        }

        impl $attrs {
            /// Writes every set attribute into `base`.
            pub fn apply_to(&self, base: &mut $concrete) {
                $( if let Some(v) = &self.$f { base.$f = v.clone(); } )*
            }

            /// Overlays the attributes set in `other` onto `self`.
            pub fn merge(&mut self, other: &Self) {
                $( if other.$f.is_some() { self.$f = other.$f.clone(); } )*
            }

            /// Whether no attribute is set.
            pub fn is_empty(&self) -> bool {
                [$( self.$f.is_none(), )*].iter().all(|b| *b)
            }

            /// The attributes of `target` that differ from `base`.
            pub fn diff(base: &$concrete, target: &$concrete) -> Self {
                Self { $( $f: (base.$f != target.$f).then(|| target.$f.clone()), )* }
            }

            /// Attributes setting every field to the value in `format`.
            pub fn from_format(format: &$concrete) -> Self {
                Self { $( $f: Some(format.$f.clone()), )* }
            }
        }
    };
}

/// Paragraph alignment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Alignment {
    /// Flush left.
    #[default]
    Left,
    /// Flush right.
    Right,
    /// Centred.
    Center,
    /// Justified, last line flush left.
    Justify,
    /// Justified including the last line.
    ForceJustify,
}

/// How the first baseline is placed relative to the leading slug.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeadingMethod {
    /// PageMaker default: baseline at 2/3 of the leading slug.
    #[default]
    Proportional,
    /// Top of the tallest ascender aligns with the slug top.
    TopOfCaps,
    /// Leading measured upward from the baseline (InDesign style).
    Baseline,
}

/// Tab stop alignment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabAlign {
    /// Left.
    #[default]
    Left,
    /// Right.
    Right,
    /// Centre.
    Center,
    /// Decimal point.
    Decimal,
}

/// A tab stop.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabStop {
    /// Position from the left indent.
    pub position: f64,
    /// Alignment.
    pub align: TabAlign,
    /// Leader characters (empty for none), e.g. `"."`.
    pub leader: String,
}

/// Hyphenation settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hyphenation {
    /// Hyphenation enabled.
    pub enabled: bool,
    /// Use the dictionary (otherwise only manual/discretionary hyphens).
    pub dictionary: bool,
    /// Shortest word that may be hyphenated.
    pub min_word: u8,
    /// Minimum characters before a hyphen.
    pub min_before: u8,
    /// Minimum characters after a hyphen.
    pub min_after: u8,
    /// Maximum consecutive hyphenated lines (0 = unlimited).
    pub max_consecutive: u8,
    /// Hyphenation zone for unjustified text, in points.
    pub zone: f64,
}

impl Default for Hyphenation {
    fn default() -> Self {
        Self {
            enabled: true,
            dictionary: true,
            min_word: 5,
            min_before: 2,
            min_after: 3,
            max_consecutive: 3,
            zone: 36.0,
        }
    }
}

/// A paragraph rule above or below.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParaRule {
    /// Line weight.
    pub width: f64,
    /// Line style.
    pub style: super::item::StrokeStyle,
    /// Colour.
    pub color: ColorId,
    /// Tint percent.
    pub tint: f64,
    /// Span the column width (otherwise the text width).
    pub width_of_column: bool,
    /// Left indent of the rule.
    pub left_indent: f64,
    /// Right indent of the rule.
    pub right_indent: f64,
    /// Offset from the baseline (below) or slug top (above); `None` = automatic.
    pub offset: Option<f64>,
}

/// Word and letter spacing limits for justification, in percent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spacing {
    /// Minimum word space.
    pub word_min: f64,
    /// Desired word space.
    pub word_desired: f64,
    /// Maximum word space.
    pub word_max: f64,
    /// Minimum letter space.
    pub letter_min: f64,
    /// Desired letter space.
    pub letter_desired: f64,
    /// Maximum letter space.
    pub letter_max: f64,
}

impl Default for Spacing {
    /// PageMaker defaults.
    fn default() -> Self {
        Self {
            word_min: 75.0,
            word_desired: 100.0,
            word_max: 150.0,
            letter_min: -5.0,
            letter_desired: 0.0,
            letter_max: 25.0,
        }
    }
}

/// Line-composition strategy hint.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Composer {
    /// Engine default.
    #[default]
    Default,
    /// Line-by-line (PageMaker).
    SingleLine,
    /// Whole-paragraph optimisation.
    Paragraph,
    /// Complex-script aware composer (InDesign World-Ready).
    WorldReady,
}

/// Drop cap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DropCap {
    /// Lines tall.
    pub lines: u8,
    /// Number of characters.
    pub chars: u8,
}

formats! {
    /// Fully resolved paragraph formatting.
    ParaFormat;
    /// Sparse paragraph overrides; unset fields inherit.
    ParaAttrs;
    {
        /// Alignment.
        alignment: Alignment = Alignment::Left,
        /// Left indent.
        left_indent: f64 = 0.0,
        /// Right indent.
        right_indent: f64 = 0.0,
        /// First-line indent relative to the left indent (negative = hanging).
        first_indent: f64 = 0.0,
        /// Space before the paragraph.
        space_before: f64 = 0.0,
        /// Space after the paragraph.
        space_after: f64 = 0.0,
        /// Leading method.
        leading_method: LeadingMethod = LeadingMethod::Proportional,
        /// Auto leading as percent of the font size.
        auto_leading_pct: f64 = 120.0,
        /// Tab stops (empty = default stops every half inch).
        tabs: Vec<TabStop> = Vec::new(),
        /// Hyphenation.
        hyphenation: Hyphenation = Hyphenation::default(),
        /// Justification spacing limits.
        spacing: Spacing = Spacing::default(),
        /// Keep with the next N lines (0 = off).
        keep_with_next: u8 = 0,
        /// Keep all lines of the paragraph together.
        keep_together: bool = false,
        /// Widow control: minimum lines at the top of a column (0 = off).
        widow_control: u8 = 0,
        /// Orphan control: minimum lines at the bottom of a column (0 = off).
        orphan_control: u8 = 0,
        /// Start in the next column.
        column_break_before: bool = false,
        /// Start on the next page.
        page_break_before: bool = false,
        /// Rule above.
        rule_above: Option<ParaRule> = None,
        /// Rule below.
        rule_below: Option<ParaRule> = None,
        /// Language override (BCP 47); `None` uses the document language.
        language: Option<String> = None,
        /// Composer hint.
        composer: Composer = Composer::Default,
        /// Include in a generated table of contents.
        include_in_toc: bool = false,
        /// Spelling/hyphenation dictionary name.
        dictionary: Option<String> = None,
        /// Drop cap.
        drop_cap: Option<DropCap> = None,
    }
}

/// Line spacing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum Leading {
    /// Auto leading: the paragraph's `auto_leading_pct` of the largest size on the line.
    #[default]
    Auto,
    /// Fixed leading in points.
    Fixed(f64),
}

/// Capitalisation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Case {
    /// As typed.
    #[default]
    Normal,
    /// All capitals.
    AllCaps,
    /// Small capitals.
    SmallCaps,
}

/// Vertical position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    /// Baseline.
    #[default]
    Normal,
    /// Superscript.
    Superscript,
    /// Subscript.
    Subscript,
}

/// Tracking (range kerning). PageMaker uses named tracks whose amount varies
/// with point size; `Custom` is a fixed amount in 1/1000 em.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum Tracking {
    /// No track.
    #[default]
    NoTrack,
    /// Very loose.
    VeryLoose,
    /// Loose.
    Loose,
    /// Normal.
    Normal,
    /// Tight.
    Tight,
    /// Very tight.
    VeryTight,
    /// Fixed amount in 1/1000 em.
    Custom(f64),
}

formats! {
    /// Fully resolved character formatting.
    CharFormat;
    /// Sparse character overrides; unset fields inherit.
    CharAttrs;
    {
        /// Font; `None` uses the application default font.
        font: Option<FontId> = None,
        /// Size in points.
        size: f64 = 12.0,
        /// Leading.
        leading: Leading = Leading::Auto,
        /// Bold.
        bold: bool = false,
        /// Italic.
        italic: bool = false,
        /// Underline.
        underline: bool = false,
        /// Strikethrough.
        strikethrough: bool = false,
        /// Capitalisation.
        case: Case = Case::Normal,
        /// Superscript/subscript.
        position: Position = Position::Normal,
        /// Reverse (paper-coloured) text.
        reverse: bool = false,
        /// Outline.
        outline: bool = false,
        /// Shadow.
        shadow: bool = false,
        /// Tracking.
        tracking: Tracking = Tracking::NoTrack,
        /// Manual kerning after this character, in 1/1000 em.
        kerning: f64 = 0.0,
        /// Horizontal scale (set width) percent.
        horizontal_scale: f64 = 100.0,
        /// Baseline shift in points (up is positive).
        baseline_shift: f64 = 0.0,
        /// Colour.
        color: ColorId = Color::BLACK,
        /// Tint percent.
        tint: f64 = 100.0,
        /// Language override (BCP 47).
        language: Option<String> = None,
        /// Do not break a line inside this text.
        no_break: bool = false,
        /// Original 8-bit font name retained after legacy-to-Unicode conversion.
        legacy_font: Option<String> = None,
    }
}

/// A paragraph style.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParaStyle {
    /// Id.
    pub id: StyleId,
    /// Name.
    pub name: String,
    /// Parent style.
    pub based_on: Option<StyleId>,
    /// Style applied to the following paragraph after Enter.
    pub next_style: Option<StyleId>,
    /// Paragraph attributes set by this style.
    pub para: ParaAttrs,
    /// Character attributes set by this style.
    pub char: CharAttrs,
}

/// A character style.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharStyle {
    /// Id.
    pub id: StyleId,
    /// Name.
    pub name: String,
    /// Parent style.
    pub based_on: Option<StyleId>,
    /// Character attributes set by this style.
    pub char: CharAttrs,
}

/// Which style table a style id refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StyleKind {
    /// Paragraph styles.
    Paragraph,
    /// Character styles.
    Character,
}

/// A formatting run over `start..start + len` (byte offsets).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Run<A> {
    /// First byte.
    pub start: usize,
    /// Length in bytes.
    pub len: usize,
    /// Applied style.
    pub style: Option<StyleId>,
    /// Local overrides on top of the style.
    pub overrides: A,
}

impl<A> Run<A> {
    /// One past the last byte.
    pub fn end(&self) -> usize {
        self.start + self.len
    }

    /// The covered byte range.
    pub fn range(&self) -> Range<usize> {
        self.start..self.end()
    }
}

/// A footnote anchored in a story; its text is a separate story.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Footnote {
    /// Byte offset of the reference mark.
    pub anchor: usize,
    /// Story holding the footnote text.
    pub story: StoryId,
    /// Custom reference mark instead of automatic numbering.
    pub custom_mark: Option<String>,
}

/// An inline graphic that flows with the text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InlineItem {
    /// Byte offset of its [`INLINE_ANCHOR`] character.
    pub anchor: usize,
    /// The item; its bounds give the size, position is set by composition.
    pub item: Item,
    /// Vertical offset of the item's bottom from the baseline.
    pub baseline_offset: f64,
}

/// Page range of an index entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IndexRange {
    /// The page the marker is on.
    CurrentPage,
    /// Until the next paragraph style change.
    UntilNextStyleChange,
    /// Until the next use of a paragraph style.
    UntilNextUseOf(StyleId),
    /// For the next N paragraphs.
    ForParagraphs(u32),
    /// No page number.
    SuppressPageRange,
    /// "See" cross-reference.
    See(String),
    /// "See also" cross-reference.
    SeeAlso(String),
}

/// An index marker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IndexMarker {
    /// Byte offset.
    pub anchor: usize,
    /// Topic levels (up to three in PageMaker), outermost first.
    pub topics: Vec<String>,
    /// Sort keys per level (empty strings sort by topic).
    pub sort_keys: Vec<String>,
    /// Page range.
    pub range: IndexRange,
}

/// A non-printing note anchored in the text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// Byte offset.
    pub anchor: usize,
    /// Author.
    pub author: String,
    /// Note text.
    pub text: String,
}

/// A story: the text and formatting shared by a chain of threaded text blocks.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Story {
    /// Id.
    pub id: StoryId,
    /// Optional name.
    #[serde(default)]
    pub name: Option<String>,
    /// Unicode text.
    pub text: String,
    /// Paragraph runs, sorted. The run covering a paragraph's first byte formats the paragraph.
    pub para_runs: Vec<Run<ParaAttrs>>,
    /// Character runs, sorted and non-overlapping. Uncovered text uses defaults.
    pub char_runs: Vec<Run<CharAttrs>>,
    /// Footnotes.
    #[serde(default)]
    pub footnotes: Vec<Footnote>,
    /// Inline graphics.
    #[serde(default)]
    pub inline_items: Vec<InlineItem>,
    /// Index markers.
    #[serde(default)]
    pub index_markers: Vec<IndexMarker>,
    /// Notes.
    #[serde(default)]
    pub notes: Vec<Note>,
}

fn run_at<A>(runs: &[Run<A>], offset: usize, text_len: usize) -> Option<&Run<A>> {
    runs.iter()
        .find(|r| r.start <= offset && offset < r.end())
        .or_else(|| {
            (offset == text_len)
                .then(|| runs.iter().rev().find(|r| r.len > 0 && r.end() == offset))
                .flatten()
        })
}

/// Splits runs at `range` boundaries, fills uncovered gaps inside `range`
/// with default runs, applies `f` to every run inside `range`, then merges
/// adjacent identical runs.
fn edit_runs<A: Clone + Default + PartialEq>(
    runs: &mut Vec<Run<A>>,
    range: Range<usize>,
    mut f: impl FnMut(&mut Run<A>),
) {
    runs.sort_by_key(|r| r.start);
    let mut out: Vec<Run<A>> = Vec::with_capacity(runs.len() + 2);
    let mut cursor = range.start;
    let push_gap = |out: &mut Vec<Run<A>>, from: usize, to: usize| {
        if to > from {
            out.push(Run {
                start: from,
                len: to - from,
                style: None,
                overrides: A::default(),
            });
        }
    };
    for r in runs.drain(..) {
        let (s, e) = (r.start, r.end());
        if e <= range.start || s >= range.end {
            if s >= range.end && cursor < range.end {
                push_gap(&mut out, cursor, range.end);
                cursor = range.end;
            }
            out.push(r);
            continue;
        }
        if s > cursor {
            push_gap(&mut out, cursor, s);
        }
        for (a, b) in [
            (s, range.start.max(s)),
            (range.start.max(s), range.end.min(e)),
            (range.end.min(e), e),
        ] {
            if b > a {
                out.push(Run {
                    start: a,
                    len: b - a,
                    ..r.clone()
                });
            }
        }
        cursor = cursor.max(e.min(range.end));
    }
    if cursor < range.end {
        push_gap(&mut out, cursor, range.end);
    }
    out.sort_by_key(|r| r.start);
    for r in out.iter_mut() {
        if r.start >= range.start && r.end() <= range.end {
            f(r);
        }
    }
    *runs = out;
    merge_runs(runs);
}

fn merge_runs<A: PartialEq>(runs: &mut Vec<Run<A>>) {
    runs.retain(|r| r.len > 0);
    let mut i = 1;
    while i < runs.len() {
        let (a, b) = (&runs[i - 1], &runs[i]);
        if a.end() == b.start && a.style == b.style && a.overrides == b.overrides {
            runs[i - 1].len += runs[i].len;
            runs.remove(i);
        } else {
            i += 1;
        }
    }
}

fn shift_runs_for_insert<A>(runs: &mut [Run<A>], offset: usize, n: usize) {
    let grow = runs
        .iter()
        .position(|r| r.start < offset && offset <= r.end())
        .or_else(|| runs.iter().position(|r| r.start == offset));
    for (i, r) in runs.iter_mut().enumerate() {
        if Some(i) == grow {
            r.len += n;
        } else if r.start >= offset {
            r.start += n;
        }
    }
}

fn shift_runs_for_delete<A: PartialEq>(runs: &mut Vec<Run<A>>, range: &Range<usize>) {
    let map = |p: usize| {
        if p <= range.start {
            p
        } else if p >= range.end {
            p - range.len()
        } else {
            range.start
        }
    };
    for r in runs.iter_mut() {
        let (s, e) = (map(r.start), map(r.end()));
        r.start = s;
        r.len = e - s;
    }
    merge_runs(runs);
}

impl Story {
    /// An empty story.
    pub fn new(id: StoryId) -> Self {
        Self {
            id,
            ..Self::default()
        }
    }

    /// A story with unformatted text.
    pub fn with_text(id: StoryId, text: impl Into<String>) -> Self {
        Self {
            id,
            text: text.into(),
            ..Self::default()
        }
    }

    fn check_offset(&self, offset: usize) -> Result<(), CoreError> {
        if self.text.is_char_boundary(offset) {
            Ok(())
        } else {
            Err(CoreError::InvalidOffset(offset))
        }
    }

    fn check_range(&self, range: &Range<usize>) -> Result<(), CoreError> {
        if range.start > range.end {
            return Err(CoreError::InvalidRange(range.start, range.end));
        }
        self.check_offset(range.start)?;
        self.check_offset(range.end)
    }

    /// Byte range of the paragraph containing `offset`, including its terminator.
    pub fn paragraph_range(&self, offset: usize) -> Range<usize> {
        let offset = offset.min(self.text.len());
        let start = self.text[..offset]
            .rfind(PARAGRAPH_END)
            .map_or(0, |i| i + PARAGRAPH_END.len_utf8());
        let end = self.text[offset..]
            .find(PARAGRAPH_END)
            .map_or(self.text.len(), |i| offset + i + PARAGRAPH_END.len_utf8());
        start..end
    }

    /// Byte ranges of all paragraphs, terminators included. An empty story has
    /// one empty paragraph.
    pub fn paragraphs(&self) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut start = 0;
        for (i, _) in self.text.match_indices(PARAGRAPH_END) {
            let end = i + PARAGRAPH_END.len_utf8();
            out.push(start..end);
            start = end;
        }
        if start < self.text.len() || out.is_empty() {
            out.push(start..self.text.len());
        }
        out
    }

    /// The paragraph run formatting the paragraph containing `offset`.
    pub fn para_run_at(&self, offset: usize) -> Option<&Run<ParaAttrs>> {
        run_at(
            &self.para_runs,
            self.paragraph_range(offset).start,
            self.text.len(),
        )
    }

    /// The character run at `offset` (at the end of the text, the last run).
    pub fn char_run_at(&self, offset: usize) -> Option<&Run<CharAttrs>> {
        run_at(&self.char_runs, offset, self.text.len())
    }

    /// Inserts text at `offset`. The run containing the insertion point grows;
    /// anchors at or after it move.
    pub fn insert_text(&mut self, offset: usize, s: &str) -> Result<(), CoreError> {
        if offset > self.text.len() {
            return Err(CoreError::InvalidOffset(offset));
        }
        self.check_offset(offset)?;
        let n = s.len();
        self.text.insert_str(offset, s);
        shift_runs_for_insert(&mut self.para_runs, offset, n);
        shift_runs_for_insert(&mut self.char_runs, offset, n);
        let mv = |a: &mut usize| {
            if *a >= offset {
                *a += n;
            }
        };
        self.footnotes.iter_mut().for_each(|x| mv(&mut x.anchor));
        self.inline_items.iter_mut().for_each(|x| mv(&mut x.anchor));
        self.index_markers
            .iter_mut()
            .for_each(|x| mv(&mut x.anchor));
        self.notes.iter_mut().for_each(|x| mv(&mut x.anchor));
        Ok(())
    }

    /// Deletes a byte range. Runs shrink; anchors inside the range are removed.
    pub fn delete(&mut self, range: Range<usize>) -> Result<(), CoreError> {
        if range.end > self.text.len() {
            return Err(CoreError::InvalidRange(range.start, range.end));
        }
        self.check_range(&range)?;
        self.text.replace_range(range.clone(), "");
        shift_runs_for_delete(&mut self.para_runs, &range);
        shift_runs_for_delete(&mut self.char_runs, &range);
        let keep = |a: &mut usize| -> bool {
            if *a >= range.end {
                *a -= range.len();
                true
            } else {
                *a < range.start
            }
        };
        self.footnotes.retain_mut(|x| keep(&mut x.anchor));
        self.inline_items.retain_mut(|x| keep(&mut x.anchor));
        self.index_markers.retain_mut(|x| keep(&mut x.anchor));
        self.notes.retain_mut(|x| keep(&mut x.anchor));
        Ok(())
    }

    fn para_span(&self, range: &Range<usize>) -> Range<usize> {
        let start = self.paragraph_range(range.start).start;
        let last = if range.end > range.start {
            range.end - 1
        } else {
            range.end
        };
        let end = self.paragraph_range(last).end.max(start);
        start..end
    }

    /// Applies a paragraph style to every paragraph touched by `range`,
    /// clearing their local paragraph overrides.
    pub fn set_para_style(
        &mut self,
        range: Range<usize>,
        style: Option<StyleId>,
    ) -> Result<(), CoreError> {
        self.check_range(&range)?;
        let span = self.para_span(&range);
        edit_runs(&mut self.para_runs, span, |r| {
            r.style = style;
            r.overrides = ParaAttrs::default();
        });
        Ok(())
    }

    /// Applies a character style to `range`, clearing local character overrides.
    pub fn set_char_style(
        &mut self,
        range: Range<usize>,
        style: Option<StyleId>,
    ) -> Result<(), CoreError> {
        self.check_range(&range)?;
        edit_runs(&mut self.char_runs, range, |r| {
            r.style = style;
            r.overrides = CharAttrs::default();
        });
        Ok(())
    }

    /// Merges paragraph overrides into every paragraph touched by `range`.
    pub fn set_para_overrides(
        &mut self,
        range: Range<usize>,
        attrs: &ParaAttrs,
    ) -> Result<(), CoreError> {
        self.check_range(&range)?;
        let span = self.para_span(&range);
        edit_runs(&mut self.para_runs, span, |r| r.overrides.merge(attrs));
        Ok(())
    }

    /// Merges character overrides into `range`.
    pub fn set_char_overrides(
        &mut self,
        range: Range<usize>,
        attrs: &CharAttrs,
    ) -> Result<(), CoreError> {
        self.check_range(&range)?;
        edit_runs(&mut self.char_runs, range, |r| r.overrides.merge(attrs));
        Ok(())
    }

    /// Checks run ordering, bounds and character boundaries plus anchor bounds.
    /// Importers should call this before handing a story to other crates.
    pub fn validate(&self) -> Result<(), CoreError> {
        fn check<A>(story: &Story, runs: &[Run<A>], overlap_ok: bool) -> Result<(), CoreError> {
            let mut prev_end = 0;
            for r in runs {
                let range = r.range();
                if range.end > story.text.len() || (!overlap_ok && r.start < prev_end) {
                    return Err(CoreError::InvalidRange(range.start, range.end));
                }
                story.check_range(&range)?;
                prev_end = r.end();
            }
            Ok(())
        }
        check(self, &self.para_runs, false)?;
        check(self, &self.char_runs, false)?;
        let anchors = self
            .footnotes
            .iter()
            .map(|x| x.anchor)
            .chain(self.inline_items.iter().map(|x| x.anchor))
            .chain(self.index_markers.iter().map(|x| x.anchor))
            .chain(self.notes.iter().map(|x| x.anchor));
        for a in anchors {
            if a > self.text.len() {
                return Err(CoreError::InvalidOffset(a));
            }
            self.check_offset(a)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold() -> CharAttrs {
        CharAttrs {
            bold: Some(true),
            ..Default::default()
        }
    }

    #[test]
    fn paragraphs_and_ranges() {
        let s = Story::with_text(StoryId(1), "one\ntwo\n\nthree");
        assert_eq!(s.paragraphs(), vec![0..4, 4..8, 8..9, 9..14]);
        assert_eq!(s.paragraph_range(5), 4..8);
        assert_eq!(s.paragraph_range(14), 9..14);
        assert_eq!(Story::new(StoryId(2)).paragraphs(), vec![0..0]);
    }

    #[test]
    fn run_editing() {
        let mut s = Story::with_text(StoryId(1), "hello world");
        s.set_char_overrides(6..11, &bold()).unwrap();
        assert_eq!(s.char_runs.len(), 1);
        assert_eq!(s.char_runs[0].range(), 6..11);
        s.set_char_style(0..8, Some(StyleId(9))).unwrap();
        let ranges: Vec<_> = s.char_runs.iter().map(|r| (r.range(), r.style)).collect();
        assert_eq!(
            ranges,
            vec![(0..8, Some(StyleId(9))), (8..11, None)],
            "{:?}",
            s.char_runs
        );
        assert!(s.char_runs[0].overrides.is_empty());
        assert_eq!(s.char_runs[1].overrides, bold());
        // Insert grows the containing run and shifts later ones.
        s.insert_text(2, "XX").unwrap();
        assert_eq!(s.char_runs[0].range(), 0..10);
        assert_eq!(s.char_runs[1].range(), 10..13);
        s.delete(5..11).unwrap();
        assert_eq!(s.text, "heXXlld");
        assert_eq!(s.char_runs[0].range(), 0..5);
        assert_eq!(s.char_runs[1].range(), 5..7);
        s.validate().unwrap();
        assert!(s.insert_text(100, "x").is_err());
        let mut u = Story::with_text(StoryId(3), "क्ष");
        assert!(u.set_char_style(0..1, None).is_err());
        assert!(u.delete(0..3).is_ok());
    }

    #[test]
    fn para_style_expands_to_paragraphs() {
        let mut s = Story::with_text(StoryId(1), "aa\nbb\ncc");
        s.set_para_style(4..5, Some(StyleId(5))).unwrap();
        assert_eq!(s.para_runs.len(), 1);
        assert_eq!(s.para_runs[0].range(), 3..6);
        assert_eq!(s.para_run_at(5).unwrap().style, Some(StyleId(5)));
        assert!(s.para_run_at(7).is_none());
    }

    #[test]
    fn attrs_serde_keeps_explicit_none() {
        let a = CharAttrs {
            font: Some(None),
            size: Some(10.0),
            ..Default::default()
        };
        let j = serde_json::to_string(&a).unwrap();
        assert_eq!(j, r#"{"font":null,"size":10.0}"#);
        assert_eq!(serde_json::from_str::<CharAttrs>(&j).unwrap(), a);
        let base = CharFormat::default();
        let target = base.with(&bold());
        assert_eq!(CharAttrs::diff(&base, &target), bold());
    }
}

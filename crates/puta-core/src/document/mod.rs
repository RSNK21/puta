//! Publication document model shared by every Puta crate.
//!
//! The model follows PageMaker concepts: a [`Publication`] has a
//! [`PageSetup`], pages and master pages holding [`Item`]s, and [`Story`]s
//! whose text flows through threaded [`TextBlock`]s.

mod geometry;
mod ids;
mod item;
mod page;
mod resources;
mod setup;
mod text;

pub use geometry::*;
pub use ids::*;
pub use item::*;
pub use page::*;
pub use resources::*;
pub use setup::*;
pub use text::*;

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::error::CoreError;

/// Version of the `publication.json` schema written by this crate.
pub const FORMAT_VERSION: u32 = 1;

/// Maximum depth followed through `based_on` chains (guards against cycles).
const MAX_STYLE_DEPTH: usize = 32;

/// A complete publication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Publication {
    /// Schema version, see [`FORMAT_VERSION`].
    pub format_version: u32,
    /// Title.
    pub title: String,
    /// Document setup.
    pub setup: PageSetup,
    /// Pages in order.
    pub pages: Vec<Page>,
    /// Master pages; the first is the Document Master.
    pub masters: Vec<MasterPage>,
    /// Stories (including footnote stories).
    pub stories: Vec<Story>,
    /// Paragraph styles.
    pub para_styles: Vec<ParaStyle>,
    /// Character styles.
    pub char_styles: Vec<CharStyle>,
    /// Colour swatches; ids 0–3 are the built-ins.
    pub colors: Vec<Color>,
    /// Fonts referenced by character formats.
    pub fonts: Vec<FontDef>,
    /// Layers, bottom to top.
    pub layers: Vec<Layer>,
    /// Embedded images.
    pub images: Vec<ImageAsset>,
    /// Embedded font files.
    pub embedded_fonts: Vec<FontAsset>,
    /// Preferences.
    pub prefs: Preferences,
    /// Metadata.
    pub metadata: Metadata,
    /// Next id handed out by [`Publication::alloc_id`].
    pub next_id: u32,
}

impl Default for Publication {
    /// Same as `Publication::new(PageSetup::default())`.
    fn default() -> Self {
        Self::new(PageSetup::default())
    }
}

impl Publication {
    /// Id of the default layer created by [`Publication::new`].
    pub const DEFAULT_LAYER: LayerId = LayerId(0);
    /// Id of the Document Master created by [`Publication::new`].
    pub const DOCUMENT_MASTER: MasterId = MasterId(0);

    /// An empty publication with built-in colours, a default layer and the
    /// Document Master (a left/right pair when double-sided). No pages.
    pub fn new(setup: PageSetup) -> Self {
        let left = setup.double_sided.then(MasterSide::default);
        Self {
            format_version: FORMAT_VERSION,
            title: String::new(),
            pages: Vec::new(),
            masters: vec![MasterPage {
                id: Self::DOCUMENT_MASTER,
                name: MasterPage::DOCUMENT_MASTER.into(),
                based_on: None,
                left,
                right: MasterSide::default(),
            }],
            stories: Vec::new(),
            para_styles: Vec::new(),
            char_styles: Vec::new(),
            colors: Color::builtins(),
            fonts: Vec::new(),
            layers: vec![Layer {
                id: Self::DEFAULT_LAYER,
                name: "Default".into(),
                visible: true,
                locked: false,
                color: [0x30, 0x60, 0xff],
            }],
            images: Vec::new(),
            embedded_fonts: Vec::new(),
            prefs: Preferences::default(),
            metadata: Metadata::default(),
            next_id: 16,
            setup,
        }
    }

    /// Page width in points (compatibility accessor for `setup.width_pt`).
    pub fn page_width_pt(&self) -> f64 {
        self.setup.width_pt
    }

    /// Page height in points (compatibility accessor for `setup.height_pt`).
    pub fn page_height_pt(&self) -> f64 {
        self.setup.height_pt
    }

    /// Allocates a fresh id of any kind, e.g. `let id: ItemId = publication.alloc_id();`.
    pub fn alloc_id<T: From<u32>>(&mut self) -> T {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        T::from(id)
    }

    /// Appends a page using the Document Master and returns its id.
    pub fn add_page(&mut self) -> PageId {
        let id = self.alloc_id();
        let master = self.masters.first().map(|m| m.id);
        self.pages.push(Page {
            id,
            number: 0,
            master,
            items: Vec::new(),
            guides: Vec::new(),
            hide_master_items: false,
        });
        self.renumber_pages();
        id
    }

    /// Recomputes page numbers from `setup.start_page_number`.
    pub fn renumber_pages(&mut self) {
        let start = self.setup.start_page_number;
        for (i, p) in self.pages.iter_mut().enumerate() {
            p.number = start.saturating_add(u32::try_from(i).unwrap_or(u32::MAX));
        }
    }

    /// Adds a story with unformatted text and returns its id.
    pub fn add_story(&mut self, text: impl Into<String>) -> StoryId {
        let id = self.alloc_id();
        self.stories.push(Story::with_text(id, text));
        id
    }

    /// Adds an item to a page and returns its id (the item's `id` is replaced).
    pub fn add_item(&mut self, page: PageId, mut item: Item) -> Result<ItemId, CoreError> {
        let id = self.alloc_id();
        item.id = id;
        self.page_mut(page)
            .ok_or(CoreError::UnknownPage(page))?
            .items
            .push(item);
        Ok(id)
    }

    /// Adds a colour swatch, assigning its id.
    pub fn add_color(&mut self, mut color: Color) -> ColorId {
        color.id = self.alloc_id();
        let id = color.id;
        self.colors.push(color);
        id
    }

    /// Returns the id of a font with this family and style, adding it if new.
    pub fn intern_font(&mut self, family: &str, style: &str) -> FontId {
        if let Some(f) = self
            .fonts
            .iter()
            .find(|f| f.family == family && f.style == style)
        {
            return f.id;
        }
        let id = self.alloc_id();
        self.fonts.push(FontDef {
            id,
            family: family.into(),
            style: style.into(),
            postscript_name: None,
            legacy_encoding: None,
            embedded_file: None,
        });
        id
    }

    /// Adds a paragraph style, assigning its id.
    pub fn add_para_style(&mut self, mut style: ParaStyle) -> StyleId {
        style.id = self.alloc_id();
        let id = style.id;
        self.para_styles.push(style);
        id
    }

    /// Adds a character style, assigning its id.
    pub fn add_char_style(&mut self, mut style: CharStyle) -> StyleId {
        style.id = self.alloc_id();
        let id = style.id;
        self.char_styles.push(style);
        id
    }

    /// Page by id.
    pub fn page(&self, id: PageId) -> Option<&Page> {
        self.pages.iter().find(|p| p.id == id)
    }

    /// Mutable page by id.
    pub fn page_mut(&mut self, id: PageId) -> Option<&mut Page> {
        self.pages.iter_mut().find(|p| p.id == id)
    }

    /// Master by id.
    pub fn master(&self, id: MasterId) -> Option<&MasterPage> {
        self.masters.iter().find(|m| m.id == id)
    }

    /// Story by id.
    pub fn story(&self, id: StoryId) -> Option<&Story> {
        self.stories.iter().find(|s| s.id == id)
    }

    /// Mutable story by id.
    pub fn story_mut(&mut self, id: StoryId) -> Option<&mut Story> {
        self.stories.iter_mut().find(|s| s.id == id)
    }

    /// Paragraph style by id.
    pub fn para_style(&self, id: StyleId) -> Option<&ParaStyle> {
        self.para_styles.iter().find(|s| s.id == id)
    }

    /// Character style by id.
    pub fn char_style(&self, id: StyleId) -> Option<&CharStyle> {
        self.char_styles.iter().find(|s| s.id == id)
    }

    /// Colour by id.
    pub fn color(&self, id: ColorId) -> Option<&Color> {
        self.colors.iter().find(|c| c.id == id)
    }

    /// Font by id.
    pub fn font(&self, id: FontId) -> Option<&FontDef> {
        self.fonts.iter().find(|f| f.id == id)
    }

    /// Finds an item on any page or master, including inside groups.
    pub fn find_item(&self, id: ItemId) -> Option<&Item> {
        self.pages
            .iter()
            .find_map(|p| p.find_item(id))
            .or_else(|| self.masters.iter().find_map(|m| m.find_item(id)))
    }

    /// Mutable version of [`Publication::find_item`].
    pub fn find_item_mut(&mut self, id: ItemId) -> Option<&mut Item> {
        for p in &mut self.pages {
            if let Some(i) = p.items.iter_mut().find_map(|i| i.find_mut(id)) {
                return Some(i);
            }
        }
        for m in &mut self.masters {
            let sides = m.left.iter_mut().chain(std::iter::once(&mut m.right));
            for side in sides {
                if let Some(i) = side.items.iter_mut().find_map(|i| i.find_mut(id)) {
                    return Some(i);
                }
            }
        }
        None
    }

    /// Links text blocks into one thread in the given order: sets
    /// `prev`/`next`/`column_index` and checks they all show the same story.
    pub fn thread_blocks(&mut self, blocks: &[ItemId]) -> Result<(), CoreError> {
        let mut story = None;
        for &id in blocks {
            let tb = self
                .find_item(id)
                .ok_or(CoreError::UnknownItem(id))?
                .text_block()
                .ok_or(CoreError::NotATextBlock(id))?;
            match story {
                None => story = Some(tb.story),
                Some(s) if s != tb.story => return Err(CoreError::StoryMismatch(id)),
                _ => {}
            }
        }
        for (i, &id) in blocks.iter().enumerate() {
            let prev = i.checked_sub(1).map(|j| blocks[j]);
            let next = blocks.get(i + 1).copied();
            if let Some(tb) = self.find_item_mut(id).and_then(Item::text_block_mut) {
                tb.prev = prev;
                tb.next = next;
                tb.column_index = u32::try_from(i).unwrap_or(u32::MAX);
            }
        }
        Ok(())
    }

    /// The text blocks of a story's thread in order, starting from the block
    /// without a `prev`.
    pub fn story_blocks(&self, story: StoryId) -> Vec<ItemId> {
        let mut heads = Vec::new();
        let mut visit = |i: &Item| {
            if let Some(tb) = i.text_block() {
                if tb.story == story && tb.prev.is_none() {
                    heads.push(i.id);
                }
            }
        };
        for p in &self.pages {
            p.items.iter().for_each(|i| i.walk(&mut visit));
        }
        for m in &self.masters {
            m.items().for_each(|i| i.walk(&mut visit));
        }
        let mut out = Vec::new();
        let mut cur = heads.first().copied();
        while let Some(id) = cur {
            if out.contains(&id) {
                break;
            }
            out.push(id);
            cur = self
                .find_item(id)
                .and_then(Item::text_block)
                .and_then(|tb| tb.next);
        }
        out
    }

    /// Applies a paragraph or character style to `range` of a story. Paragraph
    /// styles extend to whole paragraphs. Local overrides in the range are cleared.
    pub fn apply_style(
        &mut self,
        story: StoryId,
        range: Range<usize>,
        kind: StyleKind,
        style: Option<StyleId>,
    ) -> Result<(), CoreError> {
        if let Some(id) = style {
            let known = match kind {
                StyleKind::Paragraph => self.para_style(id).is_some(),
                StyleKind::Character => self.char_style(id).is_some(),
            };
            if !known {
                return Err(CoreError::UnknownStyle(id));
            }
        }
        let s = self
            .story_mut(story)
            .ok_or(CoreError::UnknownStory(story))?;
        match kind {
            StyleKind::Paragraph => s.set_para_style(range, style),
            StyleKind::Character => s.set_char_style(range, style),
        }
    }

    /// Paragraph style and its ancestors, root first.
    pub fn para_style_chain(&self, id: StyleId) -> Vec<&ParaStyle> {
        let mut chain = Vec::new();
        let mut cur = Some(id);
        while let Some(s) = cur.and_then(|i| self.para_style(i)) {
            if chain.len() >= MAX_STYLE_DEPTH || chain.iter().any(|c: &&ParaStyle| c.id == s.id) {
                break;
            }
            chain.push(s);
            cur = s.based_on;
        }
        chain.reverse();
        chain
    }

    /// Character style and its ancestors, root first.
    pub fn char_style_chain(&self, id: StyleId) -> Vec<&CharStyle> {
        let mut chain = Vec::new();
        let mut cur = Some(id);
        while let Some(s) = cur.and_then(|i| self.char_style(i)) {
            if chain.len() >= MAX_STYLE_DEPTH || chain.iter().any(|c: &&CharStyle| c.id == s.id) {
                break;
            }
            chain.push(s);
            cur = s.based_on;
        }
        chain.reverse();
        chain
    }

    /// Effective paragraph format of the paragraph containing `offset`:
    /// defaults → paragraph style chain → paragraph run overrides.
    /// Unknown stories yield the defaults.
    pub fn resolve_para_format(&self, story: StoryId, offset: usize) -> ParaFormat {
        let mut f = self.prefs.default_para.clone();
        if let Some(run) = self.story(story).and_then(|s| s.para_run_at(offset)) {
            if let Some(id) = run.style {
                for st in self.para_style_chain(id) {
                    st.para.apply_to(&mut f);
                }
            }
            run.overrides.apply_to(&mut f);
        }
        f
    }

    /// Effective character format at `offset`: defaults → paragraph style
    /// chain's character attributes → character style chain → character run
    /// overrides. Unknown stories yield the defaults.
    pub fn resolve_char_format(&self, story: StoryId, offset: usize) -> CharFormat {
        let mut f = self.prefs.default_char.clone();
        let Some(s) = self.story(story) else {
            return f;
        };
        if let Some(id) = s.para_run_at(offset).and_then(|r| r.style) {
            for st in self.para_style_chain(id) {
                st.char.apply_to(&mut f);
            }
        }
        if let Some(run) = s.char_run_at(offset) {
            if let Some(id) = run.style {
                for st in self.char_style_chain(id) {
                    st.char.apply_to(&mut f);
                }
            }
            run.overrides.apply_to(&mut f);
        }
        f
    }

    /// Splits a story into maximal spans of uniform character formatting
    /// (split at run and paragraph boundaries), each with its resolved format.
    pub fn char_spans(&self, story: StoryId) -> Vec<(Range<usize>, CharFormat)> {
        let Some(s) = self.story(story) else {
            return Vec::new();
        };
        let mut cuts: Vec<usize> = vec![0, s.text.len()];
        for r in &s.char_runs {
            cuts.extend([r.start, r.end()]);
        }
        cuts.extend(s.paragraphs().iter().map(|p| p.start));
        cuts.retain(|&c| c <= s.text.len());
        cuts.sort_unstable();
        cuts.dedup();
        let mut out: Vec<(Range<usize>, CharFormat)> = Vec::new();
        for w in cuts.windows(2) {
            let f = self.resolve_char_format(story, w[0]);
            match out.last_mut() {
                Some((r, last)) if *last == f && r.end == w[0] => r.end = w[1],
                _ => out.push((w[0]..w[1], f)),
            }
        }
        out
    }

    /// Validates every story and checks that ids referenced by text blocks exist.
    pub fn validate(&self) -> Result<(), CoreError> {
        for s in &self.stories {
            s.validate()?;
        }
        let mut err = None;
        let mut check = |i: &Item| {
            if let Some(tb) = i.text_block() {
                if err.is_none() && self.story(tb.story).is_none() {
                    err = Some(CoreError::UnknownStory(tb.story));
                }
            }
        };
        for p in &self.pages {
            p.items.iter().for_each(|i| i.walk(&mut check));
        }
        for m in &self.masters {
            m.items().for_each(|i| i.walk(&mut check));
        }
        err.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_item(p: &mut Publication, page: PageId, story: StoryId, y: f64) -> ItemId {
        let item = Item::new(
            ItemId(0),
            Publication::DEFAULT_LAYER,
            ItemKind::TextBlock(TextBlock::new(story)),
            Rect::new(72.0, y, 200.0, 100.0),
        );
        p.add_item(page, item).unwrap()
    }

    #[test]
    fn default_and_compat() {
        let p = Publication::default();
        assert_eq!(p.page_width_pt(), 612.0);
        assert_eq!(p.page_height_pt(), 792.0);
        assert!(p.title.is_empty());
        assert_eq!(p.colors.len(), 4);
        assert_eq!(p.color(Color::BLACK).unwrap().name, "Black");
        assert!(p.masters[0].left.is_some());
    }

    #[test]
    fn pages_and_threads() {
        let mut p = Publication::new(PageSetup {
            start_page_number: 5,
            ..Default::default()
        });
        let p1 = p.add_page();
        let p2 = p.add_page();
        assert_eq!(p.page(p2).unwrap().number, 6);
        let s = p.add_story("Lorem ipsum");
        let a = text_item(&mut p, p1, s, 72.0);
        let b = text_item(&mut p, p2, s, 72.0);
        let c = text_item(&mut p, p2, s, 300.0);
        p.thread_blocks(&[a, b, c]).unwrap();
        let tb = p.find_item(b).unwrap().text_block().unwrap();
        assert_eq!((tb.prev, tb.next, tb.column_index), (Some(a), Some(c), 1));
        assert_eq!(p.story_blocks(s), vec![a, b, c]);
        let other = p.add_story("x");
        let d = text_item(&mut p, p1, other, 400.0);
        assert!(matches!(
            p.thread_blocks(&[a, d]),
            Err(CoreError::StoryMismatch(_))
        ));
        assert!(matches!(
            p.thread_blocks(&[ItemId(9999)]),
            Err(CoreError::UnknownItem(_))
        ));
        p.validate().unwrap();
    }

    #[test]
    fn style_cascade() {
        let mut p = Publication::default();
        p.prefs.default_char.size = 11.0;
        let serif = p.intern_font("Noto Serif", "Regular");
        let sans = p.intern_font("Noto Sans", "Regular");
        assert_eq!(p.intern_font("Noto Serif", "Regular"), serif);
        let body = p.add_para_style(ParaStyle {
            id: StyleId(0),
            name: "Body".into(),
            based_on: None,
            next_style: None,
            para: ParaAttrs {
                first_indent: Some(18.0),
                space_after: Some(6.0),
                ..Default::default()
            },
            char: CharAttrs {
                font: Some(Some(serif)),
                size: Some(10.0),
                ..Default::default()
            },
        });
        let head = p.add_para_style(ParaStyle {
            id: StyleId(0),
            name: "Heading".into(),
            based_on: Some(body),
            next_style: Some(body),
            para: ParaAttrs {
                first_indent: Some(0.0),
                alignment: Some(Alignment::Center),
                ..Default::default()
            },
            char: CharAttrs {
                size: Some(18.0),
                bold: Some(true),
                ..Default::default()
            },
        });
        let emph = p.add_char_style(CharStyle {
            id: StyleId(0),
            name: "Emphasis".into(),
            based_on: None,
            char: CharAttrs {
                italic: Some(true),
                font: Some(Some(sans)),
                ..Default::default()
            },
        });
        //            0         1         2
        //            0123456 7890123456789012
        let s = p.add_story("Heading\nBody text here.");
        p.apply_style(s, 0..1, StyleKind::Paragraph, Some(head))
            .unwrap();
        p.apply_style(s, 9..10, StyleKind::Paragraph, Some(body))
            .unwrap();
        p.apply_style(s, 13..17, StyleKind::Character, Some(emph))
            .unwrap();
        p.story_mut(s)
            .unwrap()
            .set_char_overrides(
                15..17,
                &CharAttrs {
                    size: Some(14.0),
                    ..Default::default()
                },
            )
            .unwrap();

        // Heading: based-on chain, child wins.
        let hp = p.resolve_para_format(s, 3);
        assert_eq!(hp.alignment, Alignment::Center);
        assert_eq!(hp.first_indent, 0.0);
        assert_eq!(hp.space_after, 6.0);
        let hc = p.resolve_char_format(s, 3);
        assert_eq!((hc.size, hc.bold, hc.font), (18.0, true, Some(serif)));

        // Body text: paragraph style char attrs over defaults.
        let bc = p.resolve_char_format(s, 9);
        assert_eq!((bc.size, bc.bold, bc.italic), (10.0, false, false));
        assert_eq!(bc.font, Some(serif));
        assert_eq!(p.resolve_para_format(s, 9).first_indent, 18.0);

        // Character style over paragraph style.
        let ec = p.resolve_char_format(s, 13);
        assert_eq!((ec.italic, ec.font, ec.size), (true, Some(sans), 10.0));
        // Local override over character style.
        let oc = p.resolve_char_format(s, 15);
        assert_eq!((oc.italic, oc.size), (true, 14.0));

        // Unstyled story and unknown story fall back to defaults.
        let plain = p.add_story("plain");
        assert_eq!(p.resolve_char_format(plain, 0).size, 11.0);
        assert_eq!(p.resolve_char_format(StoryId(9999), 0).size, 11.0);

        let spans = p.char_spans(s);
        let sizes: Vec<_> = spans.iter().map(|(r, f)| (r.clone(), f.size)).collect();
        assert_eq!(
            sizes,
            vec![
                (0..8, 18.0),
                (8..13, 10.0),
                (13..15, 10.0),
                (15..17, 14.0),
                (17..23, 10.0)
            ]
        );

        assert!(matches!(
            p.apply_style(s, 0..1, StyleKind::Character, Some(head)),
            Err(CoreError::UnknownStyle(_))
        ));
    }

    #[test]
    fn style_cycles_terminate() {
        let mut p = Publication::default();
        let a = p.add_char_style(CharStyle {
            id: StyleId(0),
            name: "A".into(),
            based_on: None,
            char: CharAttrs::default(),
        });
        let b = p.add_char_style(CharStyle {
            id: StyleId(0),
            name: "B".into(),
            based_on: Some(a),
            char: CharAttrs::default(),
        });
        p.char_styles[0].based_on = Some(b);
        assert_eq!(p.char_style_chain(b).len(), 2);
    }
}

//! Inputs to composition: paragraphs with resolved formats, the font map from
//! document fonts to faces, and the layout context.

use std::collections::HashMap;
use std::ops::Range;

use puta_core::document::{CharFormat, FontId, ParaFormat, Publication, StoryId};

use crate::fonts::{FontRequest, FontSystem};

/// A range of paragraph text with uniform character formatting. Ranges are
/// absolute UTF-8 byte offsets in the story.
#[derive(Debug, Clone, PartialEq)]
pub struct CharSpan {
    /// Story byte range.
    pub range: Range<usize>,
    /// Resolved character format.
    pub format: CharFormat,
}

/// Size of an inline graphic anchored at a U+FFFC character. It sits on the
/// baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InlineObject {
    /// Story byte offset of the U+FFFC anchor.
    pub offset: usize,
    /// Width in points.
    pub width: f64,
    /// Height above the baseline in points.
    pub height: f64,
}

/// One paragraph ready for composition.
#[derive(Debug, Clone, PartialEq)]
pub struct Paragraph {
    /// Story byte offset of `text[0]`.
    pub start: usize,
    /// Paragraph text, normally ending with `'\n'` (the story's last
    /// paragraph may not).
    pub text: String,
    /// Resolved paragraph format.
    pub format: ParaFormat,
    /// Character formatting; gaps fall back to the first span's format.
    pub spans: Vec<CharSpan>,
    /// Inline graphic sizes.
    pub objects: Vec<InlineObject>,
}

impl Paragraph {
    /// A uniformly formatted paragraph starting at story offset `start`.
    pub fn new(
        start: usize,
        text: impl Into<String>,
        format: ParaFormat,
        char_format: CharFormat,
    ) -> Self {
        let text = text.into();
        let spans = vec![CharSpan {
            range: start..start + text.len(),
            format: char_format,
        }];
        Self {
            start,
            text,
            format,
            spans,
            objects: Vec::new(),
        }
    }

    /// Story byte offset just past the paragraph (after its `'\n'`).
    pub fn end(&self) -> usize {
        self.start + self.text.len()
    }

    /// Splits `text` into paragraphs at `'\n'`, all with the same formats,
    /// the first starting at story offset 0.
    pub fn split_story(
        text: &str,
        format: &ParaFormat,
        char_format: &CharFormat,
    ) -> Vec<Paragraph> {
        let mut out = Vec::new();
        let mut start = 0;
        for piece in text.split_inclusive('\n') {
            out.push(Paragraph::new(
                start,
                piece,
                format.clone(),
                char_format.clone(),
            ));
            start += piece.len();
        }
        if out.is_empty() {
            out.push(Paragraph::new(0, "", format.clone(), char_format.clone()));
        }
        out
    }
}

/// Builds composition input for every paragraph of a story using the
/// publication's style resolution.
pub fn story_paragraphs(publication: &Publication, story: StoryId) -> Vec<Paragraph> {
    let Some(s) = publication.story(story) else {
        return Vec::new();
    };
    let spans = publication.char_spans(story);
    s.paragraphs()
        .into_iter()
        .map(|r| {
            let format = publication.resolve_para_format(story, r.start);
            let mut ps: Vec<CharSpan> = spans
                .iter()
                .filter(|(sr, _)| sr.start < r.end && sr.end > r.start)
                .map(|(sr, f)| CharSpan {
                    range: sr.start.max(r.start)..sr.end.min(r.end),
                    format: f.clone(),
                })
                .collect();
            if ps.is_empty() {
                ps.push(CharSpan {
                    range: r.clone(),
                    format: publication.resolve_char_format(story, r.start),
                });
            }
            Paragraph {
                start: r.start,
                text: s.text[r.clone()].to_string(),
                format,
                spans: ps,
                objects: Vec::new(),
            }
        })
        .collect()
}

/// Maps document font ids to font requests.
#[derive(Debug, Clone, Default)]
pub struct FontMap {
    fonts: HashMap<FontId, FontRequest>,
    /// Family for text whose font is unset or unknown.
    pub default_family: String,
}

impl FontMap {
    /// An empty map using `default_family` for everything.
    pub fn new(default_family: impl Into<String>) -> Self {
        Self {
            fonts: HashMap::new(),
            default_family: default_family.into(),
        }
    }

    /// Map of the publication's font list.
    pub fn from_publication(publication: &Publication) -> Self {
        let mut m = Self::new("Noto Sans");
        for f in &publication.fonts {
            m.fonts.insert(f.id, style_request(&f.family, &f.style));
        }
        m
    }

    /// Adds or replaces one font.
    pub fn insert(&mut self, id: FontId, family: &str, style: &str) {
        self.fonts.insert(id, style_request(family, style));
    }

    /// Request for a character format: its font plus bold/italic.
    pub fn request(&self, f: &CharFormat) -> FontRequest {
        let mut r = f
            .font
            .and_then(|id| self.fonts.get(&id).cloned())
            .unwrap_or_else(|| FontRequest::new(self.default_family.clone()));
        if f.bold {
            r.weight = r.weight.max(700);
        }
        r.italic |= f.italic;
        r
    }
}

/// Parses a style name such as `Bold Italic` into weight and slant.
fn style_request(family: &str, style: &str) -> FontRequest {
    let s = style.to_lowercase();
    let weight = [
        ("thin", 100),
        ("extralight", 200),
        ("ultralight", 200),
        ("light", 300),
        ("medium", 500),
        ("semibold", 600),
        ("demibold", 600),
        ("extrabold", 800),
        ("ultrabold", 800),
        ("black", 900),
        ("heavy", 900),
        ("bold", 700),
    ]
    .iter()
    .find(|(k, _)| s.replace([' ', '-'], "").contains(k))
    .map_or(400, |(_, w)| *w);
    FontRequest {
        family: family.to_string(),
        weight,
        italic: s.contains("italic") || s.contains("oblique"),
    }
}

/// Everything composition needs besides the paragraph.
#[derive(Debug, Clone, Copy)]
pub struct LayoutContext<'a> {
    /// Fonts.
    pub fonts: &'a FontSystem,
    /// Document font ids to faces.
    pub font_map: &'a FontMap,
    /// Text substituted for U+0018 page-number markers.
    pub page_number: &'a str,
    /// Document hyphenation language (BCP 47) when neither the character nor
    /// the paragraph sets one; `None` infers it from the script.
    pub default_language: Option<&'a str>,
}

impl<'a> LayoutContext<'a> {
    /// A context with page number `"1"` and script-inferred languages.
    pub fn new(fonts: &'a FontSystem, font_map: &'a FontMap) -> Self {
        Self {
            fonts,
            font_map,
            page_number: "1",
            default_language: None,
        }
    }
}

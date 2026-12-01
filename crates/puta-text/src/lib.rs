//! puta-text: the text engine — font discovery and fallback, itemization,
//! complex-script shaping (Kannada, Telugu, Devanagari, Tamil, Latin, …),
//! line breaking, hyphenation, justification, paragraph composition and
//! column flow. Output is positioned glyph runs in points (y down) for
//! `puta-render` to paint and the app to hit-test.
//!
//! Offsets follow `puta-core`: UTF-8 byte offsets into the story text;
//! paragraphs end with `'\n'`, U+2028 forces a line break, U+FFFC anchors an
//! inline graphic and U+0018 is replaced by the page number.

pub mod compose;
mod error;
pub mod flow;
pub mod fonts;
pub mod input;
pub mod itemize;
pub mod linebreak;
pub mod measure;
pub mod shape;

pub use compose::{
    compose_paragraph, ComposedParagraph, GlyphRun, InlineObjectPos, KeepOptions, Line,
    RulePlacement,
};
pub use error::TextError;
pub use flow::{flow_story, ColumnBox, FlowResult, PlacedLine, PlacedRule, VerticalAlign};
pub use fonts::{FaceId, FontMetrics, FontRequest, FontSystem, PathCommand, ResolvedFont};
pub use input::{story_paragraphs, CharSpan, FontMap, InlineObject, LayoutContext, Paragraph};
pub use measure::{measure_text, size_for_width};
pub use shape::{ShapedGlyph, ShapedRun};

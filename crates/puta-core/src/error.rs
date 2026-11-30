//! Error types.

use crate::document::{ItemId, PageId, StoryId, StyleId};

/// Errors from model operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CoreError {
    /// No page with this id.
    #[error("unknown page {0}")]
    UnknownPage(PageId),
    /// No story with this id.
    #[error("unknown story {0}")]
    UnknownStory(StoryId),
    /// No item with this id.
    #[error("unknown item {0}")]
    UnknownItem(ItemId),
    /// No style with this id in the relevant table.
    #[error("unknown style {0}")]
    UnknownStyle(StyleId),
    /// The item is not a text block or text frame.
    #[error("item {0} is not a text block")]
    NotATextBlock(ItemId),
    /// The text block shows a different story than the rest of the thread.
    #[error("text block {0} belongs to a different story")]
    StoryMismatch(ItemId),
    /// Offset outside the text or not on a character boundary.
    #[error("invalid text offset {0}")]
    InvalidOffset(usize),
    /// Range reversed, outside the text, overlapping, or not on character boundaries.
    #[error("invalid text range {0}..{1}")]
    InvalidRange(usize, usize),
}

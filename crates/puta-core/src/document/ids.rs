//! Stable numeric identifiers. Ids are allocated from one counter per
//! publication ([`super::Publication::alloc_id`]) so they are unique across kinds.

use serde::{Deserialize, Serialize};

macro_rules! ids {
    ($($(#[$m:meta])* $name:ident),* $(,)?) => {$(
        $(#[$m])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u32);

        impl From<u32> for $name {
            fn from(v: u32) -> Self {
                Self(v)
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.0)
            }
        }
    )*};
}

ids! {
    /// Identifies a [`super::Page`].
    PageId,
    /// Identifies a [`super::Story`].
    StoryId,
    /// Identifies an [`super::Item`] on a page, master or inline in a story.
    ItemId,
    /// Identifies a paragraph or character style.
    StyleId,
    /// Identifies a [`super::Color`]. Ids 0–3 are the built-in None, Registration, Paper and Black.
    ColorId,
    /// Identifies a [`super::FontDef`].
    FontId,
    /// Identifies a [`super::Layer`].
    LayerId,
    /// Identifies a [`super::MasterPage`].
    MasterId,
    /// Identifies an embedded [`super::ImageAsset`] (stored as `images/<id>` in `.puta` files).
    ImageId,
}

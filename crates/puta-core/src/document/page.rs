//! Pages, master pages and ruler guides.

use serde::{Deserialize, Serialize};

use super::ids::{ItemId, MasterId, PageId};
use super::item::Item;

/// Guide orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    /// Horizontal guide; `position_pt` is a y coordinate.
    Horizontal,
    /// Vertical guide; `position_pt` is an x coordinate.
    Vertical,
}

/// What a guide belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuideOwner {
    /// A document page.
    Page(PageId),
    /// A master page.
    Master(MasterId),
}

/// A ruler guide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Guide {
    /// Orientation.
    pub axis: Axis,
    /// Position in page coordinates.
    pub position_pt: f64,
    /// Owner page or master.
    pub page_or_master: GuideOwner,
    /// Locked guide.
    #[serde(default)]
    pub locked: bool,
}

/// A document page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    /// Id.
    pub id: PageId,
    /// Page number as printed (start page number + index).
    pub number: u32,
    /// Applied master; `None` means no master items.
    pub master: Option<MasterId>,
    /// Items, bottom to top.
    pub items: Vec<Item>,
    /// Ruler guides.
    pub guides: Vec<Guide>,
    /// Hide the master's items on this page (PageMaker "Display master items" off).
    #[serde(default)]
    pub hide_master_items: bool,
}

impl Page {
    /// Finds an item, including inside groups.
    pub fn find_item(&self, id: ItemId) -> Option<&Item> {
        self.items.iter().find_map(|i| i.find(id))
    }
}

/// One side of a master page.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MasterSide {
    /// Items, bottom to top.
    pub items: Vec<Item>,
    /// Ruler guides.
    pub guides: Vec<Guide>,
}

/// A master page. Double-sided publications use a left/right pair; single-sided
/// ones use only `right` (PageMaker treats every single-sided page as a right page).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MasterPage {
    /// Id.
    pub id: MasterId,
    /// Name, e.g. `Document Master`.
    pub name: String,
    /// Master this one is based on (InDesign `BasedOn`).
    #[serde(default)]
    pub based_on: Option<MasterId>,
    /// Left-hand side; `None` for single-sided masters.
    pub left: Option<MasterSide>,
    /// Right-hand (or only) side.
    pub right: MasterSide,
}

impl MasterPage {
    /// Name of the default master.
    pub const DOCUMENT_MASTER: &'static str = "Document Master";

    /// The side used for a page; left pages fall back to `right` when there is no left side.
    pub fn side(&self, left_page: bool) -> &MasterSide {
        match (&self.left, left_page) {
            (Some(l), true) => l,
            _ => &self.right,
        }
    }

    /// Mutable version of [`MasterPage::side`].
    pub fn side_mut(&mut self, left_page: bool) -> &mut MasterSide {
        match (&mut self.left, left_page) {
            (Some(l), true) => l,
            _ => &mut self.right,
        }
    }

    /// All items on both sides.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.left
            .iter()
            .flat_map(|l| l.items.iter())
            .chain(self.right.items.iter())
    }

    /// Finds an item on either side, including inside groups.
    pub fn find_item(&self, id: ItemId) -> Option<&Item> {
        self.items().find_map(|i| i.find(id))
    }
}

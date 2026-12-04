//! Document setup: page size, margins, columns, numbering.

use serde::{Deserialize, Serialize};

use super::geometry::Rect;
use crate::page_sizes::PageSize;

/// Page orientation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Orientation {
    /// Taller than wide.
    #[default]
    Tall,
    /// Wider than tall.
    Wide,
}

/// Page margins. For single-sided documents `inside` is the left margin.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Margins {
    /// Binding-side margin (left on right-hand pages).
    pub inside: f64,
    /// Outer margin.
    pub outside: f64,
    /// Top margin.
    pub top: f64,
    /// Bottom margin.
    pub bottom: f64,
}

impl Default for Margins {
    /// PageMaker 7 defaults: 1 in inside, 0.75 in elsewhere.
    fn default() -> Self {
        Self {
            inside: 72.0,
            outside: 54.0,
            top: 54.0,
            bottom: 54.0,
        }
    }
}

/// Column guides.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Columns {
    /// Number of columns (at least 1).
    pub count: u32,
    /// Space between columns.
    pub gutter: f64,
}

impl Default for Columns {
    fn default() -> Self {
        Self {
            count: 1,
            gutter: 12.0,
        }
    }
}

impl Columns {
    /// Splits `area` horizontally into column rectangles.
    pub fn split(&self, area: &Rect) -> Vec<Rect> {
        let n = self.count.max(1);
        let w = ((area.width - self.gutter * f64::from(n - 1)) / f64::from(n)).max(0.0);
        (0..n)
            .map(|i| {
                Rect::new(
                    area.x + f64::from(i) * (w + self.gutter),
                    area.y,
                    w,
                    area.height,
                )
            })
            .collect()
    }
}

/// Bleed beyond the trim edge.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Bleed {
    /// Top bleed.
    pub top: f64,
    /// Bottom bleed.
    pub bottom: f64,
    /// Binding-side bleed.
    pub inside: f64,
    /// Outer bleed.
    pub outside: f64,
}

/// PageMaker "Document Setup".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageSetup {
    /// Trim width in points (already reflecting orientation).
    pub width_pt: f64,
    /// Trim height in points (already reflecting orientation).
    pub height_pt: f64,
    /// Orientation chosen in setup.
    pub orientation: Orientation,
    /// Double-sided (inside/outside margins alternate).
    pub double_sided: bool,
    /// Display left and right pages as spreads.
    pub facing_pages: bool,
    /// Number of the first page.
    pub start_page_number: u32,
    /// Margins.
    pub margins: Margins,
    /// Default column guides.
    pub columns: Columns,
    /// Catalogue id of the page size ([`crate::page_sizes`]), when it matches one.
    pub page_size_id: Option<String>,
    /// Target output resolution in dpi.
    pub target_resolution: u32,
    /// Bleed.
    pub bleed: Bleed,
    /// Page number style (Document Setup ▸ Numbers).
    pub number_style: NumberStyle,
    /// Prefix for page numbers in a table of contents and index.
    pub toc_prefix: String,
}

/// Page numbering styles of PageMaker's Page Numbering dialog.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NumberStyle {
    /// 1, 2, 3, …
    #[default]
    Arabic,
    /// I, II, III, …
    UpperRoman,
    /// i, ii, iii, …
    LowerRoman,
    /// A, B, C, … AA, BB, CC, …
    UpperAlpha,
    /// a, b, c, … aa, bb, cc, …
    LowerAlpha,
}

impl NumberStyle {
    /// Formats page number `n` in this style.
    pub fn format(self, n: u32) -> String {
        fn roman(mut n: u32) -> String {
            let t = [
                (1000, "m"),
                (900, "cm"),
                (500, "d"),
                (400, "cd"),
                (100, "c"),
                (90, "xc"),
                (50, "l"),
                (40, "xl"),
                (10, "x"),
                (9, "ix"),
                (5, "v"),
                (4, "iv"),
                (1, "i"),
            ];
            let mut s = String::new();
            for (v, r) in t {
                while n >= v {
                    s.push_str(r);
                    n -= v;
                }
            }
            s
        }
        fn alpha(n: u32) -> String {
            if n == 0 {
                return String::new();
            }
            let c = char::from(b'a' + ((n - 1) % 26) as u8);
            std::iter::repeat_n(c, ((n - 1) / 26 + 1) as usize).collect()
        }
        match self {
            NumberStyle::Arabic => n.to_string(),
            NumberStyle::UpperRoman => roman(n).to_uppercase(),
            NumberStyle::LowerRoman => roman(n),
            NumberStyle::UpperAlpha => alpha(n).to_uppercase(),
            NumberStyle::LowerAlpha => alpha(n),
        }
    }
}

impl Default for PageSetup {
    /// US Letter, tall, double-sided facing pages, 1 column (PageMaker 7 defaults).
    fn default() -> Self {
        Self {
            width_pt: 612.0,
            height_pt: 792.0,
            orientation: Orientation::Tall,
            double_sided: true,
            facing_pages: true,
            start_page_number: 1,
            margins: Margins::default(),
            columns: Columns::default(),
            page_size_id: Some("letter".into()),
            target_resolution: 300,
            bleed: Bleed::default(),
            number_style: NumberStyle::Arabic,
            toc_prefix: String::new(),
        }
    }
}

impl PageSetup {
    /// Setup for a catalogue page size in the given orientation, other fields default.
    pub fn from_page_size(size: &PageSize, orientation: Orientation) -> Self {
        let (s, l) = (
            size.width_pt.min(size.height_pt),
            size.width_pt.max(size.height_pt),
        );
        let (width_pt, height_pt) = match orientation {
            Orientation::Tall => (s, l),
            Orientation::Wide => (l, s),
        };
        Self {
            width_pt,
            height_pt,
            orientation,
            page_size_id: Some(size.id.clone()),
            ..Self::default()
        }
    }

    /// Whether page `number` is a left-hand (even) page. Single-sided documents
    /// have only right-hand pages.
    pub fn is_left_page(&self, number: u32) -> bool {
        self.double_sided && number.is_multiple_of(2)
    }

    /// Page rectangle at the origin.
    pub fn page_rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.width_pt, self.height_pt)
    }

    /// Area inside the margins for page `number`.
    pub fn margin_rect(&self, number: u32) -> Rect {
        let m = &self.margins;
        let (l, r) = if self.is_left_page(number) {
            (m.outside, m.inside)
        } else {
            (m.inside, m.outside)
        };
        Rect::new(
            l,
            m.top,
            (self.width_pt - l - r).max(0.0),
            (self.height_pt - m.top - m.bottom).max(0.0),
        )
    }

    /// Default column rectangles for page `number`.
    pub fn column_rects(&self, number: u32) -> Vec<Rect> {
        self.columns.split(&self.margin_rect(number))
    }
}

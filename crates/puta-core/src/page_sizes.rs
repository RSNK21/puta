//! Built-in page size catalogue, compiled in from `data/page-sizes.json`.

use std::sync::OnceLock;

static RAW: &str = include_str!("../../../data/page-sizes.json");
static CATALOGUE: OnceLock<Vec<PageSize>> = OnceLock::new();

/// One named page (trim) size from the catalogue, in the orientation it is
/// usually quoted (mostly portrait; lookups ignore orientation).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSize {
    /// Stable identifier, e.g. `a4`, `letter`, `demy-8`.
    pub id: String,
    /// Display name, e.g. `1/8 Demy (Octavo)`.
    pub name: String,
    /// Family, e.g. `iso`, `us`, `book-uk-india`, `trade`, `newspaper`, `envelope`,
    /// `photo`, `japanese`, `chinese`, `french`, `business-card`, `misc`.
    pub family: String,
    /// Width in points.
    pub width_pt: f64,
    /// Height in points.
    pub height_pt: f64,
    /// Width in millimetres.
    pub width_mm: f64,
    /// Height in millimetres.
    pub height_mm: f64,
    /// Parent sheet the size is folded/cut from, if any.
    pub sheet: Option<String>,
    /// Free-form notes (provenance, accuracy caveats).
    #[serde(default)]
    pub notes: String,
    /// Source reference URL or description.
    #[serde(default)]
    pub source: String,
}

/// Every catalogue entry in file order.
pub fn all() -> &'static [PageSize] {
    CATALOGUE.get_or_init(|| {
        // The JSON is bundled at compile time and covered by tests.
        serde_json::from_str(RAW).expect("bundled data/page-sizes.json must be valid")
    })
}

/// Looks up an entry by its id.
pub fn by_id(id: &str) -> Option<&'static PageSize> {
    all().iter().find(|p| p.id == id)
}

/// Distinct family names in catalogue order.
pub fn families() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for p in all() {
        if !out.contains(&p.family.as_str()) {
            out.push(&p.family);
        }
    }
    out
}

/// All entries of one family.
pub fn by_family(family: &str) -> Vec<&'static PageSize> {
    all().iter().filter(|p| p.family == family).collect()
}

fn family_rank(f: &str) -> u8 {
    match f {
        "iso" => 0,
        "us" => 1,
        "book-uk-india" => 2,
        "trade" => 3,
        "newspaper" => 4,
        "magazine" => 5,
        "envelope" => 6,
        "misc" => 8,
        _ => 7,
    }
}

/// Entries whose size matches `w_pt` × `h_pt` within `tolerance_pt`, in either
/// orientation. Results are ordered best first: same orientation, then standard
/// families before regional/specialist ones and application presets (`misc`),
/// then smallest error, then file order.
pub fn find_by_dimensions(w_pt: f64, h_pt: f64, tolerance_pt: f64) -> Vec<&'static PageSize> {
    let mut hits: Vec<(bool, u8, f64, usize, &'static PageSize)> = Vec::new();
    for (i, p) in all().iter().enumerate() {
        let straight = (p.width_pt - w_pt).abs().max((p.height_pt - h_pt).abs());
        let rotated = (p.height_pt - w_pt).abs().max((p.width_pt - h_pt).abs());
        let (err, swapped) = if straight <= rotated {
            (straight, false)
        } else {
            (rotated, true)
        };
        if err <= tolerance_pt {
            hits.push((swapped, family_rank(&p.family), err, i, p));
        }
    }
    hits.sort_by(|a, b| {
        (a.0, a.1)
            .cmp(&(b.0, b.1))
            .then(a.2.total_cmp(&b.2))
            .then(a.3.cmp(&b.3))
    });
    hits.into_iter().map(|h| h.4).collect()
}

/// The best match from [`find_by_dimensions`], if any.
pub fn best_match(w_pt: f64, h_pt: f64, tolerance_pt: f64) -> Option<&'static PageSize> {
    find_by_dimensions(w_pt, h_pt, tolerance_pt)
        .into_iter()
        .next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_entry_parses() {
        let raw: Vec<serde_json::Value> = serde_json::from_str(RAW).unwrap();
        assert_eq!(all().len(), raw.len());
        assert!(all().len() > 250);
        for p in all() {
            assert!(!p.id.is_empty() && !p.name.is_empty(), "{p:?}");
            assert!(p.width_pt > 0.0 && p.height_pt > 0.0, "{}", p.id);
            assert!(
                (p.width_mm * crate::units::PT_PER_MM - p.width_pt).abs() < 0.6,
                "{} mm/pt mismatch",
                p.id
            );
        }
        let mut ids: Vec<_> = all().iter().map(|p| &p.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), all().len(), "duplicate ids");
        assert_eq!(families()[0], "iso");
        assert!(families().contains(&"book-uk-india"));
    }

    #[test]
    fn finds_standard_sizes() {
        assert_eq!(best_match(612.0, 792.0, 0.5).unwrap().id, "letter");
        assert_eq!(best_match(792.0, 612.0, 0.5).unwrap().id, "letter");
        assert_eq!(best_match(595.3, 841.9, 0.5).unwrap().id, "a4");
        assert_eq!(by_id("a4").unwrap().width_mm, 210.0);
        let demy = by_id("demy-8").unwrap();
        assert_eq!((demy.width_pt, demy.height_pt), (405.0, 630.0));
        let hits = find_by_dimensions(405.0, 630.0, 0.5);
        assert_eq!(hits[0].id, "demy-8");
        assert!(by_id("india-demy-1-8-mm").is_some());
        assert!(find_by_dimensions(1.0, 1.0, 0.5).is_empty());
        assert!(by_family("us").iter().any(|p| p.id == "letter"));
    }

    #[test]
    fn print_wiki_merge() {
        const PW: &str = "https://print.wiki/data/paper-sizes/";
        for fam in [
            "photo",
            "billboard",
            "chinese",
            "japanese",
            "french",
            "canadian",
            "colombian",
            "engineering",
            "postcard",
            "business-card",
        ] {
            assert!(!by_family(fam).is_empty(), "family {fam} missing");
        }
        assert!(all().len() > 600);
        // Indian sheets and folds (inch-exact).
        let size = |id: &str| {
            let p = by_id(id).unwrap_or_else(|| panic!("{id} missing"));
            (p.width_pt, p.height_pt)
        };
        assert_eq!(size("indian-demy"), (1260.0, 1620.0));
        assert_eq!(size("indian-medium"), (1296.0, 1656.0));
        assert_eq!(size("indian-demy-1-8"), (405.0, 630.0));
        assert_eq!(size("indian-royal-1-4"), (720.0, 900.0));
        assert_eq!(size("indian-letter"), (612.0, 792.0));
        assert_eq!(by_id("indian-demy-1-8").unwrap().source, PW);
        // Regional sizes are found but standard families still rank first.
        assert_eq!(best_match(612.0, 792.0, 0.5).unwrap().id, "letter");
        assert!(find_by_dimensions(612.0, 792.0, 0.5)
            .iter()
            .any(|p| p.id == "indian-letter"));
        // Disagreements: print.wiki wins and the old value is noted.
        let dd = by_id("sheet-double-demy").unwrap();
        assert_eq!(dd.height_pt, 2556.0);
        assert!(dd.notes.contains("Previously 571.5x889 mm"));
        // Agreeing recalled entries are untouched.
        assert!(by_id("a4").unwrap().source.contains("wikipedia"));
        assert!(by_id("jis-b11").unwrap().width_mm < 30.0);
    }
}

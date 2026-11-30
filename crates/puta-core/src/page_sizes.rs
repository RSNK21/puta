//! Page size catalogue (filled from data/page-sizes.json at build time).

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PageSize {
    pub id: String,
    pub name: String,
    pub family: String,
    pub width_pt: f64,
    pub height_pt: f64,
}

pub fn all() -> Vec<PageSize> {
    Vec::new()
}

//! Publication, pages, master pages, text blocks and stories.

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Publication {
    pub title: String,
    pub page_width_pt: f64,
    pub page_height_pt: f64,
}

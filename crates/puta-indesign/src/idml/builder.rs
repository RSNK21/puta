//! Constructing new IDML content. New paragraphs containing Indic text get
//! the World-Ready Paragraph Composer (`HL Composer Optyca`) unless a
//! composer is set explicitly; the Adobe Paragraph Composer cannot shape
//! Indic scripts.

use super::model::*;
use super::package::MIMETYPE;
use crate::xml::{Node, DEFAULT_DECL};

pub const PACKAGING_NS: &str = "http://ns.adobe.com/AdobeInDesign/idml/1.0/packaging";
pub const DOM_VERSION: &str = "8.0";
pub const NO_CHARACTER_STYLE: &str = "CharacterStyle/$ID/[No character style]";
pub const NO_PARAGRAPH_STYLE: &str = "ParagraphStyle/$ID/[No paragraph style]";
pub const NORMAL_PARAGRAPH_STYLE: &str = "ParagraphStyle/$ID/NormalParagraphStyle";

/// True for characters of the Indic blocks U+0900–U+0DFF (Devanagari through
/// Sinhala) plus Vedic extensions and Devanagari Extended.
pub fn is_indic_char(c: char) -> bool {
    matches!(c as u32, 0x0900..=0x0DFF | 0x1CD0..=0x1CFF | 0xA8E0..=0xA8FF)
}

pub fn contains_indic(s: &str) -> bool {
    s.chars().any(is_indic_char)
}

impl ParagraphStyleRange {
    /// A new paragraph: one character style range with `text` and a
    /// trailing `<Br/>` when `paragraph_break` is set. Line feeds inside
    /// `text` become `<Br/>` too.
    pub fn paragraph(style: &str, text: &str, paragraph_break: bool) -> Self {
        let mut csr = CharacterStyleRange {
            applied_character_style: Some(NO_CHARACTER_STYLE.into()),
            ..Default::default()
        };
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                csr.children.push(TextNode::Br(Br::default()));
            }
            if !line.is_empty() {
                csr.children
                    .push(TextNode::Content(Content::from_text(line)));
            }
        }
        if paragraph_break {
            csr.children.push(TextNode::Br(Br::default()));
        }
        let mut p = ParagraphStyleRange {
            applied_paragraph_style: Some(style.into()),
            children: vec![TextNode::CharacterStyleRange(csr)],
            ..Default::default()
        };
        p.apply_world_ready_default();
        p
    }

    /// Set the World-Ready Paragraph Composer if this paragraph contains
    /// Indic text and no composer is set.
    pub fn apply_world_ready_default(&mut self) {
        if self.text.composer.is_none() && contains_indic(&plain_text(&self.children)) {
            self.text.composer = Some(Composer::WORLD_READY_PARAGRAPH);
        }
    }
}

impl Story {
    pub fn new(self_id: &str) -> Self {
        Story {
            self_id: Some(self_id.into()),
            applied_toc_style: Some("n".into()),
            track_changes: Some(false),
            story_title: Some("$ID/".into()),
            applied_named_grid: Some("n".into()),
            children: vec![TextNode::StoryPreference(StoryPreference {
                optical_margin_alignment: Some(false),
                optical_margin_size: Some(12.0),
                frame_type: Some("TextFrameType".into()),
                story_orientation: Some("Horizontal".into()),
                story_direction: Some("LeftToRightDirection".into()),
                ..Default::default()
            })],
            ..Default::default()
        }
    }

    /// Story from paragraphs (`style`, `text`) with World-Ready defaults.
    pub fn from_paragraphs(self_id: &str, paragraphs: &[(&str, &str)]) -> Self {
        let mut s = Story::new(self_id);
        let n = paragraphs.len();
        for (i, (style, text)) in paragraphs.iter().enumerate() {
            s.children.push(TextNode::ParagraphStyleRange(
                ParagraphStyleRange::paragraph(style, text, i + 1 < n),
            ));
        }
        s
    }
}

fn header(path: &str, root: &str) -> PartHeader {
    PartHeader {
        path: path.into(),
        decl: Some(DEFAULT_DECL.into()),
        prolog: Vec::new(),
        root_name: root.into(),
        root_attrs: vec![
            ("xmlns:idPkg".into(), PACKAGING_NS.into()),
            ("DOMVersion".into(), DOM_VERSION.into()),
        ],
    }
}

fn props_text(name: &str, ty: &str, value: &str) -> Properties {
    let mut p = Properties::default();
    p.set_text(name, ty, value);
    p
}

impl IdmlDocument {
    /// A minimal document with `pages` single-page spreads of the given
    /// size (points), default styles, swatches and one layer.
    pub fn new_blank(width: f64, height: f64, pages: usize) -> Self {
        let mut doc = IdmlDocument {
            mimetype: MIMETYPE.into(),
            ..Default::default()
        };
        doc.other_files.push((
            "META-INF/container.xml".into(),
            br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
	<rootfiles>
		<rootfile full-path="designmap.xml" media-type="text/xml"/>
	</rootfiles>
</container>"#
                .to_vec(),
        ));

        let mut graphic = GraphicPart {
            header: header("Resources/Graphic.xml", "idPkg:Graphic"),
            children: Vec::new(),
        };
        for (id, name, model, space, value) in [
            (
                "Color/Black",
                "Black",
                "Process",
                "CMYK",
                vec![0.0, 0.0, 0.0, 100.0],
            ),
            (
                "Color/Paper",
                "Paper",
                "Process",
                "CMYK",
                vec![0.0, 0.0, 0.0, 0.0],
            ),
            (
                "Color/Registration",
                "Registration",
                "Registration",
                "CMYK",
                vec![100.0, 100.0, 100.0, 100.0],
            ),
        ] {
            graphic.children.push(GraphicChild::Color(Color {
                self_id: Some(id.into()),
                name: Some(name.into()),
                model: Some(model.into()),
                space: Some(space.into()),
                color_value: Some(value),
                ..Default::default()
            }));
        }
        graphic.children.push(GraphicChild::Swatch(Swatch {
            self_id: Some("Swatch/None".into()),
            name: Some("None".into()),
            ..Default::default()
        }));
        doc.graphic = Some(graphic);

        let mut styles = StylesPart {
            header: header("Resources/Styles.xml", "idPkg:Styles"),
            children: Vec::new(),
        };
        styles.children.push(StylesChild::Group(StyleGroup {
            tag: "RootCharacterStyleGroup".into(),
            self_id: Some("u79".into()),
            children: vec![StyleChild::CharacterStyle(CharacterStyle {
                self_id: Some(NO_CHARACTER_STYLE.into()),
                name: Some("$ID/[No character style]".into()),
                imported: Some(false),
                ..Default::default()
            })],
            ..Default::default()
        }));
        let base = ParagraphStyle {
            self_id: Some(NO_PARAGRAPH_STYLE.into()),
            name: Some("$ID/[No paragraph style]".into()),
            imported: Some(false),
            next_style: Some(NO_PARAGRAPH_STYLE.into()),
            text: TextAttrs {
                point_size: Some(12.0),
                fill_color: Some("Color/Black".into()),
                applied_language: Some("$ID/English: USA".into()),
                composer: Some(Composer {
                    kind: ComposerKind::AdobeParagraph,
                    id_prefix: false,
                }),
                ..Default::default()
            },
            children: vec![StyleChildNode::Properties(props_text(
                "AppliedFont",
                "string",
                "Minion Pro",
            ))],
            ..Default::default()
        };
        let normal = ParagraphStyle {
            self_id: Some(NORMAL_PARAGRAPH_STYLE.into()),
            name: Some("$ID/NormalParagraphStyle".into()),
            imported: Some(false),
            next_style: Some(NORMAL_PARAGRAPH_STYLE.into()),
            children: vec![StyleChildNode::Properties(props_text(
                "BasedOn",
                "string",
                "$ID/[No paragraph style]",
            ))],
            ..Default::default()
        };
        styles.children.push(StylesChild::Group(StyleGroup {
            tag: "RootParagraphStyleGroup".into(),
            self_id: Some("u78".into()),
            children: vec![
                StyleChild::ParagraphStyle(base),
                StyleChild::ParagraphStyle(normal),
            ],
            ..Default::default()
        }));
        doc.styles = Some(styles);

        doc.preferences = Some(PreferencesPart {
            header: header("Resources/Preferences.xml", "idPkg:Preferences"),
            children: vec![PreferencesChild::DocumentPreference(DocumentPreference {
                page_width: Some(width),
                page_height: Some(height),
                pages_per_document: Some(pages as u32),
                facing_pages: Some(false),
                ..Default::default()
            })],
        });

        let mut dd = DesignDocument {
            dom_version: Some(DOM_VERSION.into()),
            self_id: Some("d".into()),
            story_list: Some(Vec::new()),
            active_layer: Some("ua".into()),
            extra: vec![("xmlns:idPkg".into(), PACKAGING_NS.into())],
            ..Default::default()
        };
        dd.children.push(DocChild::Layer(Layer {
            self_id: Some("ua".into()),
            name: Some("Layer 1".into()),
            visible: Some(true),
            locked: Some(false),
            printable: Some(true),
            ..Default::default()
        }));
        for (kind, src) in [
            ("idPkg:Graphic", "Resources/Graphic.xml"),
            ("idPkg:Styles", "Resources/Styles.xml"),
            ("idPkg:Preferences", "Resources/Preferences.xml"),
        ] {
            dd.children.push(DocChild::PackageRef(PackageRef {
                kind: kind.into(),
                src: src.into(),
                extra: Vec::new(),
            }));
        }
        doc.designmap = DesignMap {
            decl: Some(DEFAULT_DECL.into()),
            prolog: vec![Node::PI(
                "aid".into(),
                format!(
                    r#"style="50" type="document" readerVersion="6.0" featureSet="257" product="{DOM_VERSION}""#
                ),
            )],
            document: dd,
        };

        for i in 0..pages {
            let sid = format!("usp{i}");
            let page = Page {
                self_id: Some(format!("upg{i}")),
                name: Some((i + 1).to_string()),
                applied_master: Some("n".into()),
                item_transform: Some([1.0, 0.0, 0.0, 1.0, 0.0, -height / 2.0]),
                geometric_bounds: Some([0.0, 0.0, height, width]),
                ..Default::default()
            };
            let spread = Spread {
                self_id: Some(sid.clone()),
                page_count: Some(1),
                binding_location: Some(0),
                item_transform: Some(IDENTITY),
                children: vec![SpreadChild::Page(page)],
                ..Default::default()
            };
            let path = format!("Spreads/Spread_{sid}.xml");
            doc.spreads.push(SpreadPart {
                header: header(&path, "idPkg:Spread"),
                children: vec![SpreadPartChild::Spread(spread)],
            });
            doc.designmap
                .document
                .children
                .push(DocChild::PackageRef(PackageRef {
                    kind: "idPkg:Spread".into(),
                    src: path,
                    extra: Vec::new(),
                }));
        }
        doc
    }

    /// Add a story and a text frame showing it on spread `spread_index`.
    /// `bounds` is `(left, top, right, bottom)` in page coordinates of the
    /// spread's first page. Returns the frame id.
    pub fn add_text_story(
        &mut self,
        spread_index: usize,
        bounds: (f64, f64, f64, f64),
        columns: u32,
        story: Story,
    ) -> Option<String> {
        let story_id = story.self_id.clone()?;
        let frame_id = format!("{story_id}_tf");
        let spread_part = self.spreads.get_mut(spread_index)?;
        let spread = spread_part.children.iter_mut().find_map(|c| match c {
            SpreadPartChild::Spread(s) => Some(s),
            _ => None,
        })?;
        let page_t = spread
            .pages()
            .next()
            .and_then(|p| p.item_transform)
            .unwrap_or(IDENTITY);
        let mut props = Properties::default();
        let (l, t, r, b) = bounds;
        props.set_path_geometry(&[GeometryPath::rect(l, t, r, b)]);
        let frame = TextFrame {
            self_id: Some(frame_id.clone()),
            parent_story: Some(story_id.clone()),
            previous_text_frame: Some("n".into()),
            next_text_frame: Some("n".into()),
            content_type: Some("TextType".into()),
            item_transform: Some(page_t),
            item_layer: self.designmap.document.active_layer.clone(),
            children: vec![
                ItemChild::Properties(props),
                ItemChild::TextFramePreference(TextFramePreference {
                    text_column_count: Some(columns.max(1)),
                    text_column_gutter: Some(12.0),
                    ..Default::default()
                }),
            ],
            ..Default::default()
        };
        spread
            .children
            .push(SpreadChild::Item(PageItem::TextFrame(frame)));

        let path = format!("Stories/Story_{story_id}.xml");
        self.stories.push(StoryPart {
            header: header(&path, "idPkg:Story"),
            children: vec![StoryPartChild::Story(story)],
        });
        let dd = &mut self.designmap.document;
        dd.story_list.get_or_insert_with(Vec::new).push(story_id);
        dd.children.push(DocChild::PackageRef(PackageRef {
            kind: "idPkg:Story".into(),
            src: path,
            extra: Vec::new(),
        }));
        Some(frame_id)
    }
}

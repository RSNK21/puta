//! Incremental paragraph construction shared by all importers.

use crate::legacy::{is_legacy_font, legacy_byte_with};
use crate::model::{CharProps, FootnoteRef, ImageRef, Paragraph, Run};
use encoding_rs::Encoding;

#[derive(Debug, Default)]
pub(crate) struct ParaBuilder {
    pub p: Paragraph,
}

impl ParaBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.p.text.is_empty() && self.p.table.is_none()
    }

    pub fn offset(&self) -> usize {
        self.p.text.len()
    }

    /// Append text with explicit raw bytes (or none).
    pub fn push_raw(&mut self, text: &str, props: &CharProps, raw: Option<&[u8]>) {
        if text.is_empty() {
            return;
        }
        let mut run = Run::from_props(props);
        run.start = self.p.text.len();
        run.len = text.len();
        run.raw_bytes = raw.map(<[u8]>::to_vec);
        self.p.text.push_str(text);
        if let Some(last) = self.p.runs.last_mut() {
            if last.start + last.len == run.start && last.same_format(&run) {
                last.len += run.len;
                if let (Some(a), Some(b)) = (last.raw_bytes.as_mut(), run.raw_bytes) {
                    a.extend_from_slice(&b);
                }
                return;
            }
        }
        self.p.runs.push(run);
    }

    /// Append Unicode text; for legacy-font runs the 8-bit codes are recovered through
    /// `enc` (single-byte source encoding) or the Windows-1252 mapping.
    pub fn push(&mut self, text: &str, props: &CharProps, enc: Option<&'static Encoding>) {
        let legacy = props.font_name.as_deref().is_some_and(is_legacy_font);
        if !legacy {
            self.push_raw(text, props, None);
            return;
        }
        // Split into segments that do / do not map back to single bytes.
        let mut seg = String::new();
        let mut bytes = Vec::new();
        let mut seg_mapped = true;
        for c in text.chars() {
            let b = legacy_byte_with(c, enc);
            if b.is_some() != seg_mapped && !seg.is_empty() {
                self.push_raw(&seg, props, seg_mapped.then_some(bytes.as_slice()));
                seg.clear();
                bytes.clear();
            }
            seg_mapped = b.is_some();
            seg.push(c);
            if let Some(b) = b {
                bytes.push(b);
            }
        }
        if !seg.is_empty() {
            self.push_raw(&seg, props, seg_mapped.then_some(bytes.as_slice()));
        }
    }

    pub fn push_footnote_ref(&mut self, mark: &str, props: &CharProps, footnote: usize) {
        let offset = self.offset();
        let mut p = props.clone();
        p.superscript = Some(true);
        p.subscript = Some(false);
        self.push_raw(mark, &p, None);
        self.p.footnote_refs.push(FootnoteRef { offset, footnote });
    }

    pub fn push_image(&mut self, props: &CharProps, image: usize) {
        let offset = self.offset();
        let mut buf = [0u8; 4];
        self.push_raw(
            crate::model::OBJECT_REPLACEMENT.encode_utf8(&mut buf),
            props,
            None,
        );
        self.p.images.push(ImageRef { offset, image });
    }

    pub fn take(&mut self) -> Paragraph {
        std::mem::take(&mut self.p)
    }
}

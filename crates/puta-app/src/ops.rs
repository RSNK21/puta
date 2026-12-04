//! Document operations shared by menus, palettes and dialogs.

use std::ops::Range;

use puta_core::document::*;
use puta_core::Publication;

use crate::commands::{Arrange, StyleCmd};
use crate::state::*;

pub struct PageSpec {
    pub setup: PageSetup,
    pub pages: u32,
}

/// A fresh publication with PageMaker's stock paragraph styles.
pub fn new_publication(spec: &PageSpec) -> Publication {
    let mut p = Publication::new(spec.setup.clone());
    for _ in 0..spec.pages.max(1) {
        p.add_page();
    }
    p.intern_font("Noto Sans", "Regular");
    let style = |name: &str, size: f64, bold: bool, italic: bool, before: f64, after: f64| {
        let mut ch = CharAttrs {
            size: Some(size),
            ..CharAttrs::default()
        };
        if bold {
            ch.bold = Some(true);
        }
        if italic {
            ch.italic = Some(true);
        }
        let para = ParaAttrs {
            space_before: Some(before),
            space_after: Some(after),
            ..ParaAttrs::default()
        };
        ParaStyle {
            id: StyleId(0),
            name: name.into(),
            based_on: None,
            next_style: None,
            para,
            char: ch,
        }
    };
    for s in [
        style("Body text", 11.0, false, false, 0.0, 6.0),
        style("Headline", 28.0, true, false, 0.0, 10.0),
        style("Subhead 1", 16.0, true, false, 8.0, 4.0),
        style("Subhead 2", 13.0, true, true, 6.0, 3.0),
        style("Caption", 9.0, false, true, 2.0, 2.0),
    ] {
        p.add_para_style(s);
    }
    p
}

pub fn current_char(doc: &Doc) -> CharFormat {
    match target_range(doc) {
        Some((s, r)) => doc.publ.resolve_char_format(
            s,
            r.start.min(doc.publ.story(s).map_or(0, |x| x.text.len())),
        ),
        None => doc.publ.prefs.default_char.clone(),
    }
}

pub fn current_para(doc: &Doc) -> ParaFormat {
    match target_range(doc) {
        Some((s, r)) => doc.publ.resolve_para_format(
            s,
            r.start.min(doc.publ.story(s).map_or(0, |x| x.text.len())),
        ),
        None => doc.publ.prefs.default_para.clone(),
    }
}

/// Text affected by type commands: the selection, else the caret's paragraph,
/// else the whole story of the selected text block.
pub fn target_range(doc: &Doc) -> Option<(StoryId, Range<usize>)> {
    if let Some(c) = doc.caret {
        let st = doc.publ.story(c.story)?;
        let r = c.range();
        return Some((
            c.story,
            if r.is_empty() {
                st.paragraph_range(c.pos.min(st.text.len()))
            } else {
                r
            },
        ));
    }
    let story = doc
        .selected_items()
        .iter()
        .find_map(|i| i.text_block().map(|t| t.story))?;
    Some((story, 0..doc.publ.story(story)?.text.len()))
}

pub fn apply_char(doc: &mut Doc, attrs: CharAttrs) {
    let Some((s, r)) = target_range(doc) else {
        return;
    };
    doc.edit(|p| {
        if let Some(st) = p.story_mut(s) {
            let _ = st.set_char_overrides(r, &attrs);
        }
    });
}

pub fn apply_para(doc: &mut Doc, attrs: ParaAttrs) {
    let Some((s, r)) = target_range(doc) else {
        return;
    };
    doc.edit(|p| {
        if let Some(st) = p.story_mut(s) {
            let _ = st.set_para_overrides(r, &attrs);
        }
    });
}

pub fn apply_para_style(doc: &mut Doc, style: Option<StyleId>) {
    let Some((s, r)) = target_range(doc) else {
        return;
    };
    doc.edit(|p| {
        let _ = p.apply_style(s, r, StyleKind::Paragraph, style);
    });
}

pub fn apply_style_cmd(doc: &mut Doc, c: StyleCmd) {
    let cur = current_char(doc);
    let a = match c {
        StyleCmd::Normal => CharAttrs {
            bold: Some(false),
            italic: Some(false),
            underline: Some(false),
            strikethrough: Some(false),
            reverse: Some(false),
            case: Some(Case::Normal),
            position: Some(Position::Normal),
            ..CharAttrs::default()
        },
        StyleCmd::Bold => CharAttrs {
            bold: Some(!cur.bold),
            ..CharAttrs::default()
        },
        StyleCmd::Italic => CharAttrs {
            italic: Some(!cur.italic),
            ..CharAttrs::default()
        },
        StyleCmd::Underline => CharAttrs {
            underline: Some(!cur.underline),
            ..CharAttrs::default()
        },
        StyleCmd::Strike => CharAttrs {
            strikethrough: Some(!cur.strikethrough),
            ..CharAttrs::default()
        },
        StyleCmd::Reverse => CharAttrs {
            reverse: Some(!cur.reverse),
            ..CharAttrs::default()
        },
        StyleCmd::AllCaps => CharAttrs {
            case: Some(if cur.case == Case::AllCaps {
                Case::Normal
            } else {
                Case::AllCaps
            }),
            ..CharAttrs::default()
        },
        StyleCmd::Superscript => CharAttrs {
            position: Some(if cur.position == Position::Superscript {
                Position::Normal
            } else {
                Position::Superscript
            }),
            ..CharAttrs::default()
        },
        StyleCmd::Subscript => CharAttrs {
            position: Some(if cur.position == Position::Subscript {
                Position::Normal
            } else {
                Position::Subscript
            }),
            ..CharAttrs::default()
        },
    };
    apply_char(doc, a);
}

pub fn font_family(publ: &Publication, f: &CharFormat) -> String {
    f.font
        .and_then(|id| publ.font(id))
        .map_or_else(|| "Noto Sans".to_string(), |d| d.family.clone())
}

pub fn set_font(doc: &mut Doc, family: &str) {
    if target_range(doc).is_none() {
        return;
    }
    let fam = family.to_string();
    let id = doc.publ.intern_font(&fam, "Regular");
    apply_char(
        doc,
        CharAttrs {
            font: Some(Some(id)),
            ..CharAttrs::default()
        },
    );
}

// ---- arrange / group / lock --------------------------------------------------------

pub fn arrange(doc: &mut Doc, how: &Arrange) {
    let ids = doc.selection.clone();
    if ids.is_empty() {
        return;
    }
    doc.edit(|p| {
        for id in &ids {
            for t in all_targets(p) {
                let Some(v) = items_of_mut(p, t) else {
                    continue;
                };
                let Some(i) = v.iter().position(|x| x.id == *id) else {
                    continue;
                };
                let it = v.remove(i);
                let n = v.len();
                let at = match how {
                    Arrange::Front => n,
                    Arrange::Back => 0,
                    Arrange::Forward => (i + 1).min(n),
                    Arrange::Backward => i.saturating_sub(1),
                };
                v.insert(at, it);
            }
        }
    });
}

pub fn group(doc: &mut Doc) -> bool {
    if doc.selection.len() < 2 {
        return false;
    }
    let Some(t) = doc.find_target_of(doc.selection[0]) else {
        return false;
    };
    let ids = doc.selection.clone();
    let gid: ItemId = doc.publ.alloc_id();
    let mut made = false;
    doc.edit(|p| {
        let Some(v) = items_of_mut(p, t) else { return };
        let mut kids = Vec::new();
        let mut at = 0;
        for id in &ids {
            if let Some(i) = v.iter().position(|x| x.id == *id) {
                at = at.max(i);
                kids.push(v[i].clone());
            }
        }
        if kids.len() < 2 {
            return;
        }
        v.retain(|x| !ids.contains(&x.id));
        let at = at.saturating_sub(kids.len() - 1).min(v.len());
        let b = kids
            .iter()
            .map(|k| k.visual_bounds())
            .reduce(|a, b| a.union(&b))
            .unwrap_or_default();
        v.insert(
            at,
            Item::new(gid, Publication::DEFAULT_LAYER, ItemKind::Group(kids), b),
        );
        made = true;
    });
    if made {
        doc.selection = vec![gid];
    }
    made
}

pub fn ungroup(doc: &mut Doc) {
    let ids = doc.selection.clone();
    let mut out = Vec::new();
    doc.edit(|p| {
        for t in all_targets(p) {
            let Some(v) = items_of_mut(p, t) else {
                continue;
            };
            let mut i = 0;
            while i < v.len() {
                if ids.contains(&v[i].id) {
                    if let ItemKind::Group(kids) = &v[i].kind {
                        let kids = kids.clone();
                        v.remove(i);
                        out.extend(kids.iter().map(|k| k.id));
                        for (k, c) in kids.into_iter().enumerate() {
                            v.insert(i + k, c);
                        }
                        continue;
                    }
                }
                i += 1;
            }
        }
    });
    if !out.is_empty() {
        doc.selection = out;
    }
}

pub fn set_lock(doc: &mut Doc, lock: bool) {
    let ids = doc.selection.clone();
    doc.edit(|p| {
        for id in ids {
            if let Some(i) = p.find_item_mut(id) {
                i.locked = lock;
            }
        }
    });
}

pub fn for_selected(doc: &mut Doc, mut f: impl FnMut(&mut Item)) {
    let ids = doc.selection.clone();
    doc.edit(|p| {
        for id in ids {
            if let Some(i) = p.find_item_mut(id) {
                f(i);
            }
        }
    });
}

pub fn set_fill_pattern(doc: &mut Doc, n: u8) {
    let pat = match n {
        0 => FillPattern::None,
        1 => FillPattern::Paper,
        2 => FillPattern::Solid,
        3 => FillPattern::Horizontal,
        4 => FillPattern::Vertical,
        5 => FillPattern::DiagonalUp,
        6 => FillPattern::DiagonalDown,
        7 => FillPattern::Cross,
        _ => FillPattern::DiagonalCross,
    };
    for_selected(doc, |i| {
        if let Some(f) = fill_mut(i) {
            f.pattern = pat;
            if pat != FillPattern::None && pat != FillPattern::Paper && f.color == Color::PAPER {
                f.color = Color::BLACK;
            }
        }
    });
}

pub fn fill_mut(i: &mut Item) -> Option<&mut Fill> {
    match &mut i.kind {
        ItemKind::Rect(r) => Some(&mut r.fill),
        ItemKind::Ellipse(e) => Some(&mut e.fill),
        ItemKind::Polygon(p) => Some(&mut p.fill),
        ItemKind::Frame(f) => Some(&mut f.fill),
        _ => None,
    }
}

pub fn stroke_mut(i: &mut Item) -> Option<&mut puta_core::document::Stroke> {
    match &mut i.kind {
        ItemKind::Rect(r) => Some(&mut r.stroke),
        ItemKind::Ellipse(e) => Some(&mut e.stroke),
        ItemKind::Polygon(p) => Some(&mut p.stroke),
        ItemKind::Frame(f) => Some(&mut f.stroke),
        ItemKind::Line(l) => Some(&mut l.stroke),
        _ => None,
    }
}

pub fn set_stroke_width(doc: &mut Doc, w: f64) {
    for_selected(doc, |i| {
        if let Some(s) = stroke_mut(i) {
            s.width = w;
            s.style = if w <= 0.0 {
                StrokeStyle::None
            } else if matches!(s.style, StrokeStyle::None) {
                StrokeStyle::Solid
            } else {
                s.style.clone()
            };
        }
    });
}

pub fn apply_color(doc: &mut Doc, color: ColorId, stroke: bool) {
    for_selected(doc, |i| {
        if stroke {
            if let Some(s) = stroke_mut(i) {
                s.color = color;
            }
        } else if let Some(f) = fill_mut(i) {
            f.color = color;
            if matches!(f.pattern, FillPattern::None | FillPattern::Paper) {
                f.pattern = FillPattern::Solid;
            }
        }
    });
}

// ---- clipboard -------------------------------------------------------------------------

pub type Clip = Vec<(Item, Option<Story>)>;

pub fn copy_selection(doc: &Doc) -> Clip {
    doc.selected_items()
        .into_iter()
        .map(|i| {
            let st = i
                .text_block()
                .and_then(|t| doc.publ.story(t.story))
                .cloned();
            (i.clone(), st)
        })
        .collect()
}

pub fn paste(doc: &mut Doc, clip: &Clip) {
    let Some(t) = doc.current_target() else {
        return;
    };
    if clip.is_empty() {
        return;
    }
    let mut ids = Vec::new();
    doc.edit(|p| {
        for (item, story) in clip {
            let mut it = item.clone();
            it.id = p.alloc_id();
            it.bounds = it.bounds.translate(12.0, 12.0);
            let b = it.bounds;
            if let ItemKind::Line(l) = &mut it.kind {
                l.start = Point::new(l.start.x + 12.0, l.start.y + 12.0);
                l.end = Point::new(l.end.x + 12.0, l.end.y + 12.0);
            }
            let _ = b;
            if let Some(mut st) = story.clone() {
                let sid: StoryId = p.alloc_id();
                st.id = sid;
                p.stories.push(st);
                if let Some(tb) = it.text_block_mut() {
                    tb.story = sid;
                    tb.prev = None;
                    tb.next = None;
                }
            }
            ids.push(it.id);
            if let Some(v) = items_of_mut(p, t) {
                v.push(it);
            }
        }
    });
    doc.selection = ids;
}

// ---- pages ------------------------------------------------------------------------------

pub fn insert_pages(doc: &mut Doc, count: u32, at: usize) {
    doc.edit(|p| {
        for k in 0..count {
            p.add_page();
            if let Some(pg) = p.pages.pop() {
                let i = (at + k as usize).min(p.pages.len());
                p.pages.insert(i, pg);
            }
        }
        p.renumber_pages();
    });
    doc.current_page = at.min(doc.publ.pages.len().saturating_sub(1));
}

pub fn remove_pages(doc: &mut Doc, from: usize, to: usize) {
    let n = doc.publ.pages.len();
    if n == 0 || from >= n {
        return;
    }
    let to = to.min(n - 1);
    if to - from + 1 >= n {
        return;
    }
    let mut ids = Vec::new();
    for pg in &doc.publ.pages[from..=to] {
        for it in &pg.items {
            it.walk(&mut |i| ids.push(i.id));
        }
    }
    doc.edit(|p| {
        p.pages.drain(from..=to);
        p.renumber_pages();
        unthread(p, &ids);
    });
    doc.selection.clear();
    doc.current_page = doc.current_page.min(doc.publ.pages.len() - 1);
}

fn unthread(p: &mut Publication, removed: &[ItemId]) {
    let mut all = Vec::new();
    for t in all_targets(p) {
        if let Some(v) = items_of(p, t) {
            for it in v {
                it.walk(&mut |i| all.push(i.id));
            }
        }
    }
    for id in all {
        if let Some(tb) = p.find_item_mut(id).and_then(|i| i.text_block_mut()) {
            if tb.prev.is_some_and(|x| removed.contains(&x)) {
                tb.prev = None;
            }
            if tb.next.is_some_and(|x| removed.contains(&x)) {
                tb.next = None;
            }
        }
    }
}

pub fn align_selection(doc: &mut Doc, h: Option<u8>, v: Option<u8>) {
    let items: Vec<(ItemId, Rect)> = doc
        .selected_items()
        .iter()
        .map(|i| (i.id, i.bounds))
        .collect();
    if items.len() < 2 {
        return;
    }
    let u = items
        .iter()
        .map(|x| x.1)
        .reduce(|a, b| a.union(&b))
        .unwrap_or_default();
    doc.edit(|p| {
        for (id, r) in &items {
            let mut nx = r.x;
            let mut ny = r.y;
            match h {
                Some(0) => nx = u.left(),
                Some(1) => nx = u.center().x - r.width / 2.0,
                Some(2) => nx = u.right() - r.width,
                _ => {}
            }
            match v {
                Some(0) => ny = u.top(),
                Some(1) => ny = u.center().y - r.height / 2.0,
                Some(2) => ny = u.bottom() - r.height,
                _ => {}
            }
            if let Some(it) = p.find_item_mut(*id) {
                set_bounds(it, Rect::new(nx, ny, r.width, r.height));
            }
        }
    });
}

pub fn select_all(doc: &mut Doc) {
    if let Some(t) = doc.current_target() {
        doc.selection = items_of(&doc.publ, t)
            .map(|v| v.iter().map(|i| i.id).collect())
            .unwrap_or_default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shot::demo_publication;

    fn doc() -> Doc {
        Doc::new(1, demo_publication(), None)
    }

    #[test]
    fn group_ungroup_roundtrip_and_undo() {
        let mut d = doc();
        d.current_page = 2;
        ops_select_page_items(&mut d);
        let n_before = d.publ.pages[2].items.len();
        assert!(group(&mut d));
        assert_eq!(d.publ.pages[2].items.len(), 2);
        ungroup(&mut d);
        assert_eq!(d.publ.pages[2].items.len(), n_before);
        d.undo();
        assert_eq!(d.publ.pages[2].items.len(), 2);
    }

    fn ops_select_page_items(d: &mut Doc) {
        d.selection = d.publ.pages[2]
            .items
            .iter()
            .filter(|i| i.text_block().is_none())
            .map(|i| i.id)
            .collect();
    }

    #[test]
    fn page_insert_remove_renumbers() {
        let mut d = doc();
        insert_pages(&mut d, 2, 1);
        assert_eq!(d.publ.pages.len(), 5);
        assert_eq!(d.publ.pages.last().map(|p| p.number), Some(5));
        remove_pages(&mut d, 1, 2);
        assert_eq!(d.publ.pages.len(), 3);
        assert!(d.publ.validate().is_ok());
    }

    #[test]
    fn paste_duplicates_story() {
        let mut d = doc();
        let story = d.publ.stories[0].id;
        let blk = d.publ.story_blocks(story)[0];
        d.selection = vec![blk];
        let clip = copy_selection(&d);
        d.current_page = 1;
        paste(&mut d, &clip);
        assert_eq!(d.publ.stories.len(), 2);
        assert_eq!(d.selection.len(), 1);
    }

    #[test]
    fn char_style_applies_to_caret_paragraph() {
        let mut d = doc();
        let story = d.publ.stories[0].id;
        let blk = d.publ.story_blocks(story)[0];
        d.caret = Some(Caret {
            item: blk,
            story,
            pos: 0,
            anchor: 0,
        });
        apply_style_cmd(&mut d, StyleCmd::Italic);
        assert!(d.publ.resolve_char_format(story, 0).italic);
    }

    #[test]
    fn typing_inserts_at_caret_and_undoes() {
        let mut d = doc();
        let story = d.publ.stories[0].id;
        let blk = d.publ.story_blocks(story)[0];
        d.caret = Some(Caret {
            item: blk,
            story,
            pos: 0,
            anchor: 0,
        });
        let len0 = d.publ.story(story).unwrap().text.len();
        crate::canvas::replace_selection(&mut d, "ಅ");
        crate::canvas::replace_selection(&mut d, "b");
        assert_eq!(d.publ.story(story).unwrap().text.len(), len0 + 4);
        assert_eq!(d.caret.unwrap().pos, 4);
        d.undo();
        assert_eq!(d.publ.story(story).unwrap().text.len(), len0);
    }

    #[test]
    fn transliterate_selection_to_kannada_and_back() {
        let mut d = doc();
        let story = d.publ.stories[0].id;
        let blk = d.publ.story_blocks(story)[0];
        d.caret = Some(Caret {
            item: blk,
            story,
            pos: 0,
            anchor: 0,
        });
        crate::canvas::replace_selection(&mut d, "rāma ");
        d.caret = Some(Caret {
            item: blk,
            story,
            pos: 0,
            anchor: "rāma".len(),
        });
        transliterate_selection(&mut d, crate::commands::Translit::Kannada).unwrap();
        let s = d.publ.story(story).unwrap().text.clone();
        assert!(s.starts_with("ರಾಮ "), "{s}");
        assert_eq!(detect_scheme("ರಾಮ"), puta_legacy_fonts::Scheme::Kannada);
        transliterate_selection(&mut d, crate::commands::Translit::Devanagari).unwrap();
        assert!(d.publ.story(story).unwrap().text.starts_with("राम "));
    }

    #[test]
    fn resize_moves_polygon_vertices() {
        let mut it = Item::new(
            ItemId(1),
            Publication::DEFAULT_LAYER,
            ItemKind::Line(LineShape {
                start: Point::new(0.0, 0.0),
                end: Point::new(10.0, 10.0),
                stroke: Default::default(),
            }),
            Rect::new(0.0, 0.0, 10.0, 10.0),
        );
        set_bounds(&mut it, Rect::new(5.0, 5.0, 20.0, 20.0));
        let ItemKind::Line(l) = &it.kind else {
            unreachable!()
        };
        assert_eq!(
            (l.start, l.end),
            (Point::new(5.0, 5.0), Point::new(25.0, 25.0))
        );
    }
}

// ---- transliteration (BV Mudrana's toolbar) ----------------------------------------------

/// The script a piece of text is written in, judged by its letters.
pub fn detect_scheme(text: &str) -> puta_legacy_fonts::Scheme {
    use puta_legacy_fonts::Scheme;
    let (mut deva, mut knda, mut telu) = (0, 0, 0);
    for c in text.chars() {
        match c as u32 {
            0x0900..=0x097F => deva += 1,
            0x0C80..=0x0CFF => knda += 1,
            0x0C00..=0x0C7F => telu += 1,
            _ => {}
        }
    }
    if deva == 0 && knda == 0 && telu == 0 {
        Scheme::Iast
    } else if deva >= knda && deva >= telu {
        Scheme::Devanagari
    } else if knda >= telu {
        Scheme::Kannada
    } else {
        Scheme::Telugu
    }
}

/// Replaces the selected text with its transliteration into `to`.
pub fn transliterate_selection(doc: &mut Doc, to: crate::commands::Translit) -> Result<(), String> {
    use puta_legacy_fonts::Scheme;
    let c = doc
        .caret
        .ok_or("Select some text with the text tool first.")?;
    let range = c.range();
    if range.is_empty() {
        return Err("Select some text with the text tool first.".into());
    }
    let text = doc
        .publ
        .story(c.story)
        .and_then(|s| s.text.get(range.clone()))
        .ok_or("Select some text with the text tool first.")?
        .to_string();
    let target = match to {
        crate::commands::Translit::Devanagari => Scheme::Devanagari,
        crate::commands::Translit::Kannada => Scheme::Kannada,
        crate::commands::Translit::Iast => Scheme::Iast,
    };
    let from = detect_scheme(&text);
    let out = puta_legacy_fonts::transliterate(from, target, &text);
    if out == text {
        return Ok(());
    }
    let start = range.start;
    doc.edit(|p| {
        if let Some(st) = p.story_mut(c.story) {
            let _ = st.insert_text(range.end, &out);
            let _ = st.delete(range.clone());
        }
    });
    doc.caret = Some(Caret {
        pos: start + out.len(),
        anchor: start,
        ..c
    });
    Ok(())
}

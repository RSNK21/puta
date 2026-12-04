//! Per-publication window state: model, undo history, view, tool and selection.

use std::collections::HashMap;
use std::path::PathBuf;

use egui::{TextureHandle, Vec2};
use puta_core::document::*;
use puta_core::Publication;

use crate::engine::FlowCache;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Tool {
    Pointer,
    Text,
    Rotate,
    Crop,
    Line,
    ConstrainedLine,
    Rect,
    RectFrame,
    Ellipse,
    EllipseFrame,
    Polygon,
    PolygonFrame,
    Hand,
    Zoom,
}

impl Tool {
    /// Toolbox order (two columns, row by row).
    pub const ALL: [Tool; 14] = [
        Tool::Pointer,
        Tool::Text,
        Tool::Rotate,
        Tool::Crop,
        Tool::Line,
        Tool::ConstrainedLine,
        Tool::Rect,
        Tool::RectFrame,
        Tool::Ellipse,
        Tool::EllipseFrame,
        Tool::Polygon,
        Tool::PolygonFrame,
        Tool::Hand,
        Tool::Zoom,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Pointer => "Pointer tool",
            Tool::Text => "Text tool",
            Tool::Rotate => "Rotating tool",
            Tool::Crop => "Cropping tool",
            Tool::Line => "Line tool",
            Tool::ConstrainedLine => "Constrained-line tool",
            Tool::Rect => "Rectangle tool",
            Tool::RectFrame => "Rectangle frame tool",
            Tool::Ellipse => "Ellipse tool",
            Tool::EllipseFrame => "Ellipse frame tool",
            Tool::Polygon => "Polygon tool",
            Tool::PolygonFrame => "Polygon frame tool",
            Tool::Hand => "Hand tool",
            Tool::Zoom => "Zoom tool",
        }
    }

    /// PageMaker 7 keys: Shift+F1..F6 for the left column of the toolbox,
    /// Shift+Alt+F1..F6 for the right column. Hand and Zoom are held keys
    /// (Space, Ctrl+Space) rather than shortcuts.
    pub fn keys(self) -> Option<(egui::Modifiers, egui::Key)> {
        use egui::Key::*;
        use egui::Modifiers as M;
        let alt = M::SHIFT | M::ALT;
        Some(match self {
            Tool::Pointer => (M::SHIFT, F1),
            Tool::Text => (alt, F1),
            Tool::Rotate => (M::SHIFT, F2),
            Tool::Crop => (alt, F2),
            Tool::Line => (M::SHIFT, F3),
            Tool::ConstrainedLine => (alt, F3),
            Tool::Rect => (M::SHIFT, F4),
            Tool::RectFrame => (alt, F4),
            Tool::Ellipse => (M::SHIFT, F5),
            Tool::EllipseFrame => (alt, F5),
            Tool::Polygon => (M::SHIFT, F6),
            Tool::PolygonFrame => (alt, F6),
            Tool::Hand | Tool::Zoom => return None,
        })
    }

    /// Material Symbols icon for the toolbox; frames add a cross on top.
    pub fn icon(self) -> egui_material_icons::MaterialIcon {
        use egui_material_icons::icons::*;
        match self {
            Tool::Pointer => ICON_ARROW_SELECTOR_TOOL,
            Tool::Text => ICON_TEXT_FIELDS,
            Tool::Rotate => ICON_ROTATE_RIGHT,
            Tool::Crop => ICON_CROP,
            Tool::Line => ICON_DIAGONAL_LINE,
            Tool::ConstrainedLine => ICON_HORIZONTAL_RULE,
            Tool::Rect | Tool::RectFrame => ICON_CROP_SQUARE,
            Tool::Ellipse | Tool::EllipseFrame => ICON_CIRCLE,
            Tool::Polygon | Tool::PolygonFrame => ICON_PENTAGON,
            Tool::Hand => ICON_PAN_TOOL,
            Tool::Zoom => ICON_ZOOM_IN,
        }
    }

    pub fn is_frame(self) -> bool {
        matches!(
            self,
            Tool::RectFrame | Tool::EllipseFrame | Tool::PolygonFrame
        )
    }

    pub fn shortcut_text(self) -> Option<String> {
        match self {
            Tool::Hand => Some("hold Space".into()),
            Tool::Zoom => Some("hold Ctrl+Space".into()),
            _ => self.keys().map(|(m, k)| {
                format!(
                    "{}{}",
                    if m.alt { "Shift+Alt+" } else { "Shift+" },
                    k.name()
                )
            }),
        }
    }
}

/// What File ▸ Place left on the pointer: PageMaker's loaded text or
/// graphic icon. Nothing enters the publication until the click.
#[derive(Clone)]
pub enum Loaded {
    Text(std::rc::Rc<crate::io::PlacedText>),
    Graphic(std::rc::Rc<crate::io::PlacedGraphic>),
}

/// How a click with loaded text flows it: PageMaker's manual, semi-automatic
/// (Shift) and automatic (Ctrl, or Layout ▸ Autoflow) modes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FlowMode {
    Manual,
    Semi,
    Auto,
}

impl FlowMode {
    pub fn from(autoflow: bool, mods: egui::Modifiers) -> Self {
        if mods.shift {
            FlowMode::Semi
        } else if autoflow != mods.command {
            FlowMode::Auto
        } else {
            FlowMode::Manual
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Page(PageId),
    Master(MasterId, bool),
}

pub fn items_of(publ: &Publication, t: Target) -> Option<&Vec<Item>> {
    match t {
        Target::Page(id) => publ.page(id).map(|p| &p.items),
        Target::Master(id, left) => publ
            .masters
            .iter()
            .find(|m| m.id == id)
            .map(|m| &m.side(left).items),
    }
}

pub fn items_of_mut(publ: &mut Publication, t: Target) -> Option<&mut Vec<Item>> {
    match t {
        Target::Page(id) => publ.page_mut(id).map(|p| &mut p.items),
        Target::Master(id, left) => publ
            .masters
            .iter_mut()
            .find(|m| m.id == id)
            .map(|m| &mut m.side_mut(left).items),
    }
}

pub fn guides_of_mut(publ: &mut Publication, t: Target) -> Option<&mut Vec<Guide>> {
    match t {
        Target::Page(id) => publ.page_mut(id).map(|p| &mut p.guides),
        Target::Master(id, left) => publ
            .masters
            .iter_mut()
            .find(|m| m.id == id)
            .map(|m| &mut m.side_mut(left).guides),
    }
}

pub fn guides_of(publ: &Publication, t: Target) -> Vec<Guide> {
    match t {
        Target::Page(id) => publ.page(id).map(|p| p.guides.clone()).unwrap_or_default(),
        Target::Master(id, left) => publ
            .masters
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.side(left).guides.clone())
            .unwrap_or_default(),
    }
}

/// A page (or master side) placed on the pasteboard.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub target: Target,
    pub origin: Vec2,
    pub number: u32,
    pub left: bool,
    pub is_master: bool,
}

pub const PASTEBOARD_PAD: f32 = 60.0;
pub const SPREAD_GAP: f32 = 48.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Handle {
    TopLeft,
    Top,
    TopRight,
    Left,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Handle {
    pub const ALL: [Handle; 8] = [
        Handle::TopLeft,
        Handle::Top,
        Handle::TopRight,
        Handle::Left,
        Handle::Right,
        Handle::BottomLeft,
        Handle::Bottom,
        Handle::BottomRight,
    ];
    pub fn pos(self, r: &Rect) -> Point {
        let (fx, fy) = match self {
            Handle::TopLeft => (0.0, 0.0),
            Handle::Top => (0.5, 0.0),
            Handle::TopRight => (1.0, 0.0),
            Handle::Left => (0.0, 0.5),
            Handle::Right => (1.0, 0.5),
            Handle::BottomLeft => (0.0, 1.0),
            Handle::Bottom => (0.5, 1.0),
            Handle::BottomRight => (1.0, 1.0),
        };
        Point::new(r.x + r.width * fx, r.y + r.height * fy)
    }
}

#[derive(Clone, Debug)]
pub enum Drag {
    Move {
        start: Point,
        orig: Vec<(ItemId, Rect)>,
        moved: bool,
    },
    Resize {
        item: ItemId,
        handle: Handle,
        orig: Rect,
    },
    Create {
        tool: Tool,
        slot: usize,
        start: Point,
        cur: Point,
    },
    Marquee {
        slot: usize,
        start: Point,
        cur: Point,
    },
    Pan {
        scroll0: Vec2,
        mouse0: egui::Pos2,
    },
    Rotate {
        item: ItemId,
        center: Vec2,
        angle0: f32,
        rot0: f64,
    },
    Shade {
        item: ItemId,
        top: bool,
        orig: Rect,
        moved: bool,
    },
    Guide {
        axis: Axis,
        index: Option<usize>,
        slot: usize,
        pos: f64,
    },
    ZeroPoint,
    TextSelect,
    /// Click or drag with a loaded text/graphic icon.
    Place {
        slot: usize,
        start: Point,
        cur: Point,
    },
}

/// Text insertion point in a story (byte offsets) and the block it was placed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caret {
    pub item: ItemId,
    pub story: StoryId,
    pub pos: usize,
    pub anchor: usize,
}

impl Caret {
    pub fn range(&self) -> std::ops::Range<usize> {
        self.pos.min(self.anchor)..self.pos.max(self.anchor)
    }
}

pub struct Doc {
    pub id: u64,
    pub publ: Publication,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub rev: u64,
    pub undo: Vec<Publication>,
    pub redo: Vec<Publication>,
    pub typing: bool,

    pub zoom: f32,
    pub scroll: Vec2,
    pub fit_pending: Option<FitMode>,
    pub tool: Tool,
    pub selection: Vec<ItemId>,
    pub current_page: usize,
    pub editing_master: Option<MasterId>,
    pub story_editor: Option<StoryId>,
    pub drag: Option<Drag>,
    pub caret: Option<Caret>,
    pub threading: Option<ItemId>,
    pub loaded: Option<Loaded>,
    pub polygon_sides: u32,
    pub page_history: Vec<usize>,
    pub page_history_pos: usize,

    pub show_rulers: bool,
    pub show_guides: bool,
    pub lock_guides: bool,
    pub snap_guides: bool,
    pub snap_rulers: bool,
    pub zero_lock: bool,
    pub show_scrollbars: bool,
    pub display_master_items: bool,
    pub display_nonprinting: bool,
    pub zero_point: Vec2,
    pub zero_auto: bool,
    pub proxy: ReferencePoint,

    pub flows: FlowCache,
    pub tex: HashMap<(ItemId, u32), TextureHandle>,
    /// Decoded placed graphics; `None` when the bytes could not be decoded.
    pub img_tex: HashMap<ImageId, Option<TextureHandle>>,
    pub canvas_size: Vec2,
    pub se_tex: HashMap<(StoryId, usize), (u64, TextureHandle, Vec2)>,
    pub se_focus: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FitMode {
    Window,
    Pasteboard,
}

impl Doc {
    pub fn new(id: u64, publ: Publication, path: Option<PathBuf>) -> Self {
        let mut d = Self {
            id,
            publ,
            path,
            dirty: false,
            rev: 1,
            undo: Vec::new(),
            redo: Vec::new(),
            typing: false,
            zoom: 1.0,
            scroll: Vec2::ZERO,
            fit_pending: Some(FitMode::Window),
            tool: Tool::Pointer,
            selection: Vec::new(),
            current_page: 0,
            editing_master: None,
            story_editor: None,
            drag: None,
            caret: None,
            threading: None,
            loaded: None,
            polygon_sides: 5,
            page_history: vec![0],
            page_history_pos: 0,
            show_rulers: true,
            show_guides: true,
            lock_guides: false,
            snap_guides: true,
            snap_rulers: true,
            zero_lock: false,
            show_scrollbars: true,
            display_master_items: true,
            display_nonprinting: true,
            zero_point: Vec2::ZERO,
            zero_auto: true,
            proxy: ReferencePoint::TopLeft,
            flows: FlowCache::default(),
            tex: HashMap::new(),
            img_tex: HashMap::new(),
            canvas_size: Vec2::new(800.0, 600.0),
            se_tex: HashMap::new(),
            se_focus: None,
        };
        d.snap_guides = d.publ.prefs.snap_to_guides;
        d.snap_rulers = d.publ.prefs.snap_to_rulers;
        d.zero_point = d.slots().first().map_or(Vec2::ZERO, |s| s.origin);
        d
    }

    pub fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .or_else(|| (!self.publ.title.is_empty()).then(|| self.publ.title.clone()))
            .unwrap_or_else(|| "Untitled".into());
        format!("{}{}", name, if self.dirty { " *" } else { "" })
    }

    // ---- history -------------------------------------------------------

    pub fn push_undo(&mut self) {
        self.undo.push(self.publ.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.typing = false;
    }

    /// Records an undo snapshot, then mutates the publication.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Publication) -> R) -> R {
        self.push_undo();
        self.touch();
        f(&mut self.publ)
    }

    /// Mutates without a snapshot (continuation of a gesture already recorded).
    pub fn mutate<R>(&mut self, f: impl FnOnce(&mut Publication) -> R) -> R {
        self.touch();
        f(&mut self.publ)
    }

    pub fn touch(&mut self) {
        self.rev += 1;
        self.dirty = true;
    }

    pub fn undo(&mut self) {
        if let Some(p) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.publ, p));
            self.after_history();
        }
    }

    pub fn redo(&mut self) {
        if let Some(p) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.publ, p));
            self.after_history();
        }
    }

    fn after_history(&mut self) {
        self.touch();
        self.typing = false;
        self.caret = None;
        self.selection
            .retain(|id| self.publ.find_item(*id).is_some());
        self.current_page = self
            .current_page
            .min(self.publ.pages.len().saturating_sub(1));
    }

    // ---- layout of pages on the pasteboard ----------------------------------

    pub fn slots(&self) -> Vec<Slot> {
        let s = &self.publ.setup;
        let (w, h) = (s.width_pt as f32, s.height_pt as f32);
        let mut out = Vec::new();
        if let Some(mid) = self.editing_master {
            if let Some(m) = self.publ.masters.iter().find(|m| m.id == mid) {
                let mut x = PASTEBOARD_PAD;
                if m.left.is_some() {
                    out.push(Slot {
                        target: Target::Master(mid, true),
                        origin: Vec2::new(x, PASTEBOARD_PAD),
                        number: 0,
                        left: true,
                        is_master: true,
                    });
                    x += w;
                }
                out.push(Slot {
                    target: Target::Master(mid, false),
                    origin: Vec2::new(x, PASTEBOARD_PAD),
                    number: 0,
                    left: false,
                    is_master: true,
                });
            }
            return out;
        }
        let facing = s.double_sided;
        let mut x = PASTEBOARD_PAD;
        let mut y = PASTEBOARD_PAD;
        let mut prev_left_x: Option<f32> = None;
        for p in &self.publ.pages {
            let left = s.is_left_page(p.number);
            let ox;
            if facing {
                if left {
                    if prev_left_x.is_some() || x > PASTEBOARD_PAD {
                        y += h + SPREAD_GAP;
                    }
                    ox = PASTEBOARD_PAD;
                    prev_left_x = Some(ox);
                } else if prev_left_x.take().is_some() {
                    ox = PASTEBOARD_PAD + w;
                } else {
                    if x > PASTEBOARD_PAD || !out.is_empty() {
                        y += h + SPREAD_GAP;
                    }
                    ox = PASTEBOARD_PAD + w;
                }
                x = ox + w;
            } else {
                ox = x;
                x += w + SPREAD_GAP;
            }
            out.push(Slot {
                target: Target::Page(p.id),
                origin: Vec2::new(ox, y),
                number: p.number,
                left,
                is_master: false,
            });
        }
        out
    }

    /// Bounding box of all pages on the pasteboard.
    /// Top-left of the spread holding the current page (the default zero point).
    pub fn spread_origin(&self) -> Vec2 {
        let slots = self.slots();
        let Some(cur) = slots.get(self.current_page).or(slots.first()) else {
            return Vec2::ZERO;
        };
        let x = slots
            .iter()
            .filter(|s| (s.origin.y - cur.origin.y).abs() < 1.0)
            .map(|s| s.origin.x)
            .fold(f32::MAX, f32::min);
        Vec2::new(x, cur.origin.y)
    }

    pub fn world_bounds(&self) -> egui::Rect {
        let s = &self.publ.setup;
        let size = Vec2::new(s.width_pt as f32, s.height_pt as f32);
        let mut r: Option<egui::Rect> = None;
        for sl in self.slots() {
            let pr = egui::Rect::from_min_size(sl.origin.to_pos2(), size);
            r = Some(r.map_or(pr, |a| a.union(pr)));
        }
        r.unwrap_or(egui::Rect::from_min_size(egui::Pos2::ZERO, size))
    }

    pub fn goto_page(&mut self, page: usize, record: bool) {
        let page = page.min(self.publ.pages.len().saturating_sub(1));
        self.current_page = page;
        let slots = self.slots();
        if let Some(sl) = slots.get(page) {
            let sz = &self.publ.setup;
            let center = sl.origin + Vec2::new(sz.width_pt as f32, sz.height_pt as f32) / 2.0;
            self.scroll = center - self.canvas_size / self.zoom / 2.0;
        }
        if record && self.page_history.get(self.page_history_pos) != Some(&page) {
            self.page_history.truncate(self.page_history_pos + 1);
            self.page_history.push(page);
            self.page_history_pos = self.page_history.len() - 1;
        }
    }

    pub fn fit(&mut self, mode: FitMode) {
        let avail = self.canvas_size.max(Vec2::splat(50.0));
        match mode {
            FitMode::Window => {
                let slots = self.slots();
                let s = &self.publ.setup;
                let size = Vec2::new(s.width_pt as f32, s.height_pt as f32);
                // Fit the spread containing the current page.
                let cur = slots.get(self.current_page).or(slots.first());
                let mut r = cur.map(|c| egui::Rect::from_min_size(c.origin.to_pos2(), size));
                if let (Some(c), true) = (cur, self.editing_master.is_none()) {
                    for o in &slots {
                        if (o.origin.y - c.origin.y).abs() < 1.0 {
                            let or = egui::Rect::from_min_size(o.origin.to_pos2(), size);
                            r = r.map(|a| a.union(or));
                        }
                    }
                } else if self.editing_master.is_some() {
                    r = Some(self.world_bounds());
                }
                let r = r.unwrap_or(self.world_bounds()).expand(24.0);
                self.zoom = (avail.x / r.width())
                    .min(avail.y / r.height())
                    .clamp(0.05, 8.0);
                self.scroll = r.center().to_vec2() - avail / self.zoom / 2.0;
            }
            FitMode::Pasteboard => {
                let r = self.world_bounds().expand(PASTEBOARD_PAD);
                self.zoom = (avail.x / r.width())
                    .min(avail.y / r.height())
                    .clamp(0.05, 8.0);
                self.scroll = r.center().to_vec2() - avail / self.zoom / 2.0;
            }
        }
    }

    pub fn zoom_about(&mut self, new_zoom: f32, screen_anchor: Vec2) {
        let new_zoom = new_zoom.clamp(0.05, 8.0);
        let world = screen_anchor / self.zoom + self.scroll;
        self.zoom = new_zoom;
        self.scroll = world - screen_anchor / new_zoom;
    }

    // ---- items ---------------------------------------------------------------

    pub fn current_target(&self) -> Option<Target> {
        let slots = self.slots();
        slots
            .get(self.current_page)
            .or(slots.first())
            .map(|s| s.target)
    }

    pub fn find_target_of(&self, id: ItemId) -> Option<Target> {
        for p in &self.publ.pages {
            if p.items.iter().any(|i| i.find(id).is_some()) {
                return Some(Target::Page(p.id));
            }
        }
        for m in &self.publ.masters {
            for left in [true, false] {
                if left && m.left.is_none() {
                    continue;
                }
                if m.side(left).items.iter().any(|i| i.find(id).is_some()) {
                    return Some(Target::Master(m.id, left));
                }
            }
        }
        None
    }

    pub fn add_item(&mut self, target: Target, kind: ItemKind, bounds: Rect) -> ItemId {
        self.push_undo();
        self.touch();
        let id: ItemId = self.publ.alloc_id();
        let item = Item::new(id, Publication::DEFAULT_LAYER, kind, bounds);
        match target {
            Target::Page(_) | Target::Master(..) => {
                if let Some(v) = items_of_mut(&mut self.publ, target) {
                    v.push(item);
                }
            }
        }
        id
    }

    pub fn selected_items(&self) -> Vec<&Item> {
        self.selection
            .iter()
            .filter_map(|id| self.publ.find_item(*id))
            .collect()
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let ids = std::mem::take(&mut self.selection);
        self.edit(|p| {
            for id in &ids {
                for t in all_targets(p) {
                    if let Some(v) = items_of_mut(p, t) {
                        remove_item(v, *id);
                    }
                }
            }
            unthread_removed(p, &ids);
        });
        self.caret = None;
    }

    pub fn story_of_selection(&self) -> Option<StoryId> {
        if let Some(c) = &self.caret {
            return Some(c.story);
        }
        self.selected_items()
            .iter()
            .find_map(|i| i.text_block().map(|t| t.story))
    }
}

pub fn all_targets(p: &Publication) -> Vec<Target> {
    let mut v: Vec<Target> = p.pages.iter().map(|pg| Target::Page(pg.id)).collect();
    for m in &p.masters {
        if m.left.is_some() {
            v.push(Target::Master(m.id, true));
        }
        v.push(Target::Master(m.id, false));
    }
    v
}

pub fn remove_item(v: &mut Vec<Item>, id: ItemId) -> bool {
    if let Some(i) = v.iter().position(|it| it.id == id) {
        v.remove(i);
        return true;
    }
    for it in v.iter_mut() {
        if let ItemKind::Group(children) = &mut it.kind {
            if remove_item(children, id) {
                return true;
            }
        }
    }
    false
}

/// Repairs thread links after blocks were removed.
fn unthread_removed(p: &mut Publication, removed: &[ItemId]) {
    let mut ids = Vec::new();
    for t in all_targets(p) {
        if let Some(v) = items_of(p, t) {
            for it in v {
                it.walk(&mut |i| ids.push(i.id));
            }
        }
    }
    for id in ids {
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

/// Item bounds in page space accounting for its transform.
pub fn item_hit(item: &Item, p: Point) -> bool {
    if item.transform.is_identity() {
        return item.bounds.contains(p);
    }
    let a = item.transform.to_affine(&item.bounds);
    a.inverse()
        .is_some_and(|inv| item.bounds.contains(inv.apply(p)))
}

pub fn clamp_size(r: Rect) -> Rect {
    Rect::new(r.x, r.y, r.width.max(1.0), r.height.max(1.0))
}

/// Sets an item's bounds and carries page-space vertices (lines, polygons) along.
pub fn set_bounds(it: &mut Item, nb: Rect) {
    let ob = it.bounds;
    let map = |p: Point| {
        let fx = if ob.width > 1e-9 {
            (p.x - ob.x) / ob.width
        } else {
            0.0
        };
        let fy = if ob.height > 1e-9 {
            (p.y - ob.y) / ob.height
        } else {
            0.0
        };
        Point::new(nb.x + fx * nb.width, nb.y + fy * nb.height)
    };
    match &mut it.kind {
        ItemKind::Line(l) => {
            l.start = map(l.start);
            l.end = map(l.end);
        }
        ItemKind::Polygon(p) => p.points.iter_mut().for_each(|q| *q = map(*q)),
        ItemKind::Frame(FrameItem {
            shape: FrameShape::Polygon(pts),
            ..
        }) => {
            pts.iter_mut().for_each(|q| *q = map(*q));
        }
        ItemKind::Group(ch) => {
            for c in ch {
                let b = c.bounds;
                set_bounds(
                    c,
                    Rect::new(
                        map(Point::new(b.x, b.y)).x,
                        map(Point::new(b.x, b.y)).y,
                        b.width
                            * if ob.width > 1e-9 {
                                nb.width / ob.width
                            } else {
                                1.0
                            },
                        b.height
                            * if ob.height > 1e-9 {
                                nb.height / ob.height
                            } else {
                                1.0
                            },
                    ),
                );
            }
        }
        _ => {}
    }
    it.bounds = nb;
}

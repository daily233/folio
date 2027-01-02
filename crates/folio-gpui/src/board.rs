use crate::selectable::selectable;
pub(crate) mod agent;
pub(crate) mod archive;
mod archive_rules;
mod collage;
mod compare;
mod depth_panel;
pub(crate) mod external;
mod grading;
mod groups;
mod hud;
pub(crate) mod layout;
pub(crate) mod mentions;
mod nodes;
mod note_hud;
mod notes;
mod paint;
mod picking;
mod playback;
mod studio_panel;
use super::*;
use folio_core::models::{Board, BoardItem};
pub(crate) use paint::Tool;
use picking::CanvasPick;
use serde_json::{Value, json};
use std::{cell::Cell, rc::Rc};
pub(crate) use studio_panel::track;
fn row_start(center: f64, widths: impl Iterator<Item = f64>) -> f64 {
    center - (widths.map(|w| w + 24.).sum::<f64>() - 24.).max(0.) / 2.
}
fn initial_size(a: &Asset) -> (f64, f64) {
    media_size(a.width.zip(a.height))
}
fn media_size(dim: Option<(u32, u32)>) -> (f64, f64) {
    let (w, h) = dim.filter(|&(w, h)| w > 0 && h > 0).unwrap_or((16, 9));
    let ratio = (w as f64 / h as f64).clamp(1. / 9., 9.);
    let height = 360. / ratio.sqrt();
    (height * ratio, height)
}
#[core::prelude::v1::test]
fn canvas_sizes() {
    let widths = [480., 270., 360.];
    let mut x = row_start(0., widths.into_iter());
    let first = x;
    for w in widths {
        x += w + 24.;
    }
    assert_eq!(first, -(x - 24.));
    for (w, h, x, y) in [
        (16, 9, 480., 270.),
        (9, 16, 270., 480.),
        (1, 1, 360., 360.),
        (4, 3, 416., 312.),
        (3, 2, 441., 294.),
        (21, 9, 550., 236.),
    ] {
        let (a, b) = media_size(Some((w, h)));
        assert_eq!((a.round(), b.round()), (x, y));
        assert!((a * b - 129600.).abs() < 0.01);
    }
    assert_eq!(media_size(None), (480., 270.));
    assert_eq!(media_size(Some((999, 1))), (1080., 120.));
}
pub type Region = Rc<Cell<Bounds<Pixels>>>;
pub fn measure(area: Region) -> impl IntoElement {
    canvas(move |b, _, _| area.set(b), |_, _, _, _| {})
        .absolute()
        .size_full()
}
fn purge_items<'a>(items: impl Iterator<Item = &'a BoardItem>, lib: &Library) {
    let mut p = depth::Purge::default();
    for i in items {
        if let Some(id) = &i.asset_id {
            p.ids.insert(id.clone());
        } else if let Some(a) = external::resolve(i, lib) {
            p.add(&a);
        }
    }
    if !p.ids.is_empty() {
        for a in &lib.assets {
            if p.ids.contains(&a.id) {
                p.paths.insert(a.abs_path.clone());
            }
        }
        depth::purge(p);
    }
}
const MIN_ZOOM: f64 = 0.05;
const MAX_ZOOM: f64 = 32.;
#[derive(Debug, PartialEq, Clone, Copy)]
struct View {
    x: f64,
    y: f64,
    k: f64,
}
impl Default for View {
    fn default() -> Self {
        Self {
            x: 0.,
            y: 0.,
            k: 1.,
        }
    }
}
fn in_viewport(item: &BoardItem, view: View, size: (f32, f32)) -> bool {
    // Keep the HUD available until the canvas has been measured.
    if size.0 <= 0. || size.1 <= 0. {
        return true;
    }
    let x = item.x * view.k + view.x;
    let y = item.y * view.k + view.y;
    x + item.width * view.k > 0.
        && x < f64::from(size.0)
        && y + item.height * view.k > 0.
        && y < f64::from(size.1)
}

impl View {
    fn fit(
        mut items: impl Iterator<Item = (f64, f64, f64, f64)>,
        width: f64,
        height: f64,
    ) -> Option<Self> {
        let (mut l, mut t, mut r, mut b) = items.next()?;
        for (x, y, right, bottom) in items {
            l = l.min(x);
            t = t.min(y);
            r = r.max(right);
            b = b.max(bottom);
        }
        let k = (0.9 * (width / (r - l)).min(height / (b - t))).clamp(MIN_ZOOM, MAX_ZOOM);
        Some(Self {
            x: (width - (l + r) * k) / 2.,
            y: (height - (t + b) * k) / 2.,
            k,
        })
    }
    fn interpolate(self, to: Self, t: f64) -> Self {
        if t >= 1. {
            return to;
        }
        let t = t * t * (3. - 2. * t);
        let k = self.k * (to.k / self.k).powf(t);
        let u = if (to.k - self.k).abs() < 1e-8 {
            t
        } else {
            (k - self.k) / (to.k - self.k)
        };
        Self {
            k,
            x: self.x + (to.x - self.x) * u,
            y: self.y + (to.y - self.y) * u,
        }
    }

    fn world(self, (x, y): (f64, f64)) -> (f64, f64) {
        ((x - self.x) / self.k, (y - self.y) / self.k)
    }
    fn zoom(&mut self, p: (f64, f64), k: f64) {
        let (x, y) = self.world(p);
        self.k = k.clamp(MIN_ZOOM, MAX_ZOOM);
        self.x = p.0 - x * self.k;
        self.y = p.1 - y * self.k;
    }
}
pub fn crop(raw: &str) -> [f64; 4] {
    let v: Value = serde_json::from_str(raw).unwrap_or_default();
    let [x, y, w, h] = ["x", "y", "w", "h"].map(|k| v[k].as_f64().unwrap_or(0.));
    if x >= 0. && y >= 0. && w > 0. && h > 0. && x + w <= 1.00001 && y + h <= 1.00001 {
        [x, y, w, h]
    } else {
        [0., 0., 1., 1.]
    }
}
fn trim(i: &mut BoardItem) {
    if let Some(raw) = i.crop_json.take() {
        let [x, y, w, h] = crop(&raw);
        i.width /= w;
        i.height /= h;
        i.x -= i.width * if i.flip_x { 1. - x - w } else { x };
        i.y -= i.height * if i.flip_y { 1. - y - h } else { y };
    }
}
fn apply_crop(i: &mut BoardItem, [l, t, r, b]: [f64; 4]) {
    let [x, y, w, h] = crop(i.crop_json.as_deref().unwrap_or(""));
    let start = if i.flip_x { 1. - r } else { l };
    let top = if i.flip_y { 1. - b } else { t };
    i.crop_json = Some(json!({"x":x+w*start,"y":y+h*top,"w":w*(r-l),"h":h*(b-t)}).to_string());
    i.x += i.width * l;
    i.y += i.height * t;
    i.width *= r - l;
    i.height *= b - t;
}
fn insert_item(
    b: &mut Board,
    selected: &HashSet<String>,
    selected_nodes: &HashSet<String>,
    cursor: (f64, f64),
    a: Option<&Asset>,
) -> String {
    let mut item = if let Some(asset) = a {
        let (width, height) = if matches!(asset.file_type.as_str(), "image" | "video") {
            initial_size(asset)
        } else {
            (220., 135.)
        };
        external::item(&asset.file_type, String::new(), width, height)
    } else {
        external::note(String::new())
    };
    item.asset_id = a.map(|a| a.id.clone());
    (item.x, item.y) = if a.is_none() {
        b.items
            .iter()
            .filter(|i| selected.contains(&i.id))
            .map(|i| (i.x, i.y))
            .chain(
                b.nodes
                    .iter()
                    .filter(|n| selected_nodes.contains(&n.id))
                    .map(|n| (n.x, n.y)),
            )
            .reduce(|(x, y), (u, v)| (x.min(u), y.min(v)))
            .unwrap_or(cursor)
    } else {
        cursor
    };
    item.z_index = b
        .items
        .iter()
        .map(|i| i.z_index)
        .max()
        .map_or(0, |z| z.saturating_add(1));
    let id = item.id.clone();
    b.items.push(item);
    id
}

fn resize(i: &mut BoardItem, dx: f64, dy: f64, x: i8, y: i8) {
    let (w, h) = (i.width, i.height);
    let (u, v) = (x as f64, y as f64);
    // Project motion onto the active axes. A side drag fixes the midpoint
    // of the opposite side, while a corner drag fixes the opposite corner.
    let (nw, nh) = if i.kind == "note" && (x == 0 || y == 0) {
        ((w + u * dx).max(16.), (h + v * dy).max(16.))
    } else {
        let (a, b) = (u * w, v * h);
        let k = (1. + (dx * a + dy * b) / (a * a + b * b)).max(16. / w.min(h));
        (w * k, h * k)
    };
    i.x += (w - nw) * (1. - u) / 2.;
    i.y += (h - nh) * (1. - v) / 2.;
    if i.kind == "note" && (w != nw || h != nh) {
        notes::fix_width(i);
    }
    i.width = nw;
    i.height = nh;
}

pub(crate) const RESIZE_ZONES: [(i8, i8); 8] = [
    (0, -1),
    (0, 1),
    (-1, 0),
    (1, 0),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];

pub(crate) fn resize_zone(w: f64, h: f64, x: i8, y: i8) -> (f64, f64, f64, f64) {
    let corner = 10_f64.min(w.min(h) * 0.25);
    let edge = 6_f64.min(w.min(h) * 0.18);
    let depth = if x != 0 && y != 0 { corner } else { edge };
    let span = |len: f64, axis: i8| match axis {
        -1 => (-4., depth + 4.),
        1 => (len - depth, depth + 4.),
        _ => (corner, len - 2. * corner),
    };
    let (left, width) = span(w, x);
    let (top, height) = span(h, y);
    (left, top, width, height)
}

pub(crate) fn resize_cursor(d: Div, x: i8, y: i8) -> Div {
    let d = d.cursor(match (x, y) {
        (0, _) => CursorStyle::ResizeUpDown,
        (_, 0) => CursorStyle::ResizeLeftRight,
        _ if x == y => CursorStyle::ResizeUpLeftDownRight,
        _ => CursorStyle::ResizeUpRightDownLeft,
    });
    // GPUI 0.2.2 maps diagonal cursors to IDC_ARROW on Windows.
    #[cfg(windows)]
    if x != 0 && y != 0 {
        return d.on_mouse_move(move |_, _, _| {
            use windows::Win32::UI::WindowsAndMessaging::{
                IDC_SIZENESW, IDC_SIZENWSE, LoadCursorW, SetCursor,
            };
            let shape = if x == y { IDC_SIZENWSE } else { IDC_SIZENESW };
            // Shared system cursors remain valid for the lifetime of the UI thread.
            unsafe {
                if let Ok(cursor) = LoadCursorW(None, shape) {
                    let _ = SetCursor(Some(cursor));
                }
            }
        });
    }
    d
}
fn pack(items: &mut [BoardItem], ids: &HashSet<String>) {
    let mut items: Vec<_> = items
        .iter_mut()
        .filter(|i| i.kind != "stroke" && (ids.len() < 2 || ids.contains(&i.id)))
        .collect();
    items.sort_by(|a, b| b.height.total_cmp(&a.height));
    let width = items
        .iter()
        .map(|i| (i.width + 8.) * (i.height + 8.))
        .sum::<f64>()
        .sqrt()
        * 1.35;
    let x0 = items.iter().map(|i| i.x).reduce(f64::min).unwrap_or(0.);
    let mut y = items.iter().map(|i| i.y).reduce(f64::min).unwrap_or(0.);
    let mut x = x0;
    let mut height = 0.;
    for i in items {
        if x > x0 && x + i.width > x0 + width {
            x = x0;
            y += height + 8.;
            height = 0.;
        }
        i.x = x;
        i.y = y;
        x += i.width + 8.;
        height = f64::max(height, i.height);
    }
}
#[cfg(windows)]
fn pin(w: &Window, on: bool) -> anyhow::Result<()> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
    let RawWindowHandle::Win32(raw) = HasWindowHandle::window_handle(w)
        .map_err(|_| anyhow::anyhow!("窗口句柄不可用"))?
        .as_raw()
    else {
        anyhow::bail!("窗口句柄不可用")
    };
    // The handle belongs to the live GPUI window on this UI thread.
    unsafe {
        SetWindowPos(
            HWND(raw.hwnd.get() as *mut _),
            Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }),
            0,
            0,
            0,
            0,
            SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
        )?
    }
    Ok(())
}
#[derive(Clone, Copy, PartialEq)]
enum Gesture {
    Node,
    Pan,
    Draw,
    Marquee,
    Move,
    Resize(i8, i8),
    Crop(i8, i8),
}
#[derive(Default)]
pub struct CanvasState {
    canvas_pick: Option<CanvasPick>,
    pick_hover: bool,
    pick_light: f32,
    pick_glow: std::cell::RefCell<Option<(String, std::time::Instant)>>,
    arrange_menu: Option<hud::ArrangeMenu>,
    guides: [Option<Guide>; 2],
    drag_origin: Point<Pixels>,
    drag_moved: bool,
    drag_button: Option<MouseButton>,
    frame_pending: bool,
    pending_save: bool,
    pub(crate) mark_text_dirty: bool,
    after_drag: Vec<Completion>,
    node_base: HashSet<String>,
    pub(crate) naming: Option<String>,
    collapse: Option<(bool, String)>,
    note_bar: ScrollHandle,
    ink_bar: ScrollHandle,
    pub(crate) graph: nodes::State,
    line_mode: nodes::LineMode,
    ink: paint::Ink,
    strokes: paint::Cache,
    collage: collage::Options,
    sheet_snapshot: Option<(Board, usize)>,
    sheet_pdf: bool,
    pub(crate) conflicts: std::collections::VecDeque<depth::Conflict>,
    numeric: Option<studio_panel::Numeric>,
    pub grading: Option<String>,
    depth_mode: bool,
    depth_drag: Option<(usize, Bounds<Pixels>)>,
    grade_drag: Option<grading::Drag>,
    undo: Vec<Board>,
    redo: Vec<Board>,
    checkpoint: Option<Board>,
    pub dirty: Option<std::time::Instant>,
    right: Option<(Point<Pixels>, Option<String>)>,
    pub draft: Option<[f64; 4]>,
    pub movie: Option<video::Reference>,
    scrub: Option<playback::Scrub>,
    pub list: Vec<Board>,
    pub active: Option<Board>,
    view: View,
    transition: Option<(View, View, std::time::Instant)>,
    restore: Option<(String, View)>,
    pub selected: Selection,
    pub space: bool,
    anchor: (f64, f64),
    base: HashSet<String>,
    region: Region,
    point: (f64, f64),
    resize_start: (f64, f64),
    resize_rects: HashMap<String, (f64, f64, f64, f64)>,
    drag: Option<(Gesture, Point<Pixels>)>,
    pub panel: &'static str,
    category: String,
    pub(crate) category_open: bool,
    pub editing: Option<String>,
    font_scroll: ScrollHandle,
    pub(crate) note_popup: note_hud::Hud,
}
impl CanvasState {
    fn begin_drag(&mut self, mode: Gesture, p: Point<Pixels>, button: MouseButton) {
        self.guides = Default::default();
        self.resize_rects.clear();
        if matches!(mode, Gesture::Resize(..)) {
            self.stop_focus();
            self.resize_start = self.view.world(self.local(p));
            if let Some(b) = &self.active {
                for i in &b.items {
                    if i.kind != "stroke" && self.selected.ids.contains(&i.id) {
                        self.resize_rects
                            .insert(i.id.clone(), (i.x, i.y, i.width, i.height));
                    }
                }
            }
        }
        self.drag = Some((mode, p));
        self.drag_button = Some(button);
        self.drag_origin = p;
        self.drag_moved = false;
    }
    fn resize_to(&mut self, cur: (f64, f64), x: i8, y: i8) {
        let Some(b) = &mut self.active else { return };
        for i in &mut b.items {
            if let Some(&rect) = self.resize_rects.get(&i.id) {
                (i.x, i.y, i.width, i.height) = rect;
                resize(
                    i,
                    cur.0 - self.resize_start.0,
                    cur.1 - self.resize_start.1,
                    x,
                    y,
                );
            }
        }
    }
    fn moving(&self) -> bool {
        self.drag.is_some() && self.drag_moved
    }
    fn advance_drag(&mut self, p: Point<Pixels>) -> bool {
        let Some((mode, _)) = self.drag else {
            return false;
        };
        let delta = p - self.drag_origin;
        if !self.drag_moved
            && matches!(
                mode,
                Gesture::Node | Gesture::Move | Gesture::Resize(..) | Gesture::Pan
            )
            && f32::from(delta.x).hypot(f32::from(delta.y)) <= 3.
        {
            return false;
        }
        // try_save_board holds the pre-gesture checkpoint until take_commit.
        if !self.drag_moved
            && matches!(mode, Gesture::Move | Gesture::Node)
            && let Some(b) = &mut self.active
        {
            raise_selection(&mut b.items, &self.selected.ids);
        }
        self.drag_moved = true;
        true
    }
    // A click only changes selection. Ink dots must still commit without motion.
    fn take_commit(&mut self) -> Option<Gesture> {
        self.drag_button = None;
        let moved = std::mem::take(&mut self.drag_moved);
        self.guides = Default::default();
        let (mode, _) = self.drag.take()?;
        match mode {
            Gesture::Marquee | Gesture::Crop(..) => None,
            Gesture::Draw => Some(mode),
            _ if moved => Some(mode),
            _ => None,
        }
    }

    fn step_history(&mut self, redo: bool, library: &Library) -> bool {
        let (src, dst) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let (Some(old), Some(b)) = (src.pop(), &mut self.active) {
            let kept = old
                .items
                .iter()
                .map(|i| &i.id)
                .collect::<std::collections::HashSet<_>>();
            purge_items(b.items.iter().filter(|i| !kept.contains(&i.id)), library);
            dst.push(b.clone());
            b.global_grayscale = old.global_grayscale;
            b.annotations = old.annotations;
            b.items = old.items;
            b.nodes = old.nodes;
            b.edges = old.edges;
            b.groups = old.groups;
            b.recipes = old.recipes;
            b.defaults = old.defaults;
            self.graph = Default::default();
            self.checkpoint = Some(b.clone());
            self.selected = Default::default();
            self.grading = None;
            self.movie = None;
            self.draft = None;
            return true;
        }
        false
    }
    fn stop_focus(&mut self) {
        self.transition = None;
        self.restore = None;
    }
    pub(crate) fn animate_view(&mut self) -> bool {
        let Some((from, to, start)) = self.transition else {
            return false;
        };
        let t = start.elapsed().as_secs_f64() / 0.2;
        self.view = from.interpolate(to, t);
        if t >= 1. {
            self.transition = None;
        }
        self.dirty = Some(std::time::Instant::now());
        true
    }
    fn fit_view(&mut self, selected: bool, double: Option<&str>) {
        let size = self.region.get().size;
        let items = self
            .active
            .iter()
            .flat_map(|b| &b.items)
            .filter(|i| match double {
                Some(id) => i.id == id,
                None => !selected || self.selected.ids.contains(&i.id),
            });
        let nodes = self
            .active
            .iter()
            .flat_map(|b| &b.nodes)
            .filter(|n| double.is_none() && (!selected || self.graph.selected.contains(&n.id)))
            .map(|n| (n.x, n.y, n.x + n.w, n.y + n.h));
        let Some(mut target) = View::fit(
            items
                .map(|i| (i.x, i.y, i.x + i.width, i.y + i.height))
                .chain(nodes),
            f32::from(size.width) as f64,
            f32::from(size.height) as f64,
        ) else {
            return;
        };
        let old = self.restore.take();
        if let Some(id) = double {
            if let Some((_, previous)) = old.filter(|(key, _)| key == id) {
                target = previous
            } else {
                self.restore = Some((id.to_owned(), self.view));
            }
        }
        self.transition = Some((self.view, target, std::time::Instant::now()));
    }

    pub(crate) fn current(&self) -> Option<&BoardItem> {
        let id = self.selected.current.as_ref()?;
        self.active.as_ref()?.items.iter().find(|i| &i.id == id)
    }
    fn note_hud(&self) -> Option<&BoardItem> {
        if self.selected.ids.len() != 1
            || !self.graph.selected.is_empty()
            || !self.panel.is_empty()
            || self.graph.compare.is_some()
            || self.graph.expanded.is_some()
            || self.picking()
            || self.drawing_active()
            || self.draft.is_some()
            || self.graph.wire.is_some()
            || self.naming.is_some()
            || self.right.is_some()
            || !self.conflicts.is_empty()
        {
            return None;
        }
        let size = self.region.get().size;
        self.current().filter(|i| {
            i.kind == "note"
                && self.selected.ids.contains(&i.id)
                && in_viewport(i, self.view, (size.width.into(), size.height.into()))
        })
    }
    fn sync_note_popup(&mut self) {
        let visible = self.note_hud().map(|i| i.id.clone());
        self.note_popup.sync(visible.as_deref());
    }
    fn current_mut(&mut self) -> Option<&mut BoardItem> {
        let id = self.selected.current.as_ref()?;
        self.active.as_mut()?.items.iter_mut().find(|i| &i.id == id)
    }
    pub fn drawing_active(&self) -> bool {
        self.ink.tool != Tool::Off
    }
    pub fn cancel_drag(&mut self) {
        self.graph.dismiss();
        self.collapse = None;
        self.scrub = None;
        self.drag = None;
        self.right = None;
    }
    pub(crate) fn refresh_deleted(&mut self, db: &VaultDb, lib: &Library) {
        let Some(active) = &self.active else { return };
        let ids: HashSet<_> = lib.assets.iter().map(|a| a.id.as_str()).collect();
        if !active
            .items
            .iter()
            .any(|i| i.asset_id.as_deref().is_some_and(|id| !ids.contains(id)))
        {
            return;
        }
        if let Ok(saved) = db.get_board_detail(active.id.clone()) {
            for board in self
                .active
                .iter_mut()
                .chain(self.undo.iter_mut())
                .chain(self.redo.iter_mut())
                .chain(self.checkpoint.iter_mut())
            {
                board.items.retain_mut(|item| {
                    if item.asset_id.as_deref().is_none_or(|id| ids.contains(id)) {
                        return true;
                    }
                    if let Some(copy) = saved
                        .items
                        .iter()
                        .find(|i| i.id == item.id && external::external(i))
                    {
                        item.asset_id = None;
                        item.note_text.clone_from(&copy.note_text);
                        true
                    } else {
                        false
                    }
                });
                nodes::prune(board)
            }
            self.selected
                .ids
                .retain(|id| saved.items.iter().any(|i| i.id == *id));
            if self
                .selected
                .current
                .as_ref()
                .is_some_and(|id| !self.selected.ids.contains(id))
            {
                self.selected.current = None
            }
        }
    }
    pub(crate) fn workbench(&self) -> bool {
        self.graph.selected.is_empty()
            && self.selected.ids.len() == 1
            && self.current().is_some_and(|i| {
                Some(&i.id) == self.grading.as_ref() && matches!(i.kind.as_str(), "image" | "video")
            })
    }
    fn marquee(&mut self) {
        let (x, y) = self.view.world(self.anchor);
        let (u, v) = self.view.world(self.point);
        self.selected.ids.clone_from(&self.base);
        self.graph.selected.clone_from(&self.node_base);
        self.edge_marquee((x, y), (u, v));
        if let Some(b) = &self.active {
            for n in &b.nodes {
                if n.x <= x.max(u)
                    && n.y <= y.max(v)
                    && n.x + n.w >= x.min(u)
                    && n.y + n.h >= y.min(v)
                {
                    self.graph.selected.insert(n.id.clone());
                }
            }
        }
        if let Some(b) = &self.active {
            for i in &b.items {
                if i.x <= x.max(u)
                    && i.y <= y.max(v)
                    && i.x + i.width >= x.min(u)
                    && i.y + i.height >= y.min(v)
                {
                    self.selected.ids.insert(i.id.clone());
                }
            }
            self.selected.current = b
                .items
                .iter()
                .rev()
                .find(|i| self.selected.ids.contains(&i.id))
                .map(|i| i.id.clone());
        }
        self.expand_groups();
    }
    fn focus_item(&mut self, id: &str) {
        if self.grading.as_deref() != Some(id) {
            self.grading = None
        }
        if !self.selected.ids.contains(id) {
            self.selected.select(id.to_owned(), false)
        } else {
            self.selected.current = Some(id.to_owned())
        }
    }

    fn local(&self, p: Point<Pixels>) -> (f64, f64) {
        let d = p - self.region.get().origin;
        (f32::from(d.x) as f64, f32::from(d.y) as f64)
    }
}
fn coord(v: f64) -> Pixels {
    px(v as f32)
}
impl Studio {
    pub fn boards(&mut self) {
        if let Some(db) = &self.db {
            match db.list_boards() {
                Ok(list) => self.board.list = list,
                Err(e) => self.error(e),
            }
        }
    }
    pub fn leave(&mut self) {
        self.board.cancel_canvas_pick();
        self.board.arrange_menu = None;
        if self.board.graph.end_edit() {
            self.save_board()
        }
        self.finish_note();
        self.end_drag();
        self.board.ink = Default::default();
        self.board.grading = None;
        self.flush_view();
        self.board.numeric = None;
        self.board.movie = None;
        self.board.right = None;
        self.board.draft = None;
        self.cg.detail = None;
        self.board.space = false;
        self.board.drag = None;
        self.decoder.clear_grade_base();
        self.board.stop_focus();
        if self.board.active.is_some() {
            self.close_agent();
        }
        self.board.active = None;
        self.board.panel = "";
        self.cg.open = false;
        self.player.compare = false;
        self.preview = false;
        self.confirm = None;
    }
    pub fn open_board(&mut self, id: String) {
        self.flush_view();
        let Some(db) = &self.db else { return };
        match db.get_board_detail(id) {
            Err(e) => self.error(e),
            Ok(mut b) => {
                nodes::prune(&mut b);
                nodes::normalize_previews(&mut b);
                self.leave();
                self.restore_agent(&b.id);
                let v: Value = serde_json::from_str(&b.viewport_json).unwrap_or_default();
                self.board = CanvasState {
                    view: View {
                        x: v["x"].as_f64().unwrap_or_default(),
                        y: v["y"].as_f64().unwrap_or_default(),
                        k: v["k"].as_f64().unwrap_or(1.).clamp(MIN_ZOOM, MAX_ZOOM),
                    },
                    strokes: std::mem::take(&mut self.board.strokes),
                    checkpoint: Some(b.clone()),
                    active: Some(b),
                    list: std::mem::take(&mut self.board.list),
                    point: (80., 80.),
                    ..Default::default()
                };
            }
        }
    }
    pub(crate) fn flush_mark_text(&mut self) {
        if self.board.mark_text_dirty {
            self.save_board()
        }
    }
    pub fn flush_view(&mut self) {
        self.flush_mark_text();
        if self.board.drag.is_some() {
            return;
        }
        if self.board.dirty.take().is_none() {
            return;
        }
        let v = self.board.view;
        if let (Some(db), Some(b)) = (&self.db, &mut self.board.active) {
            b.viewport_json = json!({"x":v.x,"y":v.y,"k":v.k}).to_string();
            if let Err(e) = db.update_board_viewport(&b.id, &b.viewport_json) {
                self.error(e)
            }
        }
    }
    pub fn history(&mut self, redo: bool) {
        self.end_drag();
        self.flush_mark_text();
        if self.board.step_history(redo, &self.library) {
            self.marks.stop();
            self.save_board()
        }
    }
    pub fn board_right(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        if let Some((start, id)) = self.board.right.take() {
            let d = e.position - start;
            if f32::from(d.x).hypot(f32::from(d.y)) <= 4. {
                self.board.graph.close_menus();
                self.board.point = self.board.local(e.position);
                self.board.panel = "";
                self.board.draft = None;
                if let Some(id) = id {
                    if !self.board.selected.ids.contains(&id) {
                        self.board.graph.dismiss();
                        self.board.focus_item(&id);
                        self.board.expand_groups();
                    }
                    self.board.focus_item(&id);
                    self.menu(
                        "画布项",
                        self.selected_asset(),
                        String::new(),
                        e.position,
                        w,
                        cx,
                    )
                } else {
                    self.board.graph.dismiss();
                    self.board.selected = Default::default();
                    self.menu("画布", None, String::new(), e.position, w, cx)
                }
            }
        } else if self.board.active.is_some() {
            self.end_drag()
        }
        cx.notify()
    }
    pub fn save_board(&mut self) {
        if let Err(e) = self.try_save_board() {
            self.error(e)
        }
    }
    fn try_save_board(&mut self) -> Result<(), String> {
        if self.board.drag.is_some() {
            self.board.pending_save = true;
            return Ok(());
        }
        self.board.pending_save = false;
        self.board.mark_text_dirty = false;
        self.board.dirty = None;
        let v = self.board.view;
        if let (Some(db), Some(b)) = (&self.db, &mut self.board.active) {
            b.viewport_json = json!({"x":v.x,"y":v.y,"k":v.k}).to_string();
            nodes::prune(b);
            if !b.annotations.is_empty() {
                let ids: HashSet<_> = b.items.iter().map(|i| &i.id).collect();
                b.annotations.retain(|id, _| ids.contains(id));
            }
            b.items.sort_by_key(|i| i.z_index);
            db.save_board_state(b.clone()).map_err(|e| e.to_string())?;
            if let Some(old) = self.board.checkpoint.replace(b.clone())
                && (old.nodes != b.nodes
                    || old.recipes != b.recipes
                    || old.groups != b.groups
                    || old.edges != b.edges
                    || old.annotations != b.annotations
                    || old.items != b.items
                    || old.global_grayscale != b.global_grayscale)
            {
                self.board.redo.clear();
                self.board.undo.push(old);
                if self.board.undo.len() > 80 {
                    self.board.undo.remove(0);
                }
            }
            if self
                .board
                .movie
                .as_ref()
                .is_some_and(|m| !b.items.iter().any(|i| i.id == m.item))
            {
                self.board.movie = None
            }
        }
        Ok(())
    }
    pub fn board_list(&self, cx: &Context<Self>) -> Div {
        let mut list = stack().flex_shrink_0().child(
            bar()
                .child(icon("board"))
                .child(div().flex_1())
                .child(
                    button("import-board", "", cx, |s, _, _| s.import_fols(vec![]))
                        .child(icon(controls::action_icon(archive::IMPORT)))
                        .tooltip(|w, cx| {
                            gpui_component::tooltip::Tooltip::new(archive::IMPORT).build(w, cx)
                        }),
                )
                .child(
                    button("create", "", cx, |s, w, cx| {
                        s.board.panel = "新建画布";
                        s.board_name.update(cx, |i, cx| {
                            i.set_value("新画布", w, cx);
                            i.focus(w, cx);
                        });
                    })
                    .child(icon("add")),
                ),
        );
        for (n, b) in self.board.list.iter().enumerate() {
            let id = b.id.clone();
            let target = id.clone();
            let row = button(("board", n), "", cx, move |s, _, _| {
                s.open_board(id.clone())
            })
            .w_full()
            .h_auto()
            .min_h(px(32.))
            .py_1()
            .child(icon("board").size(px(14.)))
            .child(div().flex_1().min_w_0().child(b.name.clone()))
            .when(
                self.board.active.as_ref().is_some_and(|v| v.id == b.id),
                |d| d.bg(rgb(0x324659)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    s.menu("画布管理", None, target.clone(), e.position, w, cx)
                }),
            );
            list = list.child(row);
        }
        list
    }
    pub fn add_to_board(&mut self, id: String, items: Vec<Arc<Asset>>) {
        self.open_board(id.clone());
        if self.board.active.as_ref().is_none_or(|b| b.id != id) {
            return;
        }
        for a in items {
            self.add_item(Some(&a));
            self.board.point.0 += (initial_size(&a).0 + 24.) * self.board.view.k;
        }
        self.save_board();
    }
    pub fn add_item(&mut self, a: Option<&Asset>) {
        let (x, y) = self.board.view.world(self.board.point);
        let Some(b) = &mut self.board.active else {
            return;
        };
        let id = insert_item(
            b,
            &self.board.selected.ids,
            &self.board.graph.selected,
            (x, y),
            a,
        );
        if let Some(item) = b.items.last_mut() {
            notes::inherit(item, self.note_style.as_deref());
        }
        self.board.graph.dismiss();
        self.board.selected.select(id, false);
        self.board.panel = "";
    }
    pub fn pick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.board.ink.tool = Tool::Off;
        self.board.panel = "搜索";
        self.bars.categories = Default::default();
        self.bars.picker = Default::default();
        self.board.category_open = false;
        self.board.category = "推荐".into();
        self.edit(String::new(), w, cx);
    }
    pub fn action(&mut self, op: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        match op {
            "导出画布全景图 PNG…" => return self.export_sheet(None, true, false),
            controls::SHEET => return self.choose_sheet(None),
            _ => {}
        }
        if op == "对比画面" || op.starts_with("卷帘对比") {
            self.compare_selection(w, cx);
            return;
        }
        if layout::ACTIONS.contains(&op) {
            self.board.arrange_selection(op);
            self.save_board();
            return;
        }
        if matches!(op, "打组" | "取消打组") {
            self.group_action(op == "取消打组");
            return;
        }
        if op == "发给右侧 Agent" {
            self.attach_selected(w, cx);
            return;
        }
        if self.node_action(op) {
            return;
        }
        if matches!(op, "画笔标注 (B)" | "退出画笔 (Esc)") {
            self.drawing(if self.board.drawing_active() {
                Tool::Off
            } else {
                Tool::Pen
            });
            return;
        }
        if op == "导入到素材库" {
            self.import_external();
            return;
        }
        let state = &mut self.board;
        let Some(b) = &mut state.active else { return };
        match op {
            "导出拼图 PNG…" => {
                state.collage = Default::default();
                state.panel = collage::TITLE;
                return;
            }
            "重命名" => {
                state.panel = op;
                let name = b.name.clone();
                self.edit(name, w, cx);
                return;
            }
            "删除画布" => {
                state.panel = op;
                return;
            }
            "搜索" => {
                self.pick(w, cx);
                return;
            }
            "调色盘…" | "深度贴图…" => {
                state.restore = None;
                state.transition = None;
                // Reframe only when docking would cut off the selected image.
                if state.grading != state.selected.current
                    && let Some(i) = b
                        .items
                        .iter()
                        .find(|i| Some(&i.id) == state.selected.current.as_ref())
                {
                    let size = state.region.get().size;
                    let width = (f32::from(size.width)
                        + if self.right { self.agent.width } else { 0. }
                        - studio_panel::WIDTH) as f64;
                    let height = f32::from(size.height) as f64;
                    let v = &mut state.view;
                    if i.x * v.k + v.x < 0.
                        || (i.x + i.width) * v.k + v.x > width
                        || i.y * v.k + v.y < 0.
                        || (i.y + i.height) * v.k + v.y > height
                    {
                        v.k =
                            v.k.min((width - 24.) / i.width)
                                .min((height - 24.) / i.height)
                                .clamp(MIN_ZOOM, MAX_ZOOM);
                        v.x = width / 2. - (i.x + i.width / 2.) * v.k;
                        v.y = height / 2. - (i.y + i.height / 2.) * v.k;
                        state.dirty = Some(std::time::Instant::now());
                    }
                }
                state.grading = state.selected.current.clone();
                state.depth_mode = op == "深度贴图…";
                state.ink.tool = Tool::Off;
                if state.depth_mode
                    && let Some(item) = state.current()
                {
                    if item.depth_json.is_some() {
                        let model = depth::DepthParams::for_item(item).model;
                        depth::select_model(model);
                        depth::inspect_cache(model);
                    } else {
                        let id = item.id.clone();
                        let video = item.kind == "video";
                        self.background(
                            move || Ok(depth::default_model(video)),
                            move |s, model, _| {
                                if s.board.depth_mode
                                    && s.board.grading.as_ref() == Some(&id)
                                    && let Some(item) = s.board.current_mut()
                                    && item.id == id
                                    && item.depth_json.is_none()
                                {
                                    depth::select_model(model);
                                    depth::inspect_cache(model);
                                    item.depth_json =
                                        depth::DepthParams::initial(video, model).encode();
                                    s.save_board();
                                }
                            },
                        );
                    }
                }
                return;
            }
            "便签" => {
                state.ink.tool = Tool::Off;
                state.grading = None;
                self.add_item(None);
                self.start_note(w, cx);
            }
            "重置" => {
                state.stop_focus();
                state.view = View::default();
            }
            "适应" | "聚焦选中项" => {
                state.fit_view(op == "聚焦选中项", None);
                return;
            }
            "紧密排布" => pack(&mut b.items, &HashSet::new()),
            "自动排布" => pack(&mut b.items, &state.selected.ids),
            "裁切" if state.selected.ids.len() == 1 => {
                if let Some(i) = b.items.iter_mut().find(|i| {
                    state.selected.ids.contains(&i.id)
                        && matches!(i.kind.as_str(), "image" | "video")
                }) {
                    if let Some(rect) = state.draft.take() {
                        apply_crop(i, rect)
                    } else {
                        state.draft = Some([0., 0., 1., 1.]);
                        return;
                    }
                }
            }
            "全灰" => b.global_grayscale ^= true,
            "移除" => {
                purge_items(
                    b.items
                        .iter()
                        .filter(|i| state.selected.ids.contains(&i.id)),
                    &self.library,
                );
                for id in &state.graph.selected {
                    if let Some(job) = self.ai.running.remove(id) {
                        job.cancel()
                    }
                }
                state.delete_selection();
                state.panel = "";
            }
            "编辑便签" => {
                self.start_note(w, cx);
                return;
            }
            _ => {
                let single = state.selected.ids.len() == 1 && state.graph.selected.is_empty();
                for i in b
                    .items
                    .iter_mut()
                    .filter(|i| state.selected.ids.contains(&i.id))
                {
                    match op {
                        "翻转" | "垂直翻转" | "灰度"
                            if i.kind == "image" || single && i.kind == "video" =>
                        {
                            match op {
                                "翻转" => i.flip_x ^= true,
                                "垂直翻转" => i.flip_y ^= true,
                                _ => i.grayscale ^= true,
                            }
                        }
                        "还原裁切" if matches!(i.kind.as_str(), "image" | "video") => {
                            state.draft = None;
                            trim(i)
                        }
                        _ => {}
                    }
                }
            }
        }
        self.save_board();
    }
    pub fn resolve_conflict(&mut self, policy: Option<depth::ConflictPolicy>) {
        if let Some(c) = self.board.conflicts.pop_front()
            && let Some(p) = policy
            && (!c.protected || p == depth::ConflictPolicy::Increment)
        {
            let _ = c.reply.send(p);
        }
    }
    pub(crate) fn cancel_board_panel(&mut self) {
        self.board.sheet_snapshot = None;
        self.board.panel = "";
    }
    pub fn board_modal_open(&self) -> bool {
        !self.board.conflicts.is_empty()
            || matches!(
                self.board.panel,
                collage::TITLE | collage::SHEET_TITLE | "新建画布" | "重命名" | "删除画布"
            )
    }
    pub fn board_modal(&self, cx: &Context<Self>) -> Div {
        let overlay = stack()
            .overflow_hidden()
            .min_h_0()
            .min_w_0()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000099))
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation());
        if let Some(c) = self.board.conflicts.front() {
            use depth::ConflictPolicy::*;
            let mut dialog = ui::inset()
                .w(px(420.))
                .shadow_lg()
                .gap_2()
                .child(ui::heading("文件已存在"))
                .child(c.name.clone());
            if c.protected {
                dialog = dialog.child("源素材受保护，禁止覆盖");
            } else {
                dialog = dialog.child(button(
                    "replace-export",
                    "覆盖同名文件",
                    cx,
                    |s, _, _| s.resolve_conflict(Some(Overwrite)),
                ));
            }
            return overlay.child(
                dialog.child(format!("递进预览 · {}", c.preview)).child(
                    bar()
                        .justify_end()
                        .child(button("cancel-export", "取消", cx, |s, _, _| {
                            s.resolve_conflict(None)
                        }))
                        .child(
                            button("increment-export", "自动递进命名", cx, |s, _, _| {
                                s.resolve_conflict(Some(Increment))
                            })
                            .bg(rgb(0x205678)),
                        ),
                ),
            );
        }
        let sheet = self.board.panel == collage::SHEET_TITLE;
        let collage = self.board.panel == collage::TITLE;
        let remove = self.board.panel == "删除画布";
        let create = self.board.panel == "新建画布";
        let mut box_ = ui::inset()
            .w(px(380.))
            .shadow_lg()
            .child(ui::heading(self.board.panel));
        if collage || sheet {
            box_ = box_
                .max_w_full()
                .max_h_full()
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                .overflow_hidden()
                .min_h_0()
                .min_w_0()
                .on_mouse_down_out(cx.listener(|s, _, _, cx| {
                    s.cancel_board_panel();
                    cx.stop_propagation();
                    cx.notify();
                }))
                .child(if sheet {
                    self.sheet_options(cx)
                } else {
                    self.collage_options(cx)
                });
        } else if remove {
            box_ = box_.child("将移除画布和便签，保留原素材。");
        } else {
            box_ = box_.child(Input::new(if create {
                &self.board_name
            } else {
                &self.field
            }));
        }
        overlay.child(
            box_.child(
                bar()
                    .justify_end()
                    .gap_1()
                    .child(button("cancel-board", "取消", cx, |s, _, _| {
                        s.cancel_board_panel()
                    }))
                    .when(collage, |d| {
                        d.child(
                            button("copy-collage", "复制无损原图", cx, |s, _, _| {
                                s.export_collage(true)
                            })
                            .bg(rgb(0x264b6b)),
                        )
                    })
                    .child(
                        button(
                            "save-board",
                            if sheet {
                                "导出"
                            } else if collage {
                                "保存 PNG 文件"
                            } else if remove {
                                "确认删除"
                            } else if create {
                                "创建"
                            } else {
                                "保存"
                            },
                            cx,
                            |s, _, cx| s.submit_board(cx),
                        )
                        .bg(rgb(if remove { 0x873448 } else { 0x205678 })),
                    ),
            ),
        )
    }
    pub fn submit_board(&mut self, cx: &Context<Self>) {
        if self.board.panel == collage::SHEET_TITLE {
            self.board.panel = "";
            if let Some((snapshot, _)) = self.board.sheet_snapshot.take() {
                self.export_sheet(Some(snapshot), false, self.board.sheet_pdf);
            }
            return;
        }
        if self.board.panel == collage::TITLE {
            self.export_collage(false);
            return;
        }
        if self.board.panel == "新建画布" {
            let name = self.board_name.read(cx).value().trim().to_owned();
            if name.is_empty() {
                return;
            }
            if let Some(db) = &self.db {
                match db.create_board(name) {
                    Ok(id) => {
                        self.boards();
                        self.open_board(id)
                    }
                    Err(e) => self.error(e),
                }
            }
            return;
        }
        let mut value = self.value(cx);
        if self.board.panel == "重命名" {
            value = value.trim().into();
            if value.is_empty() {
                return;
            }
        }
        let (Some(b), Some(db)) = (&mut self.board.active, &self.db) else {
            return;
        };
        match self.board.panel {
            "重命名" if !value.trim().is_empty() => {
                if let Err(e) = db.rename_board(b.id.clone(), value.clone()) {
                    self.error(e);
                    return;
                }
                b.name = value;
                self.boards();
            }
            "删除画布" => {
                if let Err(e) = db.delete_board(b.id.clone()) {
                    self.error(e);
                    return;
                }
                purge_items(b.items.iter(), &self.library);
                self.leave();
                self.boards();
            }
            _ => {}
        }
        self.board.panel = "";
    }
    fn zoom_canvas(&mut self, e: &ScrollWheelEvent, w: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        if self.marks.drag.is_some() {
            return;
        }
        let p = self.board.local(e.position);
        let delta = f32::from(e.delta.pixel_delta(px(20.)).y);
        self.board.stop_focus();
        let v = &mut self.board.view;
        v.zoom(p, v.k * (delta as f64 * 0.002).exp());
        self.reset_note_scroll(w, cx);
        self.board.dirty = Some(std::time::Instant::now());
        cx.notify();
    }
    pub fn board_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.board.sync_note_popup();
        let show_selection = self.board.sync_selection_hud(
            self.popup.is_some()
                || self.settings.is_some()
                || self.confirm.is_some()
                || self.lightbox.is_some(),
        );
        let scale = window.scale_factor();
        let state = &self.board;
        self.decoder.cache_only = state.moving() || self.agent.resizing();
        if state.grading.is_none() || state.depth_mode {
            self.decoder.clear_grade_base();
        }
        let b = state.active.as_ref().unwrap();
        let v = state.view;
        let tools = bar()
            .h(px(42.))
            .flex_shrink_0()
            .px_2()
            .bg(rgb(0x1b1b21))
            .child(
                button("board-name", b.name.clone(), cx, |s, w, cx| {
                    s.action("重命名", w, cx)
                })
                .max_w(px(180.))
                .truncate(),
            )
            .child(selection_info(state, &self.library, cx))
            .child(
                button("fit", format!("{:.0}%", v.k * 100.), cx, |s, w, cx| {
                    s.action(
                        if s.board.selected.ids.is_empty() && s.board.graph.selected.is_empty() {
                            "适应"
                        } else {
                            "聚焦选中项"
                        },
                        w,
                        cx,
                    )
                })
                .rounded_full()
                .bg(rgb(0x292932)),
            )
            .child(hud::line_toggle(state.line_mode, cx))
            .child(
                button("pick", "", cx, |s, w, cx| s.pick(w, cx))
                    .child(icon(controls::action_icon("添加素材"))),
            );
        #[cfg(windows)]
        let tools = tools.child(
            button("topmost", "", cx, |s, w, _| match pin(w, !s.pinned) {
                Ok(()) => s.pinned ^= true,
                Err(e) => s.error(e),
            })
            .child(icon(controls::action_icon("置顶")))
            .when(self.pinned, |d| d.bg(rgb(0x285579))),
        );
        let index = &self.annotation_index;
        let regions = |item: &BoardItem| {
            b.annotations
                .get(&item.id)
                .or_else(|| index.get(item.asset_id.as_ref()?))
        };
        let tools = tools.when(
            state.selected.ids.len() == 1
                && state.current().is_some_and(|i| i.kind == "image")
                && state.graph.selected.is_empty()
                && !state.workbench()
                && !state.drawing_active(),
            |d| {
                d.child(
                    annotations::tool(
                        "board-annotate",
                        "annotate",
                        "框选标注",
                        self.marks.board_item.is_some(),
                        cx,
                        |s, _, _| s.board_marks(),
                    )
                    .relative()
                    .children(annotations::corner(
                        state.current().and_then(regions).map_or(0, Vec::len),
                    )),
                )
            },
        );
        let tools = if state.draft.is_some() {
            bar()
                .h(px(42.))
                .px_2()
                .child(ui::heading("无损裁切"))
                .child(div().flex_1())
                .child(button("reset-crop", "重置裁切", cx, |s, w, cx| {
                    s.action("还原裁切", w, cx)
                }))
                .child(button("cancel-crop", "取消", cx, |s, _, _| {
                    s.board.draft = None
                }))
                .child(ui::primary(button(
                    "apply-crop",
                    "确认裁切",
                    cx,
                    |s, w, cx| s.action("裁切", w, cx),
                )))
        } else {
            tools
        };
        let mut area = div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(rgb(0x111116))
            .child(measure(state.region.clone()))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    w.focus(&s.focus);
                    let st = &s.board;
                    let pos = st.view.world(st.local(e.position));
                    let hit = st
                        .active
                        .iter()
                        .flat_map(|b| &b.items)
                        .rev()
                        .find(|i| paint::hit(i, pos, 4. / st.view.k))
                        .map(|i| i.id.clone());
                    if hit.is_none() && s.board.click_edge(pos, false, true) {
                        s.menu("连线", None, String::new(), e.position, w, cx);
                        return;
                    }
                    s.board.right = Some((e.position, hit));
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|s, e: &MouseDownEvent, _, _| {
                    s.board
                        .begin_drag(Gesture::Pan, e.position, MouseButton::Middle)
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    s.board.graph.close_menus();
                    s.finish_note();
                    w.focus(&s.focus);
                    if s.board.draft.is_some() {
                        return;
                    }
                    s.board.panel = "";
                    let st = &mut s.board;
                    st.point = st.local(e.position);
                    if st.space {
                        st.begin_drag(Gesture::Pan, e.position, MouseButton::Left);
                    } else if st.ink.tool != Tool::Off {
                        st.begin_drag(Gesture::Draw, e.position, MouseButton::Left);
                        st.draw(true);
                        cx.notify()
                    } else if e.click_count == 2 {
                        s.pick(w, cx)
                    } else {
                        let multi = e.modifiers.shift || e.modifiers.control;
                        if let Some(id) = st
                            .active
                            .as_ref()
                            .and_then(|b| {
                                b.items.iter().rev().find(|i| {
                                    paint::hit(i, st.view.world(st.point), 4. / st.view.k)
                                })
                            })
                            .map(|i| i.id.clone())
                        {
                            st.pick_member(id, e);
                            cx.notify();
                            return;
                        }
                        if st.click_edge(st.view.world(st.point), multi, false) {
                            cx.notify();
                            return;
                        }
                        if !multi {
                            st.graph.edges.clear();
                            st.graph.selected.clear();
                            st.selected = Default::default();
                            st.grading = None;
                        }
                        st.graph.edge_base = st.graph.edges.clone();
                        st.node_base = st.graph.selected.clone();
                        st.base = st.selected.ids.clone();
                        st.anchor = st.point;
                        st.begin_drag(Gesture::Marquee, e.position, MouseButton::Left);
                    }
                    cx.notify();
                }),
            )
            .on_scroll_wheel(cx.listener(Self::zoom_canvas))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                let st = &mut s.board;
                if st.drag.is_none()
                    && st.graph.wire.is_none()
                    && st.panel.is_empty()
                    && s.popup.is_none()
                {
                    st.point = st.local(e.position);
                    st.hover_ports(w, cx)
                }
            }));
        area = self.group_frames(area, cx);
        area = nodes::lines(area, state);
        for i in &b.items {
            let id = i.id.clone();
            let editing = state.editing.as_deref() == Some(&i.id);
            // Committed text was already fitted on Change. Only measure provisional IME text.
            let mut preview;
            let i = if let Some(value) = editing.then(|| self.note_input.read(cx).value())
                && value.as_ref() != i.note_text.as_str()
            {
                preview = i.clone();
                preview.note_text = value.to_string();
                notes::fit_layout(&mut preview, v.k, Some(window), cx, true);
                &preview
            } else {
                i
            };
            let chosen = state.selected.ids.contains(&id);
            let (x, y, w, h) = (
                i.x * v.k + v.x,
                i.y * v.k + v.y,
                i.width * v.k,
                i.height * v.k,
            );
            let size = state.region.get().size;
            if x + w < 0.
                || y + h < 0.
                || x > f32::from(size.width).max(1920.) as f64
                || y > f32::from(size.height).max(1080.) as f64
            {
                continue;
            }
            let focusable = matches!(i.kind.as_str(), "image" | "video");
            let is_note = i.kind == "note";
            let right = id.clone();
            if i.kind == "stroke" {
                area = area.child(paint::render(i, v, &state.strokes));
                if chosen {
                    area = area.child(
                        div()
                            .absolute()
                            .left(coord(x))
                            .top(coord(y))
                            .w(coord(w))
                            .h(coord(h))
                            .border_1()
                            .border_color(rgb(0x38bdf8)),
                    );
                }
                continue;
            }
            let mut card = div()
                .absolute()
                .left(coord(x))
                .top(coord(y))
                .w(coord(w))
                .h(coord(h))
                .overflow_hidden()
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        w.focus(&s.focus);
                        s.board.right = Some((e.position, Some(right.clone())));
                    }),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        if s.board.ink.tool != Tool::Off {
                            return;
                        }
                        cx.stop_propagation();
                        if editing {
                            return;
                        }
                        s.board.graph.close_menus();
                        s.finish_note();
                        w.focus(&s.focus);
                        s.board.panel = "";
                        if s.board.space {
                            s.board
                                .begin_drag(Gesture::Pan, e.position, MouseButton::Left);
                            return;
                        }
                        if s.board.draft.is_some() {
                            return;
                        }
                        let multi = e.modifiers.control || e.modifiers.shift;
                        s.board.pick_member(id.clone(), e);
                        if focusable && !multi && e.click_count == 2 {
                            s.board.drag = None;
                            s.board.fit_view(true, Some(&id));
                        } else if is_note && !multi && e.click_count == 2 {
                            s.board.drag = None;
                            s.start_note(w, cx);
                        }
                        cx.notify();
                    }),
                );
            let asset = external::resolve(i, &self.library);
            let mut transparent_note = false;
            if is_note {
                (card, transparent_note) = notes::card(
                    card,
                    i,
                    editing.then_some(&self.note_input),
                    &state.note_popup,
                    window,
                    v.k,
                );
            } else if let Some(a) = asset.as_ref() {
                let movie = state.movie.as_ref().filter(|m| m.item == i.id);
                let processed = depth::preview(
                    a,
                    i,
                    movie.and_then(|m| m.frame()),
                    b.global_grayscale,
                    movie.is_some_and(|m| !m.paused),
                );
                let waiting = processed.is_none()
                    && movie.is_some()
                    && i.depth_json.as_deref().is_some_and(|json| {
                        let params = depth::DepthParams::parse(Some(json));
                        params.enabled && params.view != depth::DepthViewMode::Original
                    });
                if let Some(pic) = processed {
                    card = card.child(img(pic).size_full().object_fit(ObjectFit::Fill))
                } else if !i.flip_x
                    && !i.flip_y
                    && let Some(pic) = movie
                        .filter(|m| !waiting || !m.paused)
                        .and_then(|m| m.pic())
                {
                    // Direct playback while ORT initializes. Mirrored clips use their processed poster until the first frame is ready.
                    card = card.child(img(pic).size_full().object_fit(ObjectFit::Contain))
                } else if let Some(media::Media::Picture(pic)) = self.decoder.board_effects(
                    &i.id,
                    state.grading.as_ref() == Some(&i.id) && !state.depth_mode,
                    state.grading.as_ref() == Some(&i.id) && state.grade_drag.is_some(),
                    a,
                    media::Tier::screen(w.max(h) * scale as f64),
                    media::Effects::from_item(i, b.global_grayscale),
                ) {
                    card = card.child(img(pic).size_full().object_fit(ObjectFit::Fill));
                } else {
                    card = card.child(a.name.clone());
                }
                if waiting {
                    let status = depth::status();
                    card = card.child(
                        div()
                            .absolute()
                            .top_2()
                            .left_2()
                            .max_w_full()
                            .px_2()
                            .py_1()
                            .text_xs()
                            .rounded_md()
                            .bg(rgba(0x111318cc))
                            .child(if status.text.is_empty() {
                                "正在生成深度…".to_owned()
                            } else {
                                status.text
                            }),
                    );
                }
            }
            let bare = transparent_note && !chosen && !editing;
            card = card.child(
                div()
                    .absolute()
                    .inset_0()
                    .border_1()
                    .when(external::external(i) || chosen, |d| d.border_2())
                    .border_color(rgb(if chosen || editing {
                        0x38bdf8
                    } else if external::external(i) {
                        0xf59e0b
                    } else {
                        0x303038
                    }))
                    .when(bare, |d| {
                        d.border_color(rgba(0))
                            .hover(|d| d.border_color(rgb(0x38bdf8)))
                    }),
            );
            if chosen
                && state.selected.ids.len() == 1
                && i.kind == "image"
                && w >= 90.
                && h >= 55.
                && !state.moving()
                && let Some(a) = external::resolve(i, &self.library)
            {
                let fx = media::Effects::from_item(i, b.global_grayscale);
                card = card.child(
                    generation::expand(cx, move |s| {
                        s.preview_outputs(vec![a.clone()], 0);
                        if let Some(view) = s.lightbox.as_mut() {
                            view.effects = fx.clone();
                        }
                    })
                    .top(px(12.))
                    .right(px(12.)),
                )
            }
            let (origin_x, origin_y) = (x, y);
            // Visible canvas in card-local pixels, including partially panned images.
            let clip = [
                (-x as f32).max(0.),
                (-y as f32).max(0.),
                (f32::from(size.width) - x as f32).min(w as f32),
                (f32::from(size.height) - y as f32).min(h as f32),
            ];
            let mut handles = Vec::new();
            if i.kind == "image"
                && self.marks.board_item.as_deref() != Some(&i.id)
                && !editing
                && state.draft.is_none()
                && !state.workbench()
                && !state.drawing_active()
                && let Some(rows) = regions(i)
            {
                card = card.children(annotations::passive(
                    rows,
                    i,
                    (w as f32, h as f32),
                    clip,
                    cx,
                ));
            }
            if self.marks.board_item.as_deref() == Some(&i.id) {
                card = card.child(self.marks.layer(
                    None,
                    1.,
                    (0., 0.),
                    Some(((w as f32, h as f32), clip)),
                    cx,
                ));
            } else if chosen && !editing {
                let cropping = state.draft.is_some();
                let [l, t, r, b] = state.draft.unwrap_or([0., 0., 1., 1.]);
                if cropping {
                    card = card.child(
                        div()
                            .absolute()
                            .left(coord(l * w))
                            .top(coord(t * h))
                            .w(coord((r - l) * w))
                            .h(coord((b - t) * h))
                            .border_1()
                            .border_color(rgb(0x38bdf8))
                            .bg(rgba(0x38bdf814)),
                    );
                }
                for (x, y) in RESIZE_ZONES {
                    if cropping && w.min(h) < 8. {
                        continue;
                    }
                    let zone = if cropping {
                        let handle = (w.min(h) * 0.22).clamp(3., 12.);
                        let pos = |a: f64, b: f64, k: i8, len: f64| {
                            let v = match k {
                                -1 => a,
                                1 => b,
                                _ => (a + b) / 2.,
                            };
                            coord((v * len - handle / 2.).clamp(0., (len - handle - 2.).max(0.)))
                        };
                        div()
                            .absolute()
                            .left(pos(l, r, x, w))
                            .top(pos(t, b, y, h))
                            .size(coord(handle))
                            .rounded_sm()
                            .border_1()
                            .border_color(rgb(0x111116))
                            .bg(rgb(0x7dd3fc))
                    } else {
                        let (left, top, width, height) = resize_zone(w, h, x, y);
                        div()
                            .absolute()
                            .left(coord(origin_x + left))
                            .top(coord(origin_y + top))
                            .w(coord(width))
                            .h(coord(height))
                    };
                    let handle = resize_cursor(zone, x, y).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            cx.stop_propagation();
                            w.focus(&s.focus);
                            s.board.begin_drag(
                                if s.board.space {
                                    Gesture::Pan
                                } else if cropping {
                                    Gesture::Crop(x, y)
                                } else {
                                    Gesture::Resize(x, y)
                                },
                                e.position,
                                MouseButton::Left,
                            )
                        }),
                    );
                    if cropping {
                        card = card.child(handle);
                    } else {
                        handles.push(handle);
                    }
                }
            }
            if i.kind == "video"
                && state.ink.tool == Tool::Off
                && state.draft.is_none()
                && (chosen
                    || state
                        .movie
                        .as_ref()
                        .is_some_and(|m| m.item == i.id && !m.paused))
                && let Some(a) = asset.as_ref()
            {
                card = card.child(playback::controls(i, a, state, w, cx));
            }
            if chosen
                && !state.depth_mode
                && state.grading.as_ref() == Some(&i.id)
                && state.draft.is_none()
            {
                card = grading::outline(card, i, cx);
            }
            area = area.child(card).children(handles);
        }
        area = Self::node_layer(
            window,
            area,
            scale,
            state,
            &self.ai,
            &self.bars,
            &self.library,
            &mut self.decoder,
            cx,
        );
        area = paint::overlay(area, state, cx);
        if state.moving() {
            let v = state.view;
            for (axis, g) in state.guides.iter().enumerate() {
                if let Some(g) = g {
                    let line = div().absolute().bg(rgb(0x5ae0ff));
                    area = area.child(if axis == 0 {
                        line.left(coord(g.at * v.k + v.x))
                            .top_0()
                            .h_full()
                            .w(px(1.))
                    } else {
                        line.top(coord(g.at * v.k + v.y))
                            .left_0()
                            .w_full()
                            .h(px(1.))
                    });
                }
            }
        }
        if show_selection {
            area = hud::selection(area, state, cx);
        } else if let Some(item) = state.note_hud() {
            area = notes::toolbar(area, item, state, cx)
        }
        if matches!(state.drag, Some((Gesture::Marquee, _))) {
            let (x, y) = state.anchor;
            let (u, v) = state.point;
            area = area.child(
                div()
                    .absolute()
                    .left(coord(x.min(u)))
                    .top(coord(y.min(v)))
                    .w(coord((x - u).abs()))
                    .h(coord((y - v).abs()))
                    .bg(rgba(0x38bdf826))
                    .border_1()
                    .border_color(rgb(0x38bdf8)),
            );
        }
        let mut panel = stack().flex_1().min_w_0().child(tools);

        if state.panel == "搜索" {
            let size = state.region.get().size;
            let width = f32::from(size.width).clamp(240., 370.);
            let height = f32::from(size.height).clamp(160., 470.);
            let opened = state.category_open;
            let mut picker = bar()
                .relative()
                .child(div().flex_1().min_w_0().child(Input::new(&self.field)))
                .child(
                    button("picker-category", "", cx, move |s, _, _| {
                        s.board.category_open = !opened
                    })
                    .max_w(px(122.))
                    .bg(rgb(0x30333e))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(state.category.trim_start_matches("folder:").to_string()),
                    )
                    .child("▾"),
                );
            if opened {
                let mut tabs = stack()
                    .id("pick-types")
                    .size_full()
                    .child(ui::heading("类型"));
                let categories = ["推荐", "图片", "视频", "文档/3D", "全部"]
                    .into_iter()
                    .map(|s| (s.to_string(), s.to_string()))
                    .chain(
                        self.paths()
                            .into_iter()
                            .skip(1)
                            .map(|(p, _)| (format!("folder:{p}"), p)),
                    );
                for (n, (key, label)) in categories.enumerate() {
                    if n == 5 {
                        tabs = tabs.child(ui::heading("文件夹"))
                    }
                    let active = state.category == key;
                    tabs = tabs.child(
                        button(("pick-tab", n), "", cx, move |s, _, _| {
                            s.bars.picker = Default::default();
                            s.board.category_open = false;
                            s.board.category = key.clone()
                        })
                        .child(div().flex_1().truncate().child(label))
                        .text_xs()
                        .when(active, |v| v.bg(rgb(0x285070))),
                    );
                }
                picker = picker.child(ui::floating_list(
                    218.,
                    (height - 58.).min(248.),
                    &self.bars.categories,
                    tabs,
                    cx,
                    |s| s.board.category_open = false,
                ));
            }
            let q = self.value(cx).to_lowercase();
            let (forced, term) = picker_query(&q);
            let mut hits: Vec<_> = self
                .library
                .assets
                .iter()
                .enumerate()
                .filter_map(|(i, a)| {
                    let rank =
                        picker_rank(&state.category, forced, &a.file_type, &a.relative_path)?;
                    self.library.index[i].matches(term).then_some((rank, i))
                })
                .collect();
            hits.sort_unstable();
            let mut edit = stack()
                .overflow_hidden()
                .min_w_0()
                .min_h_0()
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                .absolute()
                .w(px(width))
                .h(px(height))
                .left(coord(
                    state
                        .point
                        .0
                        .min(f32::from(size.width - px(width)) as f64)
                        .max(0.),
                ))
                .top(coord(
                    state
                        .point
                        .1
                        .min(f32::from(size.height - px(height)) as f64)
                        .max(0.),
                ))
                .bg(rgb(0x202028))
                .gap_2()
                .border_1()
                .border_color(rgba(0xffffff1a))
                .shadow_lg()
                .rounded_lg()
                .p_3()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(picker);
            if hits.is_empty() {
                edit = edit.child(ui::heading("没有匹配的素材"))
            } else {
                edit = edit.child(ui::overlay(
                    ui::fill(),
                    &self.bars.picker,
                    uniform_list(
                        SharedString::from(format!("picker:{}:{q}", state.category)),
                        hits.len(),
                        cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                            range
                                .map(|r| {
                                    let n = hits[r].1;
                                    let asset = s.library.assets[n].clone();
                                    let add = asset.clone();
                                    if asset.file_type == "image" {
                                        let d =
                                            ui::button_base(("hit", n), "", cx, move |s, _, _| {
                                                s.add_item(Some(&add));
                                                s.save_board()
                                            });
                                        return mentions::picker_row(
                                            d,
                                            &asset,
                                            s.decoder.get(&asset, false),
                                        );
                                    }
                                    let thumb =
                                        div().w(px(48.)).h(px(36.)).rounded_md().overflow_hidden();
                                    let thumb = if let Some(media::Media::Picture(pic)) =
                                        s.decoder.get(&asset, false)
                                    {
                                        thumb.child(
                                            img(pic).size_full().object_fit(ObjectFit::Contain),
                                        )
                                    } else {
                                        thumb.child(icon(match asset.file_type.as_str() {
                                            "video" => "video",
                                            "image" => "image",
                                            "audio" => "audio",
                                            "model3d" => "model3d",
                                            _ => "doc",
                                        }))
                                    };
                                    button(("hit", n), "", cx, move |s, _, _| {
                                        s.add_item(Some(&add));
                                        s.save_board()
                                    })
                                    .h(px(52.))
                                    .w_full()
                                    .child(thumb)
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child(asset.name.clone()),
                                    )
                                    .child(div().text_xs().child(asset.format.clone()))
                                })
                                .collect::<Vec<_>>()
                        }),
                    )
                    .track_scroll(self.bars.picker.clone())
                    .size_full(),
                ));
            }
            area = area.child(edit);
        }
        if let Some(target) = &state.canvas_pick {
            area = area.child(self.pick_layer(target, window, cx));
        }
        let mut row = div().flex().flex_1().min_h_0().min_w_0().child(area);
        if let Some(i) = state.current().filter(|_| state.workbench()) {
            if state.depth_mode {
                row = row.child(depth_panel::panel(
                    &self.bars.depth,
                    i,
                    state.numeric.as_ref(),
                    state.movie.as_ref().filter(|m| m.item == i.id),
                    cx,
                ))
            } else {
                row = row.child(grading::panel(
                    &self.bars.grade,
                    i,
                    state.numeric.as_ref(),
                    cx,
                ))
            }
        }
        panel = panel.child(row);
        panel
    }
    // Let the drag commit its own undo snapshot before applying AI output.
    pub(crate) fn apply_when_idle(&mut self, task: Completion, cx: &mut Context<Self>) {
        if self.board.drag.is_some() {
            self.board.after_drag.push(task)
        } else {
            task(self, cx)
        }
    }
    pub(crate) fn capture_board_motion(
        &mut self,
        e: &MouseMoveEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.agent.resizing() {
            cx.stop_propagation();
            self.resize_agent(e, w, cx);
            return;
        }
        let st = &mut self.board;
        if st.active.is_none()
            || (st.drag.is_none() && st.graph.wire.is_none() && st.right.is_none())
        {
            return;
        }
        st.point = st.local(e.position);
        if st.graph.wire.is_some() {
            if e.pressed_button.is_none() {
                st.graph.close_menus();
                cx.notify()
            } else {
                st.hover_ports(w, cx)
            }
            return;
        }
        if let Some((start, _)) = &st.right {
            let d = e.position - *start;
            if e.pressed_button == Some(MouseButton::Right)
                && f32::from(d.x).hypot(f32::from(d.y)) > 4.
            {
                st.begin_drag(Gesture::Pan, *start, MouseButton::Right);
                st.right = None
            } else if e.pressed_button.is_none() {
                st.right = None
            }
        }
        if let Some((mode, last)) = st.drag {
            if e.pressed_button.is_none() {
                self.end_drag();
                cx.notify();
                return;
            }
            if !st.advance_drag(e.position) {
                return;
            }
            let delta = e.position - last;
            st.drag = Some((mode, e.position));
            let (x, y) = (f32::from(delta.x) as f64, f32::from(delta.y) as f64);
            if x != 0. || y != 0. {
                st.collapse = None;
            }
            if matches!(mode, Gesture::Node | Gesture::Move) {
                st.guided_move(x, y, e.modifiers.alt)
            } else if mode == Gesture::Draw {
                st.draw(false)
            } else if mode == Gesture::Marquee {
                st.marquee();
            } else if mode == Gesture::Pan {
                st.stop_focus();
                st.view.x += x;
                st.view.y += y;
            } else if let Gesture::Resize(x, y) = mode {
                st.resize_to(st.view.world(st.local(e.position)), x, y);
                if let Some(b) = &mut st.active {
                    for item in b
                        .items
                        .iter_mut()
                        .filter(|i| st.resize_rects.contains_key(&i.id))
                    {
                        if item.kind == "note" {
                            let requested = item.height;
                            notes::fit(item, st.view.k, Some(w), cx);
                            if y != 0 {
                                item.height = item.height.max(requested);
                            }
                        }
                    }
                }
            } else if let Some(b) = &mut st.active {
                for i in b
                    .items
                    .iter_mut()
                    .filter(|i| st.selected.ids.contains(&i.id))
                {
                    let (dx, dy) = (x / st.view.k, y / st.view.k);
                    if i.kind == "stroke" {
                        continue;
                    }
                    if let Gesture::Crop(x, y) = mode {
                        if let Some([l, t, r, b]) = &mut st.draft {
                            if x < 0 {
                                *l = (*l + dx / i.width).clamp(0., *r - 0.02)
                            } else if x > 0 {
                                *r = (*r + dx / i.width).clamp(*l + 0.02, 1.)
                            }
                            if y < 0 {
                                *t = (*t + dy / i.height).clamp(0., *b - 0.02)
                            } else if y > 0 {
                                *b = (*b + dy / i.height).clamp(*t + 0.02, 1.)
                            }
                        }
                    } else {
                        i.x += dx;
                        i.y += dy;
                    }
                }
            }
            st.schedule_frame(w, cx);
        }
    }
    pub(crate) fn capture_board_release(
        &mut self,
        e: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.agent.resizing() && e.button == MouseButton::Left {
            cx.stop_propagation();
            self.agent.end_resize();
            cx.notify();
            return;
        }
        if self.board.active.is_none() {
            return;
        }
        if self.board.graph.wire.is_some() && e.button == MouseButton::Left {
            self.finish_wire(e.position);
        } else if self.board.drag.is_some() && self.board.drag_button == Some(e.button) {
            self.end_drag();
        } else {
            return;
        }
        cx.stop_propagation();
        cx.notify()
    }
    pub fn end_drag(&mut self) {
        if let Some((node, id)) = self.board.collapse.take() {
            if node {
                self.board.selected = Default::default();
                self.board.graph.selected = HashSet::from([id]);
            } else {
                self.board.graph.selected.clear();
                self.board.selected.select(id, false)
            }
        }
        self.board.scrub = None;
        if self.board.grade_drag.take().is_some() || self.board.depth_drag.take().is_some() {
            self.save_board()
        }
        if let Some(mode) = self.board.take_commit() {
            if mode == Gesture::Draw {
                self.board.commit_ink()
            }
            if mode == Gesture::Pan {
                self.board.dirty = Some(std::time::Instant::now());
            } else {
                self.save_board()
            }
        }
        if self.board.pending_save {
            self.save_board()
        }
        for task in self.board.after_drag.drain(..) {
            let _ = self.done.send(task);
        }
    }
}
#[core::prelude::v1::test]
fn click_and_drag_commit_policy() {
    let origin = point(px(100.), px(25.));
    let mut state = CanvasState::default();
    for gesture in [
        Gesture::Node,
        Gesture::Move,
        Gesture::Resize(1, 1),
        Gesture::Pan,
    ] {
        state.begin_drag(gesture, origin, MouseButton::Left);
        for offset in [0., 1., 2., 3.] {
            assert!(!state.advance_drag(point(px(100. + offset), px(25.))))
        }
        assert!(!state.moving());
        assert!(state.take_commit().is_none());
        state.begin_drag(gesture, origin, MouseButton::Left);
        assert!(state.advance_drag(point(px(98.), px(22.))));
        assert!(state.moving());
        assert!(state.advance_drag(origin));
        assert!(state.take_commit() == Some(gesture));
        assert!(!state.moving());
        assert!(state.take_commit().is_none())
    }
    state.begin_drag(Gesture::Draw, origin, MouseButton::Left);
    assert!(matches!(state.take_commit(), Some(Gesture::Draw)));
}
#[core::prelude::v1::test]
fn viewport() {
    let mut v = View::default();
    v.zoom((80., 50.), 100.);
    assert_eq!(v.world((80., 50.)), (80., 50.));
    assert_eq!(v.k, 32.);
    assert!(v.k * 220. > 4096.);
    v.zoom((80., 50.), 0.);
    assert_eq!(v.k, 0.05);
}
#[core::prelude::v1::test]
fn invalid_crop() {
    assert_eq!(crop("{}"), [0., 0., 1., 1.]);
}

#[core::prelude::v1::test]
fn crop_roundtrip() {
    let mut item = BoardItem {
        id: "x".into(),
        kind: "image".into(),
        asset_id: None,
        x: 10.,
        y: 20.,
        width: 200.,
        height: 120.,
        z_index: 0,
        flip_x: true,
        flip_y: true,
        grayscale: false,
        crop_json: None,
        depth_json: None,
        grade_json: None,
        note_text: String::new(),
    };
    let before = item.clone();
    apply_crop(&mut item, [0.125, 0.125, 0.875, 0.625]);
    assert_eq!(
        crop(item.crop_json.as_deref().unwrap()),
        [0.125, 0.375, 0.75, 0.5]
    );
    trim(&mut item);
    assert_eq!(item.y, before.y);
    assert!((item.x - before.x).abs() < 1e-8);
    assert_eq!(item.width, before.width);
    assert_eq!(item.height, before.height);
    for (x, y) in RESIZE_ZONES {
        let mut target = before.clone();
        let anchor = |i: &BoardItem| {
            (
                i.x + i.width * (1. - x as f64) / 2.,
                i.y + i.height * (1. - y as f64) / 2.,
            )
        };
        resize(&mut target, 40., -10., x, y);
        assert!((target.width / target.height - 200. / 120.).abs() < 1e-8);
        let (a, b) = anchor(&target);
        let (u, v) = anchor(&before);
        assert!((a - u).abs() < 1e-8 && (b - v).abs() < 1e-8);
        if x == 0 {
            assert!((target.height - (120. - 10. * y as f64)).abs() < 1e-8);
        }
        if y == 0 {
            assert!((target.width - (200. + 40. * x as f64)).abs() < 1e-8);
        }
    }
    item.kind = "note".into();
    resize(&mut item, 40., 30., -1, 0);
    assert_eq!(
        (item.x, item.y, item.width, item.height),
        (50., 20., 160., 120.)
    );
    resize(&mut item, 60., 30., 0, 1);
    assert_eq!((item.width, item.height), (160., 150.));
}

#[core::prelude::v1::test]
fn border_hit_zones_leave_center_free() {
    for (w, h) in [(200., 120.), (8., 10.), (3.2, 3.2)] {
        for (x, y) in RESIZE_ZONES {
            let (l, t, a, b) = resize_zone(w, h, x, y);
            assert!(a > 0. && b > 0.);
            if x != 0 {
                let edge = if x < 0 { 0. } else { w };
                assert!(l < edge && l + a > edge);
            }
            if y != 0 {
                let edge = if y < 0 { 0. } else { h };
                assert!(t < edge && t + b > edge);
            }
            assert!(l > w / 2. || l + a < w / 2. || t > h / 2. || t + b < h / 2.);
        }
    }
    assert_eq!(resize_zone(200., 120., 1, 1), (190., 110., 14., 14.));
    assert_eq!(resize_zone(200., 120., 0, -1), (10., -4., 180., 10.));
}

#[core::prelude::v1::test]
fn marquee_in_world_space_preserves_additive_selection() {
    let item = |id: &str, x: f64, kind: &str| BoardItem {
        id: id.into(),
        kind: kind.into(),
        asset_id: None,
        x,
        y: 10.,
        width: 20.,
        height: 20.,
        z_index: 0,
        flip_x: false,
        flip_y: false,
        grayscale: false,
        crop_json: None,
        depth_json: None,
        grade_json: None,
        note_text: String::new(),
    };
    let mut state = CanvasState {
        active: Some(Board {
            nodes: vec![],
            edges: vec![],
            groups: vec![],
            recipes: vec![],
            annotations: Default::default(),
            defaults: Default::default(),
            id: "a".into(),
            name: "demo".into(),
            viewport_json: String::new(),
            global_grayscale: false,
            items: vec![
                item("p", 10., "image"),
                item("n", 60., "note"),
                item("other", 200., "note"),
            ],
        }),
        view: View {
            x: 5.,
            y: 5.,
            k: 2.,
        },
        anchor: (135., 55.),
        point: (45., 45.),
        ..Default::default()
    };
    state.marquee();
    assert_eq!(state.selected.ids, HashSet::from(["p".into(), "n".into()]));
    state.focus_item("p");
    assert_eq!(state.selected.ids.len(), 2);
    state.base = state.selected.ids.clone();
    state.anchor = (400., 10.);
    state.point = (430., 40.);
    state.marquee();
    assert_eq!(state.selected.ids.len(), 3);
    state.base.clear();
    state.marquee();
    assert_eq!(state.selected.current.as_deref(), Some("other"));
}

fn picker_query(q: &str) -> (bool, &str) {
    let q = q.trim();
    match q.strip_prefix('@') {
        Some(term) => (true, term.trim_start()),
        None => (false, q),
    }
}
fn picker_rank(category: &str, forced: bool, kind: &str, path: &str) -> Option<u8> {
    if forced || category == "全部" {
        return Some(0);
    }
    match category {
        "推荐" => match kind {
            "image" => Some(0),
            "video" => Some(1),
            _ => None,
        },
        "图片" => (kind == "image").then_some(0),
        "视频" => (kind == "video").then_some(0),
        "文档/3D" => matches!(kind, "doc" | "model3d").then_some(0),
        _ => std::path::Path::new(path)
            .starts_with(category.strip_prefix("folder:")?)
            .then_some(0),
    }
}
#[core::prelude::v1::test]
fn picker_priority() {
    let kinds = [
        "video", "audio", "image", "doc", "model3d", "project", "image",
    ];
    let hits = |q: &str| {
        let (force, term) = picker_query(q);
        let mut rows: Vec<_> = kinds
            .iter()
            .enumerate()
            .filter_map(|(i, k)| {
                let rank = picker_rank("推荐", force, k, "")?;
                k.contains(term).then_some((rank, i))
            })
            .collect();
        rows.sort_unstable();
        rows.into_iter().map(|(_, n)| n).collect::<Vec<_>>()
    };
    assert_eq!(hits(""), [2, 6, 0]);
    assert_eq!(hits("@"), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(hits("@audio"), [1]);
    assert_eq!(picker_rank("folder:A", false, "doc", "A/b.txt"), Some(0));
}

#[cfg(test)]
fn photo_state() -> CanvasState {
    let photo:BoardItem=serde_json::from_value(json!({"id":"p","kind":"image","x":40,"y":-13,"width":220,"height":123.75,"z_index":0,"flip_x":false,"grayscale":false,"note_text":""})).unwrap();
    let mut other = photo.clone();
    other.id = "other".into();
    other.x = 10000.;
    CanvasState {
        active: Some(Board {
            nodes: vec![],
            edges: vec![],
            groups: vec![],
            recipes: vec![],
            annotations: Default::default(),
            defaults: Default::default(),
            id: "b".into(),
            name: "".into(),
            viewport_json: String::new(),
            global_grayscale: false,
            items: vec![photo, other],
        }),
        ..Default::default()
    }
}
#[core::prelude::v1::test]
fn note_hud_viewport() {
    use note_hud::Menu::*;
    let mut st = photo_state();
    let item = &mut st.active.as_mut().unwrap().items[0];
    item.kind = "note".into();
    (item.x, item.y, item.width, item.height) = (20., 10., 40., 30.);
    st.selected.select("p".into(), false);
    st.region
        .set(Bounds::new(Point::default(), size(px(200.), px(100.))));
    assert!(st.note_hud().is_some());

    for (x, y, menu) in [
        (-60., 0., TextColor),
        (180., 0., Font),
        (0., -40., Size),
        (0., 90., BgColor),
    ] {
        st.note_popup.toggle("p", menu);
        st.note_popup.hover("p", menu, 3, true);
        st.sync_note_popup();
        assert_eq!(st.note_popup.popup("p").unwrap().hover, Some(3));
        st.view = View { x, y, k: 1. };
        st.sync_note_popup();
        assert!(st.note_hud().is_none());
        assert!(st.note_popup.popup("p").is_none());
        assert_eq!(st.note_popup.preview("p", 1, 2), (1, 2));

        st.view = View::default();
        st.sync_note_popup();
        assert!(st.note_hud().is_some());
        assert!(st.note_popup.popup("p").is_none());
    }

    st.view = View {
        x: -119.,
        y: -79.,
        k: 2.,
    };
    assert!(st.note_hud().is_some()); // Only one pixel remains on each axis.
    st.view.k = 0.5;
    assert!(st.note_hud().is_none());
    let item = st.current().unwrap();
    assert!(in_viewport(item, st.view, (0., 100.)));
    assert!(in_viewport(item, st.view, (200., -1.)));
}
#[core::prelude::v1::test]
fn note_hud_selection() {
    let mut st = photo_state();
    st.active.as_mut().unwrap().items[0].kind = "note".into();
    st.selected.select("p".into(), false);
    st.note_popup.toggle("p", note_hud::Menu::Font);
    st.sync_note_popup();
    assert!(st.note_hud().is_some() && st.note_popup.popup("p").is_some());
    st.selected.ids.insert("other".into());
    st.sync_note_popup();
    assert!(st.note_hud().is_none() && st.note_popup.popup("p").is_none());
    st.active.as_mut().unwrap().items[1].kind = "note".into();
    assert!(st.note_hud().is_none());
    st.selected.ids.remove("other");
    st.graph.selected.insert("node".into());
    assert!(st.note_hud().is_none());
    st.graph.selected.clear();
    st.panel = "便签";
    assert!(st.note_hud().is_none());
    st.panel = "";
    st.selected.ids.clear();
    assert!(st.note_hud().is_none());
}
#[core::prelude::v1::test]
fn note_insert_position_and_layer() {
    let mut st = photo_state();
    let b = st.active.as_mut().unwrap();
    b.items[0].z_index = 17;
    b.items[1].y = -40.;
    let cursor = (11., 22.);
    for (ids, expected, z) in [
        (HashSet::from(["p".into()]), (40., -13.), 18),
        (HashSet::from(["p".into(), "other".into()]), (40., -40.), 19),
        (HashSet::new(), cursor, 20),
    ] {
        let id = insert_item(b, &ids, &HashSet::new(), cursor, None);
        let i = b.items.last().unwrap();
        assert_eq!(i.id, id);
        assert_eq!((i.x, i.y), expected);
        assert_eq!(i.z_index, z);
        assert_eq!((i.width, i.height), notes::EMPTY_SIZE);
        assert_eq!(i.crop_json.as_deref(), Some(notes::default_json().as_str()));
    }
}
#[core::prelude::v1::test]
fn resize_returns_from_minimum_at_every_zoom() {
    for k in [0.2, 0.25, 1., 4., 8.] {
        for (x, y) in RESIZE_ZONES {
            for kind in ["image", "note"] {
                let mut st = photo_state();
                st.view = View { x: 33., y: -42., k };
                st.active.as_mut().unwrap().items[0].kind = kind.into();
                st.selected.select("p".into(), false);
                let original = st.current().unwrap().clone();
                let (u, v) = (x as f64, y as f64);
                let handle = |i: &BoardItem| {
                    (
                        i.x + i.width * (1. + u) / 2.,
                        i.y + i.height * (1. + v) / 2.,
                    )
                };
                let (a, b) = handle(&original);
                let start = point(coord(a * k + 33.), coord(b * k - 42.));
                st.begin_drag(Gesture::Resize(x, y), start, MouseButton::Left);
                let (sx, sy) = st.local(start);
                st.resize_to(
                    st.view.world((sx - u * 1000. * k, sy - v * 1000. * k)),
                    x,
                    y,
                );
                let i = st.current().unwrap();
                assert!((i.width.min(i.height) - 16.).abs() < 1e-7);
                let (dx, dy) = (
                    u * original.width * 0.25 * k,
                    v * original.height * 0.25 * k,
                );
                st.resize_to(st.view.world((sx + dx, sy + dy)), x, y);
                let (r, t) = handle(st.current().unwrap());
                assert!(((r - a) * k - dx).abs() < 1e-6 && ((t - b) * k - dy).abs() < 1e-6);
            }
        }
    }
}
#[core::prelude::v1::test]
fn focus_and_restore() {
    let mut st = photo_state();
    st.region.set(Bounds::new(
        point(px(0.), px(0.)),
        size(px(2560.), px(1440.)),
    ));
    st.selected.select("p".into(), false);
    let original = st.view;
    st.fit_view(true, None);
    let fit = st.transition.unwrap().1;
    assert!((fit.k * 220. - 2304.).abs() < 1e-6);
    assert!((fit.x + 150. * fit.k - 1280.).abs() < 1e-6);
    assert!((fit.y + 48.875 * fit.k - 720.).abs() < 1e-6);
    st.fit_view(true, Some("p"));
    st.view = st.transition.unwrap().1;
    assert_eq!(st.view, fit);
    st.fit_view(true, Some("p"));
    assert_eq!(st.transition.unwrap().1, original);
}

impl CanvasState {
    pub(crate) fn prune_strokes(&self, w: &mut Window) {
        self.strokes.borrow_mut().retain(|_, entry| {
            if std::mem::take(&mut entry.visible) {
                return true;
            }
            let _ = w.drop_image(entry.image.clone());
            false
        });
    }
}

impl CanvasState {
    fn pick_item(&mut self, id: String, multi: bool, p: Point<Pixels>) {
        self.collapse = None;
        if multi {
            self.selected.select(id.clone(), true);
            if !self.selected.ids.contains(&id) {
                return;
            }
        } else {
            if self.selected.ids.contains(&id) {
                self.collapse = Some((false, id.clone()))
            } else {
                self.graph.selected.clear()
            }
            self.focus_item(&id)
        }
        self.begin_drag(Gesture::Move, p, MouseButton::Left)
    }
    fn schedule_frame(&mut self, w: &Window, cx: &Context<Studio>) {
        if self.frame_pending {
            return;
        }
        self.frame_pending = true;
        let view = cx.weak_entity();
        w.on_next_frame(move |w, cx| {
            let _ = view.update(cx, |s, cx| {
                let st = &mut s.board;
                st.frame_pending = false;
                if st.drag.is_none() && st.animate_ports(w) {
                    st.schedule_frame(w, cx)
                }
                cx.notify()
            });
        });
    }
}
fn media_info(i: &BoardItem, a: &Asset) -> (bool, String, String, String) {
    (
        external::external(i),
        a.name.clone(),
        a.width
            .zip(a.height)
            .filter(|(w, h)| *w > 0 && *h > 0)
            .map(|(w, h)| format!("{w} × {h}"))
            .unwrap_or_default(),
        a.format.to_uppercase(),
    )
}
fn selection_info(st: &CanvasState, lib: &Library, cx: &Context<Studio>) -> Div {
    let mut row = bar()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .gap_2()
        .text_xs()
        .text_color(rgb(0xa1a1aa));
    let count = st.selected.ids.len() + st.graph.selected.len();
    if count > 1 {
        let pending = st
            .active
            .iter()
            .flat_map(|b| &b.items)
            .filter(|i| st.selected.ids.contains(&i.id) && external::external(i))
            .count();
        row = row.child(format!("已选 {count} 项"));
        if pending > 0 {
            row = row.child(
                div()
                    .text_color(rgb(0xfbbf24))
                    .child(format!("含 {pending} 项尚未入库")),
            )
        }
    } else if let Some(i) = st.current()
        && let Some(a) = external::resolve(i, lib)
    {
        let (pending, name, size, format) = media_info(i, &a);
        if pending {
            row = row.child(
                button("import-selection", "尚未入库", cx, |s, _, _| {
                    s.import_external()
                })
                .rounded_full()
                .h(px(23.))
                .bg(rgb(0x49351c))
                .text_color(rgb(0xffcb75)),
            )
        }
        row = row
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(0xd4d4d8))
                    .child(name),
            )
            .child(div().flex_shrink_0().child(size))
            .child(format);
    }
    row
}

#[derive(Clone, Copy)]
struct Guide {
    at: f64,
    offset: f64,
}
impl CanvasState {
    fn guided_move(&mut self, x: f64, y: f64, alt: bool) {
        let Some(b) = &self.active else { return };
        let k = self.view.k;
        // Remove the previous correction so small pointer deltas accumulate through the snap.
        let mut delta = [x / k, y / k];
        for (d, g) in delta.iter_mut().zip(self.guides) {
            *d -= g.map_or(0., |g| g.offset);
        }
        let rects = b
            .items
            .iter()
            .filter(|i| i.kind != "stroke")
            .map(|i| {
                (
                    self.selected.ids.contains(&i.id),
                    [i.x, i.y, i.x + i.width, i.y + i.height],
                )
            })
            .chain(b.nodes.iter().map(|n| {
                (
                    self.graph.selected.contains(&n.id),
                    [n.x, n.y, n.x + n.w, n.y + n.h],
                )
            }));
        self.guides = [None; 2];
        if !alt
            && let Some(selection) = rects.clone().filter(|r| r.0).map(|r| r.1).reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            })
        {
            for (_, target) in rects.filter(|r| !r.0) {
                for axis in 0..2 {
                    let anchors = |a: [f64; 4]| [a[axis], a[axis + 2]];
                    for origin in anchors(selection) {
                        for at in anchors(target) {
                            let offset = at - (origin + delta[axis]);
                            if offset.abs() <= 6. / k
                                && self.guides[axis].is_none_or(|g| offset.abs() < g.offset.abs())
                            {
                                self.guides[axis] = Some(Guide { at, offset });
                            }
                        }
                    }
                }
            }
        }
        for (d, g) in delta.iter_mut().zip(self.guides) {
            *d += g.map_or(0., |g| g.offset);
        }
        self.move_node(delta[0] * k, delta[1] * k);
    }
}

// Stable sorting keeps equal-z layers in their original painting order.
fn raise_selection(items: &mut [BoardItem], ids: &HashSet<String>) {
    if ids.is_empty() {
        return;
    }
    let selected = |i: &BoardItem| ids.contains(&i.id);
    let Some(base) = items
        .iter()
        .filter(|i| !selected(i))
        .map(|i| i.z_index)
        .max()
    else {
        return;
    };
    if items
        .iter()
        .filter(|i| selected(i))
        .all(|i| i.z_index > base)
    {
        return;
    }
    items.sort_by_key(|i| (selected(i), i.z_index));
    if base.checked_add(ids.len() as i64).is_none() {
        for (j, i) in items.iter_mut().enumerate() {
            i.z_index = j as i64;
        }
    } else {
        for (j, i) in items.iter_mut().filter(|i| selected(i)).enumerate() {
            i.z_index = base + 1 + j as i64;
        }
    }
}

use super::*;
use folio_core::db::annotations::Annotation;
use std::time::Instant;
use viewer::Pair;

fn contraction(seconds: f32) -> f32 {
    0.5 - 0.5 * (std::f32::consts::TAU * (seconds % 0.76) / 0.76).cos()
}

pub fn badge(count: usize) -> Option<Div> {
    (count > 0).then(|| {
        bar()
            .min_w(px(17.))
            .h(px(17.))
            .px_1()
            .flex_shrink_0()
            .justify_center()
            .rounded_full()
            .bg(rgb(0x087bf5))
            .text_color(rgb(0xffffff))
            .text_size(px(11.))
            .font_weight(FontWeight::BOLD)
            .child(count.to_string())
    })
}

pub fn corner(count: usize) -> Option<Div> {
    badge(count).map(|b| b.absolute().top(px(-3.)).right(px(-3.)))
}

type Rect = [f32; 4];

#[derive(Clone, Copy)]
pub(crate) struct Mapping {
    crop: Rect,
    turns: u8,
    flip_x: bool,
    flip_y: bool,
}

impl Mapping {
    pub(crate) fn from(fx: &media::Effects) -> Self {
        let [x, y, w, h] = fx
            .crop
            .as_deref()
            .map(board::crop)
            .unwrap_or([0., 0., 1., 1.])
            .map(|v| v as f32);
        Self {
            crop: [x, y, w, h],
            turns: fx.turns,
            flip_x: fx.flip_x,
            flip_y: fx.flip_y,
        }
    }
    fn mirror(self, (x, y): Pair) -> Pair {
        (
            if self.flip_x { 1. - x } else { x },
            if self.flip_y { 1. - y } else { y },
        )
    }
    fn to_image(self, point: Pair) -> Pair {
        let (mut x, mut y) = self.mirror(point);
        for _ in 0..self.turns {
            (x, y) = (y, 1. - x)
        }
        let [l, t, w, h] = self.crop;
        ((l + x * w).clamp(0., 1.), (t + y * h).clamp(0., 1.))
    }
    fn to_view(self, (x, y): Pair) -> Pair {
        let [l, t, w, h] = self.crop;
        let (mut x, mut y) = ((x - l) / w, (y - t) / h);
        for _ in 0..self.turns {
            (x, y) = (1. - y, x)
        }
        self.mirror((x, y))
    }
    pub(crate) fn visible(self, [l, t, r, b]: Rect) -> Option<Rect> {
        let [x, y, u, v] =
            ordered(self.to_view((l, t)), self.to_view((r, b))).map(|v| v.clamp(0., 1.));
        (x < u && y < v).then_some([x, y, u, v])
    }
}
fn ordered((x, y): Pair, (u, v): Pair) -> Rect {
    [x.min(u), y.min(v), x.max(u), y.max(v)]
}

#[derive(Clone, Copy)]
struct Frame {
    origin: Pair,
    size: Pair,
}
impl Frame {
    fn contain((w, h): Pair, (a, b): (u32, u32), zoom: f32, pan: Pair) -> Self {
        let scale = zoom * (w / a.max(1) as f32).min(h / b.max(1) as f32);
        let (x, y) = (scale * a as f32, scale * b as f32);
        Self {
            origin: ((w - x) * 0.5 + pan.0, (h - y) * 0.5 + pan.1),
            size: (x, y),
        }
    }
    fn at(self, (x, y): Pair) -> Pair {
        (
            (x - self.origin.0) / self.size.0,
            (y - self.origin.1) / self.size.1,
        )
    }
}

#[derive(Clone, Copy)]
struct Adjustment {
    id: i64,
    direction: (i8, i8),
    original: Rect,
}

impl Adjustment {
    fn bounds(self, map: Mapping, size: Pair, (a, b): (Pair, Pair)) -> Rect {
        if a == b {
            return self.original;
        }
        let [l, t, r, d] = self.original;
        let [x, y, u, v] = ordered(map.to_view((l, t)), map.to_view((r, d)));
        // Use the full rectangle so clipping at a crop edge never discards hidden pixels.
        let axis = |lo: f32, hi: f32, delta: f32, dir: i8, pixels: f32| {
            let min = (8. / pixels).clamp(0.01, 1.);
            match dir {
                -1 => (
                    (lo.max(0.) + delta).clamp(0., (hi.min(1.) - min).max(0.)),
                    hi,
                ),
                1 => (
                    lo,
                    (hi.min(1.) + delta).clamp((lo.max(0.) + min).min(1.), 1.),
                ),
                _ if self.direction == (0, 0) => {
                    let shift = delta.clamp((-lo).min(0.), (1. - hi).max(0.));
                    (lo + shift, hi + shift)
                }
                _ => (lo, hi),
            }
        };
        let (x, u) = axis(x, u, b.0 - a.0, self.direction.0, size.0);
        let (y, v) = axis(y, v, b.1 - a.1, self.direction.1, size.1);
        ordered(map.to_image((x, y)), map.to_image((u, v)))
    }
}

#[derive(Default)]
pub(crate) struct Editor {
    asset: String,
    pub board_item: Option<String>,
    local: bool,
    pub drawing: bool,
    pub fx: media::Effects,
    pub rows: Vec<Annotation>,
    collapsed: bool,
    hovered: Option<i64>,
    pulse: Option<Instant>,
    inputs: HashMap<i64, Entity<InputState>>,
    selected: Option<i64>,
    focus: Option<i64>,
    region: board::Region,
    adjustment: Option<Adjustment>,
    pub drag: Option<(Pair, Pair)>,
}

impl Editor {
    fn sync_image<E>(
        &mut self,
        asset: &str,
        preview: bool,
        load: impl FnOnce() -> Result<Vec<Annotation>, E>,
    ) -> Result<(), E> {
        if self.asset != asset {
            *self = Self {
                asset: asset.to_owned(),
                ..Default::default()
            };
            self.rows = load()?;
        }
        if !preview {
            self.stop();
            self.fx = media::Effects::default();
        }
        Ok(())
    }

    fn shows_list(&self, asset: &str) -> bool {
        self.asset == asset && (self.drawing || !self.rows.is_empty())
    }

    pub fn tick(&mut self) -> bool {
        if self.hovered.is_none() {
            self.pulse = None;
        }
        self.pulse.is_some()
    }
    pub fn stop(&mut self) {
        if self.board_item.is_some() {
            *self = Self::default()
        }
        self.hovered = None;
        self.pulse = None;
        self.adjustment = None;
        self.drawing = false;
        self.drag = None;
    }
    pub fn rotate(&mut self) {
        self.fx.turns = (self.fx.turns + if self.fx.flip_x { 3 } else { 1 }) % 4;
    }
    pub fn layer(
        &self,
        picture: Option<(Arc<RenderImage>, (u32, u32))>,
        zoom: f32,
        pan: Pair,
        board: Option<(Pair, Rect)>,
        cx: &Context<Studio>,
    ) -> Div {
        let region = self.region.clone();
        let view = cx.entity_id();
        let mut layer = div().absolute().inset_0().overflow_hidden().child(
            canvas(
                move |b, _, cx| {
                    if region.replace(b).size != b.size && board.is_none() {
                        cx.notify(view)
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        );
        let bounds = self.region.get();
        // The measured bounds belong to the previous layout. Scale the overlay
        // with this frame's card, keeping the measured origin for mouse events.
        let extent = board
            .map(|(size, _)| size)
            .unwrap_or_else(|| viewer::xy(point(bounds.size.width, bounds.size.height)));
        if extent.0 <= 0. || extent.1 <= 0. {
            return layer;
        }
        let frame = if let Some((pic, dim)) = picture {
            let f = Frame::contain(extent, dim, zoom, pan);
            layer = layer.child(
                img(pic)
                    .absolute()
                    .left(px(f.origin.0))
                    .top(px(f.origin.1))
                    .w(px(f.size.0))
                    .h(px(f.size.1))
                    .object_fit(ObjectFit::Fill),
            );
            f
        } else {
            Frame {
                origin: (0., 0.),
                size: extent,
            }
        };
        let map = Mapping::from(&self.fx);
        if self.drawing {
            layer = layer
                .cursor(CursorStyle::Crosshair)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        if e.modifiers.alt || s.board.space {
                            return;
                        }
                        cx.stop_propagation();
                        w.focus(&s.focus);
                        let p = frame.at(viewer::xy(e.position - s.marks.region.get().origin));
                        if (0.0..=1.).contains(&p.0) && (0.0..=1.).contains(&p.1) {
                            s.viewer.cancel();
                            s.marks.adjustment = None;
                            s.marks.drag = Some((p, p));
                            s.marks.selected = None;
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                    if let Some((start, _)) = s.marks.drag {
                        let (x, y) = frame.at(viewer::xy(e.position - s.marks.region.get().origin));
                        let end = if s.marks.adjustment.is_some() {
                            (x, y)
                        } else {
                            (x.clamp(0., 1.), y.clamp(0., 1.))
                        };
                        s.marks.drag =
                            (e.pressed_button == Some(MouseButton::Left)).then_some((start, end));
                        cx.stop_propagation();
                        cx.notify();
                    }
                }));
            let finish = move |s: &mut Studio,
                               e: &MouseUpEvent,
                               _: &mut Window,
                               cx: &mut Context<Studio>| {
                if let Some((a, _)) = s.marks.drag.take() {
                    cx.stop_propagation();
                    let (x, y) = frame.at(viewer::xy(e.position - s.marks.region.get().origin));
                    let b = (x.clamp(0., 1.), y.clamp(0., 1.));
                    if let Some(edit) = s.marks.adjustment.take() {
                        if ((x - a.0) * frame.size.0).hypot((y - a.1) * frame.size.1) < 2. {
                            s.right = true;
                            s.single = true;
                            s.marks.focus = Some(edit.id);
                        } else {
                            s.update_mark(edit.id, edit.bounds(map, frame.size, (a, (x, y))));
                        }
                    } else if (a.0 - b.0).abs() * frame.size.0 >= 4.
                        && (a.1 - b.1).abs() * frame.size.1 >= 4.
                    {
                        s.add_mark(ordered(map.to_image(a), map.to_image(b)));
                    }
                    cx.notify();
                }
            };
            layer = layer
                .on_mouse_up(MouseButton::Left, cx.listener(finish))
                .on_mouse_up_out(MouseButton::Left, cx.listener(finish));
        }
        if let Some((a, b)) = self.drag
            && self.adjustment.is_none()
        {
            let [l, t, r, b] = ordered(a, b);
            layer = layer.child(outline(
                (
                    frame.origin.0 + l * frame.size.0,
                    frame.origin.1 + t * frame.size.1,
                ),
                ((r - l) * frame.size.0, (b - t) * frame.size.1),
                true,
            ));
        }
        layer.children(
            frame.boxes(
                &self.rows,
                map,
                board
                    .map(|(_, clip)| clip)
                    .unwrap_or([0., 0., extent.0, extent.1]),
                "preview",
                Some(self),
                cx,
            ),
        )
    }
}

fn outline((x, y): Pair, (w, h): Pair, active: bool) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .rounded_sm()
        .border_1()
        .border_color(rgb(0x248bff))
        .bg(rgba(if active { 0x1680ff30 } else { 0x1680ff17 }))
}

impl Frame {
    fn boxes(
        self,
        rows: &[Annotation],
        map: Mapping,
        [left_edge, top_edge, right, bottom]: Rect,
        key: &str,
        editor: Option<&Editor>,
        cx: &Context<Studio>,
    ) -> Vec<Stateful<Div>> {
        let mut boxes = Vec::new();
        let editing = editor.is_some_and(|e| e.drawing);
        for (n, row) in rows.iter().enumerate() {
            let adjustment = editor
                .and_then(|e| e.adjustment.zip(e.drag))
                .filter(|(edit, _)| edit.id == row.id);
            let bounds =
                adjustment.map_or(row.bounds, |(edit, drag)| edit.bounds(map, self.size, drag));
            let Some([l, t, r, b]) = map.visible(bounds) else {
                continue;
            };
            let id = row.id;
            let x = self.origin.0 + l * self.size.0;
            let y = self.origin.1 + t * self.size.1;
            let w = (r - l) * self.size.0;
            let h = (b - t) * self.size.1;
            if x + w <= left_edge || y + h <= top_edge || x >= right || y >= bottom {
                continue;
            }
            let hover = editor.filter(|e| e.hovered == Some(id));
            let show = hover.is_some() || editing;
            let active = hover.is_some() || editor.is_some_and(|e| e.selected == Some(id));
            let inset = hover.and_then(|e| e.pulse).map_or(0., |start| {
                contraction(start.elapsed().as_secs_f32()) * (w.min(h) * 0.13).min(14.)
            });
            // Keep the hit region fixed while the outline contracts.
            let mut hit = div()
                .id(SharedString::from(format!("mark-hit-{key}-{id}")))
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w))
                .h(px(h))
                .when(!show, |d| d.opacity(0.).hover(|d| d.opacity(1.)))
                .child(outline(
                    (inset, inset),
                    (w - 2. * inset, h - 2. * inset),
                    active,
                ));
            let ax = (x + w * 0.5).clamp(left_edge + 17., (right - 17.).max(left_edge + 17.));
            let ay = (y + h * 0.5).clamp(top_edge + 17., (bottom - 17.).max(top_edge + 17.));
            let name = row.text.trim();
            if !name.is_empty() && right - left_edge > 56. {
                let width = (right - left_edge - 8.)
                    .min(300.)
                    .min(32. + 17. * name.chars().take(16).count() as f32);
                let left = (ax - width * 0.5)
                    .clamp(left_edge + 4., (right - width - 4.).max(left_edge + 4.));
                let top = if ay + 56. <= bottom {
                    ay + 20.
                } else {
                    (ay - 56.).max(top_edge)
                };
                hit = hit.child(
                    bar()
                        .absolute()
                        .left(px(left - x))
                        .top(px(top - y))
                        .w(px(width))
                        .justify_center()
                        .child(
                            div()
                                .max_w(px(width))
                                .rounded_full()
                                .px_3()
                                .py_1()
                                .border_1()
                                .border_color(rgba(0xffffff38))
                                .shadow_md()
                                .bg(rgba(0x0f1722f2))
                                .text_color(rgb(0xffffff))
                                .text_size(px(16.))
                                .line_height(px(24.))
                                .truncate()
                                .child(name.to_owned()),
                        ),
                );
            }
            let badge = bar()
                .absolute()
                .left(px(ax - x - 17.))
                .top(px(ay - y - 17.))
                .size(px(34.))
                .rounded_full()
                .border_2()
                .border_color(rgb(0xffffff))
                .bg(rgb(0x0a84ff))
                .text_color(rgb(0xffffff))
                .text_size(px(17.))
                .font_weight(FontWeight::BOLD)
                .justify_center()
                .shadow_md()
                .child((n + 1).to_string());
            if editing {
                let original = row.bounds;
                let begin = move |direction| {
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        if e.modifiers.alt || s.board.space {
                            return;
                        }
                        cx.stop_propagation();
                        w.focus(&s.focus);
                        s.viewer.cancel();
                        let p = self.at(viewer::xy(e.position - s.marks.region.get().origin));
                        s.marks.drag = Some((p, p));
                        s.marks.adjustment = Some(Adjustment {
                            id,
                            direction,
                            original,
                        });
                        s.marks.selected = Some(id);
                        cx.notify();
                    })
                };
                hit = hit
                    .cursor(if adjustment.is_some() {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::OpenHand
                    })
                    .on_mouse_down(MouseButton::Left, begin((0, 0)));
                let mut handles = div()
                    .absolute()
                    .inset_0()
                    .when(!active, |d| d.opacity(0.).hover(|d| d.opacity(1.)));
                for (dx, dy) in board::RESIZE_ZONES {
                    let (left, top, zw, zh) = board::resize_zone(w.into(), h.into(), dx, dy);
                    let zone = bar()
                        .absolute()
                        .left(px(left as f32))
                        .top(px(top as f32))
                        .w(px(zw as f32))
                        .h(px(zh as f32))
                        .justify_center()
                        .child(
                            div()
                                .size(px(6.))
                                .rounded_sm()
                                .bg(rgb(0xffffff))
                                .border_1()
                                .border_color(rgb(0x0a84ff)),
                        );
                    handles = handles.child(
                        board::resize_cursor(zone, dx, dy)
                            .on_mouse_down(MouseButton::Left, begin((dx, dy))),
                    );
                }
                hit = hit
                    .child(badge.on_mouse_down(MouseButton::Left, begin((0, 0))))
                    .child(handles);
            } else {
                hit = hit.child(badge);
            }
            boxes.push(hit);
        }
        boxes
    }
}

pub fn passive(
    rows: &[Annotation],
    item: &folio_core::models::BoardItem,
    size: Pair,
    clip: Rect,
    cx: &Context<Studio>,
) -> Vec<Stateful<Div>> {
    let map = Mapping::from(&media::Effects::from_item(item, false));
    Frame {
        origin: (0., 0.),
        size,
    }
    .boxes(rows, map, clip, &item.id, None, cx)
}

impl Studio {
    pub(crate) fn sync_marks(&mut self, current: Option<&Arc<Asset>>) {
        if !self.right || self.cg.detail.is_some() {
            self.marks.hovered = None;
            self.marks.pulse = None;
        }
        if self.marks.board_item.is_none() {
            self.flush_mark_text();
        }
        if let Some(id) = &self.marks.board_item {
            if self.board.current().is_some_and(|i| &i.id == id)
                && self.board.selected.ids.len() == 1
                && self.board.draft.is_none()
                && !self.board.workbench()
                && !self.board.drawing_active()
            {
                let i = self.board.current().unwrap();
                self.marks.fx = media::Effects::from_item(
                    i,
                    self.board.active.as_ref().unwrap().global_grayscale,
                );
                return;
            }
            self.flush_mark_text();
            self.marks.stop();
        }
        let Some(a) = current.filter(|a| {
            !self.player.compare && a.file_type == "image" && self.board.active.is_none()
        }) else {
            if !self.marks.asset.is_empty() {
                self.marks = Editor::default()
            }
            return;
        };
        if let Err(e) = self.marks.sync_image(&a.id, self.preview, || {
            self.db
                .as_ref()
                .map_or_else(|| Ok(Vec::new()), |db| db.annotations(&a.id))
        }) {
            self.error(e);
        }
    }
    fn load_marks(&mut self) {
        if let Some(db) = &self.db {
            match db.annotations(&self.marks.asset) {
                Ok(rows) => self.marks.rows = rows,
                Err(e) => self.error(e),
            }
        }
    }
    pub(crate) fn board_marks(&mut self) {
        if self.marks.board_item.is_some() {
            self.marks.stop();
            return;
        }
        let Some(i) = self.board.current().filter(|i| i.kind == "image") else {
            return;
        };
        let Some(a) = board::external::resolve(i, &self.library) else {
            return self.error("图片原件不可用");
        };
        let saved = self.board.active.as_ref().unwrap().annotations.get(&i.id);
        self.marks = Editor {
            asset: a.id.clone(),
            board_item: Some(i.id.clone()),
            local: i.asset_id.is_none() || saved.is_some(),
            rows: saved.cloned().unwrap_or_default(),
            drawing: true,
            ..Default::default()
        };
        if !self.marks.local {
            self.load_marks()
        }
        self.right = true;
    }
    fn store_marks(&mut self, editing: bool) {
        if !self.marks.local {
            if self.marks.rows.is_empty() {
                self.annotation_index.remove(&self.marks.asset);
            } else {
                self.annotation_index
                    .insert(self.marks.asset.clone(), self.marks.rows.clone());
            }
            return;
        }
        if let Some(item) = &self.marks.board_item
            && let Some(b) = &mut self.board.active
        {
            b.annotations.insert(item.clone(), self.marks.rows.clone());
            // Commit a text edit once on blur, navigation or close, not once per keystroke.
            self.board.mark_text_dirty = true;
            if !editing {
                self.flush_mark_text();
            }
        }
    }
    fn update_mark(&mut self, id: i64, bounds: Rect) {
        if !self.marks.local {
            let Some(db) = &self.db else {
                return self.error("素材库不可用");
            };
            if let Err(e) = db.update_annotation_bounds(&self.marks.asset, id, bounds) {
                return self.error(e);
            }
        }
        if let Some(row) = self.marks.rows.iter_mut().find(|row| row.id == id) {
            row.bounds = bounds;
            self.store_marks(false);
        }
    }
    fn add_mark(&mut self, bounds: Rect) {
        let Some(db) = &self.db else {
            return self.error("素材库不可用");
        };
        let id = if self.marks.local {
            self.marks.rows.len() as i64 + 1
        } else {
            match db.add_annotation(&self.marks.asset, bounds) {
                Ok(id) => id,
                Err(e) => return self.error(e),
            }
        };
        self.marks.rows.push(Annotation {
            id,
            bounds,
            text: String::new(),
        });
        self.store_marks(false);
        self.marks.focus = Some(id);
        self.single = true;
        self.right = true;
    }
    fn remove_mark(&mut self, id: i64) {
        if !self.marks.local
            && let Some(db) = &self.db
            && let Err(e) = db.remove_annotation(&self.marks.asset, id)
        {
            return self.error(e);
        }
        self.marks.rows.retain(|r| r.id != id);
        self.marks.inputs.remove(&id);
        if self.marks.local {
            self.marks.inputs.clear();
            for (i, r) in self.marks.rows.iter_mut().enumerate() {
                r.id = i as i64 + 1
            }
        }
        self.marks.hovered = None;
        self.marks.selected = None;
        self.store_marks(false);
    }
    pub(crate) fn mark_list(
        &mut self,
        a: &Arc<Asset>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !self.marks.shows_list(&a.id) {
            return None;
        }
        if self.marks.focus.is_some() {
            self.marks.collapsed = false;
        }
        let folded = self.marks.collapsed;
        let mut list = stack().flex_shrink_0().gap_1().child(
            bar()
                .id("fold-marks")
                .cursor_pointer()
                .py_1()
                .gap_1()
                .rounded_sm()
                .hover(|d| d.bg(rgb(0x28292f)))
                .child(icon(if folded { "right" } else { "down" }).size(px(12.)))
                .child(ui::heading("标注"))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x969baa))
                        .child(self.marks.rows.len().to_string()),
                )
                .on_click(cx.listener(|s, _, w, cx| {
                    s.marks.collapsed ^= true;
                    s.marks.hovered = None;
                    w.focus(&s.focus);
                    cx.notify();
                })),
        );
        if folded {
            return Some(list);
        }
        if self.marks.rows.is_empty() {
            list = list.child(
                div()
                    .text_sm()
                    .text_color(rgb(0x969baa))
                    .child("在图片上拖动框选区域"),
            )
        }
        let mapping = Mapping::from(&self.marks.fx);
        let focus = self.marks.focus.take();
        if focus.is_some() {
            self.marks.selected = focus
        }
        for (n, row) in self.marks.rows.iter().enumerate() {
            let id = row.id;
            let input = self.marks.inputs.entry(id).or_insert_with(|| {
                let field = cx.new(|cx| {
                    InputState::new(w, cx)
                        .placeholder("空的标注")
                        .default_value(row.text.clone())
                });
                cx.subscribe_in(&field, w, move |s, field, event: &InputEvent, w, cx| {
                    if s.marks.inputs.get(&id) != Some(field) {
                        return;
                    }
                    match event {
                        InputEvent::Focus => {
                            s.marks.selected = Some(id);
                            cx.notify()
                        }
                        InputEvent::PressEnter { .. } => w.focus(&s.focus),
                        InputEvent::Change => {
                            let text = field.read(cx).value().to_string();
                            if !s.marks.local
                                && let Some(db) = &s.db
                                && let Err(e) = db.edit_annotation(&s.marks.asset, id, &text)
                            {
                                return s.error(e);
                            }
                            if let Some(row) = s.marks.rows.iter_mut().find(|r| r.id == id) {
                                row.text = text;
                            }
                            s.store_marks(true);
                            cx.notify();
                        }
                        InputEvent::Blur => s.flush_mark_text(),
                    }
                })
                .detach();
                field
            });
            let anchor = ScrollAnchor::for_handle(self.bars.inspector.clone());
            if focus == Some(id) {
                anchor.scroll_to(w, cx);
                input.update(cx, |i, cx| i.focus(w, cx));
            }
            let [l, t, r, b] = row.bounds;
            let mut fx = self.marks.fx.clone();
            fx.crop = Some(serde_json::json!({"x":l,"y":t,"w":r-l,"h":b-t}).to_string());
            let mut thumb = div()
                .relative()
                .size(px(46.))
                .flex_shrink_0()
                .rounded_sm()
                .overflow_hidden()
                .bg(rgb(0x151519));
            if let Some(media::Media::Picture(pic)) =
                self.decoder.effects(a, media::Tier::Thumb, fx)
            {
                thumb = thumb.child(img(pic).size_full().object_fit(ObjectFit::Contain));
            }
            let visible = mapping.visible(row.bounds).is_some();
            let index = (n + 1).to_string();
            list = list.child(
                bar()
                    .id(("mark", n))
                    .on_hover(cx.listener(move |s, on: &bool, _, cx| {
                        if *on && (s.preview || s.marks.board_item.is_some()) {
                            s.marks.hovered = Some(id);
                            s.marks.pulse = Some(Instant::now());
                        } else if s.marks.hovered == Some(id) {
                            s.marks.hovered = None;
                            s.marks.pulse = None;
                        }
                        cx.notify();
                    }))
                    .anchor_scroll(Some(anchor))
                    .flex_shrink_0()
                    .min_w_0()
                    .rounded_md()
                    .p_1()
                    .bg(rgb(if self.marks.selected == Some(id) {
                        0x203855
                    } else {
                        0x28292f
                    }))
                    .child(
                        thumb
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .bg(rgb(0x1674da))
                                    .px_1()
                                    .text_xs()
                                    .text_color(rgb(0xffffff))
                                    .child(index),
                            )
                            .cursor_pointer()
                            .when(!visible, |d| d.opacity(0.45))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |s, _, _, cx| {
                                    cx.stop_propagation();
                                    s.marks.focus = Some(id);
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(input).appearance(false)),
                    )
                    .child(
                        button(("remove-mark", n), "", cx, move |s, _, _| s.remove_mark(id))
                            .px_1()
                            .child(icon("delete").size(px(14.)))
                            .tooltip(|w, cx| {
                                gpui_component::tooltip::Tooltip::new("删除标注").build(w, cx)
                            }),
                    ),
            );
        }
        Some(list)
    }
}

pub(crate) fn tool(
    id: &'static str,
    glyph: &'static str,
    label: &'static str,
    active: bool,
    cx: &Context<Studio>,
    action: impl Fn(&mut Studio, &mut Window, &mut Context<Studio>) + 'static,
) -> Stateful<Div> {
    button(id, "", cx, action)
        .p_0()
        .size(px(30.))
        .justify_center()
        .when(active, |d| d.bg(rgb(0x203e60)))
        .child(
            icon(glyph)
                .size(px(17.))
                .when(active, |i| i.text_color(rgb(0x76c8ff))),
        )
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(label).build(w, cx))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[core::prelude::v1::test]
    fn library_selection_loads_only_visible_marks() {
        let mut editor = Editor::default();
        editor
            .sync_image::<()>("image", false, || Ok(vec![sample_mark()]))
            .unwrap();
        assert!(editor.shows_list("image"));
        assert!(!editor.drawing);
        editor
            .sync_image::<()>("blank", false, || Ok(vec![]))
            .unwrap();
        assert!(!editor.shows_list("blank"));
        assert!(!editor.shows_list("image"));
    }

    fn sample_mark() -> Annotation {
        Annotation {
            id: 1,
            bounds: [0., 0., 0.5, 0.5],
            text: "note".into(),
        }
    }

    #[core::prelude::v1::test]
    fn leaving_preview_preserves_rows() {
        let mut editor = Editor {
            asset: "image".into(),
            rows: vec![sample_mark()],
            drawing: true,
            drag: Some(((0., 0.), (0.5, 0.5))),
            hovered: Some(1),
            pulse: Some(Instant::now()),
            ..Default::default()
        };
        editor.fx.turns = 1;
        editor
            .sync_image::<()>("image", false, || panic!("unexpected reload"))
            .unwrap();
        assert!(editor.shows_list("image"));
        assert_eq!(editor.rows, vec![sample_mark()]);
        assert!(!editor.drawing && editor.drag.is_none());
        assert!(editor.hovered.is_none() && editor.pulse.is_none());
        assert_eq!(editor.fx.turns, 0);
    }

    #[core::prelude::v1::test]
    fn cropped_and_mirrored_coordinates_roundtrip() {
        let mut fx = media::Effects::default();
        fx.crop = Some(r#"{"x":0.25,"y":0.1,"w":0.5,"h":0.8}"#.into());
        for turns in 0..4 {
            for mirror in 0..4 {
                fx.turns = turns;
                fx.flip_x = mirror & 1 != 0;
                fx.flip_y = mirror & 2 != 0;
                let map = Mapping::from(&fx);
                let a = map.to_image((0.85, 0.1));
                let b = map.to_image((0.05, 0.75));
                let rect = map.visible(ordered(a, b)).unwrap();
                for (v, expected) in rect.into_iter().zip([0.05, 0.1, 0.85, 0.75]) {
                    assert!((v - expected).abs() < 0.00001);
                }
                assert!(map.visible([0., 0., 0.1, 0.05]).is_none());
            }
        }
    }
    #[core::prelude::v1::test]
    fn displayed_regions_follow_pixels_after_rotation() {
        let pixels =
            image::RgbaImage::from_fn(4, 3, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
        let mut editor = Editor::default();
        for flipped in [false, true] {
            editor.fx.flip_x = flipped;
            for _ in 0..4 {
                let before = editor.fx.geometry(pixels.clone().into()).into_rgba8();
                editor.rotate();
                let after = editor.fx.geometry(pixels.clone().into()).into_rgba8();
                assert_eq!(after, image::imageops::rotate90(&before));
                let map = Mapping::from(&editor.fx);
                for (x, y, pixel) in after.enumerate_pixels() {
                    let (u, v) = map.to_image((
                        (x as f32 + 0.5) / after.width() as f32,
                        (y as f32 + 0.5) / after.height() as f32,
                    ));
                    assert_eq!(pixel, &pixels[((u * 4.) as u32, (v * 3.) as u32)]);
                }
            }
        }
    }
    #[core::prelude::v1::test]
    fn pulse_returns_to_original_bounds() {
        assert_eq!(contraction(0.), 0.);
        assert_eq!(contraction(0.38), 1.);
        assert_eq!(contraction(0.76), 0.);
    }
    #[core::prelude::v1::test]
    fn pulse_repeats_until_leave() {
        for i in 1..6 {
            assert!((contraction(i as f32 * 0.76 + 0.38) - 1.).abs() < 0.0001);
        }
        let mut e = Editor {
            hovered: Some(1),
            pulse: Some(Instant::now()),
            ..Default::default()
        };
        assert!(e.tick());
        e.hovered = None;
        assert!(!e.tick());
    }
    #[core::prelude::v1::test]
    fn move_and_eight_handles_follow_view_axes() {
        let mut fx = media::Effects::default();
        fx.turns = 1;
        fx.flip_y = true;
        fx.crop = Some(r#"{"x":0.25,"y":0.1,"w":0.5,"h":0.8}"#.into());
        let map = Mapping::from(&fx);
        let original = ordered(map.to_image((0.2, 0.2)), map.to_image((0.6, 0.6)));
        for dx in -1..=1 {
            for dy in -1..=1 {
                let edit = Adjustment {
                    id: 1,
                    original,
                    direction: (dx, dy),
                };
                let result = edit.bounds(map, (100., 100.), ((0., 0.), (1., 1.)));
                let view = map.visible(result).unwrap();
                let axis = |d| match d {
                    -1 => (0.52, 0.6),
                    1 => (0.2, 1.),
                    _ if dx == dy => (0.6, 1.),
                    _ => (0.2, 0.6),
                };
                let (l, r) = axis(dx);
                let (t, b) = axis(dy);
                for (a, b) in view.into_iter().zip([l, t, r, b]) {
                    assert!((a - b).abs() < 0.0001);
                }
            }
        }
    }
    #[core::prelude::v1::test]
    fn letterbox_and_pan() {
        let frame = Frame::contain((800., 600.), (600, 300), 1., (0., 0.));
        assert_eq!(frame.at((0., 100.)), (0., 0.));
        assert!(frame.at((0., 50.)).1 < 0.);
        let frame = Frame::contain((800., 600.), (300, 600), 2., (-10., 30.));
        assert_eq!(frame.at((390., 330.)), (0.5, 0.5));
    }
}

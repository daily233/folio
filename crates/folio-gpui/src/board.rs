use super::*;
use folio_core::models::{Board, BoardItem};
use serde_json::{Value, json};
use std::{cell::Cell, rc::Rc};
pub type Region = Rc<Cell<Bounds<Pixels>>>;
pub fn measure(area: Region) -> impl IntoElement {
    canvas(move |b, _, _| area.set(b), |_, _, _, _| {})
        .absolute()
        .size_full()
}
#[derive(Clone, Copy)]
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
impl View {
    fn world(self, (x, y): (f64, f64)) -> (f64, f64) {
        ((x - self.x) / self.k, (y - self.y) / self.k)
    }
    fn zoom(&mut self, p: (f64, f64), k: f64) {
        let (x, y) = self.world(p);
        self.k = k.clamp(0.15, 4.);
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
        i.y -= i.height * y;
    } else {
        i.x += i.width * 0.1;
        i.y += i.height * 0.1;
        i.width *= 0.8;
        i.height *= 0.8;
        i.crop_json = Some(json!({"x":0.1,"y":0.1,"w":0.8,"h":0.8}).to_string());
    }
}
#[derive(Default)]
pub struct CanvasState {
    pub list: Vec<Board>,
    pub active: Option<Board>,
    view: View,
    selected: Selection,
    region: Region,
    point: (f64, f64),
    drag: Option<(&'static str, Point<Pixels>)>,
    panel: &'static str,
}
impl CanvasState {
    fn local(&self, p: Point<Pixels>) -> (f64, f64) {
        let d = p - self.region.get().origin;
        (f32::from(d.x) as f64, f32::from(d.y) as f64)
    }
    pub fn asset(&self) -> Option<&str> {
        let id = self.selected.current.as_ref()?;
        self.active
            .as_ref()?
            .items
            .iter()
            .find(|v| &v.id == id)?
            .asset_id
            .as_deref()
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
        self.board.active = None;
        self.board.panel = "";
        self.cg.open = false;
        self.player.compare = false;
        self.preview = false;
        self.confirm = false;
    }
    pub fn open_board(&mut self, id: String) {
        let Some(db) = &self.db else { return };
        match db.get_board_detail(id) {
            Err(e) => self.error(e),
            Ok(b) => {
                self.leave();
                let v: Value = serde_json::from_str(&b.viewport_json).unwrap_or_default();
                self.board = CanvasState {
                    view: View {
                        x: v["x"].as_f64().unwrap_or_default(),
                        y: v["y"].as_f64().unwrap_or_default(),
                        k: v["k"].as_f64().unwrap_or(1.).clamp(0.15, 4.),
                    },
                    active: Some(b),
                    list: std::mem::take(&mut self.board.list),
                    point: (80., 80.),
                    ..Default::default()
                };
            }
        }
    }
    pub fn save_board(&mut self) {
        let v = self.board.view;
        if let (Some(db), Some(b)) = (&self.db, &mut self.board.active) {
            b.viewport_json = json!({"x":v.x,"y":v.y,"k":v.k}).to_string();
            b.items.sort_by_key(|i| i.z_index);
            if let Err(e) = db.save_board_state(b.clone()) {
                self.error(e)
            }
        }
    }
    pub fn board_list(&self, cx: &Context<Self>) -> Div {
        let mut list = stack().flex_shrink_0().child(
            bar().child(icon("board")).child("参考画布").child(
                button("create", "", cx, |s, w, cx| {
                    if let Some(db) = &s.db {
                        match db.create_board("新画布".into()) {
                            Ok(id) => {
                                s.boards();
                                s.open_board(id);
                                s.board.panel = "重命名";
                                s.edit("新画布".into(), w, cx)
                            }
                            Err(e) => s.error(e),
                        }
                    }
                })
                .child(icon("add")),
            ),
        );
        for (n, b) in self.board.list.iter().enumerate() {
            let id = b.id.clone();
            let target = id.clone();
            let mut row = bar().child(
                button(("board", n), b.name.clone(), cx, move |s, _, _| {
                    s.open_board(id.clone())
                })
                .flex_1()
                .min_w_0()
                .truncate()
                .when(
                    self.board.active.as_ref().is_some_and(|v| v.id == b.id),
                    |d| d.bg(rgb(0x324659)),
                ),
            );
            if self.board.active.is_none() && !self.selection.ids.is_empty() {
                row = row.child(button(("add", n), "加入画布", cx, move |s, _, _| {
                    let items: Vec<_> = s
                        .library
                        .assets
                        .iter()
                        .filter(|a| s.selection.ids.contains(&a.id))
                        .cloned()
                        .collect();
                    s.open_board(target.clone());
                    for a in items {
                        s.add_item(Some(&a));
                        s.board.point.0 += 32.;
                        s.board.point.1 += 32.;
                    }
                    s.save_board();
                }));
            }
            list = list.child(row);
        }
        list
    }
    pub fn add_item(&mut self, a: Option<&Asset>) {
        let (x, y) = self.board.view.world(self.board.point);
        let Some(b) = &mut self.board.active else {
            return;
        };
        let id = uuid::Uuid::new_v4().to_string();
        let height = a
            .and_then(|a| Some(220. * a.height? as f64 / a.width?.max(1) as f64))
            .unwrap_or(135.)
            .clamp(30., 1600.);
        b.items.push(BoardItem {
            id: id.clone(),
            kind: a.map_or("note", |a| &a.file_type).into(),
            asset_id: a.map(|a| a.id.clone()),
            x,
            y,
            width: 220.,
            height,
            z_index: b.items.last().map_or(0, |v| v.z_index + 1),
            flip_x: false,
            grayscale: false,
            crop_json: None,
            note_text: "便签".into(),
        });
        self.board.selected.select(id, false);
        self.board.panel = "";
    }
    pub fn pick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.board.panel = "搜索";
        self.edit(String::new(), w, cx);
    }
    pub fn action(&mut self, op: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        let state = &mut self.board;
        let Some(b) = &mut state.active else { return };
        match op {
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
            "便签" => {
                self.add_item(None);
                self.board.panel = "编辑";
                self.edit(String::new(), w, cx);
            }
            "重置" => state.view = View::default(),
            "适应" => {
                let size = state.region.get().size;
                let (w, h) = (f32::from(size.width) as f64, f32::from(size.height) as f64);
                if let Some(first) = b.items.first() {
                    let (mut x, mut y, mut r, mut bot) = (first.x, first.y, first.x, first.y);
                    for i in &b.items {
                        x = x.min(i.x);
                        y = y.min(i.y);
                        r = r.max(i.x + i.width);
                        bot = bot.max(i.y + i.height)
                    }
                    let k = ((w - 40.) / (r - x))
                        .min((h - 40.) / (bot - y))
                        .clamp(0.15, 4.);
                    state.view = View {
                        x: (w - (r + x) * k) / 2.,
                        y: (h - (bot + y) * k) / 2.,
                        k,
                    };
                }
            }
            "全灰" => b.global_grayscale ^= true,
            "移除" => b.items.retain(|i| !state.selected.ids.contains(&i.id)),
            _ => {
                let top = b.items.last().map_or(0, |i| i.z_index + 1);
                let bottom = b.items.first().map_or(0, |i| i.z_index - 1);
                for i in b
                    .items
                    .iter_mut()
                    .filter(|i| state.selected.ids.contains(&i.id))
                {
                    match op {
                        "置顶" => i.z_index = top,
                        "置底" => i.z_index = bottom,
                        "翻转" => i.flip_x ^= true,
                        "灰度" => i.grayscale ^= true,
                        "裁切" if i.kind == "image" => trim(i),
                        _ => {}
                    }
                }
            }
        }
        self.save_board();
    }
    fn submit_board(&mut self, cx: &Context<Self>) {
        let value = self.value(cx);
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
                self.leave();
                self.boards();
            }
            "编辑" => {
                if let Some(i) = b
                    .items
                    .iter_mut()
                    .find(|i| Some(&i.id) == self.board.selected.current.as_ref())
                {
                    i.note_text = value;
                    self.save_board();
                }
            }
            _ => {}
        }
        self.board.panel = "";
    }
    pub fn board_view(&mut self, cx: &Context<Self>) -> Div {
        let state = &self.board;
        let b = state.active.as_ref().unwrap();
        let v = state.view;
        let mut tools = bar().flex_wrap().child(format!("{:.0}%", v.k * 100.));
        for name in [
            "适应",
            "重置",
            "全灰",
            "搜索",
            "便签",
            "置顶",
            "置底",
            "翻转",
            "灰度",
            "裁切",
            "移除",
            "重命名",
            "删除画布",
        ] {
            tools = tools.child(button(name, name, cx, move |s, w, cx| {
                s.action(name, w, cx)
            }));
        }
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
                    s.menu("空白", None, s.filter.target(), e.position, w, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|s, e: &MouseDownEvent, _, _| s.board.drag = Some(("pan", e.position))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    w.focus(&s.focus);
                    s.board.panel = "";
                    s.board.selected = Default::default();
                    s.board.point = s.board.local(e.position);
                    if e.click_count == 2 {
                        s.pick(w, cx)
                    }
                    cx.notify();
                }),
            )
            .on_scroll_wheel(cx.listener(|s, e: &ScrollWheelEvent, _, cx| {
                let p = s.board.local(e.position);
                let delta = f32::from(e.delta.pixel_delta(px(20.)).y);
                let v = &mut s.board.view;
                v.zoom(p, v.k * (delta as f64 * 0.002).exp());
                if let (Some(db), Some(b)) = (&s.db, &mut s.board.active) {
                    b.viewport_json = json!({"x":v.x,"y":v.y,"k":v.k}).to_string();
                    if let Err(e) = db.update_board_viewport(&b.id, &b.viewport_json) {
                        s.error(e);
                    }
                }
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                let st = &mut s.board;
                if st.panel.is_empty() {
                    st.point = st.local(e.position);
                }
                if let Some((mode, last)) = st.drag {
                    if e.pressed_button.is_none() {
                        st.drag = None;
                        s.save_board();
                        return;
                    }
                    let delta = e.position - last;
                    st.drag = Some((mode, e.position));
                    let (x, y) = (f32::from(delta.x) as f64, f32::from(delta.y) as f64);
                    if mode == "pan" {
                        st.view.x += x;
                        st.view.y += y;
                    } else if let Some(b) = &mut st.active {
                        for i in b
                            .items
                            .iter_mut()
                            .filter(|i| st.selected.ids.contains(&i.id))
                        {
                            let (dx, dy) = (x / st.view.k, y / st.view.k);
                            if mode == "size" {
                                i.width = (i.width + dx).max(25.);
                                i.height = (i.height + dy).max(25.);
                            } else {
                                i.x += dx;
                                i.y += dy;
                            }
                        }
                    }
                    cx.notify();
                }
            }));
        for i in &b.items {
            let id = i.id.clone();
            let note = i.note_text.clone();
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
            let is_note = i.kind == "note";
            let right = id.clone();
            let mut card = div()
                .absolute()
                .left(coord(x))
                .top(coord(y))
                .w(coord(w))
                .h(coord(h))
                .overflow_hidden()
                .border_1()
                .border_color(if chosen { rgb(0x38bdf8) } else { rgb(0x303038) })
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        s.board.selected.select(right.clone(), false);
                        if let Some(a) = s.selected_asset() {
                            s.menu("素材", Some(a), String::new(), e.position, w, cx)
                        }
                    }),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        w.focus(&s.focus);
                        s.board.panel = "";
                        let multi = e.modifiers.control || e.modifiers.shift;
                        if multi || !s.board.selected.ids.contains(&id) {
                            s.board.selected.select(id.clone(), multi);
                        } else {
                            s.board.selected.current = Some(id.clone());
                        }
                        s.board.drag = Some(("move", e.position));
                        if is_note && !multi {
                            s.board.panel = "编辑";
                            s.edit(note.clone(), w, cx);
                        }
                        cx.notify();
                    }),
                );
            if is_note {
                card = card.bg(rgb(0x473e2e)).p_2().child(i.note_text.clone());
            } else if let Some(a) = self
                .library
                .assets
                .iter()
                .find(|a| Some(&a.id) == i.asset_id.as_ref())
            {
                if let Some(media::Media::Picture(pic)) = self.decoder.effects(
                    a,
                    false,
                    media::Effects(
                        i.flip_x,
                        i.grayscale || b.global_grayscale,
                        i.crop_json.clone(),
                    ),
                ) {
                    card = card.child(img(pic).size_full().object_fit(ObjectFit::Fill));
                } else {
                    card = card.child(a.name.clone());
                }
            }
            if chosen {
                card = card.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .right_0()
                        .size(px(13.))
                        .bg(rgb(0x38bdf8))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, e: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                s.board.drag = Some(("size", e.position));
                            }),
                        ),
                );
            }
            area = area.child(card);
        }
        let mut panel = stack().flex_1().min_w_0().child(tools);
        if !state.panel.is_empty() {
            let mut edit = stack()
                .absolute()
                .w(px(270.))
                .bg(rgb(0x292932))
                .rounded_lg()
                .p_2()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    bar().child(state.panel).child(
                        button("close-panel", "", cx, |s, _, _| s.board.panel = "")
                            .child(icon("close")),
                    ),
                );
            if state.panel != "删除画布" {
                edit = edit.child(Input::new(&self.field));
            }
            if state.panel == "搜索" {
                let size = state.region.get().size;
                edit = edit
                    .left(coord(
                        state
                            .point
                            .0
                            .min(f32::from(size.width) as f64 - 275.)
                            .max(0.),
                    ))
                    .top(coord(
                        state
                            .point
                            .1
                            .min(f32::from(size.height) as f64 - 340.)
                            .max(0.),
                    ));
                let q = self.value(cx).to_lowercase();
                for (n, _) in self
                    .library
                    .index
                    .iter()
                    .enumerate()
                    .filter(|(_, i)| i.matches(&q))
                    .take(8)
                {
                    let a = self.library.assets[n].clone();
                    edit = edit.child(
                        button(("hit", n), a.name.clone(), cx, move |s, _, _| {
                            s.add_item(Some(&a));
                            s.save_board();
                        })
                        .truncate(),
                    );
                }
            } else {
                edit = edit.child(button("submit", "确认", cx, |s, _, cx| {
                    s.submit_board(cx)
                }));
            }
            area = area.child(edit);
        }
        panel = panel.child(area);
        panel
    }
    pub fn end_drag(&mut self) {
        if self.board.drag.take().is_some() {
            self.save_board()
        }
    }
}
#[core::prelude::v1::test]
fn viewport() {
    let mut v = View::default();
    v.zoom((80., 50.), 10.);
    assert_eq!(v.world((80., 50.)), (80., 50.));
    assert_eq!(v.k, 4.);
    v.zoom((80., 50.), 0.);
    assert_eq!(v.k, 0.15);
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
        grayscale: false,
        crop_json: None,
        note_text: String::new(),
    };
    let before = item.clone();
    trim(&mut item);
    assert_eq!(
        crop(item.crop_json.as_deref().unwrap()),
        [0.1, 0.1, 0.8, 0.8]
    );
    trim(&mut item);
    assert!((item.x - before.x).abs() < 1e-8);
    assert_eq!(item.width, before.width);
    assert_eq!(item.height, before.height);
}

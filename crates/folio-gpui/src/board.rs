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
#[derive(Clone, Copy, PartialEq)]
enum Gesture {
    Pan,
    Marquee,
    Move,
    Resize,
}
#[derive(Default)]
pub struct CanvasState {
    pub list: Vec<Board>,
    pub active: Option<Board>,
    view: View,
    pub selected: Selection,
    pub space: bool,
    anchor: (f64, f64),
    base: HashSet<String>,
    region: Region,
    point: (f64, f64),
    drag: Option<(Gesture, Point<Pixels>)>,
    pub panel: &'static str,
}
impl CanvasState {
    fn marquee(&mut self) {
        let (x, y) = self.view.world(self.anchor);
        let (u, v) = self.view.world(self.point);
        self.selected.ids.clone_from(&self.base);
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
    }
    fn focus_item(&mut self, id: &str) {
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
        self.cg.detail = None;
        self.board.space = false;
        self.board.drag = None;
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
            self.board.point.0 += 32.;
            self.board.point.1 += 32.;
        }
        self.save_board();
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
            "移除" => {
                b.items.retain(|i| !state.selected.ids.contains(&i.id));
                state.selected = Default::default();
                state.panel = "";
            }
            "编辑便签" => {
                if let Some(i) = b.items.iter().find(|i| state.selected.ids.contains(&i.id)) {
                    state.panel = "编辑";
                    let note = i.note_text.clone();
                    self.edit(note, w, cx);
                }
                return;
            }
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
    pub fn board_view(&mut self, scale: f32, cx: &Context<Self>) -> Div {
        let state = &self.board;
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
                .truncate(),
            )
            .child(div().flex_1())
            .child(
                button("fit", format!("{:.0}%", v.k * 100.), cx, |s, w, cx| {
                    s.action("适应", w, cx)
                })
                .rounded_full()
                .bg(rgb(0x292932)),
            )
            .child(button("pick", "", cx, |s, w, cx| s.pick(w, cx)).child(icon("add")));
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
                    s.board.point = s.board.local(e.position);
                    s.board.panel = "";
                    s.board.selected = Default::default();
                    s.menu("画布", None, String::new(), e.position, w, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|s, e: &MouseDownEvent, _, _| {
                    s.board.drag = Some((Gesture::Pan, e.position))
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    w.focus(&s.focus);
                    s.board.panel = "";
                    let st = &mut s.board;
                    st.point = st.local(e.position);
                    if st.space {
                        st.drag = Some((Gesture::Pan, e.position));
                    } else if e.click_count == 2 {
                        s.pick(w, cx)
                    } else {
                        if !e.modifiers.shift {
                            st.selected = Default::default();
                        }
                        st.base = st.selected.ids.clone();
                        st.anchor = st.point;
                        st.drag = Some((Gesture::Marquee, e.position));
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
                if st.panel.is_empty() && s.popup.is_none() {
                    st.point = st.local(e.position);
                }
                if let Some((mode, last)) = st.drag {
                    if e.pressed_button.is_none() {
                        s.end_drag();
                        cx.notify();
                        return;
                    }
                    let delta = e.position - last;
                    st.drag = Some((mode, e.position));
                    let (x, y) = (f32::from(delta.x) as f64, f32::from(delta.y) as f64);
                    if mode == Gesture::Marquee {
                        st.marquee();
                    } else if mode == Gesture::Pan {
                        st.view.x += x;
                        st.view.y += y;
                    } else if let Some(b) = &mut st.active {
                        for i in b
                            .items
                            .iter_mut()
                            .filter(|i| st.selected.ids.contains(&i.id))
                        {
                            let (dx, dy) = (x / st.view.k, y / st.view.k);
                            if mode == Gesture::Resize {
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
                        s.board.panel = "";
                        s.board.focus_item(&right);
                        s.menu(
                            "画布项",
                            s.selected_asset(),
                            String::new(),
                            e.position,
                            w,
                            cx,
                        )
                    }),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        w.focus(&s.focus);
                        s.board.panel = "";
                        if s.board.space {
                            s.board.drag = Some((Gesture::Pan, e.position));
                            return;
                        }
                        let multi = e.modifiers.control || e.modifiers.shift;
                        if multi {
                            s.board.selected.select(id.clone(), true);
                            if !s.board.selected.ids.contains(&id) {
                                cx.notify();
                                return;
                            }
                        } else {
                            s.board.focus_item(&id)
                        }
                        s.board.drag = Some((Gesture::Move, e.position));
                        if is_note && !multi && e.click_count == 2 {
                            s.board.drag = None;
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
                    media::Tier::screen(w.max(h) * scale as f64),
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
                                s.board.drag = Some((
                                    if s.board.space {
                                        Gesture::Pan
                                    } else {
                                        Gesture::Resize
                                    },
                                    e.position,
                                ));
                            }),
                        ),
                );
            }
            area = area.child(card);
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
        if !state.panel.is_empty() {
            let mut edit = stack()
                .absolute()
                .w(px(270.))
                .bg(rgb(0x202028))
                .gap_2()
                .border_1()
                .border_color(rgba(0xffffff1a))
                .shadow_lg()
                .rounded_lg()
                .p_3()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    bar()
                        .justify_between()
                        .child(ui::heading(state.panel))
                        .child(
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
                            .min(f32::from(size.height) as f64 - 370.)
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
                let remove = state.panel == "删除画布";
                if remove {
                    edit = edit.child("将移除画布和便签，保留原素材。")
                }
                edit = edit.child(
                    button(
                        "submit",
                        if remove { "确认删除" } else { "保存" },
                        cx,
                        |s, _, cx| s.submit_board(cx),
                    )
                    .justify_center()
                    .bg(rgb(if remove { 0x762b3a } else { 0x244763 })),
                );
            }
            area = area.child(edit);
        }
        panel = panel.child(area);
        panel
    }
    pub fn end_drag(&mut self) {
        if let Some((mode, _)) = self.board.drag.take()
            && mode != Gesture::Marquee
        {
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
        grayscale: false,
        crop_json: None,
        note_text: String::new(),
    };
    let mut state = CanvasState {
        active: Some(Board {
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

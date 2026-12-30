use super::*;
use NodeKind::*;
use Port::*;
use folio_core::{
    ai,
    models::{BoardEdge as Edge, BoardNode as Node, NodeEndpoint as Port, NodeKind},
};
type XY = (f64, f64);
fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}
#[derive(Default)]
pub(super) struct State {
    pub selected: Option<String>,
    pub wire: Option<Port>,
    menu: Option<String>,
    editor: Option<(String, Entity<InputState>)>,

    errors: HashMap<String, String>,
}
impl State {
    pub fn end_edit(&mut self) -> bool {
        self.editor.take().is_some()
    }
    pub fn dismiss(&mut self) {
        self.selected = None;
        self.menu = None;
        self.wire = None
    }
}
fn key(p: &Port) -> (bool, &str) {
    match p {
        ItemOutput { item_id } | ItemInput { item_id } => (true, item_id),
        NodeRefImageIn { node_id }
        | NodeTextOut { node_id }
        | NodePromptIn { node_id }
        | NodeImageOut { node_id } => (false, node_id),
    }
}
fn node<'a>(b: &'a Board, id: &str) -> Option<&'a Node> {
    b.nodes.iter().find(|n| n.id == id)
}
fn node_mut<'a>(b: &'a mut Board, id: &str) -> Option<&'a mut Node> {
    b.nodes.iter_mut().find(|n| n.id == id)
}
fn pos(b: &Board, p: &Port) -> Option<XY> {
    let (is_item, id) = key(p);
    if is_item {
        let i = b.items.iter().find(|i| i.id == id && i.kind == "image")?;
        return Some((
            if matches!(p, ItemOutput { .. }) {
                i.x + i.width
            } else {
                i.x
            },
            i.y + i.height * 0.5,
        ));
    }
    let n = node(b, id)?;
    match p {
        NodePromptIn { .. } => Some((n.x, n.y + 62.)),
        NodeRefImageIn { .. } => Some((n.x, n.y + 99.)),
        NodeTextOut { .. } if n.kind == Agent => Some((n.x + n.w, n.y + n.h * 0.5)),
        NodeImageOut { .. } if n.kind == ImageGen => Some((n.x + n.w, n.y + n.h * 0.5)),
        _ => None,
    }
}
fn compatible(b: &Board, from: &Port, to: &Port) -> bool {
    if !matches!(
        (from, to),
        (ItemOutput { .. }, NodeRefImageIn { .. })
            | (NodeTextOut { .. }, NodePromptIn { .. })
            | (NodeImageOut { .. }, ItemInput { .. })
    ) || pos(b, from).is_none()
        || pos(b, to).is_none()
        || b.edges
            .iter()
            .any(|e| &e.to == to && (&e.from == from || matches!(to, ItemInput { .. })))
    {
        return false;
    }
    let mut pending = vec![key(to)];
    let mut visited = HashSet::new();
    while let Some(k) = pending.pop() {
        if k == key(from) {
            return false;
        }
        if visited.insert(k) {
            pending.extend(
                b.edges
                    .iter()
                    .filter(|e| key(&e.from) == k)
                    .map(|e| key(&e.to)),
            )
        }
    }
    true
}
fn connect(b: &mut Board, from: Port, to: Port) -> bool {
    if !compatible(b, &from, &to) {
        return false;
    }
    b.edges.push(Edge {
        id: uid(),
        from,
        to,
    });
    true
}
pub(super) fn prune(b: &mut Board) {
    let mut edges = std::mem::take(&mut b.edges);
    edges.retain(|e| pos(b, &e.from).is_some() && pos(b, &e.to).is_some());
    b.edges = edges
}
fn add(b: &mut Board, kind: NodeKind, (x, y): XY) -> String {
    let id = uid();
    let mut n = Node {
        id: id.clone(),
        kind,
        x,
        y,
        ..Node::default()
    };
    if kind == Agent {
        n.title = "Agent".into();
        n.h = 390.
    }
    b.nodes.push(n);
    id
}
fn target(p: &Port, id: String) -> Port {
    if matches!(p, ItemOutput { .. }) {
        NodeRefImageIn { node_id: id }
    } else {
        NodePromptIn { node_id: id }
    }
}
fn route(b: &mut Board, source: Port, kind: NodeKind, at: XY) -> String {
    let id = b
        .nodes
        .iter()
        .filter(|n| n.kind == kind && compatible(b, &source, &target(&source, n.id.clone())))
        .min_by(|a, d| {
            let dist = |n: &Node| (n.x - at.0).hypot(n.y - at.1);
            dist(a).total_cmp(&dist(d))
        })
        .map(|n| n.id.clone())
        .unwrap_or_else(|| add(b, kind, at));
    let to = target(&source, id.clone());
    connect(b, source, to);
    id
}
fn inputs<'a>(b: &'a Board, n: &Node) -> (String, Vec<&'a BoardItem>) {
    let mut text = vec![];
    let mut images = vec![];
    for e in b.edges.iter().filter(|e| key(&e.to) == (false, &n.id)) {
        match &e.from {
            NodeTextOut { node_id } => {
                if let Some(a) = node(b, node_id).filter(|a| !a.output_text.trim().is_empty()) {
                    text.push(a.output_text.as_str())
                }
            }
            ItemOutput { item_id } => {
                if let Some(i) = b.items.iter().find(|i| &i.id == item_id) {
                    images.push(i)
                }
            }
            _ => (),
        }
    }
    text.push(n.prompt.trim());
    (text.join("\n\n").trim().to_string(), images)
}
impl CanvasState {
    pub(super) fn move_node(&mut self, dx: f64, dy: f64) {
        if let Some(id) = &self.graph.selected
            && let Some(n) = self.active.as_mut().and_then(|b| node_mut(b, id))
        {
            n.x += dx / self.view.k;
            n.y += dy / self.view.k;
        }
    }
}
impl Studio {
    pub(super) fn node_action(&mut self, op: &str) -> bool {
        let (kind, link) = match op {
            "添加 AI 生图节点" => (ImageGen, false),
            "添加 Agent 节点" => (Agent, false),
            "作为参考图发到 AI 生图节点" => (ImageGen, true),
            "发给 Agent 节点分析" => (Agent, true),
            _ => return false,
        };
        self.finish_note();
        let st = &mut self.board;
        let Some(b) = &mut st.active else {
            return false;
        };
        let id = if link {
            let items = b
                .items
                .iter()
                .filter(|i| i.kind == "image" && st.selected.ids.contains(&i.id))
                .cloned()
                .collect::<Vec<_>>();
            let Some(i) = items.first() else { return true };
            let id = route(
                b,
                ItemOutput {
                    item_id: i.id.clone(),
                },
                kind,
                (i.x + i.width + 80., i.y),
            );
            for i in items.iter().skip(1) {
                connect(
                    b,
                    ItemOutput {
                        item_id: i.id.clone(),
                    },
                    NodeRefImageIn {
                        node_id: id.clone(),
                    },
                );
            }
            id
        } else {
            add(b, kind, st.view.world(st.point))
        };
        st.panel = "";
        st.ink.tool = Tool::Off;
        st.selected = Default::default();
        st.graph.selected = Some(id);
        self.save_board();
        true
    }
    pub(crate) fn remove_selected_node(&mut self) -> bool {
        let Some(id) = self.board.graph.selected.take() else {
            return false;
        };
        if let Some(b) = &mut self.board.active {
            b.nodes.retain(|n| n.id != id);
            prune(b)
        }
        self.ai.running.remove(&id);
        self.board.graph.errors.remove(&id);
        self.save_board();
        true
    }
    fn change_node(&mut self, id: &str, f: impl FnOnce(&mut Node)) {
        if let Some(n) = self.board.active.as_mut().and_then(|b| node_mut(b, id)) {
            f(n);
            self.save_board()
        }
    }
    fn edit_prompt(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        if self.board.graph.end_edit() {
            self.save_board()
        }
        let Some(n) = self.board.active.as_ref().and_then(|b| node(b, &id)) else {
            return;
        };
        let field = cx.new(|cx| {
            InputState::new(w, cx)
                .multi_line(true)
                .rows(3)
                .default_value(n.prompt.clone())
        });
        self.board.graph.editor = Some((id.clone(), field.clone()));
        cx.subscribe(&field, move |s, field, event, cx| {
            if !s
                .board
                .graph
                .editor
                .as_ref()
                .is_some_and(|(_, f)| f == &field)
            {
                return;
            }
            match event {
                InputEvent::Change => {
                    if let Some(n) = s.board.active.as_mut().and_then(|b| node_mut(b, &id)) {
                        n.prompt = field.read(cx).value().to_string()
                    }
                }
                InputEvent::Blur => {
                    s.board.graph.editor = None;
                    s.save_board();
                    cx.notify()
                }
                _ => (),
            }
        })
        .detach();
        field.update(cx, |i, cx| i.focus(w, cx))
    }
    pub(crate) fn finish_wire(&mut self, p: Point<Pixels>) {
        let st = &mut self.board;
        let Some(source) = st.graph.wire.take() else {
            return;
        };
        let (x, y) = st.view.world(st.local(p));
        let radius = 12. / st.view.k.min(1.);
        let Some(b) = &mut st.active else { return };
        let Some(to) = ports(b).into_iter().find(|port| {
            matches!(
                port,
                ItemInput { .. } | NodePromptIn { .. } | NodeRefImageIn { .. }
            ) && pos(b, port).is_some_and(|(u, v)| (u - x).hypot(v - y) < radius)
        }) else {
            return;
        };
        if connect(b, source, to) {
            self.save_board()
        } else {
            self.error("端口类型不匹配、重复连线或形成循环")
        }
    }
}
fn ports(b: &Board) -> Vec<Port> {
    let mut out = vec![];
    for i in b.items.iter().filter(|i| i.kind == "image") {
        out.push(ItemOutput {
            item_id: i.id.clone(),
        });
        out.push(ItemInput {
            item_id: i.id.clone(),
        })
    }
    for n in &b.nodes {
        let node_id = n.id.clone();
        out.push(NodePromptIn {
            node_id: node_id.clone(),
        });
        out.push(NodeRefImageIn {
            node_id: node_id.clone(),
        });
        out.push(if n.kind == Agent {
            NodeTextOut { node_id }
        } else {
            NodeImageOut { node_id }
        })
    }
    out
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum LineMode {
    #[default]
    All,
    Compact,
    Hidden,
}
impl LineMode {
    pub(super) fn next(self) -> Self {
        match self {
            Self::All => Self::Compact,
            Self::Compact => Self::Hidden,
            Self::Hidden => Self::All,
        }
    }
}

fn line_pairs(st: &CanvasState) -> Vec<(XY, XY)> {
    let Some(b) = &st.active else { return vec![] };
    let selected = |port: &Port| match key(port) {
        (true, id) => st.selected.ids.contains(id),
        (false, id) => st.graph.selected.as_deref() == Some(id),
    };
    let mut pairs = Vec::new();
    if st.line_mode != LineMode::Hidden {
        pairs.extend(
            b.edges
                .iter()
                .filter(|e| st.line_mode == LineMode::All || selected(&e.from) || selected(&e.to))
                .filter_map(|e| Some((pos(b, &e.from)?, pos(b, &e.to)?))),
        );
    }
    // A live drag is feedback for the current gesture, independent of saved edges.
    if let Some(p) = &st.graph.wire
        && let Some(start) = pos(b, p)
    {
        pairs.push((start, st.view.world(st.point)));
    }
    pairs
}

pub(super) fn lines(area: Div, st: &CanvasState) -> Div {
    let v = st.view;
    let pairs = line_pairs(st);
    if pairs.is_empty() {
        return area;
    }
    area.child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let point_at =
                    |(x, y): XY| bounds.origin + point(coord(x * v.k + v.x), coord(y * v.k + v.y));
                for (start, end) in pairs {
                    let a = point_at(start);
                    let b = point_at(end);
                    let offset = point(
                        coord(((end.0 - start.0).abs() * 0.45).max(44.) * v.k),
                        px(0.),
                    );
                    let mut path = PathBuilder::stroke(px(1.8));
                    path.move_to(a);
                    path.cubic_bezier_to(b, a + offset, b - offset);
                    if let Ok(line) = path.build() {
                        window.paint_path(line, rgba(0x72bce7ca))
                    }
                }
            },
        )
        .absolute()
        .size_full(),
    )
}

fn reference(a: Arc<Asset>, item: BoardItem, gray: bool) -> Result<Vec<u8>, String> {
    let rgba = depth::collage_pixels(a, item, None, gray)
        .map_err(|e| format!("参考图原图处理失败：{e}"))?;
    let mut png = std::io::Cursor::new(vec![]);
    rgba.write_to(&mut png, image::ImageFormat::Png)
        .map_err(|_| "参考图编码失败")?;
    Ok(png.into_inner())
}
fn apply_output(b: &mut Board, id: &str, text: String, assets: Vec<Asset>, ratio: &str) {
    let Some(n) = node_mut(b, id) else { return };
    n.output_text = text;
    n.output_asset_ids
        .extend(assets.iter().map(|a| a.id.clone()));
    let x = n.x + n.w + 82.;
    let mut y = n.y;
    for edge in &b.edges {
        if let (NodeImageOut { node_id }, ItemInput { item_id }) = (&edge.from, &edge.to)
            && node_id == id
            && let Some(i) = b.items.iter().find(|i| &i.id == item_id)
            && (i.x - x).abs() < 220.
        {
            y = y.max(i.y + i.height + 24.)
        }
    }
    for a in assets {
        let item_id = uid();
        // Keep the full native file. Some services support only square, portrait or landscape.
        let aspect = match ratio {
            "16:9" => 16. / 9.,
            "9:16" => 9. / 16.,
            "4:3" => 4. / 3.,
            "3:2" => 1.5,
            _ => 1.,
        };
        let height = 220. / aspect;
        let crop_json = a.width.zip(a.height).and_then(|(w, h)| {
            let native = w.max(1) as f64 / h.max(1) as f64;
            let cw = (aspect / native).min(1.);
            let ch = (native / aspect).min(1.);
            ((native - aspect).abs() > 0.001)
                .then(|| json!({"x":(1.-cw)/2.,"y":(1.-ch)/2.,"w":cw,"h":ch}).to_string())
        });
        b.items.push(BoardItem {
            id: item_id.clone(),
            kind: "image".into(),
            asset_id: Some(a.id),
            x,
            y,
            width: 220.,
            height,
            z_index: b.items.last().map_or(0, |i| i.z_index + 1),
            flip_x: false,
            grayscale: false,
            crop_json,
            depth_json: None,
            grade_json: None,
            note_text: String::new(),
        });
        connect(
            b,
            NodeImageOut { node_id: id.into() },
            ItemInput { item_id },
        );
        y += height + 24.;
    }
}
impl Studio {
    fn run_node(&mut self, id: String) {
        let st = &mut self.board;
        if self.ai.running.contains_key(&id) {
            return;
        }
        let Some(b) = &st.active else { return };
        let Some(n) = node(b, &id) else { return };
        let Some(c) = self
            .ai
            .providers
            .iter()
            .find(|p| {
                p.enabled
                    && p.kind.image() == (n.kind == ImageGen)
                    && Some(&p.id) == n.provider_id.as_ref()
            })
            .cloned()
        else {
            st.graph.errors.insert(id, "请先选择已启用的接口".into());
            return;
        };
        let (prompt, items) = inputs(b, n);
        if items.is_empty() && prompt.is_empty() {
            st.graph
                .errors
                .insert(id, "请输入提示词或连接上游输出".into());
            return;
        }
        let refs = items
            .into_iter()
            .map(|i| (external::resolve(i, &self.library), i.clone()))
            .collect::<Vec<_>>();
        let gray = b.global_grayscale;
        let board_id = b.id.clone();
        let ratio = n.aspect_ratio.clone();
        let count = if n.kind == ImageGen {
            n.count.clamp(1, 4)
        } else {
            1
        };
        let queue = self.services.queue.clone();
        let root = self.library.root.clone();
        let done = self.done.clone();
        let token = uid();
        self.ai.running.insert(id.clone(), token.clone());
        st.graph.errors.remove(&id);
        std::thread::spawn(move || {
            let mut assets = vec![];
            let mut text = String::new();
            let result = (|| -> Result<(), String> {
                let refs = refs
                    .into_iter()
                    .map(|(a, i)| reference(a.ok_or("找不到参考图原文件")?, i, gray))
                    .collect::<Result<Vec<_>, String>>()?;
                for _ in 0..count {
                    let out = ai::run(&c, &prompt, &refs, &ratio)?;
                    text.push_str(&out.text);
                    if c.kind.image() {
                        let bytes = out.images.into_iter().next().ok_or("未返回图片")?;
                        assets.push(queue.generated(root.clone(), &prompt, bytes)?)
                    }
                }
                Ok(())
            })();
            let _ = done.send(Box::new(move |s, _| {
                if s.ai.running.get(&id) != Some(&token) {
                    return;
                }
                s.ai.running.remove(&id);
                if s.library.root != root {
                    return;
                }
                let st = &mut s.board;
                if st.active.as_ref().is_some_and(|b| b.id == board_id) {
                    if st.active.as_ref().and_then(|b| node(b, &id)).is_none() {
                        return;
                    }
                    if let Err(e) = result {
                        st.graph.errors.insert(id.clone(), e);
                    }
                    if !assets.is_empty() || !text.is_empty() {
                        apply_output(st.active.as_mut().unwrap(), &id, text, assets, &ratio);
                        s.save_board()
                    }
                } else if let Some(db) = &s.db
                    && let Ok(mut b) = db.get_board_detail(board_id)
                    && node(&b, &id).is_some()
                {
                    if !assets.is_empty() || !text.is_empty() {
                        apply_output(&mut b, &id, text, assets, &ratio);
                        if let Err(e) = db.save_board_state(b) {
                            s.error(e)
                        }
                    }
                    if let Err(e) = result {
                        s.error(e)
                    }
                }
            }));
        });
    }
}

fn chip(
    n: &Node,
    key: &'static str,
    label: impl Into<SharedString>,
    k: f64,
    cx: &Context<Studio>,
    f: impl Fn(&mut Studio, String, &mut Window, &mut Context<Studio>) + 'static,
) -> Stateful<Div> {
    let id = n.id.clone();
    button(key, label, cx, move |s, w, cx| f(s, id.clone(), w, cx))
        .h(coord(28. * k))
        .px(coord(7. * k))
        .text_size(coord(12. * k))
}
impl Studio {
    pub(super) fn node_layer(&self, mut area: Div, cx: &Context<Self>) -> Div {
        let st = &self.board;
        let b = st.active.as_ref().unwrap();
        let v = st.view;
        let mut handles = self.bars.nodes.borrow_mut();
        let active: HashSet<_> = b.nodes.iter().map(|n| &n.id).collect();
        handles.retain(|id, _| active.contains(id));
        for (index, n) in b.nodes.iter().enumerate() {
            let x = n.x * v.k + v.x;
            let y = n.y * v.k + v.y;
            let size = st.region.get().size;
            if x + n.w * v.k < 0.
                || y + n.h * v.k < 0.
                || x > f32::from(size.width).max(1920.) as f64
                || y > f32::from(size.height).max(1080.) as f64
            {
                continue;
            }
            let id = n.id.clone();
            let mut card = stack()
                .id(("node", index))
                .absolute()
                .left(coord(x))
                .top(coord(y))
                .w(coord(n.w * v.k))
                .h(coord(n.h * v.k))
                .rounded_lg()
                .bg(rgb(0x202129))
                .border_1()
                .border_color(rgb(if st.graph.selected.as_ref() == Some(&id) {
                    0x38bdf8
                } else {
                    0x414450
                }))
                .shadow_lg()
                .occlude()
                .overflow_hidden()
                .text_size(coord(12. * v.k))
                .line_height(coord(17. * v.k))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        s.board.selected = Default::default();
                        s.board.graph.selected = Some(id.clone());
                        cx.notify()
                    }),
                )
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
            let id = n.id.clone();
            let k = v.k;
            let title = bar()
                .flex_shrink_0()
                .cursor(CursorStyle::OpenHand)
                .h(coord(38. * k))
                .px(coord(8. * k))
                .child(icon(if n.kind == Agent { "nodes" } else { "collage" }).size(coord(16. * k)))
                .child(n.title.clone())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        s.finish_note();
                        w.focus(&s.focus);
                        s.board.selected = Default::default();
                        s.board.graph.selected = Some(id.clone());
                        s.board.graph.menu = None;
                        s.board.drag = Some((Gesture::Node, e.position));
                        cx.notify()
                    }),
                );
            if k < 0.5 {
                area = area.child(card.child(title));
                continue;
            }
            let providers = self
                .ai
                .providers
                .iter()
                .filter(|p| p.enabled && p.kind.image() == (n.kind == ImageGen))
                .collect::<Vec<_>>();
            let label = providers
                .iter()
                .find(|p| Some(&p.id) == n.provider_id.as_ref())
                .map(|p| p.name.as_str())
                .unwrap_or(if providers.is_empty() {
                    "去设置添加接口"
                } else {
                    "选择接口"
                });
            let empty = providers.is_empty();
            let selector = chip(
                n,
                "provider",
                format!("{label}  ▾"),
                k,
                cx,
                move |s, id, w, cx| {
                    if empty {
                        s.settings_tab(5, w, cx)
                    } else if s.board.graph.menu.take() != Some(id.clone()) {
                        s.bars.providers = Default::default();
                        s.board.graph.menu = Some(id)
                    }
                },
            )
            .min_w_0()
            .flex_1()
            .truncate()
            .bg(rgb(0x17181e));
            card = card.child(
                bar()
                    .bg(rgb(0x292c35))
                    .flex_shrink_0()
                    .child(title)
                    .child(selector)
                    .child(chip(n, "remove", "×", k, cx, |s, id, _, _| {
                        s.board.graph.selected = Some(id);
                        s.remove_selected_node();
                    })),
            );
            let mut content = stack().p(coord(12. * k)).gap(coord(7. * k)).flex_1();
            let scrolls = handles.entry(n.id.clone()).or_default();
            for is_text in [true, false] {
                let mut tags = bar()
                    .id(if is_text { "text-in" } else { "image-in" })
                    .flex_shrink_0()
                    .h(coord(29. * k))
                    .text_color(rgb(if is_text { 0xa5b4fc } else { 0x7dd3fc }))
                    .child(if is_text { "提示词" } else { "参考图" });
                for (i, e) in b.edges.iter().enumerate().filter(|(_, e)| {
                    key(&e.to) == (false, &n.id) && matches!(e.to, NodePromptIn { .. }) == is_text
                }) {
                    let edge = e.id.clone();
                    let label = match &e.from {
                        NodeTextOut { node_id } => {
                            if node(b, node_id).is_some_and(|a| !a.output_text.is_empty()) {
                                "Agent · 自动融合"
                            } else {
                                "Agent · 暂无输出"
                            }
                        }
                        _ => "原图",
                    };
                    tags = tags.child(
                        button(
                            ("disconnect", i),
                            format!("{label} {} ×", i + 1),
                            cx,
                            move |s, _, _| {
                                if let Some(b) = &mut s.board.active {
                                    b.edges.retain(|e| e.id != edge);
                                    s.save_board()
                                }
                            },
                        )
                        .bg(rgb(0x313744))
                        .h(coord(24. * k))
                        .px(coord(5. * k)),
                    )
                }
                // Distinct call sites keep the scrollbar element IDs independent.
                let frame = stack().flex_shrink_0();
                content = content.child(if is_text {
                    ui::horizontal(frame, &scrolls.text, tags)
                } else {
                    ui::horizontal(frame, &scrolls.images, tags)
                })
            }
            let prompt = div()
                .h(coord(80. * k))
                .flex_shrink_0()
                .bg(rgb(0x14151b))
                .rounded_md()
                .overflow_hidden();
            content = content.child(
                if let Some((_, field)) = st.graph.editor.as_ref().filter(|(id, _)| id == &n.id) {
                    prompt.child(Input::new(field).h_full())
                } else {
                    let id = n.id.clone();
                    prompt
                        .p(coord(8. * k))
                        .cursor(CursorStyle::IBeam)
                        .text_color(rgb(if n.prompt.is_empty() {
                            0x969aab
                        } else {
                            0xe4e4e7
                        }))
                        .child(if n.prompt.is_empty() {
                            "点击输入多行提示词…".into()
                        } else {
                            n.prompt.clone()
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _: &MouseDownEvent, w, cx| {
                                s.edit_prompt(id.clone(), w, cx);
                                cx.notify()
                            }),
                        )
                },
            );
            let busy = self.ai.running.contains_key(&n.id);
            let label = match (n.kind, busy) {
                (ImageGen, true) => "生成中…",
                (ImageGen, false) => "生成图片",
                (Agent, true) => "运行中…",
                (Agent, false) => "运行 Agent",
            };
            let run = chip(n, "run", label, k, cx, |s, id, _, _| s.run_node(id))
                .bg(rgb(0x225f8b))
                .justify_center()
                .flex_1();
            if n.kind == ImageGen {
                let ratio = chip(
                    n,
                    "ratio",
                    format!("画幅  {}", n.aspect_ratio),
                    k,
                    cx,
                    |s, id, _, _| {
                        s.change_node(&id, |n| {
                            let ratios = ["1:1", "16:9", "9:16", "4:3", "3:2"];
                            n.aspect_ratio = ratios[(ratios
                                .iter()
                                .position(|r| *r == n.aspect_ratio)
                                .unwrap_or(0)
                                + 1)
                                % 5]
                            .into()
                        })
                    },
                );
                let count = chip(
                    n,
                    "count",
                    format!("{} 张", n.count),
                    k,
                    cx,
                    |s, id, _, _| s.change_node(&id, |n| n.count = n.count % 4 + 1),
                );
                content = content.child(bar().child(ratio).child(count).child(run))
            } else {
                content = content.child(
                    bar()
                        .child(run)
                        .child(chip(n, "copy", "复制结果", k, cx, |s, id, _, cx| {
                            if let Some(n) = s.board.active.as_ref().and_then(|b| node(b, &id)) {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    n.output_text.clone(),
                                ))
                            }
                        }))
                        .child(chip(
                            n,
                            "link",
                            "连到生图节点",
                            k,
                            cx,
                            |s, id, _, _| {
                                if let Some(b) = &mut s.board.active
                                    && let Some(n) = node(b, &id)
                                {
                                    let at = (n.x + n.w + 80., n.y);
                                    route(b, NodeTextOut { node_id: id }, ImageGen, at);
                                    s.save_board()
                                }
                            },
                        )),
                )
            }
            let mut result = stack().id("node-result").flex_1().gap_1();
            if let Some(e) = st.graph.errors.get(&n.id) {
                result = result.child(div().text_color(rgb(0xfda4af)).child(e.clone()))
            }
            if !n.output_text.is_empty() {
                result = result.child(div().flex_shrink_0().child(n.output_text.clone()))
            }
            if n.kind == ImageGen && !n.output_asset_ids.is_empty() {
                result = result.child(format!("已入库 {} 张", n.output_asset_ids.len()))
            }
            card = card.child(content.child(ui::vertical(ui::fill(), &scrolls.result, result)));
            if st.graph.menu.as_ref() == Some(&n.id) {
                let mut list = stack()
                    .id("providers")
                    .w_full()
                    .max_h(coord(210. * k))
                    .occlude()
                    .bg(rgb(0x15161c))
                    .border_1()
                    .border_color(rgb(0x454751))
                    .rounded_md();
                for (i, p) in providers.into_iter().enumerate() {
                    let id = n.id.clone();
                    let provider = p.id.clone();
                    list = list.child(
                        button(
                            ("provider-option", i),
                            p.name.clone(),
                            cx,
                            move |s, _, _| {
                                s.board.graph.menu = None;
                                s.change_node(&id, |n| n.provider_id = Some(provider.clone()))
                            },
                        )
                        .truncate(),
                    )
                }
                card = card.child(
                    stack()
                        .absolute()
                        .top(coord(37. * k))
                        .right(coord(20. * k))
                        .w(coord(220. * k))
                        .child(ui::vertical(
                            stack().max_h(coord(210. * k)),
                            &self.bars.providers,
                            list,
                        )),
                )
            }
            area = area.child(card);
        }
        if !b.nodes.is_empty() && st.draft.is_none() && st.ink.tool == Tool::Off {
            for port in ports(b) {
                if let ItemOutput { item_id } | ItemInput { item_id } = &port
                    && !st.selected.ids.contains(item_id)
                    && !matches!(st.graph.wire, Some(NodeImageOut { .. }))
                    && !b.edges.iter().any(|e| e.from == port || e.to == port)
                {
                    continue;
                }
                let Some((x, y)) = pos(b, &port) else {
                    continue;
                };
                if let ItemInput { item_id } = &port
                    && st.selected.ids.contains(item_id)
                {
                    for (i, e) in b.edges.iter().enumerate().filter(|(_, e)| e.to == port) {
                        let id = e.id.clone();
                        area = area.child(
                            button(("detach-output", i), "来源 ×", cx, move |s, _, _| {
                                if let Some(b) = &mut s.board.active {
                                    b.edges.retain(|e| e.id != id);
                                    s.save_board()
                                }
                            })
                            .absolute()
                            .left(coord(x * v.k + v.x + 8.))
                            .top(coord(y * v.k + v.y - 13.))
                            .text_xs()
                            .bg(rgb(0x202129))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                        )
                    }
                }
                let out = matches!(
                    port,
                    ItemOutput { .. } | NodeTextOut { .. } | NodeImageOut { .. }
                );
                let text = matches!(port, NodeTextOut { .. } | NodePromptIn { .. });
                let radius = (6. * v.k).clamp(4., 9.);
                let mut dot = div()
                    .absolute()
                    .left(coord(x * v.k + v.x - radius))
                    .top(coord(y * v.k + v.y - radius))
                    .size(coord(radius * 2.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(0x14151a))
                    .bg(rgb(if text { 0xa5b4fc } else { 0x56c4ee }));
                if out {
                    dot = dot.cursor(CursorStyle::Crosshair).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            s.board.graph.wire = Some(port.clone());
                            s.board.point = s.board.local(e.position);
                            cx.notify()
                        }),
                    )
                }
                area = area.child(dot)
            }
        }

        area
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn old() -> Board {
        serde_json::from_value(json!({"id":"legacy","name":"旧画布","viewport_json":"{}","global_grayscale":false,"items":[{"id":"photo","kind":"image","asset_id":"original","x":10.0,"y":20.0,"width":30.0,"height":45.0,"z_index":0,"flip_x":true,"grayscale":true,"note_text":""}]})).unwrap()
    }
    fn text(id: &str) -> Port {
        NodeTextOut { node_id: id.into() }
    }
    fn prompt(id: &str) -> Port {
        NodePromptIn { node_id: id.into() }
    }
    #[core::prelude::v1::test]
    fn line_modes_filter_only_direct_connections() {
        let mut b = old();
        let first = route(
            &mut b,
            ItemOutput {
                item_id: "photo".into(),
            },
            Agent,
            (90., 20.),
        );
        let second = route(&mut b, text(&first), Agent, (540., 20.));
        let last = route(&mut b, text(&second), ImageGen, (990., 20.));
        let mut output = b.items[0].clone();
        output.id = "output".into();
        output.x = 1450.;
        b.items.push(output);
        assert!(connect(
            &mut b,
            NodeImageOut {
                node_id: last.clone()
            },
            ItemInput {
                item_id: "output".into()
            }
        ));
        node_mut(&mut b, &second).unwrap().output_text = "上游文本".into();
        let mut st = CanvasState {
            active: Some(b),
            ..Default::default()
        };
        assert_eq!(st.line_mode, LineMode::All);
        let all = line_pairs(&st);
        assert_eq!(all.len(), 4);
        st.line_mode = st.line_mode.next();
        assert_eq!(st.line_mode, LineMode::Compact);
        assert!(line_pairs(&st).is_empty());
        st.graph.selected = Some(second);
        assert_eq!(line_pairs(&st), all[1..3]);
        st.graph.selected = None;
        st.selected.select("photo".into(), false);
        assert_eq!(line_pairs(&st), all[..1]);
        st.selected.select("output".into(), true);
        assert_eq!(line_pairs(&st), [all[0], all[3]]);
        st.line_mode = st.line_mode.next();
        assert_eq!(st.line_mode, LineMode::Hidden);
        assert!(line_pairs(&st).is_empty());
        let board = st.active.as_ref().unwrap();
        assert_eq!(inputs(board, node(board, &first).unwrap()).1[0].id, "photo");
        assert_eq!(inputs(board, node(board, &last).unwrap()).0, "上游文本");
        st.line_mode = st.line_mode.next();
        assert_eq!(st.line_mode, LineMode::All);
        assert_eq!(line_pairs(&st), all);
    }

    #[core::prelude::v1::test]
    fn drag_preview_survives_every_line_mode() {
        let mut b = old();
        let id = add(&mut b, Agent, (10., 20.));
        route(&mut b, text(&id), ImageGen, (500., 20.));
        let mut st = CanvasState {
            active: Some(b),
            point: (210., 120.),
            view: View {
                x: 10.,
                y: 20.,
                k: 2.,
            },
            ..Default::default()
        };
        for mode in [LineMode::All, LineMode::Compact, LineMode::Hidden] {
            st.line_mode = mode;
            let mut expected = line_pairs(&st);
            st.graph.wire = Some(text(&id));
            expected.push(((370., 215.), (100., 50.)));
            assert_eq!(line_pairs(&st), expected);
            st.graph.wire = None;
        }
    }

    #[core::prelude::v1::test]
    fn legacy_and_history() {
        let mut b = old();
        assert!(b.nodes.is_empty() && b.edges.is_empty());
        let a = add(&mut b, Agent, (10., 20.));
        let n = route(&mut b, text(&a), ImageGen, (490., 20.));
        let mut st = CanvasState {
            active: Some(b.clone()),
            ..Default::default()
        };
        st.graph.selected = Some(n.clone());
        st.view.k = 2.;
        st.move_node(60., -8.);
        let current = st.active.as_mut().unwrap();
        let moved = node_mut(current, &n).unwrap();
        assert_eq!((moved.x, moved.y), (520., 16.));
        moved.prompt = "更新".into();
        let before = current.clone();
        current.nodes.retain(|node| node.id != n);
        prune(current);
        assert!(current.edges.is_empty());
        let library = Library {
            root: Default::default(),
            assets: vec![],
            folders: vec![],
            index: vec![],
        };
        st.undo = vec![old(), b.clone(), before.clone()];
        assert!(st.step_history(false, &library));
        assert_eq!(st.active.as_ref().unwrap().nodes, before.nodes);
        assert_eq!(st.active.as_ref().unwrap().edges, b.edges);
        assert!(st.step_history(false, &library));
        assert_eq!(st.active.as_ref().unwrap().nodes, b.nodes);
        assert!(st.step_history(false, &library));
        assert!(st.active.as_ref().unwrap().nodes.is_empty());
        for _ in 0..3 {
            assert!(st.step_history(true, &library))
        }
        let current = st.active.unwrap();
        assert!(current.edges.is_empty());
        assert!(node(&current, &n).is_none())
    }
    #[core::prelude::v1::test]
    fn types_and_cycles() {
        let mut b = old();
        let a = add(&mut b, Agent, (0., 0.));
        let c = add(&mut b, Agent, (500., 0.));
        let d = add(&mut b, ImageGen, (900., 0.));
        assert!(!connect(&mut b, text(&a), prompt(&a)));
        assert!(!connect(&mut b, text(&d), prompt(&a)));
        assert!(connect(&mut b, text(&a), prompt(&c)));
        assert!(!connect(&mut b, text(&a), prompt(&c)));
        assert!(!connect(&mut b, text(&c), prompt(&a)));
        assert!(connect(&mut b, text(&c), prompt(&d)));
        assert!(connect(
            &mut b,
            NodeImageOut { node_id: d },
            ItemInput {
                item_id: "photo".into()
            }
        ));
        assert!(!connect(
            &mut b,
            ItemOutput {
                item_id: "photo".into()
            },
            NodeRefImageIn { node_id: a }
        ));
    }
    #[core::prelude::v1::test]
    fn reference_and_output() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("full.png");
        let src = image::RgbaImage::from_fn(2048, 32, |x, _| {
            image::Rgba([if x < 768 { 0u8 } else { 255 }, 0, 0, 255])
        });
        src.save(&path).unwrap();
        let asset:Asset=serde_json::from_value(json!({"id":"result","name":"full.png","relativePath":"full.png","absPath":path,"folderId":"","fileType":"image","format":"png","sizeBytes":100,"rating":0,"pinned":false,"tags":[],"note":"","palette":[],"syncStatus":"","modifiedAt":"today","width":2048,"height":32})).unwrap();
        let mut b = old();
        let mut item = b.items[0].clone();
        item.crop_json = Some(json!({"x":0,"y":0,"w":0.5,"h":1}).to_string());
        let png = reference(Arc::new(asset.clone()), item, false).unwrap();
        let out = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(out.dimensions(), (1024, 32));
        let pixel = out.get_pixel(0, 0);
        assert_eq!(pixel[0], pixel[1]);
        assert!(pixel[0] > out.get_pixel(1023, 0)[0]);
        let id = add(&mut b, ImageGen, (7., 8.));
        apply_output(&mut b, &id, String::new(), vec![asset], "16:9");
        assert_eq!(b.edges.len(), 1);
        assert_eq!(b.nodes[0].output_asset_ids, ["result"]);
        assert_eq!(b.items[1].width / b.items[1].height, 16. / 9.);
        assert!(b.items[1].crop_json.is_some());
    }
    #[core::prelude::v1::test]
    fn upstream_inputs() {
        let mut b = old();
        let a = add(&mut b, Agent, (0., 0.));
        node_mut(&mut b, &a).unwrap().output_text = "构图".into();
        let d = route(&mut b, text(&a), ImageGen, (500., 0.));
        node_mut(&mut b, &d).unwrap().prompt = "光线".into();
        assert_eq!(
            route(
                &mut b,
                ItemOutput {
                    item_id: "photo".into()
                },
                ImageGen,
                (100., 0.)
            ),
            d
        );
        let (s, refs) = inputs(&b, node(&b, &d).unwrap());
        assert_eq!(s, "构图\n\n光线");
        assert_eq!(refs[0].id, "photo");
        assert!(refs[0].flip_x);
        b.edges.clear();
        assert_eq!(inputs(&b, node(&b, &d).unwrap()), ("光线".into(), vec![]))
    }
}

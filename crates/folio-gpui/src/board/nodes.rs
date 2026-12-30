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
pub(crate) struct State {
    pub selected: HashSet<String>,
    pub(super) mentions: mentions::Menu,
    viewed: HashMap<String, usize>,
    params: bool,
    hover: HashMap<Port, f64>,
    target: Option<Port>,
    last: Option<std::time::Instant>,
    pub wire: Option<Port>,
    // Cached only for highlighting. Always validate the current graph on drop.
    targets: HashSet<Port>,
    menu: Option<String>,
    editor: Option<(String, Entity<InputState>)>,

    errors: HashMap<String, String>,
}
impl State {
    pub fn end_edit(&mut self) -> bool {
        self.editor.take().is_some()
    }
    pub fn dismiss(&mut self) {
        self.selected.clear();
        self.close_menus();
    }
    pub fn close_menus(&mut self) {
        self.params = false;
        self.menu = None;
        self.targets.clear();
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
        let i = b.items.iter().find(|i| {
            i.id == id
                && (i.kind == "image" || (i.kind == "note" && matches!(p, ItemOutput { .. })))
        })?;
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
        NodePromptIn { .. } | NodeRefImageIn { .. } if n.kind == ImageGen => {
            Some((n.x, n.y + (n.h + 34.) / 2.))
        }
        NodePromptIn { .. } => Some((n.x, n.y + 62.)),
        NodeRefImageIn { .. } => Some((n.x, n.y + 99.)),
        NodeTextOut { .. } if n.kind == Agent => Some((n.x + n.w, n.y + n.h * 0.5)),
        NodeImageOut { .. } if n.kind == ImageGen => Some((n.x + n.w, n.y + (n.h + 34.) / 2.)),
        _ => None,
    }
}
fn normalize_wire(b: &Board, a: &Port, c: &Port) -> Option<(Port, Port)> {
    let (from, to) = if matches!(
        a,
        ItemInput { .. } | NodeRefImageIn { .. } | NodePromptIn { .. }
    ) {
        (c, a)
    } else {
        (a, c)
    };
    let mut to = to.clone();
    if let NodeRefImageIn { node_id } = &to {
        let text = matches!(from, NodeTextOut { .. })
            || matches!(from,ItemOutput{item_id} if b.items.iter().any(|i|i.id==*item_id&&i.kind=="note"));
        if text && node(b, node_id)?.kind == ImageGen {
            to = NodePromptIn {
                node_id: node_id.clone(),
            }
        }
    }
    compatible(b, from, &to).then(|| (from.clone(), to))
}
fn compatible(b: &Board, from: &Port, to: &Port) -> bool {
    if let ItemOutput { item_id } = from {
        let note = b.items.iter().any(|i| i.id == *item_id && i.kind == "note");
        if note != matches!(to, NodePromptIn { .. }) {
            return false;
        }
    }
    if !matches!(
        (from, to),
        (ItemOutput { .. }, NodePromptIn { .. })
            | (NodeImageOut { .. }, NodeRefImageIn { .. })
            | (ItemOutput { .. }, NodeRefImageIn { .. })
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
    let Some((from, to)) = normalize_wire(b, &from, &to) else {
        return false;
    };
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
    if kind == ImageGen {
        set_ratio(&mut n, "auto");
    }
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
fn output_index(n: &Node, state: &State) -> usize {
    state
        .viewed
        .get(&n.id)
        .copied()
        .filter(|i| *i < n.output_asset_ids.len())
        .unwrap_or_else(|| n.output_asset_ids.len().saturating_sub(1))
}
fn ref_item(b: &Board, port: &Port, state: &State) -> Option<BoardItem> {
    match port {
        ItemOutput { item_id } => b.items.iter().find(|i| i.id == *item_id).cloned(),
        NodeImageOut { node_id } => {
            let n = node(b, node_id)?;
            let asset = n.output_asset_ids.get(output_index(n, state))?;
            // Transient source for the shared reference pipeline, never added to the board.
            let mut item = external::item("image", String::new(), n.w, n.h - 34.);
            item.asset_id = Some(asset.clone());
            Some(item)
        }
        _ => None,
    }
}
fn inputs(b: &Board, n: &Node, state: &State) -> (String, Vec<BoardItem>) {
    let mut text = vec![];
    let mut images = vec![];
    for e in b.edges.iter().filter(|e| key(&e.to) == (false, &n.id)) {
        match &e.from {
            NodeTextOut { node_id } => {
                if let Some(a) = node(b, node_id).filter(|a| !a.output_text.trim().is_empty()) {
                    text.push(a.output_text.clone())
                }
            }
            ItemOutput { .. } | NodeImageOut { .. } => {
                if let Some(i) = ref_item(b, &e.from, state) {
                    if i.kind == "note" {
                        text.push(i.note_text.trim().to_string())
                    } else {
                        images.push(i)
                    }
                }
            }
            _ => (),
        }
    }
    text.push(n.prompt.trim().to_string());
    (text.join("\n\n").trim().to_string(), images)
}
impl CanvasState {
    pub(super) fn move_node(&mut self, dx: f64, dy: f64) {
        let Some(b) = &mut self.active else { return };
        let (dx, dy) = (dx / self.view.k, dy / self.view.k);
        for n in b
            .nodes
            .iter_mut()
            .filter(|n| self.graph.selected.contains(&n.id))
        {
            n.x += dx;
            n.y += dy
        }
        for i in b
            .items
            .iter_mut()
            .filter(|i| self.selected.ids.contains(&i.id))
        {
            if i.kind == "stroke" {
                paint::translate(i, dx, dy)
            } else {
                i.x += dx;
                i.y += dy
            }
        }
    }
    pub(super) fn delete_selection(&mut self) {
        if let Some(b) = &mut self.active {
            self.graph
                .viewed
                .retain(|id, _| !self.graph.selected.contains(id));
            b.nodes.retain(|n| !self.graph.selected.contains(&n.id));
            b.items.retain(|i| !self.selected.ids.contains(&i.id));
            prune(b);
        }
        self.selected = Default::default();
        self.graph.dismiss();
        self.grading = None;
    }
    fn pick_node(&mut self, id: String, e: &MouseDownEvent) {
        self.graph.close_menus();
        self.grading = None;
        self.collapse = None;
        if self.space {
            self.begin_drag(Gesture::Pan, e.position, MouseButton::Left);
            return;
        }
        if e.modifiers.control || e.modifiers.shift {
            if !self.graph.selected.insert(id.clone()) {
                self.graph.selected.remove(&id);
                return;
            }
        } else if self.graph.selected.contains(&id) {
            self.collapse = Some((true, id))
        } else {
            self.selected = Default::default();
            self.graph.selected = HashSet::from([id]);
        }
        self.begin_drag(Gesture::Node, e.position, MouseButton::Left)
    }
}
impl Studio {
    pub(super) fn node_action(&mut self, op: &str) -> bool {
        let (kind, link) = match op {
            "添加 AI 生图节点" => (ImageGen, false),

            "作为参考图发到 AI 生图节点" => (ImageGen, true),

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
        if let Some(n) = node_mut(b, &id) {
            if n.provider_id.is_none() {
                n.provider_id = self
                    .ai
                    .providers
                    .iter()
                    .find(|c| c.enabled && c.kind.image())
                    .map(|c| c.id.clone())
            }
        }
        st.graph.selected = HashSet::from([id]);
        st.reveal_creation();
        self.save_board();
        true
    }
    fn remove_node(&mut self, id: String) {
        self.board.graph.selected.remove(&id);
        if let Some(job) = self.ai.running.remove(&id) {
            job.cancel()
        }
        self.board.graph.viewed.remove(&id);
        self.board.graph.errors.remove(&id);
        if let Some(b) = &mut self.board.active {
            b.nodes.retain(|n| n.id != id);
            prune(b)
        }
        self.save_board()
    }
    fn change_node(&mut self, id: &str, f: impl FnOnce(&mut Node)) {
        if let Some(n) = self.board.active.as_mut().and_then(|b| node_mut(b, id)) {
            let h = n.h;
            f(n);
            if n.h != h {
                self.board.reveal_creation()
            }
            self.save_board()
        }
    }
    pub(super) fn insert_node_ref(
        &mut self,
        id: String,
        j: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let new = !self
            .board
            .graph
            .editor
            .as_ref()
            .is_some_and(|(current, _)| current == &id);
        if new {
            self.edit_prompt(id.clone(), w, cx)
        }
        self.board.graph.mentions.close();
        if let Some((_, f)) = &self.board.graph.editor {
            mentions::insert(f, j, new, w, cx);
            if let Some(n) = self.board.active.as_mut().and_then(|b| node_mut(b, &id)) {
                n.prompt = f.read(cx).value().to_string()
            }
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
                .placeholder("今天我们要创作什么")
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
                    s.board.graph.mentions.update(field.read(cx));
                    cx.notify();
                    if let Some(n) = s.board.active.as_mut().and_then(|b| node_mut(b, &id)) {
                        n.prompt = field.read(cx).value().to_string()
                    }
                }
                InputEvent::Blur => {
                    s.board.graph.mentions.close();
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
        st.graph.targets.clear();
        let Some(source) = st.graph.wire.take() else {
            return;
        };
        let (x, y) = st.view.world(st.local(p));
        let Some(b) = &mut st.active else { return };
        let Some(to) = near_port(b, (x, y), st.view.k, Some(&source)) else {
            if near_port(b, (x, y), st.view.k, None).is_some() {
                self.error("端口类型不匹配、重复连线或形成循环")
            }
            return;
        };
        let linked = normalize_wire(b, &source, &to).and_then(|(_, to)| match to {
            NodePromptIn { node_id } | NodeRefImageIn { node_id } => Some(node_id),
            _ => None,
        });
        if connect(b, source, to) {
            if let Some(id) = linked {
                st.selected = Default::default();
                st.graph.selected = HashSet::from([id]);
                st.reveal_creation();
            }
            self.save_board()
        } else {
            self.error("端口类型不匹配、重复连线或形成循环")
        }
    }
}
fn ports(b: &Board) -> Vec<Port> {
    let mut out = vec![];
    for i in b
        .items
        .iter()
        .filter(|i| matches!(i.kind.as_str(), "image" | "note"))
    {
        out.push(ItemOutput {
            item_id: i.id.clone(),
        });
        if i.kind == "note" {
            continue;
        }
        out.push(ItemInput {
            item_id: i.id.clone(),
        })
    }
    for n in &b.nodes {
        let node_id = n.id.clone();
        if n.kind == Agent {
            out.push(NodePromptIn {
                node_id: node_id.clone(),
            });
        }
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
        (false, id) => st.graph.selected.contains(id),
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
        let end = st
            .graph
            .target
            .as_ref()
            .filter(|t| normalize_wire(b, p, t).is_some())
            .and_then(|t| pos(b, t))
            .unwrap_or_else(|| st.view.world(st.point));
        pairs.push(
            if matches!(
                p,
                NodeRefImageIn { .. } | NodePromptIn { .. } | ItemInput { .. }
            ) {
                (end, start)
            } else {
                (start, end)
            },
        );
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

pub(super) fn reference(a: Arc<Asset>, item: BoardItem, gray: bool) -> Result<Vec<u8>, String> {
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
    if ratio == "auto"
        && n.aspect_ratio == "auto"
        && let Some((w, h)) = assets.last().and_then(|a| a.width.zip(a.height))
        && w > 0
        && h > 0
    {
        n.h = 34. + n.w * (h as f64 / w as f64).clamp(0.35, 2.5);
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
        if b.edges.iter().any(|e| {
            key(&e.to) == (false, &id)
                && matches!(e.from, NodeImageOut { .. })
                && ref_item(b, &e.from, &st.graph).is_none()
        }) {
            st.graph
                .errors
                .insert(id, "上游节点尚无可用图片，请先生成或断开连线".into());
            return;
        }
        let (prompt, items) = inputs(b, n, &st.graph);
        if items.is_empty() && prompt.is_empty() {
            st.graph
                .errors
                .insert(id, "请输入提示词或连接上游输出".into());
            return;
        }
        let refs = items
            .into_iter()
            .map(|i| (external::resolve(&i, &self.library), i))
            .collect::<Vec<_>>();
        let gray = b.global_grayscale;
        let board_id = b.id.clone();
        let quality = n.quality.clone();
        let resolution = ai::resolution(&n.resolution);
        let ratio = n.aspect_ratio.clone();
        let count = if n.kind == ImageGen {
            n.count.clamp(1, 4)
        } else {
            1
        };
        let queue = self.services.queue.clone();
        let root = self.library.root.clone();
        let done = self.done.clone();
        let token = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.ai
            .running
            .insert(id.clone(), generation::Job::new(token.clone(), 0, count));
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
                    let out = ai::run_with_options(
                        &c, &prompt, &refs, &ratio, &quality, resolution, &token,
                    )?;
                    text.push_str(&out.text);
                    if c.kind.image() {
                        let bytes = out.images.into_iter().next().ok_or("未返回图片")?;
                        if token.load(std::sync::atomic::Ordering::Acquire) {
                            break;
                        }
                        assets.push(queue.generated(root.clone(), &prompt, bytes)?);
                        let key = id.clone();
                        let signal = token.clone();
                        let _ = done.send(Box::new(move |s, cx| {
                            if let Some(job) =
                                s.ai.running
                                    .get_mut(&key)
                                    .filter(|j| Arc::ptr_eq(&j.stop, &signal))
                            {
                                job.advance();
                                cx.notify()
                            }
                        }));
                    }
                }
                Ok(())
            })();
            let task: Completion = Box::new(move |s, _| {
                if !s
                    .ai
                    .running
                    .get(&id)
                    .is_some_and(|j| Arc::ptr_eq(&j.stop, &token))
                {
                    return;
                }
                s.ai.running.remove(&id);
                let result = if token.load(std::sync::atomic::Ordering::Acquire) {
                    Ok(())
                } else {
                    result
                };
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
                        st.graph.viewed.remove(&id);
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
            });
            let _ = done.send(Box::new(move |s, cx| s.apply_when_idle(task, cx)));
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
    pub(super) fn node_layer(
        mut area: Div,
        st: &CanvasState,
        ai: &settings_ai::Panel,
        bars: &ui::Scrolls,
        library: &Library,
        decoder: &mut Decoder,
        cx: &Context<Self>,
    ) -> Div {
        let b = st.active.as_ref().unwrap();
        let v = st.view;
        let mut composer = None;
        let mut handles = bars.nodes.borrow_mut();
        if !handles.is_empty() && st.drag.is_none() {
            let active: HashSet<_> = b.nodes.iter().map(|n| &n.id).collect();
            handles.retain(|id, _| active.contains(id));
        }
        for (index, n) in b.nodes.iter().enumerate() {
            let x = n.x * v.k + v.x;
            let y = n.y * v.k + v.y;
            let size = st.region.get().size;
            if x + n.w * v.k < 0.
                || y + n.h * v.k < if show_card(st, n) { -215. } else { 0. }
                || x > f32::from(size.width).max(1920.) as f64
                || y > f32::from(size.height).max(1080.) as f64
            {
                continue;
            }
            let id = n.id.clone();
            let preview_node = n.kind == ImageGen;
            let mut card = stack()
                .group("node-frame")
                .id(("node", index))
                .absolute()
                .left(coord(x))
                .top(coord(y))
                .w(coord(n.w * v.k))
                .h(coord(n.h * v.k))
                .rounded_lg()
                .bg(rgb(0x202129))
                .border_1()
                .border_color(rgb(if st.graph.selected.contains(&id) {
                    0x38bdf8
                } else {
                    0x414450
                }))
                .overflow_hidden()
                .text_size(coord(12. * v.k))
                .line_height(coord(17. * v.k))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        if !preview_node {
                            return;
                        }
                        s.finish_note();
                        w.focus(&s.focus);
                        s.board.pick_node(id.clone(), e);
                        cx.notify()
                    }),
                )
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
            let k = v.k;
            if n.kind == ImageGen {
                let busy = ai.running.get(&n.id);
                let mut head = bar()
                    .h(coord(34. * k))
                    .px_2()
                    .flex_shrink_0()
                    .child(icon("image"))
                    .child(div().flex_1().truncate().child(n.title.clone()));
                if !st.moving() {
                    head = head.child(
                        chip(n, "remove", "×", k, cx, |s, id, _, _| s.remove_node(id))
                            .when(!st.graph.selected.contains(&n.id), |d| {
                                d.invisible().group_hover("node-frame", |d| d.visible())
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                    )
                }
                let mut preview = stack()
                    .relative()
                    .flex_1()
                    .bg(rgb(0x18181d))
                    .rounded_lg()
                    .overflow_hidden()
                    .justify_center()
                    .items_center();
                let current = output_index(n, &st.graph);
                if let Some(asset) = n
                    .output_asset_ids
                    .get(current)
                    .and_then(|id| library.assets.iter().find(|a| a.id == *id))
                {
                    preview = preview.child(if st.moving() {
                        agent::thumbnail(decoder.cached(asset))
                    } else {
                        agent::picture(decoder, asset)
                    })
                } else {
                    preview =
                        preview.child(icon("image").size(coord(44. * k)).text_color(rgb(0x505363)))
                }
                if let Some(job) = busy {
                    let key = n.id.clone();
                    preview = preview.child(
                        stack()
                            .absolute()
                            .inset_0()
                            .justify_center()
                            .bg(rgba(0x10101499))
                            .child(job.view(cx, move |s| {
                                if let Some(j) = s.ai.running.get(&key) {
                                    j.cancel();
                                }
                            })),
                    );
                } else if !st.moving() && !n.output_asset_ids.is_empty() {
                    let hidden = !st.graph.selected.contains(&n.id);
                    let node_id = n.id.clone();
                    preview = preview.child(
                        generation::expand(cx, move |s| {
                            if let Some(n) = s.board.active.as_ref().and_then(|b| node(b, &node_id))
                            {
                                let images: Vec<_> = n
                                    .output_asset_ids
                                    .iter()
                                    .filter_map(|id| {
                                        s.library.assets.iter().find(|a| &a.id == id).cloned()
                                    })
                                    .collect();
                                if let Some(selected) = n.output_asset_ids.get(current)
                                    && let Some(index) =
                                        images.iter().position(|a| &a.id == selected)
                                {
                                    s.preview_outputs(images, index)
                                }
                            }
                        })
                        .when(hidden, |d| {
                            d.invisible().group_hover("node-frame", |d| d.visible())
                        }),
                    );
                    let len = n.output_asset_ids.len();
                    if len > 1 {
                        let step = |key, label, next| {
                            chip(n, key, label, 1., cx, move |s, id, _, _| {
                                s.board.graph.viewed.insert(id, next);
                            })
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        };
                        preview = preview.child(
                            bar()
                                .absolute()
                                .bottom_2()
                                .rounded_full()
                                .bg(rgba(0x101018cf))
                                .text_xs()
                                .when(hidden, |d| {
                                    d.invisible().group_hover("node-frame", |d| d.visible())
                                })
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(step("older", "‹", (current + len - 1) % len))
                                .child(format!("{} / {}", current + 1, len))
                                .child(step("newer", "›", (current + 1) % len)),
                        );
                    }
                }
                area = area.child(
                    card.cursor(CursorStyle::OpenHand)
                        .child(head)
                        .child(preview),
                );
                if show_card(st, n) {
                    composer = Some(creation(st, n, ai, bars, library, decoder, cx));
                }
                continue;
            }
            let id = n.id.clone();

            let title = bar()
                .flex_shrink_0()
                .cursor(CursorStyle::OpenHand)
                .h(coord(38. * k))
                .px(coord(8. * k))
                .child(icon("nodes").size(coord(16. * k)))
                .child(n.title.clone())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        s.finish_note();
                        w.focus(&s.focus);
                        s.board.pick_node(id.clone(), e);
                        cx.notify()
                    }),
                );
            if k < 0.5 || st.drag.is_some() {
                area = area.child(card.child(title));
                continue;
            }
            let providers = ai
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
                        s.remove_node(id);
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
            let busy = ai.running.contains_key(&n.id);
            let label = if busy { "运行中…" } else { "运行 Agent" };
            let run = chip(n, "run", label, k, cx, |s, id, _, _| s.run_node(id))
                .bg(rgb(0x225f8b))
                .justify_center()
                .flex_1();
            content = content.child(
                bar()
                    .child(run)
                    .child(chip(n, "copy", "复制结果", k, cx, |s, id, _, cx| {
                        if let Some(n) = s.board.active.as_ref().and_then(|b| node(b, &id)) {
                            cx.write_to_clipboard(ClipboardItem::new_string(n.output_text.clone()))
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
            );
            let mut result = stack().id("node-result").flex_1().gap_1();
            if let Some(e) = st.graph.errors.get(&n.id) {
                result = result.child(div().text_color(rgb(0xfda4af)).child(e.clone()))
            }
            if !n.output_text.is_empty() {
                result = result.child(div().flex_shrink_0().child(n.output_text.clone()))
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
                            &bars.providers,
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
                    && !st.graph.targets.contains(&port)
                    && st.graph.target.as_ref() != Some(&port)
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
                let compatible = st.graph.targets.contains(&port);
                let text = matches!(port, NodeTextOut { .. } | NodePromptIn { .. });
                let progress = st.graph.hover.get(&port).copied().unwrap_or_default();
                let radius = port_radius(v.k, progress);
                let color = if compatible {
                    0x80f2cd
                } else if text {
                    0xa5b4fc
                } else {
                    0x56c4ee
                };
                let mut dot = div()
                    .absolute()
                    .left(coord(x * v.k + v.x - 12.))
                    .top(coord(y * v.k + v.y - 12.))
                    .size(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(coord(radius * 2. + 7.))
                            .rounded_full()
                            .bg(rgba(color << 8 | (progress * 58.) as u32))
                            .child(
                                div()
                                    .size(coord(radius * 2.))
                                    .rounded_full()
                                    .bg(rgb(0x171a21))
                                    .border(px(1.6))
                                    .border_color(rgb(color)),
                            ),
                    );
                {
                    dot = dot.cursor(CursorStyle::Crosshair).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            cx.stop_propagation();
                            s.finish_note();
                            w.focus(&s.focus);
                            s.board.graph.close_menus();
                            let Some(b) = &s.board.active else { return };
                            s.board.graph.targets = ports(b)
                                .into_iter()
                                .filter(|p| normalize_wire(b, &port, p).is_some())
                                .collect();
                            s.board.graph.target = None;
                            s.board.graph.wire = Some(port.clone());
                            s.board.point = s.board.local(e.position);
                            cx.notify()
                        }),
                    )
                }
                area = area.child(dot)
            }
        }

        area.children(composer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[core::prelude::v1::test]
    fn mixed_marquee_move_fit_and_delete() {
        let mut b = old();
        let a = route(
            &mut b,
            ItemOutput {
                item_id: "photo".into(),
            },
            ImageGen,
            (80., 30.),
        );
        let other = add(&mut b, ImageGen, (530., 30.));
        let far = add(&mut b, Agent, (4000., 2000.));
        let mut st = CanvasState {
            active: Some(b),
            point: (1100., 300.),
            ..Default::default()
        };
        st.view.k = 2.;
        st.marquee();
        assert_eq!(st.graph.selected, HashSet::from([a.clone(), other.clone()]));
        assert!(st.selected.ids.contains("photo"));
        st.move_node(40., 20.);
        let b = st.active.as_ref().unwrap();
        assert_eq!(b.items[0].x, 30.);
        assert_eq!(node(b, &a).unwrap().x, 100.);
        assert_eq!(node(b, &other).unwrap().y, 40.);
        assert_eq!(node(b, &far).unwrap().x, 4000.);
        st.region
            .set(Bounds::new(Point::default(), size(px(800.), px(600.))));
        st.fit_view(true, None);
        let v = st.transition.unwrap().1;
        assert!(v.x + 910. * v.k <= 800. && v.x + 30. * v.k >= 0. && v.x + 4000. * v.k > 800.);
        st.delete_selection();
        let b = st.active.unwrap();
        assert_eq!(b.nodes.len(), 1);
        assert!(b.items.is_empty() && b.edges.is_empty())
    }
    #[core::prelude::v1::test]
    fn additive_click_and_creation_visibility() {
        let mut b = old();
        let id = add(&mut b, ImageGen, (100., 50.));
        let n = b.nodes[0].clone();
        let mut st = CanvasState {
            active: Some(b),
            ..Default::default()
        };
        assert!(!show_card(&st, &n));
        let mut e = MouseDownEvent::default();
        st.pick_node(id.clone(), &e);
        assert!(show_card(&st, &n));
        assert!(!st.advance_drag(point(px(3.), px(0.))));
        assert!(st.take_commit().is_none());
        st.pick_node(id.clone(), &e);
        assert!(st.advance_drag(point(px(3.), px(1.))));
        assert!(!show_card(&st, &n));
        assert!(matches!(st.take_commit(), Some(Gesture::Node)));
        assert!(st.take_commit().is_none());
        assert!(show_card(&st, &n));
        st.pick_item("photo".into(), true, e.position);
        st.drag = None;
        assert!(!show_card(&st, &n));
        e.modifiers.control = true;
        st.pick_node(id.clone(), &e);
        assert!(st.graph.selected.is_empty());
        e.modifiers.control = false;
        e.modifiers.shift = true;
        st.pick_node(id, &e);
        assert!(st.selected.ids.contains("photo"));
        assert_eq!(st.graph.selected.len(), 1)
    }
    #[core::prelude::v1::test]
    fn port_hit_and_easing() {
        let mut b = old();
        let id = add(&mut b, ImageGen, (80., 0.));
        let input = NodeRefImageIn { node_id: id };
        let source = ItemOutput {
            item_id: "photo".into(),
        };
        assert_eq!(
            near_port(&b, (85., 99.), 2., Some(&source)),
            Some(input.clone())
        );
        assert!(near_port(&b, (65., 99.), 2., Some(&source)).is_none());
        assert_eq!(
            near_port(&b, (80., 62.), 1., Some(&source)),
            Some(input.clone())
        );
        let mut s = State {
            target: Some(input.clone()),
            ..Default::default()
        };
        assert!(s.advance(0.5));
        assert_eq!(port_radius(1., s.hover[&input]), 5.5);
        assert!(!s.advance(0.5));
        assert_eq!(port_radius(1., s.hover[&input]), 7.);
        s.target = None;
        assert!(s.advance(0.5));
        assert!(!s.advance(0.5));
        assert!(s.hover.is_empty());
        assert_eq!(port_radius(0.01, 0.), 3.5);
        assert_eq!(port_radius(50., 0.), 5.5)
    }
    #[core::prelude::v1::test]
    fn compact_metadata_and_native_aspect() {
        let mut b = old();
        let mut a = media::local_record(
            std::path::Path::new("demo.jpg"),
            "demo.jpg".into(),
            "image",
            "jpg".into(),
            0,
        );
        a.width = Some(1920);
        a.height = Some(1080);
        assert_eq!(
            media_info(&b.items[0], &a),
            (false, "demo.jpg".into(), "1920 × 1080".into(), "JPG".into())
        );
        b.items[0].asset_id = None;
        assert!(media_info(&b.items[0], &a).0);
        let id = add(&mut b, ImageGen, (0., 0.));
        apply_output(&mut b, &id, String::new(), vec![a], "auto");
        assert_eq!(b.items.len(), 1);
        assert_eq!(b.nodes[0].h, 34. + b.nodes[0].w * 9. / 16.);
    }
    #[core::prelude::v1::test]
    fn tall_node_keeps_composer_reachable() {
        let mut b = old();
        let id = add(&mut b, ImageGen, (950., 600.));
        set_ratio(node_mut(&mut b, &id).unwrap(), "9:16");
        let mut st = CanvasState {
            active: Some(b),
            ..Default::default()
        };
        st.graph.selected.insert(id);
        st.region
            .set(Bounds::new(Point::default(), size(px(800.), px(600.))));
        st.reveal_creation();
        let n = &st.active.as_ref().unwrap().nodes[0];
        assert_eq!(n.h, 674.);
        assert_eq!(n.y, 600.);
        assert!(st.view.y + n.y + n.h + 215. <= 600.);
    }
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
        st.graph.selected.insert(second);
        assert_eq!(line_pairs(&st), all[1..3]);
        st.graph.selected.clear();
        st.selected.select("photo".into(), false);
        assert_eq!(line_pairs(&st), all[..1]);
        st.selected.select("output".into(), true);
        assert_eq!(line_pairs(&st), [all[0], all[3]]);
        st.line_mode = st.line_mode.next();
        assert_eq!(st.line_mode, LineMode::Hidden);
        assert!(line_pairs(&st).is_empty());
        let board = st.active.as_ref().unwrap();
        assert_eq!(
            inputs(board, node(board, &first).unwrap(), &State::default()).1[0].id,
            "photo"
        );
        assert_eq!(
            inputs(board, node(board, &last).unwrap(), &State::default()).0,
            "上游文本"
        );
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
        st.graph.selected.insert(n.clone());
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
    fn snap_and_reference_placement() {
        let mut b = old();
        let id = add(&mut b, ImageGen, (314., 20.));
        let n = node(&b, &id).unwrap();
        assert_eq!(free_spot(&b, n, 120.), (10., 89.));
        let p = NodeRefImageIn {
            node_id: id.clone(),
        };
        let dest = near_port(&b, (15., 25.), 2., Some(&p)).unwrap();
        let mut state = CanvasState::default();
        state.graph.wire = Some(p.clone());
        state.graph.target = Some(dest.clone());
        state.active = Some(b.clone());
        assert_eq!(
            line_pairs(&state),
            vec![(pos(&b, &dest).unwrap(), pos(&b, &p).unwrap())]
        );
        assert_eq!(available(&b, &id).count(), 1);
        assert!(connect(&mut b, p, dest));
        assert_eq!(available(&b, &id).count(), 0)
    }
    #[core::prelude::v1::test]
    fn bidirectional_note_and_chain() {
        let mut b = old();
        let a = add(&mut b, ImageGen, (200., 0.));
        let z = add(&mut b, ImageGen, (760., 0.));
        let mut note = b.items[0].clone();
        note.id = "note".into();
        note.kind = "note".into();
        note.note_text = "风景".into();
        note.x = 100.;
        b.items.push(note);
        let input = NodeRefImageIn { node_id: a.clone() };
        let target = near_port(&b, (110., 40.), 1., Some(&input)).unwrap();
        assert!(connect(&mut b, input.clone(), target.clone()));
        assert!(!connect(&mut b, target, input.clone()));
        assert_eq!(
            inputs(&b, node(&b, &a).unwrap(), &State::default()).0,
            "风景"
        );
        assert!(connect(
            &mut b,
            NodeRefImageIn { node_id: z.clone() },
            NodeImageOut { node_id: a.clone() }
        ));
        assert!(!connect(&mut b, NodeImageOut { node_id: z }, input));
        assert_eq!(
            ports(&b).iter().filter(|p| key(p) == (false, &a)).count(),
            2
        );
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
        assert!(b.edges.is_empty());
        assert_eq!(b.nodes[0].output_asset_ids, ["result"]);
        assert_eq!(b.items.len(), 1);
        let next = add(&mut b, ImageGen, (600., 0.));
        assert!(connect(
            &mut b,
            NodeImageOut { node_id: id },
            NodeRefImageIn {
                node_id: next.clone()
            }
        ));
        assert_eq!(
            inputs(&b, node(&b, &next).unwrap(), &State::default()).1[0]
                .asset_id
                .as_deref(),
            Some("result")
        );
        b.nodes[0].output_asset_ids.push("second".into());
        let mut state = State::default();
        assert_eq!(
            inputs(&b, &b.nodes[1], &state).1[0].asset_id.as_deref(),
            Some("second")
        );
        state.viewed.insert(b.nodes[0].id.clone(), 0);
        assert_eq!(
            inputs(&b, &b.nodes[1], &state).1[0].asset_id.as_deref(),
            Some("result")
        );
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
        let (s, refs) = inputs(&b, node(&b, &d).unwrap(), &State::default());
        assert_eq!(s, "构图\n\n光线");
        assert_eq!(refs[0].id, "photo");
        assert!(refs[0].flip_x);
        b.edges.clear();
        assert_eq!(
            inputs(&b, node(&b, &d).unwrap(), &State::default()),
            ("光线".into(), vec![])
        )
    }
}

fn port_radius(k: f64, t: f64) -> f64 {
    let base = (4. * k.sqrt()).clamp(3.5, 5.5);
    base + (7. - base) * t * t * (3. - 2. * t)
}
// Reject distant ports before allocating IDs or walking graph edges.
fn near_port(b: &Board, point: XY, k: f64, source: Option<&Port>) -> Option<Port> {
    let mut best = None;
    let mut distance = f64::INFINITY;
    let mut check = |p: Port, at: XY, inside: bool| {
        let d = (at.0 - point.0).hypot(at.1 - point.1) * k;
        if !(if source.is_some() {
            inside || d <= 28.
        } else {
            port_hit(point, at, k)
        }) {
            return;
        }
        if d < distance && source.is_none_or(|s| normalize_wire(b, s, &p).is_some()) {
            best = Some(p);
            distance = d
        }
    };
    let contains = |x: f64, y: f64, w: f64, h: f64| {
        (x..=x + w).contains(&point.0) && (y..=y + h).contains(&point.1)
    };
    for i in &b.items {
        if !matches!(i.kind.as_str(), "image" | "note") {
            continue;
        }
        let at = i.y + i.height / 2.;
        let inside = contains(i.x, i.y, i.width, i.height);
        if (point.1 - at).abs() * k > 28. && !inside {
            continue;
        }
        if i.kind == "image" {
            check(
                ItemInput {
                    item_id: i.id.clone(),
                },
                (i.x, at),
                inside,
            )
        }
        check(
            ItemOutput {
                item_id: i.id.clone(),
            },
            (i.x + i.width, at),
            inside,
        )
    }
    for n in &b.nodes {
        let inside = contains(n.x, n.y, n.w, n.h);
        let id = n.id.clone();
        let mut test = |p: Port| {
            if let Some(at) = pos(b, &p) {
                check(p, at, inside)
            }
        };
        if n.kind == Agent {
            test(NodePromptIn {
                node_id: id.clone(),
            });
            test(NodeTextOut {
                node_id: id.clone(),
            })
        } else {
            test(NodeImageOut {
                node_id: id.clone(),
            })
        }
        test(NodeRefImageIn { node_id: id })
    }
    best
}
fn port_hit(a: XY, b: XY, k: f64) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) * k <= 12.
}
impl CanvasState {
    pub(super) fn hover_ports(&mut self, w: &Window, cx: &Context<Studio>) {
        let Some(b) = &self.active else { return };
        if b.nodes.is_empty() {
            return;
        }
        let point = self.view.world(self.point);
        let target = near_port(b, point, self.view.k, self.graph.wire.as_ref());
        if target != self.graph.target || self.graph.wire.is_some() {
            self.graph.target = target;
            self.graph.last.get_or_insert_with(std::time::Instant::now);
            self.schedule_frame(w, cx)
        }
    }
    pub(super) fn animate_ports(&mut self, w: &Window) -> bool {
        if !self.region.get().contains(&w.mouse_position()) {
            self.graph.target = None
        }
        let now = std::time::Instant::now();
        let Some(prev) = self.graph.last.replace(now) else {
            self.graph.last = None;
            return false;
        };
        let more = self.graph.advance((now - prev).as_secs_f64() / 0.14);
        if !more {
            self.graph.last = None
        }
        more
    }
}
impl State {
    fn advance(&mut self, delta: f64) -> bool {
        if let Some(p) = &self.target {
            self.hover.entry(p.clone()).or_default();
        }
        let mut moving = false;
        self.hover.retain(|p, t| {
            let active = Some(p) == self.target.as_ref();
            *t = (*t + if active { delta } else { -delta }).clamp(0., 1.);
            moving |= *t > 0. && *t < 1.;
            *t > 0.
        });
        moving
    }
}
fn show_card(st: &CanvasState, n: &Node) -> bool {
    n.kind == ImageGen
        && st.graph.wire.is_none()
        && !st.moving()
        && st.selected.ids.is_empty()
        && st.graph.selected.len() == 1
        && st.graph.selected.contains(&n.id)
        && st.ink.tool == Tool::Off
        && st.panel.is_empty()
}
pub(super) fn normalize_previews(b: &mut Board) {
    for n in b
        .nodes
        .iter_mut()
        .filter(|n| n.kind == ImageGen && n.h == 330. && n.output_asset_ids.is_empty())
    {
        set_ratio(n, &n.aspect_ratio.clone())
    }
}
impl CanvasState {
    // Make a new or resized composer reachable without changing world coordinates.
    fn reveal_creation(&mut self) {
        let Some(n) = self
            .active
            .iter()
            .flat_map(|b| &b.nodes)
            .find(|n| show_card(self, n))
        else {
            return;
        };
        let size = self.region.get().size;
        let (w, h) = (f32::from(size.width) as f64, f32::from(size.height) as f64);
        if w < 1. || h < 1. {
            return;
        }
        let v = &mut self.view;
        let x = (n.x + n.w / 2.) * v.k + v.x;
        let y = (n.y + n.h) * v.k + v.y;
        let margin = 211_f64.min(w / 2.);
        v.x += x.clamp(margin, w - margin) - x;
        v.y += y.clamp(20., (h - 220.).max(20.)) - y;
        self.transition = None;
    }
}
fn set_ratio(n: &mut Node, r: &str) {
    n.aspect_ratio = r.into();
    n.h = 34.
        + n.w
            * match r {
                "16:9" => 9. / 16.,
                "9:16" => 16. / 9.,
                "4:3" => 0.75,
                "3:2" => 2. / 3.,
                "21:9" => 9. / 21.,
                _ => 1.,
            };
}
impl Studio {
    fn open_refs(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &self.board.active else { return };
        self.board.category = if available(b, &id).next().is_some() {
            "画布图片"
        } else {
            "素材库"
        }
        .into();
        self.board.panel = "参考图";
        self.board.graph.close_menus();
        self.bars.picker = Default::default();
        self.edit(String::new(), w, cx)
    }
    fn pick_reference(&mut self, id: String, item: Option<String>, asset: &Asset) {
        let Some(b) = &mut self.board.active else {
            return;
        };
        let Some(n) = node(b, &id) else { return };
        let item_id = if let Some(item) = item {
            item
        } else {
            let height = asset
                .width
                .zip(asset.height)
                .map_or(135., |(w, h)| 220. * h as f64 / w.max(1) as f64)
                .clamp(30., 1600.);
            let (x, y) = free_spot(b, n, height);
            let uid = uid();
            b.items.push(BoardItem {
                id: uid.clone(),
                kind: "image".into(),
                asset_id: Some(asset.id.clone()),
                width: 220.,
                height,
                x,
                y,
                z_index: b.items.last().map_or(0, |i| i.z_index + 1),
                flip_x: false,
                grayscale: false,
                crop_json: None,
                depth_json: None,
                grade_json: None,
                note_text: String::new(),
            });
            uid
        };
        if connect(b, ItemOutput { item_id }, NodeRefImageIn { node_id: id }) {
            self.board.panel = "";
            self.save_board()
        }
    }
    pub(super) fn reference_picker(&self, cx: &Context<Self>) -> Div {
        let st = &self.board;
        let Some(id) = st.graph.selected.iter().next().cloned() else {
            return div();
        };
        let b = st.active.as_ref().unwrap();
        let library = st.category == "素材库";
        let mut tabs = bar();
        for (j, label) in ["画布图片", "素材库"].into_iter().enumerate() {
            tabs = tabs.child(
                button(("refs-source", j), label, cx, move |s, w, cx| {
                    s.board.category = label.into();
                    s.bars.picker = Default::default();
                    if j == 1 {
                        s.field.update(cx, |f, cx| f.focus(w, cx));
                    }
                })
                .flex_1()
                .justify_center()
                .rounded_lg()
                .when(st.category == label, |v| v.bg(rgb(0x334355))),
            )
        }
        let mut panel = ui::inset()
            .on_mouse_down_out(cx.listener(|s, _, _, cx| {
                s.board.panel = "";
                cx.notify()
            }))
            .bg(rgb(0x1d1d22))
            .rounded_2xl()
            .w(px(418.))
            .max_w_full()
            .h(px(410.))
            .max_h_full()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(tabs);
        let q = self.value(cx).to_lowercase();
        let hits: Vec<_> = if library {
            panel = panel.child(Input::new(&self.field));
            self.library
                .assets
                .iter()
                .enumerate()
                .filter(|(i, a)| a.file_type == "image" && self.library.index[*i].matches(&q))
                .map(|(_, a)| (None, a.clone()))
                .collect()
        } else {
            available(b, &id)
                .filter_map(|i| Some((Some(i.id.clone()), external::resolve(i, &self.library)?)))
                .collect()
        };
        if hits.is_empty() {
            panel = panel.child(ui::heading("没有可添加的图片"))
        } else {
            panel = panel.child(ui::overlay(
                ui::fill(),
                &self.bars.picker,
                uniform_list(
                    "ref-grid",
                    hits.len().div_ceil(3),
                    cx.processor(move |s, rows: std::ops::Range<usize>, _, cx| {
                        rows.map(|r| {
                            let mut row = bar().h(px(108.)).pr_3();
                            for k in r * 3..(r * 3 + 3).min(hits.len()) {
                                let (item, a) = hits[k].clone();
                                let target = id.clone();
                                let thumb = agent::picture(&mut s.decoder, &a);
                                let name = a.name.clone();
                                row = row.child(
                                    button(("ref-pick", k), "", cx, move |s, _, _| {
                                        s.pick_reference(target.clone(), item.clone(), &a)
                                    })
                                    .flex_col()
                                    .w_1_3()
                                    .h(px(102.))
                                    .gap_1()
                                    .p_1()
                                    .child(
                                        div()
                                            .w_full()
                                            .h(px(72.))
                                            .rounded_md()
                                            .overflow_hidden()
                                            .child(thumb),
                                    )
                                    .child(div().w_full().truncate().text_xs().child(name)),
                                )
                            }
                            row
                        })
                        .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(self.bars.picker.clone())
                .size_full(),
            ))
        }
        div()
            .absolute()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000050))
            .occlude()
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    cx.stop_propagation();
                    s.board.panel = "";
                    w.focus(&s.focus);
                    cx.notify()
                }),
            )
            .child(panel)
    }
}
fn available<'a>(b: &'a Board, id: &'a str) -> impl Iterator<Item = &'a BoardItem> {
    let target = NodeRefImageIn { node_id: id.into() };
    b.items.iter().filter(move |i| {
        i.kind == "image"
            && compatible(
                b,
                &ItemOutput {
                    item_id: i.id.clone(),
                },
                &target,
            )
    })
}
fn free_spot(b: &Board, n: &Node, h: f64) -> XY {
    let x = n.x - 304.;
    let mut y = n.y;
    // Jump below every intersecting rectangle, including other nodes.
    loop {
        let mut next = y;
        let mut avoid = |left: f64, top: f64, width: f64, height: f64| {
            if left < x + 244.
                && left + width + 24. > x
                && top < y + h + 24.
                && top + height + 24. > y
            {
                next = next.max(top + height + 24.)
            }
        };
        for i in &b.items {
            avoid(i.x, i.y, i.width, i.height)
        }
        for i in &b.nodes {
            avoid(i.x, i.y, i.w, i.h)
        }
        if next == y {
            return (x, y);
        }
        y = next
    }
}
fn creation(
    st: &CanvasState,
    n: &Node,
    ai: &settings_ai::Panel,
    bars: &ui::Scrolls,
    lib: &Library,
    decoder: &mut Decoder,
    cx: &Context<Studio>,
) -> Div {
    let v = st.view;
    let b = st.active.as_ref().unwrap();
    let bounds = st.region.get().size;
    let width = (f32::from(bounds.width) as f64).clamp(1., 402.);
    let x = ((n.x + n.w / 2.) * v.k + v.x - width / 2.)
        .clamp(0., (f32::from(bounds.width) as f64 - width).max(0.));
    let y =
        ((n.y + n.h) * v.k + v.y + 10.).clamp(0., (f32::from(bounds.height) as f64 - 218.).max(0.));
    let mut card = stack()
        .absolute()
        .left(coord(x))
        .top(coord(y))
        .w(coord(width))
        .p_3()
        .gap_2()
        .rounded_2xl()
        .border_1()
        .border_color(rgba(0xffffff18))
        .bg(rgb(0x1f212a))
        .shadow_sm()
        .text_xs()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation());
    let mut refs = bar().id("creative-refs").h(px(44.)).w_full();
    let mut linked = false;
    let mut assets = vec![];
    for (j, e) in b
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| key(&e.to) == (false, &n.id))
    {
        let edge = e.id.clone();
        let mut tile = div()
            .relative()
            .size(px(42.))
            .rounded_lg()
            .overflow_hidden()
            .flex_shrink_0()
            .bg(rgb(0x313441));
        if let Some(item) = ref_item(b, &e.from, &st.graph) {
            linked = true;
            if item.kind == "note" {
                tile = tile
                    .w(px(108.))
                    .p_1()
                    .child(icon("note"))
                    .child(div().truncate().child(item.note_text.clone()))
            } else if let Some(a) = external::resolve(&item, lib) {
                tile = tile.child(mentions::tile(
                    Some(n.id.clone()),
                    assets.len(),
                    agent::picture(decoder, &a),
                    cx,
                ));
                assets.push(a)
            } else {
                tile = tile.child("缺图")
            }
        } else {
            tile = tile.child(icon("nodes"))
        }
        refs = refs.child(
            tile.child(
                button(("unlink", j), "×", cx, move |s, _, _| {
                    if let Some(b) = &mut s.board.active {
                        b.edges.retain(|e| e.id != edge);
                        s.save_board()
                    }
                })
                .absolute()
                .top_0()
                .right_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .size(px(17.))
                .px_0()
                .justify_center()
                .rounded_full()
                .bg(rgb(0x15151a)),
            ),
        )
    }
    refs = refs.child(
        chip(
            n,
            "attach-ref",
            if linked { "+" } else { "参考图" },
            1.,
            cx,
            |s, id, w, cx| s.open_refs(id, w, cx),
        )
        .child(icon("image"))
        .rounded_lg()
        .bg(rgb(0x30343e)),
    );
    card = card.child(ui::horizontal(stack(), &bars.creation, refs));
    let prompt = div().h(px(72.)).overflow_hidden().text_sm();
    card = card.child(
        if let Some((_, field)) = st.graph.editor.as_ref().filter(|(id, _)| id == &n.id) {
            mentions::wrap(
                prompt.child(Input::new(field).appearance(false).h_full()),
                &st.graph.mentions,
                true,
                &assets,
                decoder,
                cx,
            )
        } else {
            let id = n.id.clone();
            prompt
                .cursor(CursorStyle::IBeam)
                .when(n.prompt.is_empty(), |d| d.text_color(rgb(0x9498a7)))
                .child(if n.prompt.is_empty() {
                    "今天我们要创作什么".into()
                } else {
                    n.prompt.clone()
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        s.edit_prompt(id.clone(), w, cx);
                        cx.notify()
                    }),
                )
        },
    );
    if let Some(err) = st.graph.errors.get(&n.id) {
        card = card.child(div().text_color(rgb(0xfda4af)).child(err.clone()))
    }
    let providers = ai
        .providers
        .iter()
        .filter(|c| c.enabled && c.kind.image())
        .collect::<Vec<_>>();
    let current = providers
        .iter()
        .copied()
        .find(|c| Some(&c.id) == n.provider_id.as_ref());
    let label = current.map(icons::friendly_model_name).unwrap_or_else(|| {
        if providers.is_empty() {
            "去配置接口".into()
        } else {
            "选择模型".into()
        }
    });
    let busy = ai.running.contains_key(&n.id);
    let mut menu = None;
    if st.graph.params {
        let id = n.id.clone();
        menu = Some(agent::params(
            &n.quality,
            &n.resolution,
            &n.aspect_ratio,
            n.count,
            true,
            cx,
            move |s, group, val| {
                s.change_node(&id, |n| match group {
                    0 => n.quality = val.into(),
                    1 => set_ratio(n, val),
                    3 => n.resolution = val.into(),
                    _ => n.count = val.parse().unwrap_or(1),
                })
            },
        ))
    } else if st.graph.menu.as_ref() == Some(&n.id) {
        let mut list = stack().id("image-providers").max_h(px(155.));
        for (j, p) in providers.iter().enumerate() {
            let provider = p.id.clone();
            let id = n.id.clone();
            list = list.child(
                button(("image-provider", j), "", cx, move |s, _, _| {
                    s.board.graph.close_menus();
                    s.change_node(&id, |n| n.provider_id = Some(provider.clone()))
                })
                .map(|d| icons::model_row(d, p)),
            )
        }
        menu = Some(ui::vertical(stack().max_h(px(155.)), &bars.providers, list))
    }
    let empty = providers.is_empty();
    card = card.child(
        bar()
            .child(
                chip(
                    n,
                    "options",
                    format!(
                        "{} · {} · {} 张 ▾",
                        ai::resolution(&n.resolution),
                        n.aspect_ratio,
                        n.count
                    ),
                    1.,
                    cx,
                    |s, _, _, _| {
                        s.board.graph.menu = None;
                        s.board.graph.params ^= true
                    },
                )
                .rounded_full()
                .bg(rgb(0x2d303a)),
            )
            .child(
                chip(n, "model", "", 1., cx, move |s, id, w, cx| {
                    if empty {
                        s.settings_tab(5, w, cx)
                    } else {
                        s.board.graph.params = false;
                        if s.board.graph.menu.take().is_none() {
                            s.board.graph.menu = Some(id)
                        }
                    }
                })
                .flex_1()
                .min_w_0()
                .rounded_full()
                .bg(rgb(0x2d303a))
                .map(|d| {
                    if let Some(p) = current {
                        icons::model_row(d, p)
                    } else {
                        d.child(icon("cube3d"))
                            .child(div().flex_1().truncate().child(label))
                    }
                })
                .child("▾"),
            )
            .child(
                chip(
                    n,
                    "create",
                    if busy { "生成中…" } else { "生成" },
                    1.,
                    cx,
                    |s, id, _, _| {
                        s.board.graph.close_menus();
                        s.run_node(id)
                    },
                )
                .child(icon("star"))
                .rounded_full()
                .bg(rgb(0xa6dfff))
                .text_color(rgb(0x102030)),
            ),
    );
    if let Some(m) = menu {
        card = card.child(
            stack()
                .absolute()
                .bottom(px(49.))
                .left_2()
                .right_2()
                .p_2()
                .rounded_xl()
                .bg(rgb(0x292c36))
                .occlude()
                .child(m),
        )
    }
    card
}

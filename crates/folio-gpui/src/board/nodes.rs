mod regions;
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
    pub edges: HashSet<String>,
    pub(super) edge_base: HashSet<String>,
    pub expanded: Option<bool>,
    pub compare: Option<super::compare::Compare>,
    pub(super) picker_at: Point<Pixels>,
    pub(super) picker: Option<CanvasPick>,
    owner: Option<String>,
    pending: Option<(Port, XY)>,
    drop_at: Option<XY>,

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
        self.edges.clear();
        self.close_menus();
    }
    pub(crate) fn animating_slider(&self) -> bool {
        self.params
    }
    pub fn close_menus(&mut self) {
        self.pending = None;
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
    b.nodes.iter().chain(&b.recipes).find(|n| n.id == id)
}
fn node_mut<'a>(b: &'a mut Board, id: &str) -> Option<&'a mut Node> {
    b.nodes
        .iter_mut()
        .chain(&mut b.recipes)
        .find(|n| n.id == id)
}
fn pos(b: &Board, p: &Port) -> Option<XY> {
    let (is_item, id) = key(p);
    if is_item {
        let i = b.items.iter().find(|i| {
            i.id == id
                && (i.kind == "image"
                    || (agent::attachable(&i.kind) && matches!(p, ItemOutput { .. })))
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
            Some((n.x, n.y + n.h / 2.))
        }
        NodePromptIn { .. } => Some((n.x, n.y + 62.)),
        NodeRefImageIn { .. } => Some((n.x, n.y + 99.)),
        NodeTextOut { .. } if n.kind == Agent => Some((n.x + n.w, n.y + n.h * 0.5)),
        NodeImageOut { .. } if n.kind == ImageGen => Some((n.x + n.w, n.y + n.h / 2.)),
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
    if let ItemOutput { item_id } = from
        && b.items
            .iter()
            .any(|i| &i.id == item_id && !node_source(&i.kind))
    {
        return false;
    }
    let recipe = matches!(to,ItemInput{item_id} if b.recipes.iter().any(|n|&n.id==item_id))
        && matches!(
            from,
            ItemOutput { .. } | NodeImageOut { .. } | NodeTextOut { .. }
        );
    if !recipe && let ItemOutput { item_id } = from {
        let note = b.items.iter().any(|i| i.id == *item_id && i.kind == "note");
        if note != matches!(to, NodePromptIn { .. }) {
            return false;
        }
    }
    if !recipe
        && !matches!(
            (from, to),
            (ItemOutput { .. }, NodePromptIn { .. })
                | (NodeImageOut { .. }, NodeRefImageIn { .. })
                | (ItemOutput { .. }, NodeRefImageIn { .. })
                | (NodeTextOut { .. }, NodePromptIn { .. })
                | (NodeImageOut { .. }, ItemInput { .. })
        )
        || pos(b, from).is_none()
        || pos(b, to).is_none()
        || b.edges
            .iter()
            .any(|e| &e.to == to && (&e.from == from || !recipe && matches!(to, ItemInput { .. })))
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
pub(super) fn connect(b: &mut Board, from: Port, to: Port) -> bool {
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
    b.recipes.retain(|n| b.items.iter().any(|i| i.id == n.id));
    if !b.groups.is_empty() {
        let ids: HashSet<_> = b
            .items
            .iter()
            .map(|i| &i.id)
            .chain(b.nodes.iter().map(|n| &n.id))
            .collect();
        for group in &mut b.groups {
            group.members.retain(|id| ids.contains(id))
        }
        b.groups.retain(|g| !g.members.is_empty());
    }
    b.edges = edges
}
fn preferences(n: &Node) -> folio_core::models::ImageDefaults {
    folio_core::models::ImageDefaults {
        provider_id: n.provider_id.clone(),
        upscale: ai::ComfyUpscaleOptions {
            src_dims: None,
            ..n.upscale
        },
        resolution: n.resolution.clone(),
        quality: n.quality.clone(),
        aspect_ratio: n.aspect_ratio.clone(),
    }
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
        n.w = 200.;
        let d = &b.defaults;
        n.provider_id = d.provider_id.clone();
        n.upscale = d.upscale;
        n.resolution = ai::resolution(&d.resolution).into();
        if !d.quality.is_empty() {
            n.quality.clone_from(&d.quality)
        }
        set_ratio(
            &mut n,
            if d.aspect_ratio.is_empty() {
                "auto"
            } else {
                &d.aspect_ratio
            },
        );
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
            let mut item = external::item("image", String::new(), n.w, n.h);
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
                    } else if i.kind == "image" {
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
            b.edges.retain(|e| !self.graph.edges.contains(&e.id));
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
        let multi = e.modifiers.control || e.modifiers.shift;
        if !multi {
            self.graph.edges.clear()
        }
        if self.select_group(&id, multi, e.modifiers.alt || e.click_count == 2) {
            if self.graph.selected.contains(&id) {
                self.begin_drag(Gesture::Node, e.position, MouseButton::Left)
            }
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
        st.graph.edges.clear();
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
    pub(super) fn change_node(&mut self, id: &str, f: impl FnOnce(&mut Node)) {
        if let Some(n) = self.board.active.as_mut().and_then(|b| node_mut(b, id)) {
            f(n);
            let defaults = preferences(n);
            if n.kind == ImageGen {
                self.board.active.as_mut().unwrap().defaults = defaults;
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
        if self.board.graph.expanded == Some(true)
            && let Some(field) = &self.prompt_expanded
        {
            self.board.graph.mentions.close();
            mentions::insert(field, j, false, w, cx);
            return;
        }
        let new = !self
            .board
            .graph
            .editor
            .as_ref()
            .is_some_and(|(current, _)| current == &id);
        if new {
            self.edit_prompt(id.clone(), w, cx, true)
        }
        self.board.graph.mentions.close();
        if let Some((_, f)) = &self.board.graph.editor {
            mentions::insert(f, j, new, w, cx);
            if let Some(n) = self.board.active.as_mut().and_then(|b| node_mut(b, &id)) {
                n.prompt = f.read(cx).value().to_string()
            }
        }
    }
    pub(crate) fn prepare_prompt(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let st = &self.board;
        if st.graph.selected.len() + st.selected.ids.len() != 1 || st.moving() {
            return;
        }
        let Some(id) = st.graph.selected.iter().chain(&st.selected.ids).next() else {
            return;
        };
        if st.active.as_ref().and_then(|b| editable(b, id)).is_some()
            && !st.graph.editor.as_ref().is_some_and(|(key, _)| key == id)
        {
            self.edit_prompt(id.clone(), w, cx, false)
        }
    }
    fn edit_prompt(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>, focus: bool) {
        self.board.graph.end_edit();
        let Some(n) = self
            .board
            .active
            .as_ref()
            .and_then(|b| b.nodes.iter().find(|n| n.id == id))
        else {
            return;
        };
        if n.kind == ImageGen
            && self.ai.providers.iter().any(|p| {
                Some(&p.id) == n.provider_id.as_ref()
                    && p.enabled
                    && self.ai.upscale_kind(p).is_some()
            })
        {
            return;
        }
        let field = cx.new(|cx| {
            mentions::prompt_state(w, cx)
                .rows(3)
                .placeholder("今天我们要创作什么")
                .default_value(n.prompt.clone())
        });
        self.board.graph.mentions = Default::default();
        self.board.graph.editor = Some((id.clone(), field.clone()));
        cx.subscribe(&field, move |s, field, event, cx| {
            if s.board.graph.expanded == Some(true) {
                return;
            }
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
                InputEvent::Focus => {
                    s.board.graph.mentions.focused = true;
                    cx.notify()
                }
                InputEvent::Blur => {
                    s.board.graph.mentions.blur();
                    if s.board
                        .active
                        .as_ref()
                        .and_then(|b| node(b, &id))
                        .is_some_and(|n| n.kind != ImageGen)
                    {
                        s.board.graph.editor = None;
                    }
                    s.save_board();
                    cx.notify()
                }
                _ => (),
            }
        })
        .detach();
        if focus {
            field.update(cx, |i, cx| i.focus(w, cx))
        }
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
            if st.region.get().contains(&p)
                && owner(b, (x, y), 0.).is_none()
                && near_port(b, (x, y), st.view.k, None).is_none()
            {
                st.graph.pending = Some((source, (x, y)));
                st.graph.target = None;
            } else if near_port(b, (x, y), st.view.k, None).is_some() {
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
                st.graph.edges.clear();
                st.selected = Default::default();
                st.graph.selected = HashSet::from([id]);
            }
            self.save_board()
        } else {
            self.error("端口类型不匹配、重复连线或形成循环")
        }
    }
}
fn ports(b: &Board) -> Vec<Port> {
    let mut out = vec![];
    for i in b.items.iter().filter(|i| agent::attachable(&i.kind)) {
        out.push(ItemOutput {
            item_id: i.id.clone(),
        });
        if i.kind != "image" {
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
                .filter(|e| {
                    st.line_mode == LineMode::All
                        || st.graph.edges.contains(&e.id)
                        || selected(&e.from)
                        || selected(&e.to)
                })
                .filter_map(|e| Some((pos(b, &e.from)?, pos(b, &e.to)?))),
        );
    }
    // A live drag is feedback for the current gesture, independent of saved edges.
    if let Some(p) = st
        .graph
        .wire
        .as_ref()
        .or_else(|| st.graph.pending.as_ref().map(|a| &a.0))
        && let Some(start) = pos(b, p)
    {
        let end = st
            .graph
            .target
            .as_ref()
            .filter(|t| normalize_wire(b, p, t).is_some())
            .and_then(|t| pos(b, t))
            .unwrap_or_else(|| st.view.world(st.point));
        let end = st.graph.pending.as_ref().map_or(end, |a| a.1);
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
    let highlighted: Vec<_> = st
        .active
        .iter()
        .flat_map(|b| {
            b.edges
                .iter()
                .filter(|e| st.graph.edges.contains(&e.id))
                .filter_map(|e| Some((pos(b, &e.from)?, pos(b, &e.to)?)))
        })
        .collect();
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
                    let selected = highlighted.contains(&(start, end));
                    let mut path = PathBuilder::stroke(px(if selected { 3.5 } else { 1.8 }));
                    path.move_to(a);
                    path.cubic_bezier_to(b, a + offset, b - offset);
                    if let Ok(line) = path.build() {
                        window
                            .paint_path(line, rgba(if selected { 0x38bdf8ff } else { 0x72bce7ca }))
                    }
                }
            },
        )
        .absolute()
        .size_full(),
    )
}

pub(super) fn reference(a: Arc<Asset>, item: BoardItem, gray: bool) -> Result<Vec<u8>, String> {
    numbered_reference(a, item, gray, &[], 1).map(|(png, _)| png)
}

fn numbered_reference(
    a: Arc<Asset>,
    item: BoardItem,
    gray: bool,
    regions: &[[f32; 4]],
    reference: usize,
) -> Result<(Vec<u8>, Vec<String>), String> {
    let fx = media::Effects::from_item(&item, gray);
    let mut rgba = depth::collage_pixels(a, item, None, gray)
        .map_err(|e| format!("参考图原图处理失败：{e}"))?;
    let marked = regions::draw(&mut rgba, &fx, regions, reference);
    let mut png = std::io::Cursor::new(vec![]);
    rgba.write_to(&mut png, image::ImageFormat::Png)
        .map_err(|_| "参考图编码失败")?;
    Ok((png.into_inner(), marked))
}
pub(super) fn recipe_prompt(b: &Board, item: &BoardItem, recipe: &Node) -> String {
    external::stored_prompt(item).unwrap_or_else(|| {
        let notes = b
            .edges
            .iter()
            .filter(|e| matches!(&e.to, ItemInput { item_id } if item_id == &item.id))
            .filter_map(|e| {
                let ItemOutput { item_id } = &e.from else {
                    return None;
                };
                b.items
                    .iter()
                    .find(|i| &i.id == item_id && i.kind == "note")
                    .map(|i| i.note_text.trim())
            });
        notes
            .chain(std::iter::once(recipe.prompt.trim()))
            .collect::<Vec<_>>()
            .join("\n\n")
            .trim()
            .to_owned()
    })
}

fn select_output(st: &mut CanvasState, id: &str, ids: &[String]) -> bool {
    let Some(first) = ids.first() else {
        return false;
    };
    if !st.graph.selected.remove(id) {
        return false;
    }
    st.graph.selected.clear();
    st.graph.edges.clear();
    st.selected.select(first.clone(), false);
    true
}

fn apply_output(
    b: &mut Board,
    id: &str,
    text: String,
    mut images: Vec<BoardItem>,
    recipe: &Node,
) -> Vec<String> {
    let Some(index) = b.nodes.iter().position(|n| n.id == id) else {
        return vec![];
    };
    if images.is_empty() {
        b.nodes[index].output_text = text;
        return vec![];
    }
    let old = b.nodes.remove(index);
    let ids: Vec<_> = images.iter().map(|i| i.id.clone()).collect();
    let mut x = old.x;
    let mut z = b.items.iter().map(|i| i.z_index).max().unwrap_or_default();
    for i in &mut images {
        i.x = x;
        i.y = old.y;
        z += 1;
        i.z_index = z;
        x += i.width + 32.;
        let mut meta = recipe.clone();
        meta.id = i.id.clone();
        meta.output_asset_ids.clear();
        meta.output_text.clear();
        b.recipes.push(meta);
    }
    b.items.append(&mut images);
    for group in &mut b.groups {
        if group.members.iter().any(|v| v == id) {
            group.members.retain(|v| v != id);
            group.members.extend(ids.clone())
        }
    }
    let mut extra = Vec::new();
    for e in &mut b.edges {
        if key(&e.to) == (false, id) {
            e.to = ItemInput {
                item_id: ids[0].clone(),
            };
            for item_id in ids.iter().skip(1) {
                extra.push(Edge {
                    id: uid(),
                    from: e.from.clone(),
                    to: ItemInput {
                        item_id: item_id.clone(),
                    },
                })
            }
        }
        if key(&e.from) == (false, id) {
            e.from = ItemOutput {
                item_id: ids[0].clone(),
            }
        }
    }
    b.edges.extend(extra);
    ids
}
fn editable<'a>(b: &'a Board, id: &str) -> Option<&'a Node> {
    b.nodes.iter().find(|n| n.id == id && n.kind == ImageGen)
}
fn branch(b: &mut Board, id: &str) -> Option<String> {
    let mut n = b.recipes.iter().find(|r| r.id == id)?.clone();
    n.request_size = None;
    n.upscale_model = None;
    n.upscale.src_dims = None;
    let item = b.items.iter().find(|i| i.id == id)?;
    n.x = item.x + item.width + 64.;
    n.y = item.y;
    n.w = 200.;
    let r = n.aspect_ratio.clone();
    set_ratio(&mut n, &r);
    let overlaps = |x: f64, y: f64, w: f64, h: f64, n: &Node| {
        x < n.x + n.w + 24. && x + w + 24. > n.x && y < n.y + n.h + 24. && y + h + 24. > n.y
    };
    while b
        .items
        .iter()
        .any(|i| overlaps(i.x, i.y, i.width, i.height, &n))
        || b.nodes.iter().any(|i| overlaps(i.x, i.y, i.w, i.h, &n))
    {
        n.x += n.w + 64.
    }
    n.id = uid();
    let next = n.id.clone();
    let sources: Vec<_> = b
        .edges
        .iter()
        .filter(|e| key(&e.to) == (true, id))
        .map(|e| e.from.clone())
        .collect();
    b.defaults = preferences(&n);
    b.nodes.push(n);
    for source in sources {
        connect(
            b,
            source,
            NodeRefImageIn {
                node_id: next.clone(),
            },
        );
    }
    Some(next)
}
impl Studio {
    pub(super) fn submit_node_prompt(&mut self) {
        if let Some((id, _)) = &self.board.graph.editor {
            self.generate_from_prompt(id.clone());
        }
    }
    fn generate_from_prompt(&mut self, id: String) {
        self.board.graph.close_menus();
        self.run_node(id);
    }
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
        let (mut prompt, items) = inputs(b, n, &st.graph);
        let upscale = c.upscale_only();
        if upscale.is_some() {
            prompt.clear();
            if items.is_empty() {
                st.graph.errors.insert(id, "请添加待放大的原图".into());
                return;
            }
        }
        if items.is_empty() && prompt.is_empty() {
            st.graph
                .errors
                .insert(id, "请输入提示词或连接上游输出".into());
            return;
        }
        let enabled = n.use_annotations && n.kind == ImageGen && upscale.is_none();
        let refs = items
            .into_iter()
            .map(|i| {
                let asset = external::resolve(&i, &self.library);
                let boxes = regions::bounds(
                    enabled,
                    b.annotations.get(&i.id).or_else(|| {
                        asset
                            .as_ref()
                            .and_then(|a| self.annotation_index.get(&a.id))
                    }),
                );
                (asset, i, boxes)
            })
            .collect::<Vec<_>>();
        let gray = b.global_grayscale;
        let board_id = b.id.clone();
        let quality = n.quality.clone();
        let resolution = ai::resolution(&n.resolution);
        let ratio = n.aspect_ratio.clone();
        let count = if n.kind == ImageGen && upscale.is_none() {
            n.count.clamp(1, 4)
        } else {
            1
        };
        let mut recipe = n.clone();
        agent::snapshot(&mut recipe, &c);
        if recipe.kind == ImageGen {
            st.active.as_mut().unwrap().defaults = preferences(&recipe)
        }
        let root = self.library.root.clone();
        let done = self.done.clone();
        let token = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.ai
            .running
            .insert(id.clone(), generation::Job::new(token.clone(), 0, count));
        st.graph.errors.remove(&id);
        st.graph.close_menus();
        st.graph.end_edit();
        if st.graph.expanded == Some(true) {
            st.graph.expanded = None;
            self.prompt_expanded = None;
        }
        let providers = self.ai.providers.clone();
        std::thread::spawn(move || {
            let mut assets = vec![];
            let mut size_notice = None;
            let mut text = String::new();
            let result = (|| -> Result<(), String> {
                let mut targets = Vec::new();
                let refs = refs
                    .into_iter()
                    .enumerate()
                    .map(|(index, (a, i, boxes))| {
                        let (png, visible) = numbered_reference(
                            a.ok_or("找不到参考图原文件")?,
                            i,
                            gray,
                            &boxes,
                            index + 1,
                        )?;
                        targets.extend(visible);
                        Ok(png)
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let outgoing = regions::prompt(&prompt, enabled, &targets)?;
                recipe.request_size = ai::image_request_size(&c, &refs, &ratio, resolution);
                let options = agent::record_upscale(&mut recipe, &c, &refs);
                for _ in 0..count {
                    let out = ai::run_with_runtime(
                        &c,
                        &outgoing,
                        &refs,
                        &ratio,
                        &quality,
                        resolution,
                        &token,
                        options,
                        &providers,
                        |stage| {
                            let key = id.clone();
                            let signal = token.clone();
                            let _ = done.send(Box::new(move |s, cx| {
                                if let Some(job) =
                                    s.ai.running
                                        .get_mut(&key)
                                        .filter(|j| Arc::ptr_eq(&j.stop, &signal))
                                {
                                    job.stage = stage;
                                    cx.notify()
                                }
                            }));
                        },
                    )?;
                    text.push_str(&out.text);
                    if c.kind.image() {
                        let bytes = out.images.into_iter().next().ok_or("未返回图片")?;
                        if token.load(std::sync::atomic::Ordering::Acquire) {
                            break;
                        }
                        assets.push(external::generated(&root, &bytes, &prompt)?);
                        if size_notice.is_none() {
                            size_notice = ai::size_notice(&c, &refs, &ratio, resolution, &bytes);
                        }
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
                if let Some(message) = size_notice {
                    s.show_message(message);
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
                        let ids =
                            apply_output(st.active.as_mut().unwrap(), &id, text, assets, &recipe);
                        if select_output(st, &id, &ids) {
                            st.graph.end_edit();
                            if st.graph.expanded == Some(true) {
                                st.graph.expanded = None;
                                s.prompt_expanded = None;
                            }
                            st.graph.close_menus();
                        }
                        s.save_board()
                    }
                } else if let Some(db) = &s.db
                    && let Ok(mut b) = db.get_board_detail(board_id)
                    && node(&b, &id).is_some()
                {
                    if !assets.is_empty() || !text.is_empty() {
                        apply_output(&mut b, &id, text, assets, &recipe);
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
        window: &mut Window,
        mut area: Div,
        scale: f32,
        st: &CanvasState,
        ai: &settings_ai::Panel,
        bars: &ui::Scrolls,
        library: &Library,
        decoder: &mut Decoder,
        cx: &mut Context<Self>,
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
            if show_card(st, n) && !ai.running.contains_key(&n.id) {
                composer = Some(creation(window, st, n, ai, bars, library, decoder, cx));
            }
            if x + n.w * v.k < 0.
                || y + n.h * v.k < 0.
                || x > f32::from(size.width).max(1920.) as f64
                || y > f32::from(size.height).max(1080.) as f64
            {
                continue;
            }
            let id = n.id.clone();
            let context_id = id.clone();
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
                .bg(rgb(if preview_node { 0x18181d } else { 0x202129 }))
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
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        let st = &mut s.board;
                        if !st.graph.selected.contains(&context_id) {
                            st.graph.dismiss();
                            st.selected = Default::default();
                            st.graph.selected.insert(context_id.clone());
                            st.expand_groups();
                        }
                        s.menu("画布项", None, String::new(), e.position, w, cx)
                    }),
                );
            let k = v.k;
            if n.kind == ImageGen {
                let busy = ai.running.get(&n.id);
                let mut preview = stack()
                    .relative()
                    .flex_1()
                    .bg(linear_gradient(
                        155.,
                        linear_color_stop(rgb(0x181920), 0.),
                        linear_color_stop(rgb(0x101116), 1.),
                    ))
                    .border_1()
                    .border_color(rgba(0xffffff14))
                    .rounded_lg()
                    .overflow_hidden()
                    .justify_center()
                    .items_center();
                let current = output_index(n, &st.graph);
                let has_image = if let Some(asset) = n
                    .output_asset_ids
                    .get(current)
                    .and_then(|id| library.assets.iter().find(|a| a.id == *id))
                {
                    preview = preview.child(if st.moving() {
                        agent::thumbnail(decoder.cached(asset))
                    } else {
                        agent::thumbnail(decoder.effects(
                            asset,
                            output_tier(n, v, scale),
                            Default::default(),
                        ))
                    });
                    true
                } else {
                    if busy.is_none() {
                        preview = preview.child(generation::folio_backdrop(k as f32, false, 0.));
                        if n.w * k >= 120. && n.h * k >= 96. {
                            let caption = format!(
                                "{} · {}",
                                ai::resolution(&n.resolution),
                                n.aspect_ratio
                            );
                            preview = preview.child(
                                div()
                                    .absolute()
                                    .bottom(coord(10. * k))
                                    .text_size(coord((11. * k).clamp(9., 13.)))
                                    .text_color(rgba(0xffffff38))
                                    .child(caption),
                            );
                        }
                    }
                    false
                };
                if let Some(job) = busy {
                    let key = n.id.clone();
                    preview = preview.child(job.canvas_overlay(k as f32, has_image, cx, move |s| {
                        if let Some(j) = s.ai.running.get(&key) {
                            j.cancel();
                        }
                    }));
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
                        .right(px(42.))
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
                area = area.child(card.cursor(CursorStyle::OpenHand).child(preview));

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
            let selected = providers
                .iter()
                .copied()
                .find(|p| Some(&p.id) == n.provider_id.as_ref());
            let label = if providers.is_empty() {
                "去设置添加接口"
            } else {
                "选择接口"
            };
            let empty = providers.is_empty();
            let selector = chip(n, "provider", "", k, cx, move |s, id, w, cx| {
                if empty {
                    s.settings_tab(5, w, cx)
                } else if s.board.graph.menu.take() != Some(id.clone()) {
                    s.bars.providers = Default::default();
                    s.board.graph.menu = Some(id)
                }
            })
            .min_w_0()
            .flex_1()
            .truncate()
            .map(|d| {
                if let Some(p) = selected {
                    icons::model_row(d, p)
                } else {
                    d.child(icon("cube3d")).child(label)
                }
            })
            .child("▾")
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
                    prompt.child(Input::new(field).size_full())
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
                                s.edit_prompt(id.clone(), w, cx, true);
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
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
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
                        button(("provider-option", i), "", cx, move |s, _, _| {
                            s.board.graph.menu = None;
                            s.change_node(&id, |n| n.provider_id = Some(provider.clone()))
                        })
                        .map(|d| icons::model_row(d, p)),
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
        if st.draft.is_none() && st.ink.tool == Tool::Off {
            for port in ports(b) {
                let linked=b.edges.iter().any(|e|e.from==port || e.to==port || matches!((&e.to,&port),(NodePromptIn{node_id:a},NodeRefImageIn{node_id:b}) if a==b));
                if !linked
                    && st.graph.owner.as_deref() != Some(key(&port).1)
                    && !st.graph.targets.contains(&port)
                    && st.graph.wire.as_ref() != Some(&port)
                    && st.graph.target.as_ref() != Some(&port)
                {
                    continue;
                }
                let Some((x, y)) = pos(b, &port) else {
                    continue;
                };
                if !exposed(b, &port, (x, y)) {
                    continue;
                }
                let compatible = st.graph.targets.contains(&port);
                let text = matches!(port, NodeTextOut { .. } | NodePromptIn { .. });
                let progress = st.graph.hover.get(&port).copied().unwrap_or_default();
                let mut radius = port_radius(v.k, progress);
                if key(&port).0
                    && let Some(i) = b.items.iter().find(|i| i.id == key(&port).1)
                {
                    radius = radius.min(i.width.min(i.height) * v.k * 0.2);
                    if radius < 1. {
                        continue;
                    }
                }
                let hit_radius = if key(&port).0 { radius } else { 12. };
                let center = ((x * v.k + v.x).round(), (y * v.k + v.y).round());
                let color = if compatible {
                    0x80f2cd
                } else if text {
                    0xa5b4fc
                } else {
                    0x56c4ee
                };
                let mut dot = div()
                    .absolute()
                    .left(coord(center.0 - hit_radius))
                    .top(coord(center.1 - hit_radius))
                    .size(coord(hit_radius * 2.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .size(coord(radius * 2. + 7.))
                            .rounded_full()
                            .bg(rgba(color << 8 | (progress * 58.) as u32))
                            .child(
                                div()
                                    .size(coord(radius * 2.))
                                    .rounded_full()
                                    .bg(rgb(0x171a21))
                                    .border_2()
                                    .border_color(rgb(color)),
                            ),
                    );
                {
                    dot = dot.cursor(CursorStyle::Crosshair).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            let p = s.board.local(e.position);
                            if key(&port).0 && (p.0 - center.0).hypot(p.1 - center.1) > radius {
                                return;
                            }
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

        if let Some(item) = st
            .first_selected()
            .and_then(|id| b.items.iter().find(|i| i.id == id))
            .filter(|_| {
                st.selected.ids.len() == 1
                    && st.graph.edges.is_empty()
                    && st.graph.selected.is_empty()
                    && composer_visible(st)
                    && st.draft.is_none()
                    && st.grading.is_none()
                    && st.graph.wire.is_none()
                    && st.ink.tool == Tool::Off
                    && matches!(st.panel, "" | "参考图")
            })
            && let Some(meta) = b.recipes.iter().find(|n| n.id == item.id)
        {
            let mut n = meta.clone();
            n.x = item.x;
            n.y = item.y;
            n.w = item.width;
            n.h = item.height;
            composer = Some(creation(window, st, &n, ai, bars, library, decoder, cx))
        }
        area.children(composer).children(wire_menu(st, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[core::prelude::v1::test]
    fn note_recipe_round_trip() {
        let mut b = old();
        let id = add(&mut b, ImageGen, (300., 50.));
        let note = external::item("note", " 清晨 ".into(), 100., 80.);
        let item_id = note.id.clone();
        let mut st = CanvasState::default();
        st.selected.select(item_id.clone(), false);
        st.graph.selected.insert(id.clone());
        b.items.push(note);
        assert!(connect(&mut b, ItemOutput { item_id }, prompt(&id)));
        let recipe = b.nodes[0].clone();
        assert_eq!(inputs(&b, &recipe, &st.graph).0, "清晨");
        let image = external::item("image", String::new(), 120., 100.);
        let ids = apply_output(&mut b, &id, String::new(), vec![image], &recipe);
        assert!(select_output(&mut st, &id, &ids));
        assert_eq!(st.selected.ids.len(), 1);
        assert!(st.selected.ids.contains(&ids[0]));
        assert_eq!(st.selected.current.as_ref(), ids.first());
        assert!(st.graph.selected.is_empty());
        let item = b.items.last().unwrap();
        let effective = recipe_prompt(&b, item, &b.recipes[0]);
        assert_eq!(copy_text(&effective, true, None), "清晨");
        let mut mixed = b.recipes[0].clone();
        mixed.prompt = "逆光".into();
        assert_eq!(recipe_prompt(&b, item, &mixed), "清晨\n\n逆光");
        let next = branch(&mut b, &ids[0]).unwrap();
        let n = node(&b, &next).unwrap();
        assert!(n.prompt.is_empty());
        assert_eq!(inputs(&b, n, &st.graph).0, "清晨");
        assert!(!select_output(&mut st, &id, &ids));
    }
    #[core::prelude::v1::test]
    fn guides_follow_pointer() {
        let mut b = old();
        let mut other = b.items[0].clone();
        other.id = "target".into();
        other.x += 100.;
        other.y += 100.;
        let x = other.x;
        b.items.push(other);
        let mut st = CanvasState {
            active: Some(b),
            ..Default::default()
        };
        st.view.k = 2.;
        st.selected.ids.insert("photo".into());
        assert_eq!(st.first_selected(), Some("photo"));
        // Moving right edge within 2.5 world units of target center only.
        st.guided_move(165., 0., false);
        assert!(st.guides[0].is_none());
        st.guided_move(30., 195., false);
        assert_eq!(st.guides[0].unwrap().at, x);
        assert!(st.guides[1].is_some());
        st.guided_move(0., 0., true);
        assert!(st.guides.iter().all(Option::is_none));
        assert_eq!(st.active.unwrap().items[0].x, x - 2.5);
    }
    #[core::prelude::v1::test]
    fn composer_and_legacy_zoom() {
        let n = Node {
            x: -500.,
            y: -500.,
            w: 200.,
            h: 300.,
            ..Default::default()
        };
        let v = View {
            x: 0.,
            y: 0.,
            k: 2.,
        };
        assert_eq!(anchor(&n, v, 540.), (-1070., -390.));
        assert_eq!(output_tier(&n, v, 2.), media::Tier::High);
        let n = Node {
            prompt: "原文".into(),
            ..n
        };
        assert_eq!(copy_text(&n.prompt, true, Some("其他".into())), "原文");
        assert_eq!(copy_text(&n.prompt, false, Some("编辑中".into())), "编辑中");
        let mut st = CanvasState::default();
        st.begin_drag(Gesture::Pan, Point::default(), MouseButton::Middle);
        st.drag_moved = true;
        assert!(composer_visible(&st));
    }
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
        let end = node(st.active.as_ref().unwrap(), &other).unwrap();
        assert!(
            v.x + (end.x + end.w) * v.k <= 800.
                && v.x + 30. * v.k >= 0.
                && v.x + 4000. * v.k > 800.
        );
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
        assert_eq!(port_radius(1., s.hover[&input]), 6.5);
        assert!(!s.advance(0.5));
        assert_eq!(port_radius(1., s.hover[&input]), 7.5);
        s.target = None;
        assert!(s.advance(0.5));
        assert!(!s.advance(0.5));
        assert!(s.hover.is_empty());
        assert_eq!(port_radius(0.01, 0.), 5.);
        assert_eq!(port_radius(50., 0.), 5.)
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
        assert!(matches_image(&a, "demo"));
        assert!(!matches_image(&a, "png"));
        a.width = Some(1920);
        a.height = Some(1080);
        assert_eq!(
            media_info(&b.items[0], &a),
            (false, "demo.jpg".into(), "1920 × 1080".into(), "JPG".into())
        );
        b.items[0].asset_id = None;
        assert!(media_info(&b.items[0], &a).0);
        let id = add(&mut b, ImageGen, (0., 0.));
        let recipe = b.nodes[0].clone();
        apply_output(
            &mut b,
            &id,
            String::new(),
            vec![external::item("image", String::new(), 480., 270.)],
            &recipe,
        );
        assert_eq!(b.items[1].height, 270.);
        assert!(b.nodes.is_empty());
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
        assert!((n.h - 200. * 16. / 9.).abs() < 1e-9);
        assert_eq!(n.y, 600.);
        assert!(st.view.y + n.y + n.h + 215. <= 600.);
    }
    #[core::prelude::v1::test]
    fn native_generation_branch_and_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir(&root).unwrap();
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(100, 50)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        let images = (0..2)
            .map(|_| {
                external::stage_prompt(
                    &tmp.path().join("board-external"),
                    &root,
                    bytes.get_ref(),
                    "原始节点输入",
                )
                .unwrap()
            })
            .collect();
        let mut b = old();
        let id = wired_node(
            &mut b,
            ItemOutput {
                item_id: "photo".into(),
            },
            (300., 50.),
        )
        .unwrap();
        let note = external::item("note", "提示".into(), 100., 80.);
        let item_id = note.id.clone();
        b.items.push(note);
        assert!(connect(&mut b, ItemOutput { item_id }, prompt(&id)));
        let mut recipe = b.nodes[0].clone();
        recipe.resolution = "4K".into();
        recipe.request_size = Some("3840x2160".into());
        recipe.aspect_ratio = "16:9".into();
        recipe.quality = "high".into();
        recipe.provider_id = Some("model".into());
        recipe.count = 2;
        recipe.upscale.mode = ai::UpscaleMode::Resolution;
        recipe.upscale.target_long = 7680;
        recipe.upscale.scale = 3.;
        let ids = apply_output(&mut b, &id, String::new(), images, &recipe);
        assert!(b.nodes.is_empty());
        assert_eq!(ids.len(), 2);
        assert_eq!(b.edges.len(), 4);
        assert_eq!(b.items[2].x, 300.);
        assert!(b.items[3].x > b.items[2].x + b.items[2].width);
        assert!(external::external(&b.items[2]));
        assert!(b.items[2].asset_id.is_none());
        assert_eq!(b.items[2].width, 2. * b.items[2].height);
        b.recipes[0].prompt = "修改".into();
        assert_eq!(
            external::stored_prompt(&b.items[2]).as_deref(),
            Some("原始节点输入")
        );
        assert_eq!(
            recipe_prompt(&b, &b.items[2], &b.recipes[0]),
            "原始节点输入"
        );
        let next = branch(&mut b, &ids[0]).unwrap();
        assert_eq!(b.recipes[0].request_size.as_deref(), Some("3840x2160"));
        assert!(node(&b, &next).unwrap().request_size.is_none());
        assert_eq!(b.edges.len(), 6);
        assert!(editable(&b, &ids[0]).is_none());
        assert!(editable(&b, &next).is_some());
        assert!(
            b.edges
                .iter()
                .filter(|e| key(&e.to) == (false, next.as_str()))
                .all(|e| key(&e.from) != (true, ids[0].as_str()))
        );
        assert_eq!(node(&b, &next).unwrap().prompt, "修改");
        assert_eq!(b.nodes[0].count, 2);
        assert_eq!(b.nodes[0].upscale, recipe.upscale);
        assert_eq!(b.defaults.upscale, recipe.upscale);
        let new = add(&mut b, ImageGen, (0., 0.));
        let n = node(&b, &new).unwrap();
        assert_eq!(n.resolution, "4K");
        assert_eq!(n.aspect_ratio, "16:9");
        assert_eq!(n.provider_id, recipe.provider_id);
        assert_eq!(n.upscale, recipe.upscale);
    }
    #[core::prelude::v1::test]
    fn drag_lifts_once_and_history_restores_stack() {
        let mut b = old();
        for (id, z) in [("overlay", 0), ("ai", 9)] {
            let mut i = b.items[0].clone();
            i.id = id.into();
            i.z_index = z;
            b.items.push(i);
        }
        let mut st = CanvasState {
            active: Some(b.clone()),
            checkpoint: Some(b.clone()),
            ..Default::default()
        };
        st.view.k = 1.;
        st.selected.select("photo".into(), false);
        st.begin_drag(Gesture::Move, Point::default(), MouseButton::Left);
        assert!(!st.advance_drag(point(px(3.), px(0.))));
        assert!(st.take_commit().is_none());
        assert_eq!(st.active.as_ref().unwrap().items, b.items);
        st.begin_drag(Gesture::Move, Point::default(), MouseButton::Left);
        assert!(st.advance_drag(point(px(8.), px(0.))));
        st.guided_move(8., 0., true);
        assert!(st.advance_drag(point(px(9.), px(0.))));
        st.guided_move(1., 0., true);
        let top = st.active.as_ref().unwrap().items.last().unwrap();
        assert_eq!((top.id.as_str(), top.x, top.z_index), ("photo", 19., 10));
        assert!(st.take_commit().is_some());
        st.undo.push(st.checkpoint.take().unwrap());
        let lib = Library {
            root: Default::default(),
            assets: vec![],
            folders: vec![],
            index: vec![],
        };
        assert!(st.step_history(false, &lib));
        assert_eq!(st.active.as_ref().unwrap().items, b.items);
        st.selected.ids = HashSet::from(["overlay".into(), "photo".into()]);
        assert!(st.regroup(false));
        let id = st.active.as_ref().unwrap().groups[0].id.clone();
        assert!(st.select_frame(&id, false));
        st.begin_drag(Gesture::Move, Point::default(), MouseButton::Left);
        assert!(st.advance_drag(point(px(5.), px(0.))));
        let items = &st.active.as_ref().unwrap().items;
        assert_eq!(
            items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            ["ai", "photo", "overlay"]
        );
        assert!(items.windows(2).all(|p| p[0].z_index < p[1].z_index));
    }
    #[core::prelude::v1::test]
    fn frame_selection_mixed_and_nodes() {
        let mut b = old();
        let a = add(&mut b, ImageGen, (150., 20.));
        let c = add(&mut b, ImageGen, (600., 20.));
        let d = add(&mut b, ImageGen, (900., 20.));
        let mut st = CanvasState {
            active: Some(b),
            ..Default::default()
        };
        st.view.k = 1.;
        st.selected.select("photo".into(), false);
        st.graph.selected.insert(a.clone());
        assert!(st.regroup(false));
        st.selected = Default::default();
        st.graph.selected = HashSet::from([c, d]);
        assert!(st.regroup(false));
        let groups = st.active.as_ref().unwrap().groups.clone();
        assert!(st.select_frame(&groups[1].id, false));
        st.move_node(6., 0.);
        assert_eq!(st.active.as_ref().unwrap().items[0].x, 10.);
        assert!(st.select_frame(&groups[0].id, true));
        assert_eq!(st.graph.selected.len(), 3);
        st.move_node(5., 0.);
        let b = st.active.as_ref().unwrap();
        assert_eq!(b.items[0].x, 15.);
        assert_eq!(b.nodes[0].x, 155.);
        assert_eq!(b.nodes[1].x, 611.);
        assert!(!st.select_frame(&groups[1].id, true));
        assert_eq!(st.graph.selected, HashSet::from([a]));
    }
    #[core::prelude::v1::test]
    fn canvas_reference_rejects_duplicate_wire() {
        let mut b = old();
        let id = add(&mut b, ImageGen, (200., 20.));
        assert!(can_reference(&b, &id, &b.items[0]));
        let from = ItemOutput {
            item_id: "photo".into(),
        };
        let to = ref_target(&b, &id);
        assert!(connect(&mut b, from.clone(), to.clone()));
        assert!(!can_reference(&b, &id, &b.items[0]));
        assert!(!connect(&mut b, from, to));
        assert_eq!(b.edges.len(), 1);
    }
    #[core::prelude::v1::test]
    fn groups_merge_move_and_drill_down() {
        let mut b = old();
        let a = add(&mut b, ImageGen, (150., 20.));
        let c = add(&mut b, ImageGen, (600., 20.));
        let mut st = CanvasState {
            active: Some(b),
            ..Default::default()
        };
        st.view.k = 1.;
        st.selected.select("photo".into(), false);
        st.graph.selected.insert(a.clone());
        assert!(st.regroup(false));
        st.graph.selected = HashSet::from([c]);
        assert!(st.regroup(false));
        assert_eq!(st.active.as_ref().unwrap().groups[0].members.len(), 3);
        st.selected = Default::default();
        st.graph.dismiss();
        assert!(st.select_group(&a, false, false));
        st.move_node(5., 5.);
        assert_eq!(st.active.as_ref().unwrap().items[0].x, 15.);
        assert!(!st.select_group("photo", false, true));
        assert!(st.graph.selected.is_empty());
        st.selected.select("photo".into(), false);
        assert!(st.regroup(true));
        assert!(st.active.as_ref().unwrap().groups.is_empty());
        assert!(st.regroup(false));
        st.delete_selection();
        assert!(st.active.unwrap().groups.is_empty());
    }
    #[core::prelude::v1::test]
    fn covered_ports_and_curves() {
        let mut b = old();
        let p = ItemOutput {
            item_id: "photo".into(),
        };
        let at = pos(&b, &p).unwrap();
        assert!(exposed(&b, &p, at));
        let mut cover = b.items[0].clone();
        cover.id = "cover".into();
        cover.x += 5.;
        cover.z_index += 1;
        b.items.push(cover);
        assert!(!exposed(&b, &p, at));
        assert!(curve_hit((0., 0.), (100., 100.), (40., 40.), (60., 60.)));
        assert!(!curve_hit((0., 0.), (100., 100.), (200., 30.), (220., 50.)));
        assert_eq!(port_radius(0.1, 0.), 5.);
        assert_eq!(port_radius(5., 1.), 7.5);
        assert!(matches!(media::Tier::screen(220.), media::Tier::Thumb));
        assert!(matches!(media::Tier::screen(700.), media::Tier::Medium));
        assert!(matches!(media::Tier::screen(2000.), media::Tier::High));
    }
    #[core::prelude::v1::test]
    fn loose_wire_menu_selection_and_history() {
        let mut st = CanvasState {
            active: Some(old()),
            ..Default::default()
        };
        st.view.k = 1.;
        let photo = ItemOutput {
            item_id: "photo".into(),
        };
        let at = (350., 40.);
        st.graph.pending = Some((photo.clone(), at));
        assert_eq!(line_pairs(&st)[0].1, at);
        assert!(st.graph.escape_menu());
        assert!(line_pairs(&st).is_empty());
        let b = st.active.as_mut().unwrap();
        let id = wired_node(b, photo, at).unwrap();
        assert_eq!(key(&b.edges[0].to).1, id);
        let before = b.clone();
        st.edge_marquee((160., 0.), (230., 200.));
        assert_eq!(st.graph.edges.len(), 1);
        st.undo.push(before);
        st.delete_selection();
        assert!(st.active.as_ref().unwrap().edges.is_empty());
        let lib = Library {
            root: Default::default(),
            assets: vec![],
            folders: vec![],
            index: vec![],
        };
        assert!(st.step_history(false, &lib));
        assert_eq!(st.active.as_ref().unwrap().edges.len(), 1);
        assert!(st.step_history(true, &lib));
        assert!(st.active.unwrap().edges.is_empty());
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
    fn video_output_is_agent_only() {
        let mut b = old();
        let node_id = add(&mut b, ImageGen, (500., 0.));
        let from = ItemOutput {
            item_id: "photo".into(),
        };
        let image_in = NodeRefImageIn {
            node_id: node_id.clone(),
        };
        assert!(compatible(&b, &from, &image_in));
        b.items[0].kind = "video".into();
        assert!(ports(&b).contains(&from));
        assert!(pos(&b, &from).is_some());
        assert!(!compatible(&b, &from, &prompt(&node_id)));
        assert!(!compatible(&b, &from, &image_in));
        assert!(normalize_wire(&b, &image_in, &from).is_none());
        assert!(picker_kind("video", true));
        assert!(!picker_kind("video", false));
        assert!(picker_kind("image", false));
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
        current.items[0].flip_y = true;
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
        assert!(!st.active.as_ref().unwrap().items[0].flip_y);
        assert!(st.step_history(false, &library));
        assert!(st.active.as_ref().unwrap().nodes.is_empty());
        for _ in 0..3 {
            assert!(st.step_history(true, &library))
        }
        let current = st.active.unwrap();
        assert!(current.edges.is_empty());
        assert!(current.items[0].flip_y);
        assert!(node(&current, &n).is_none())
    }
    #[core::prelude::v1::test]
    fn snap_and_reference_placement() {
        let mut b = old();
        let id = add(&mut b, ImageGen, (314., 20.));
        let n = node(&b, &id).unwrap();
        assert_eq!(free_spot(&b, n, 220., 120.), (10., 89.));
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
        let src = image::RgbaImage::from_fn(2048, 32, |x, y| {
            image::Rgba([if x < 768 || y == 0 { 0u8 } else { 255 }, 0, 0, 255])
        });
        src.save(&path).unwrap();
        let asset:Asset=serde_json::from_value(json!({"id":"result","name":"full.png","relativePath":"full.png","absPath":path,"folderId":"","fileType":"image","format":"png","sizeBytes":100,"rating":0,"pinned":false,"tags":[],"note":"","palette":[],"syncStatus":"","modifiedAt":"today","width":2048,"height":32})).unwrap();
        let mut b = old();
        let mut item = b.items[0].clone();
        item.crop_json = Some(json!({"x":0,"y":0,"w":0.5,"h":1}).to_string());
        item.flip_y = true;
        let png = reference(Arc::new(asset.clone()), item, false).unwrap();
        let out = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(out.dimensions(), (1024, 32));
        let pixel = out.get_pixel(0, 0);
        assert_eq!(pixel[0], pixel[1]);
        assert!(pixel[0] > out.get_pixel(1023, 0)[0]);
        assert!(pixel[0] > out.get_pixel(0, 31)[0]);
        let id = add(&mut b, ImageGen, (7., 8.));
        b.nodes[0].output_asset_ids.push(asset.id);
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

fn port_radius(_k: f64, t: f64) -> f64 {
    (10. + 5. * t * t * (3. - 2. * t)).round() / 2.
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
        if d < distance
            && exposed(b, &p, at)
            && source.is_none_or(|s| normalize_wire(b, s, &p).is_some())
        {
            best = Some(p);
            distance = d
        }
    };
    let contains = |x: f64, y: f64, w: f64, h: f64| {
        (x..=x + w).contains(&point.0) && (y..=y + h).contains(&point.1)
    };
    for i in &b.items {
        if !agent::attachable(&i.kind) {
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
        let point = self.view.world(self.point);
        let over = owner(b, point, 24. / self.view.k).map(str::to_owned);
        let target = near_port(b, point, self.view.k, self.graph.wire.as_ref());
        if over != self.graph.owner {
            self.graph.owner = over;
            self.schedule_frame(w, cx);
        }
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
fn composer_visible(st: &CanvasState) -> bool {
    !st.picking() && (!st.moving() || matches!(st.drag, Some((Gesture::Pan, _))))
}
fn show_card(st: &CanvasState, n: &Node) -> bool {
    n.kind == ImageGen
        && st.graph.wire.is_none()
        && composer_visible(st)
        && st.selected.ids.is_empty()
        && st.graph.selected.len() == 1
        && st.graph.selected.contains(&n.id)
        && st.ink.tool == Tool::Off
        && st.graph.edges.is_empty()
        && matches!(st.panel, "" | "参考图")
}
pub(super) fn normalize_previews(b: &mut Board) {
    for n in b
        .nodes
        .iter_mut()
        .filter(|n| n.kind == ImageGen && n.output_asset_ids.is_empty())
    {
        n.w = 200.;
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
        let margin = 280_f64.min(w / 2.);
        v.x += x.clamp(margin, w - margin) - x;
        v.y += y.clamp(20., (h - 304.).max(20.)) - y;
        self.transition = None;
    }
}
fn set_ratio(n: &mut Node, r: &str) {
    n.aspect_ratio = r.into();
    n.h = n.w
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
    pub(super) fn pick_for_chat(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.open_reference_picker(CanvasPick::AgentRef, w, cx);
    }
    pub(super) fn compare_selection(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &self.board.active else { return };
        let pics: Vec<_> = b
            .items
            .iter()
            .filter(|i| self.board.selected.ids.contains(&i.id) && i.kind == "image")
            .filter_map(|i| Some((i.id.clone(), external::resolve(i, &self.library)?)))
            .collect();
        match &pics[..] {
            [(first, a), (second, other)] => {
                self.board
                    .compare_pair(a.clone(), other.clone(), [Some(first), Some(second)]);
            }
            [(first, a)] => {
                let target = CanvasPick::Compare {
                    first_id: first.clone(),
                    first_asset: a.clone(),
                };
                self.open_reference_picker(target, w, cx);
            }
            _ => (),
        }
    }
    pub(super) fn open_refs(&mut self, id: String, w: &mut Window, cx: &mut Context<Self>) {
        self.open_reference_picker(CanvasPick::NodeRef { node_id: id }, w, cx);
    }
    fn open_reference_picker(
        &mut self,
        target: CanvasPick,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(b) = &self.board.active else { return };
        self.board.pick_hover = false;
        self.board.pick_light = 0.;
        self.board.category = match &target {
            CanvasPick::AgentRef
                if self.agent.dialogue() && b.items.iter().any(|i| agent::attachable(&i.kind)) =>
            {
                "画布素材"
            }
            CanvasPick::NodeRef { node_id } if available(b, node_id).next().is_some() => "画布图片",
            CanvasPick::AgentRef | CanvasPick::Compare { .. }
                if b.items
                    .iter()
                    .any(|i| i.kind == "image" && target.accepts(i)) =>
            {
                "画布图片"
            }
            _ => "素材库",
        }
        .into();
        self.board.panel = "参考图";
        self.board.graph.picker_at = w.mouse_position();
        self.board.graph.drop_at = None;
        self.board.graph.picker = Some(target);
        self.board.graph.close_menus();
        self.bars.picker = Default::default();
        self.edit(String::new(), w, cx)
    }
    pub(super) fn pick_reference(
        &mut self,
        target: CanvasPick,
        item: Option<String>,
        asset: &Arc<Asset>,
    ) {
        if asset.file_type != "image"
            && !(matches!(target, CanvasPick::AgentRef) && agent::attachable(&asset.file_type))
        {
            return;
        }
        let id = match target {
            CanvasPick::NodeRef { node_id } => node_id,
            CanvasPick::Compare {
                first_id,
                first_asset,
            } => {
                self.board.compare_pair(
                    first_asset,
                    asset.clone(),
                    [Some(&first_id), item.as_deref()],
                );
                self.board.panel = "";
                return;
            }
            CanvasPick::AgentRef => {
                let i = item
                    .and_then(|id| {
                        self.board
                            .active
                            .as_ref()?
                            .items
                            .iter()
                            .find(|i| i.id == id)
                            .cloned()
                    })
                    .unwrap_or_else(|| {
                        let (width, height) = initial_size(asset);
                        let mut i = external::item(&asset.file_type, String::new(), width, height);
                        i.asset_id = Some(asset.id.clone());
                        i
                    });
                self.agent.add_reference(
                    i,
                    asset.clone(),
                    self.board
                        .active
                        .as_ref()
                        .is_some_and(|b| b.global_grayscale),
                );
                self.board.panel = "";
                self.save_agent();
                return;
            }
        };

        let Some(b) = &mut self.board.active else {
            return;
        };
        let Some(n) = node(b, &id) else { return };
        let item_id = if let Some(item) = item {
            item
        } else {
            let (width, height) = initial_size(asset);
            let mut source = n.clone();
            if let Some(image) = b.items.iter().find(|i| i.id == id) {
                source.x = image.x;
                source.y = image.y;
            }
            let (x, y) = self
                .board
                .graph
                .drop_at
                .take()
                .unwrap_or_else(|| free_spot(b, &source, width, height));
            let uid = uid();
            b.items.push(BoardItem {
                id: uid.clone(),
                kind: "image".into(),
                asset_id: Some(asset.id.clone()),
                width,
                height,
                x,
                y,
                z_index: b.items.last().map_or(0, |i| i.z_index + 1),
                flip_x: false,
                flip_y: false,
                grayscale: false,
                crop_json: None,
                depth_json: None,
                grade_json: None,
                note_text: String::new(),
            });
            uid
        };
        let target = ref_target(b, &id);
        if connect(b, ItemOutput { item_id }, target) {
            self.board.panel = "";
            self.save_board()
        }
    }
    pub(crate) fn reference_picker(&self, cx: &Context<Self>) -> Div {
        let st = &self.board;
        let Some(target) = st.graph.picker.clone() else {
            return div();
        };
        let id = match &target {
            CanvasPick::NodeRef { node_id } => node_id.as_str(),
            _ => "",
        };
        let b = st.active.as_ref().unwrap();
        let library = st.category == "素材库";
        let mut tabs = bar();
        let dialogue = matches!(target, CanvasPick::AgentRef) && self.agent.dialogue();
        for (j, label) in [
            if dialogue {
                "画布素材"
            } else {
                "画布图片"
            },
            "素材库",
        ]
        .into_iter()
        .enumerate()
        {
            tabs = tabs.child(
                button(("refs-source", j), label, cx, move |s, w, cx| {
                    s.board.category = label.into();
                    s.bars.picker = Default::default();
                    s.field.update(cx, |f, cx| f.focus(w, cx));
                })
                .flex_1()
                .justify_center()
                .rounded_lg()
                .when(st.category == label, |v| v.bg(rgb(0x334355))),
            )
        }
        let comparing = matches!(target, CanvasPick::Compare { .. });
        let t = st.pick_light;
        let light = t * t * (3. - 2. * t);
        let tint = rgb(0x9ca6ba).blend(Rgba {
            a: light,
            ..rgb(0x8be0ff)
        });
        let mut panel = ui::inset()
            .overflow_hidden()
            .min_h_0()
            .min_w_0()
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(ui::heading(if comparing {
                "选择对比图片"
            } else {
                if dialogue {
                    "添加参考素材"
                } else {
                    "选择参考图"
                }
            }))
            .on_mouse_down_out(cx.listener(|s, _, _, cx| {
                s.board.panel = "";
                cx.notify()
            }))
            .bg(rgb(0x1d1d22))
            .rounded_2xl()
            .w(px(350.))
            .h(px(332.))
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(tabs)
            .child(
                Input::new(&self.field).suffix(
                    bar()
                        .id("canvas-pick")
                        .cursor_pointer()
                        .flex_shrink_0()
                        .rounded_md()
                        .border_1()
                        .border_color(rgba(0x7dd3fc00 | (102. * light) as u32))
                        .bg(rgba(0x38bdf800 | (36. * light) as u32))
                        .text_color(tint)
                        .on_hover(cx.listener(|s, hovered: &bool, _, cx| {
                            s.board.pick_hover = *hovered;
                            cx.notify()
                        }))
                        .on_click(cx.listener(|s, _, w, cx| {
                            cx.stop_propagation();
                            s.finish_note();
                            s.end_drag();
                            s.board.start_canvas_pick();
                            w.focus(&s.focus);
                            cx.notify();
                        }))
                        .size(px(22.))
                        .p_0()
                        .justify_center()
                        .child(icon("cursor").text_color(tint).size(px(14. + light * 2.)))
                        .tooltip(move |w, cx| {
                            gpui_component::tooltip::Tooltip::new(if comparing {
                                "从画布点选对比图"
                            } else {
                                "从画布点选参考素材"
                            })
                            .build(w, cx)
                        }),
                ),
            );
        let q = self.value(cx).to_lowercase();
        let mut hits: Vec<_> = if library {
            self.library
                .assets
                .iter()
                .enumerate()
                .filter(|(i, a)| {
                    picker_kind(&a.file_type, dialogue)
                        && (self.library.index[*i].matches(&q)
                            || a.relative_path.to_lowercase().contains(&q)
                            || a.abs_path.to_lowercase().contains(&q))
                })
                .map(|(_, a)| (None, a.clone()))
                .collect()
        } else {
            available(b, id)
                .chain(
                    b.items
                        .iter()
                        .filter(|i| dialogue && i.kind != "image" && agent::attachable(&i.kind)),
                )
                .filter_map(|i| {
                    Some((
                        Some(i.id.clone()),
                        agent::attachment_asset(i, &self.library)?,
                    ))
                })
                .filter(|(_, a)| matches_image(a, &q))
                .collect()
        };
        if let CanvasPick::Compare {
            first_id,
            first_asset: a,
        } = &target
        {
            hits.retain(|(item, other)| {
                item.as_ref()
                    .map_or_else(|| other.id != a.id, |id| id != first_id)
            })
        }
        if hits.is_empty() {
            panel = panel.child(ui::heading(if comparing {
                "没有匹配的对比图片"
            } else {
                if dialogue {
                    "没有匹配的参考素材"
                } else {
                    "没有匹配的参考图"
                }
            }))
        } else {
            panel = panel.child(ui::overlay(
                ui::fill(),
                &self.bars.picker,
                uniform_list(
                    SharedString::from(format!("refs:{library}:{q}")),
                    hits.len(),
                    cx.processor(move |s, rows: std::ops::Range<usize>, _, cx| {
                        rows.map(|k| {
                            let (item, a) = hits[k].clone();
                            let fx = item
                                .as_ref()
                                .and_then(|id| {
                                    let board = s.board.active.as_ref()?;
                                    let i = board.items.iter().find(|i| &i.id == id)?;
                                    Some(media::Effects::from_item(i, board.global_grayscale))
                                })
                                .unwrap_or_default();
                            let target = target.clone();
                            let selected = a.clone();
                            let d = ui::button_base(("ref-pick", k), "", cx, move |s, _, _| {
                                s.pick_reference(target.clone(), item.clone(), &selected)
                            });
                            if a.file_type != "image" {
                                return mentions::attachment_row(d, &a, true, &mut s.decoder);
                            }
                            mentions::picker_row(
                                d,
                                &a,
                                mentions::thumbnail(&mut s.decoder, &a, &fx),
                            )
                        })
                        .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(self.bars.picker.clone())
                .size_full()
                .min_h_0()
                .min_w_0(),
            ))
        }
        div().absolute().child(deferred(
            anchored()
                .position(st.graph.picker_at)
                .snap_to_window_with_margin(px(8.))
                .child(panel),
        ))
    }
}
fn picker_kind(kind: &str, dialogue: bool) -> bool {
    kind == "image" || (dialogue && kind != "note" && agent::attachable(kind))
}
fn matches_image(a: &Asset, q: &str) -> bool {
    q.is_empty()
        || crate::search::Index::new(&a.name, &a.note, &a.tags).matches(q)
        || a.format.to_lowercase().contains(q)
}
impl CanvasState {
    fn first_selected(&self) -> Option<&str> {
        self.selected
            .current
            .as_deref()
            .or_else(|| self.selected.ids.iter().next().map(String::as_str))
    }
}
fn ref_target(b: &Board, id: &str) -> Port {
    if b.recipes.iter().any(|n| n.id == id) {
        ItemInput { item_id: id.into() }
    } else {
        NodeRefImageIn { node_id: id.into() }
    }
}
pub(super) fn can_reference(b: &Board, id: &str, i: &BoardItem) -> bool {
    i.kind == "image"
        && (id.is_empty()
            || compatible(
                b,
                &ItemOutput {
                    item_id: i.id.clone(),
                },
                &ref_target(b, id),
            ))
}
fn available<'a>(b: &'a Board, id: &'a str) -> impl Iterator<Item = &'a BoardItem> {
    b.items.iter().filter(move |i| can_reference(b, id, i))
}
pub(super) fn free_spot(b: &Board, n: &Node, w: f64, h: f64) -> XY {
    vacant(b, n.x - w - 84., n.y, w, h)
}
pub(super) fn vacant(b: &Board, x: f64, mut y: f64, w: f64, h: f64) -> XY {
    // Jump below every intersecting rectangle, including other nodes.
    loop {
        let mut next = y;
        let mut avoid = |left: f64, top: f64, width: f64, height: f64| {
            if left < x + w + 24.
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
pub(super) fn copy_text(prompt: &str, generated: bool, editor: Option<String>) -> String {
    if generated {
        prompt.to_owned()
    } else {
        editor.unwrap_or_else(|| prompt.to_owned())
    }
}
fn output_tier(n: &Node, v: View, scale: f32) -> media::Tier {
    media::Tier::screen((n.w * v.k).max(n.h * v.k) * scale as f64)
}
fn anchor(n: &Node, v: View, width: f64) -> XY {
    (
        (n.x + n.w / 2.) * v.k + v.x - width / 2.,
        (n.y + n.h) * v.k + v.y + 10.,
    )
}
fn model_info(n: &Node, providers: &[ai::ApiProviderConfig]) -> (String, String) {
    let p = providers
        .iter()
        .find(|p| Some(&p.id) == n.provider_id.as_ref());
    let label = if !n.model_label.is_empty() {
        n.model_label.clone()
    } else {
        n.upscale_model
            .clone()
            .or_else(|| p.map(icons::friendly_model_name))
            .or_else(|| n.provider_id.clone())
            .unwrap_or_else(|| "未知模型".into())
    };
    let key = if n.model_brand.is_empty() {
        p.map(|p| icons::brand_key(p).to_string())
            .unwrap_or_default()
    } else {
        n.model_brand.clone()
    };
    (label, key)
}
fn region_toggle(n: &Node, cx: &Context<Studio>) -> Stateful<Div> {
    const TIP: &str =
        "发送编号框和位置，不发送标注文字。可用「1号框」指定区域。模型生成整图，框外仍可能变化。";
    let id = n.id.clone();
    let on = n.use_annotations;
    ui::button_base(
        "regions",
        if on { "框选开" } else { "框选关" },
        cx,
        move |s, _, _| {
            if let Some(node) = s.board.active.as_mut().and_then(|b| node_mut(b, &id)) {
                node.use_annotations ^= true;
                s.save_board();
            }
        },
    )
    .rounded_full()
    .h(px(28.))
    .px(px(7.))
    .text_size(px(12.))
    .text_color(rgb(if on { 0xffffff } else { 0xc4c6d0 }))
    .hover(move |d| d.bg(rgb(if on { 0x1478e5 } else { 0x414652 })))
    .bg(rgb(if on { 0x0a84ff } else { 0x2d303a }))
    .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new(TIP).build(w, cx))
}

fn creation(
    window: &mut Window,
    st: &CanvasState,
    n: &Node,
    ai: &settings_ai::Panel,
    bars: &ui::Scrolls,
    lib: &Library,
    decoder: &mut Decoder,
    cx: &mut Context<Studio>,
) -> Div {
    let v = st.view;
    let b = st.active.as_ref().unwrap();
    let bounds = st.region.get().size;
    let width = (f32::from(bounds.width) as f64).clamp(1., 540.);
    let (x, y) = anchor(n, v, width);
    let mut card = stack()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .absolute()
        .left(coord(x))
        .top(coord(y))
        .w(coord(width))
        .p_3()
        .gap_2()
        .rounded_2xl()
        .border_1()
        .border_color(rgba(0xffffff18))
        .bg(rgb(0x1c1e26))
        .shadow_sm()
        .text_xs()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation());
    let mut refs = bar().id("creative-refs").h(px(60.)).w_full();
    let generated = b.recipes.iter().any(|r| r.id == n.id);
    let providers = ai
        .providers
        .iter()
        .filter(|c| c.enabled && c.kind.image())
        .collect::<Vec<_>>();
    let current = providers
        .iter()
        .copied()
        .find(|c| Some(&c.id) == n.provider_id.as_ref());
    let upscale = current.and_then(|p| ai.upscale_kind(p)).or_else(|| {
        n.upscale_model
            .as_ref()
            .map(|_| ai::ComfyUpscaleKind::FloatScale)
    });
    if upscale.is_some() && !generated {
        card = card.child(div().text_color(rgb(0x93d7ff)).child("ComfyUI 超分放大"));
    }
    let mut assets = vec![];
    let mut has_notes = false;
    for (j, e) in b
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| key(&e.to) == (generated, &n.id))
    {
        let edge = e.id.clone();
        let mut tile = div()
            .relative()
            .size(px(60.))
            .rounded_lg()
            .overflow_hidden()
            .flex_shrink_0()
            .bg(rgb(0x313441));
        if let Some(item) = ref_item(b, &e.from, &st.graph) {
            if item.kind == "note" {
                if upscale.is_some() {
                    continue;
                }
                has_notes = true;
                tile = tile
                    .w(px(108.))
                    .p_1()
                    .child(icon("note"))
                    .child(div().truncate().child(item.note_text.clone()))
            } else if let Some(a) = external::resolve(&item, lib) {
                let fx = media::Effects::from_item(&item, b.global_grayscale);
                tile = tile.child(if generated || upscale.is_some() {
                    mentions::preview(assets.len(), &a, mentions::thumbnail(decoder, &a, &fx))
                } else {
                    mentions::tile(Some(n.id.clone()), assets.len(), &a, &fx, decoder, cx)
                });
                assets.push((a, fx))
            } else {
                tile = tile.child("缺图")
            }
        } else {
            if generated {
                continue;
            }
            tile = tile.child(icon("nodes"))
        }
        if generated {
            refs = refs.child(tile);
            continue;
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
    if !generated {
        refs = refs.child(mentions::plus(Some(n.id.clone()), false, cx));
    }
    if let Some(kind) = upscale {
        let mut opts = n.upscale;
        opts.src_dims = opts
            .src_dims
            .or_else(|| assets.first().and_then(|(a, fx)| fx.dimensions(a)));
        let actual = if generated {
            b.items
                .iter()
                .find(|i| i.id == n.id)
                .and_then(|i| external::resolve(i, lib))
                .and_then(|a| a.width.zip(a.height))
        } else {
            None
        };
        if let Some(label) = agent::dimension_label(opts, kind, actual) {
            refs = refs.child(
                div()
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(0x223346))
                    .text_color(rgb(0xa6dfff))
                    .child(label),
            )
        }
    }
    if !generated || !assets.is_empty() || has_notes || n.upscale.src_dims.is_some() {
        card = card.child(ui::horizontal(mentions::tray(), &bars.creation, refs));
    }
    if generated {
        let summary = if upscale.is_some() {
            div()
        } else {
            let prompt = b
                .items
                .iter()
                .find(|i| i.id == n.id)
                .map(|item| recipe_prompt(b, item, n))
                .unwrap_or_else(|| n.prompt.clone());
            mentions::prompt_frame(false)
                .child(
                    div()
                        .id("recipe-text")
                        .pr_2()
                        .overflow_hidden()
                        .w_full()
                        .max_h(px(112.))
                        .min_h_0()
                        .min_w_0()
                        .overflow_y_scroll()
                        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                        .whitespace_normal()
                        .text_color(rgb(0xb0b4bf))
                        .child(selectable(format!("recipe-{}", n.id), &prompt, window, cx)),
                )
                .child(mentions::prompt_tools().child(mentions::copy_button(
                    "recipe-copy",
                    move |_| copy_text(&prompt, true, None),
                    cx,
                )))
        };
        if let Some(sent) = &n.request_size
            && let Some(asset) = b
                .items
                .iter()
                .find(|i| i.id == n.id)
                .and_then(|i| external::resolve(i, lib))
            && let Some((w, h)) = asset.width.zip(asset.height)
        {
            let mismatch = sent != &format!("{w}x{h}") && sent != "auto";
            card = card.child(
                div()
                    .text_xs()
                    .text_color(rgb(if mismatch { 0xffcb75 } else { 0xb0b4bf }))
                    .child(format!(
                        "请求 {}  ·  返回 {w} × {h}",
                        sent.replace('x', " × ")
                    )),
            );
        }
        let (label, key) = model_info(n, &ai.providers);
        let details = upscale
            .map(|kind| agent::upscale_label(n.upscale, kind))
            .unwrap_or_else(|| format!("{} · {}", n.resolution, n.aspect_ratio));
        return card
            .bg(rgb(0x181a20))
            .when(upscale.is_none(), |d| d.child(summary))
            .child(
                bar()
                    .min_w_0()
                    .child(icons::saved_brand(&key))
                    .child(div().min_w_0().flex_1().truncate().child(label))
                    .child(div().text_color(rgb(0xb0b4bf)).child(details))
                    .child(
                        chip(
                            n,
                            "branch",
                            if upscale.is_some() {
                                "重新放大"
                            } else {
                                "重新生成"
                            },
                            1.,
                            cx,
                            |s, id, w, cx| {
                                if let Some(next) =
                                    s.board.active.as_mut().and_then(|b| branch(b, &id))
                                {
                                    s.board.graph.dismiss();
                                    s.board.selected = Default::default();
                                    s.board.graph.selected = HashSet::from([next.clone()]);
                                    s.board.reveal_creation();
                                    s.edit_prompt(next, w, cx, true);
                                    s.save_board()
                                }
                            },
                        )
                        .rounded_full()
                        .bg(rgb(0xa6dfff))
                        .text_color(rgb(0x102030)),
                    ),
            );
    }

    if let Some(kind) = upscale {
        card = card.child(agent::upscale_controls(
            Some(n.id.clone()),
            kind,
            n.upscale,
            cx,
        ))
    } else if let Some((_, field)) = st.graph.editor.as_ref().filter(|(id, _)| id == &n.id) {
        card = card.child(mentions::input_frame(
            mentions::Editor::Node,
            &st.graph.mentions,
            field,
            st.graph.expanded != Some(true),
            &assets,
            decoder,
            cx,
        ))
    }
    if let Some(err) = st.graph.errors.get(&n.id) {
        card = card.child(div().text_color(rgb(0xfda4af)).child(err.clone()))
    }
    let label = current.map(icons::friendly_model_name).unwrap_or_else(|| {
        if providers.is_empty() {
            "去配置接口".into()
        } else {
            "选择模型".into()
        }
    });
    let busy = ai.running.contains_key(&n.id);
    let mut menu = None;
    if st.graph.params && upscale.is_none() {
        let id = n.id.clone();
        menu = Some(agent::params(
            current,
            &n.quality,
            &n.resolution,
            &n.aspect_ratio,
            n.count,
            &ai.sliders,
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
        let mut list = stack()
            .id("image-providers")
            .overflow_hidden()
            .min_h_0()
            .min_w_0()
            .gap_0p5()
            .max_h(px(184.));
        for (j, p) in providers.iter().enumerate() {
            let provider = p.id.clone();
            let id = n.id.clone();
            let active = current.is_some_and(|c| c.id == p.id);
            list = list.child(
                button(("image-provider", j), "", cx, move |s, _, _| {
                    s.board.graph.close_menus();
                    s.board.graph.end_edit();
                    s.board.graph.errors.remove(&id);
                    s.change_node(&id, |n| n.provider_id = Some(provider.clone()))
                })
                .h(px(34.))
                .px_2p5()
                .rounded_xl()
                .bg(if active {
                    rgba(0xffffff16)
                } else {
                    rgba(0x00000000)
                })
                .hover(|d| {
                    d.bg(if active {
                        rgba(0xffffff1c)
                    } else {
                        rgba(0xffffff0c)
                    })
                })
                .map(|d| icons::model_row(d, p))
                .when(active, |d| {
                    d.child(div().text_xs().text_color(rgb(0xffffff)).child("✓"))
                }),
            )
        }
        menu = Some(
            stack()
                .w_full()
                .child(
                    bar()
                        .px_3()
                        .pt_2p5()
                        .pb_1p5()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgba(0xffffff80))
                                .child("生图模型"),
                        )
                        .child(div().flex_1()),
                )
                .child(div().px_1p5().pb_2().child(ui::vertical(
                    stack().max_h(px(184.)),
                    &bars.providers,
                    list,
                ))),
        )
    }
    let trigger = Region::default();
    let empty = providers.is_empty();
    card = card.child(
        bar()
            .w_full()
            .min_w_0()
            .gap_1p5()
            .when(upscale.is_none(), |d| {
                d.child(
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
                    .flex_shrink_0()
                    .relative()
                    .child(measure(trigger.clone()))
                    .rounded_full()
                    .bg(rgb(0x2d303a)),
                )
            })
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
                .w(px(148.))
                .flex_shrink()
                .truncate()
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
            .when(n.kind == ImageGen && upscale.is_none(), |d| {
                d.child(region_toggle(n, cx).flex_shrink_0())
            })
            .child(div().flex_1().min_w_0())
            .child(
                chip(
                    n,
                    "create",
                    if busy {
                        "生成中…"
                    } else if upscale.is_some() {
                        "开始放大"
                    } else {
                        "生成"
                    },
                    1.,
                    cx,
                    |s, id, _, _| s.generate_from_prompt(id),
                )
                .flex_shrink_0()
                .px_3()
                .rounded_full()
                .bg(rgb(0xa6dfff))
                .text_color(rgb(0x102030)),
            ),
    );
    if let Some(m) = menu {
        card = card.child(
            div().absolute().bottom(px(49.)).left_2().child(deferred(
                anchored()
                    .anchor(Corner::BottomLeft)
                    .snap_to_window_with_margin(px(8.))
                    .child(
                        stack()
                            .w(px(344.))
                            .min_w_0()
                            .min_h_0()
                            .overflow_hidden()
                            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .rounded_2xl()
                            .bg(rgb(0x15161c))
                            .border_1()
                            .border_color(rgba(0xffffff16))
                            .shadow_lg()
                            .occlude()
                            .on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                                if trigger.get().contains(&e.position) {
                                    return;
                                }
                                s.board.graph.close_menus();
                                cx.notify()
                            }))
                            .child(m),
                    ),
            )),
        )
    }
    card
}
fn owner(b: &Board, p: XY, pad: f64) -> Option<&str> {
    let hit = |x: f64, y: f64, w: f64, h: f64| {
        p.0 >= x - pad && p.0 <= x + w + pad && p.1 >= y && p.1 <= y + h
    };
    b.nodes
        .iter()
        .rev()
        .find(|n| hit(n.x, n.y, n.w, n.h))
        .map(|n| n.id.as_str())
        .or_else(|| {
            b.items
                .iter()
                .filter(|i| hit(i.x, i.y, i.width, i.height))
                .max_by_key(|i| i.z_index)
                .map(|i| i.id.as_str())
        })
}
fn exposed(b: &Board, p: &Port, at: XY) -> bool {
    owner(b, at, 0.) == Some(key(p).1)
}
fn intersects(a: XY, b: XY, p: XY, q: XY) -> bool {
    let (mut low, mut high) = (0f64, 1f64);
    for (start, end, min, max) in [
        (a.0, b.0, p.0.min(q.0), p.0.max(q.0)),
        (a.1, b.1, p.1.min(q.1), p.1.max(q.1)),
    ] {
        let d = end - start;
        if d.abs() < 1e-9 {
            if start < min || start > max {
                return false;
            }
            continue;
        }
        let l = (min - start) / d;
        let h = (max - start) / d;
        low = low.max(l.min(h));
        high = high.min(l.max(h));
    }
    low <= high
}
fn curve_hit(a: XY, b: XY, p: XY, q: XY) -> bool {
    let offset = ((b.0 - a.0).abs() * 0.45).max(44.);
    let mut prev = a;
    for step in 1..=48 {
        let t = step as f64 / 48.;
        let u = 1. - t;
        let k = t * t * (3. - 2. * t);
        let at = (
            a.0 + (b.0 - a.0) * k + 3. * u * t * (u - t) * offset,
            a.1 + (b.1 - a.1) * k,
        );
        if intersects(prev, at, p, q) {
            return true;
        }
        prev = at;
    }
    false
}
impl CanvasState {
    fn hit_edges(&self, p: XY, q: XY) -> Vec<String> {
        let Some(b) = &self.active else { return vec![] };
        if self.line_mode == LineMode::Hidden {
            return vec![];
        }
        let selected = |port: &Port| {
            let (item, id) = key(port);
            if item {
                self.selected.ids.contains(id)
            } else {
                self.graph.selected.contains(id)
            }
        };
        b.edges
            .iter()
            .filter(|e| {
                self.line_mode == LineMode::All
                    || selected(&e.from)
                    || selected(&e.to)
                    || self.graph.edges.contains(&e.id)
            })
            .filter_map(|e| curve_hit(pos(b, &e.from)?, pos(b, &e.to)?, p, q).then(|| e.id.clone()))
            .collect()
    }
    pub(super) fn edge_marquee(&mut self, p: XY, q: XY) {
        let hits = self.hit_edges(p, q);
        self.graph.edges.clone_from(&self.graph.edge_base);
        self.graph.edges.extend(hits);
    }
    pub(super) fn click_edge(&mut self, p: XY, multi: bool, right: bool) -> bool {
        let r = 5. / self.view.k;
        let Some(id) = self.hit_edges((p.0 - r, p.1 - r), (p.0 + r, p.1 + r)).pop() else {
            return false;
        };
        if right && self.graph.edges.contains(&id) {
            return true;
        }
        if !multi {
            self.selected = Default::default();
            self.graph.dismiss()
        }
        if !self.graph.edges.insert(id.clone()) {
            self.graph.edges.remove(&id);
        }
        true
    }
}
impl State {
    pub(crate) fn escape_menu(&mut self) -> bool {
        if self.pending.is_some() || self.wire.is_some() || self.params || self.menu.is_some() {
            self.close_menus();
            true
        } else {
            false
        }
    }
}
fn wired_node(b: &mut Board, port: Port, at: XY) -> Option<String> {
    let id = add(b, ImageGen, at);
    let other = if matches!(port, NodeRefImageIn { .. } | ItemInput { .. }) {
        NodeImageOut {
            node_id: id.clone(),
        }
    } else {
        NodeRefImageIn {
            node_id: id.clone(),
        }
    };
    if connect(b, port, other) {
        Some(id)
    } else {
        b.nodes.pop();
        None
    }
}
fn node_source(kind: &str) -> bool {
    matches!(kind, "image" | "note")
}
fn wire_actions(kind: &str) -> Vec<&'static str> {
    let mut choices = vec![];
    if node_source(kind) {
        choices.push("新建 AI 生图节点");
    }
    if agent::attachable(kind) {
        choices.push("发给右侧 Agent");
    }
    choices
}
#[core::prelude::v1::test]
fn agent_wire_choices() {
    for kind in ["note", "doc", "image", "video"] {
        assert!(wire_actions(kind).contains(&"发给右侧 Agent"));
    }
    assert_eq!(wire_actions("video"), ["发给右侧 Agent"]);
    assert_eq!(wire_actions("doc").len(), 1);
    assert_eq!(wire_actions("note").len(), 2);
}
fn wire_menu(st: &CanvasState, cx: &Context<Studio>) -> Option<Div> {
    let (source, at) = st.graph.pending.as_ref()?;
    let b = st.active.as_ref()?;
    let size = st.region.get().size;
    let x = (at.0 * st.view.k + st.view.x).clamp(0., (f32::from(size.width) as f64 - 202.).max(0.));
    let y =
        (at.1 * st.view.k + st.view.y).clamp(0., (f32::from(size.height) as f64 - 112.).max(0.));
    let mut menu = ui::inset()
        .overflow_hidden()
        .min_h_0()
        .min_w_0()
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .absolute()
        .left(coord(x))
        .top(coord(y))
        .w(px(200.))
        .p_2()
        .gap_1()
        .shadow_lg()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down_out(cx.listener(|s, _, _, cx| {
            s.board.graph.pending = None;
            cx.notify()
        }));
    let choices = match source {
        NodeRefImageIn { .. } | NodePromptIn { .. } => vec![
            "新建便签（提示词）",
            "从素材库添加参考图",
            "新建上游 AI 生图节点",
        ],
        ItemInput { .. } => vec!["新建上游 AI 生图节点"],
        ItemOutput { item_id } => wire_actions(&b.items.iter().find(|i| &i.id == item_id)?.kind),
        _ => vec!["新建 AI 生图节点"],
    };
    for action in choices {
        menu = menu.child(button(action, action, cx, move |s, w, cx| {
            let Some((port, at)) = s.board.graph.pending.take() else {
                return;
            };
            s.board.graph.dismiss();
            s.board.selected = Default::default();
            let Some(b) = s.board.active.as_mut() else {
                return;
            };
            match action {
                "发给右侧 Agent" => {
                    s.board.selected.select(key(&port).1.into(), false);
                    s.attach_selected(w, cx);
                    return;
                }
                "从素材库添加参考图" => {
                    let id = key(&port).1.to_owned();
                    s.board.graph.selected.insert(id.clone());
                    s.open_refs(id, w, cx);
                    s.board.category = "素材库".into();
                    s.board.graph.drop_at = Some(at);
                    return;
                }
                "新建便签（提示词）" => {
                    let mut note = external::note(String::new());
                    notes::inherit(&mut note, s.note_style.as_deref());
                    note.x = at.0;
                    note.y = at.1;
                    note.z_index = b.items.last().map_or(0, |i| i.z_index + 1);
                    let item_id = note.id.clone();
                    b.items.push(note);
                    connect(
                        b,
                        ItemOutput {
                            item_id: item_id.clone(),
                        },
                        port,
                    );
                    s.board.selected.select(item_id, false);
                    s.start_note(w, cx)
                }
                _ => {
                    if let Some(id) = wired_node(b, port, at) {
                        if let Some(n) = node_mut(b, &id)
                            && n.provider_id.is_none()
                        {
                            n.provider_id =
                                s.ai.providers
                                    .iter()
                                    .find(|p| p.enabled && p.kind.image())
                                    .map(|p| p.id.clone())
                        }
                        s.board.graph.selected.insert(id);
                        s.board.reveal_creation()
                    }
                }
            }
            s.save_board()
        }))
    }
    Some(menu)
}

impl Studio {
    pub(super) fn full_prompt(&mut self, node: bool, w: &mut Window, cx: &mut Context<Self>) {
        let field = if node {
            self.board.graph.editor.as_ref().map(|(_, f)| f.clone())
        } else {
            Some(self.agent.prompt_data().0)
        };
        let Some(source) = field else { return };
        if ime::marked(w, cx) {
            return;
        }
        let field = mentions::expanded_field(&source, w, cx);
        self.mention_menu(node).blur();
        self.board.graph.expanded = Some(node);
        self.prompt_expanded = Some(field.clone());
        cx.subscribe_in(&field, w, move |s, input, event: &InputEvent, w, cx| {
            if s.board.graph.expanded != Some(node) || s.prompt_expanded.as_ref() != Some(input) {
                return;
            }
            match event {
                InputEvent::Change => {
                    s.mention_menu(node).update(input.read(cx));
                    s.sync_full_prompt(node, input, w, cx);
                }
                InputEvent::Focus => s.mention_menu(node).focused = true,
                InputEvent::Blur => s.mention_menu(node).blur(),
                _ => return,
            }
            cx.notify();
        })
        .detach();
        let cursor = source.read(cx).cursor_position();
        field.update(cx, |i, cx| i.set_cursor_position(cursor, w, cx));
        cx.notify();
    }

    fn sync_full_prompt(
        &mut self,
        node: bool,
        field: &Entity<InputState>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if node {
            if let Some((id, small)) = &self.board.graph.editor {
                mentions::mirror(field, small, w, cx);
                if let Some(n) = self.board.active.as_mut().and_then(|b| node_mut(b, id)) {
                    n.prompt = field.read(cx).value().to_string();
                }
            }
        } else {
            self.agent.sync_prompt_draft(field, w, cx);
        }
    }

    pub(crate) fn close_prompt(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if ime::marked(w, cx) {
            return;
        }
        if let Some(node) = self.board.graph.expanded.take() {
            if let Some(field) = self.prompt_expanded.take() {
                self.sync_full_prompt(node, &field, w, cx);
            }
            self.mention_menu(node).blur();
            if node {
                self.save_board();
            } else {
                self.save_agent();
            }
        }
        w.focus(&self.focus);
        cx.notify();
    }
    pub(crate) fn prompt_overlay(&mut self, cx: &Context<Self>) -> Div {
        let st = &self.board;
        let node = st.graph.expanded.unwrap();
        let Some(field) = &self.prompt_expanded else {
            return div();
        };
        let (assets, id) = if node {
            let Some((id, _)) = &st.graph.editor else {
                return div();
            };
            let Some(b) = &st.active else { return div() };
            let pics = b
                .edges
                .iter()
                .filter(|e| key(&e.to).1 == id)
                .filter_map(|e| ref_item(b, &e.from, &st.graph))
                .filter(|i| i.kind == "image")
                .filter_map(|i| {
                    Some((
                        external::resolve(&i, &self.library)?,
                        media::Effects::from_item(&i, b.global_grayscale),
                    ))
                })
                .collect();
            (pics, Some(id.clone()))
        } else {
            (self.agent.prompt_data().1, None)
        };
        let menu = if node {
            &st.graph.mentions
        } else {
            &self.agent.mentions
        };
        let mut refs = bar().id("prompt-refs").h(px(60.)).w_full();
        for (j, (a, fx)) in assets.iter().enumerate() {
            refs = refs.child(div().size(px(60.)).flex_shrink_0().child(mentions::tile(
                id.clone(),
                j,
                a,
                fx,
                &mut self.decoder,
                cx,
            )))
        }
        let input = mentions::input_frame(
            mentions::Editor::Expanded(node),
            menu,
            field,
            true,
            &assets,
            &mut self.decoder,
            cx,
        );
        mentions::editor_mask(cx, Studio::close_prompt).child(
            mentions::editor_card()
                .when(!assets.is_empty(), |d| {
                    d.child(ui::horizontal(mentions::tray(), &self.bars.prompt, refs))
                })
                .child(input)
                .child(
                    bar().justify_end().child(
                        button("prompt-done", "完成", cx, Studio::close_prompt)
                            .bg(rgb(0xa6dfff))
                            .text_color(rgb(0x102030)),
                    ),
                ),
        )
    }
}

#[core::prelude::v1::test]
fn old_recipe_and_snapshot() {
    let mut p = ai::ApiProviderConfig::new(ai::ProviderKind::OpenAiImage);
    p.model = "gpt-image-1".into();
    let mut n: Node = serde_json::from_value(json!({"provider_id":p.id})).unwrap();
    assert!(!n.use_annotations);
    assert!(n.model_label.is_empty() && n.model_brand.is_empty());
    let old = model_info(&n, std::slice::from_ref(&p));
    assert_eq!(old.0, icons::friendly_model_name(&p));
    assert_eq!(old.1, "brand-openai");
    agent::snapshot(&mut n, &p);
    p.model = "flux".into();
    assert_eq!(model_info(&n, &[p]), old);
    assert_eq!(model_info(&n, &[]), old);
}

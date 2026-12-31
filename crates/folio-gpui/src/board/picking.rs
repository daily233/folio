use super::*;

#[derive(Clone)]
pub(super) enum CanvasPick {
    Compare {
        first_id: String,
        first_asset: Arc<Asset>,
    },
    NodeRef {
        node_id: String,
    },
    AgentRef,
}

impl CanvasPick {
    pub(super) fn accepts(&self, item: &BoardItem) -> bool {
        match self {
            Self::Compare { first_id, .. } => item.kind == "image" && &item.id != first_id,
            Self::NodeRef { .. } => item.kind == "image",
            Self::AgentRef => agent::attachable(&item.kind),
        }
    }

    // max_by_key prefers the last painted item on equal layers. Resolve only
    // candidates under the pointer, including generated images and notes.
    fn hit<'a>(
        &self,
        b: &'a Board,
        lib: &Library,
        (x, y): (f64, f64),
    ) -> Option<(&'a BoardItem, Arc<Asset>)> {
        b.items
            .iter()
            .filter(|i| {
                x >= i.x && x < i.x + i.width && y >= i.y && y < i.y + i.height && self.accepts(i)
            })
            .filter(|i| match self {
                Self::NodeRef { node_id } => nodes::can_reference(b, node_id, i),
                _ => true,
            })
            .filter_map(|i| Some((i, agent::attachment_asset(i, lib)?)))
            .max_by_key(|(i, _)| i.z_index)
    }
}

impl CanvasState {
    pub(crate) fn animate_pick(&mut self) -> bool {
        let old = self.pick_light;
        self.pick_light = if self.pick_hover && self.panel == "参考图" {
            (old + 0.1).min(1.)
        } else {
            (old - 0.1).max(0.)
        };
        old != self.pick_light || (self.canvas_pick.is_some() && self.pick_glow.borrow().is_some())
    }
    pub(super) fn start_canvas_pick(&mut self) {
        self.pick_glow.get_mut().take();
        self.pick_hover = false;
        self.canvas_pick = self.graph.picker.take();
        self.graph.close_menus();
        self.panel = "";
        self.right = None;
        self.stop_focus();
    }
    pub(super) fn take_pick(
        &mut self,
        lib: &Library,
        pos: (f64, f64),
    ) -> Option<(CanvasPick, String, Arc<Asset>)> {
        let target = self.canvas_pick.take()?;
        let (item, asset) = target.hit(self.active.as_ref()?, lib, pos)?;
        Some((target, item.id.clone(), asset))
    }

    pub(crate) fn picking(&self) -> bool {
        self.canvas_pick.is_some()
    }
    pub(crate) fn escape_canvas_pick(&mut self, key: &str) -> bool {
        key == "escape" && self.cancel_canvas_pick()
    }
    pub(crate) fn cancel_canvas_pick(&mut self) -> bool {
        self.canvas_pick.take().is_some()
    }
}

impl Studio {
    fn pick_down(&mut self, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let st = &mut self.board;
        if !st.picking() {
            return;
        }
        if e.button == MouseButton::Right {
            st.cancel_canvas_pick();
            self.end_drag();
        } else if e.button == MouseButton::Middle || st.space {
            st.begin_drag(Gesture::Pan, e.position, e.button);
        } else if st.drag.is_none() {
            let pos = st.view.world(st.local(e.position));
            if let Some((target, id, asset)) = st.take_pick(&self.library, pos) {
                self.pick_reference(target, Some(id), &asset);
            }
        }
        cx.notify()
    }

    pub(super) fn pick_layer(&self, target: &CanvasPick, w: &Window, cx: &Context<Self>) -> Div {
        let st = &self.board;
        let v = st.view;
        let pos = w.mouse_position();
        let hit = st
            .active
            .as_ref()
            .filter(|_| st.region.get().contains(&pos) && !st.space && st.drag.is_none())
            .and_then(|b| target.hit(b, &self.library, v.world(st.local(pos))));
        let hovered = hit.as_ref().map(|(i, _)| i.id.clone());
        let mut glow = st.pick_glow.borrow_mut();
        if glow.as_ref().map(|(id, _)| id) != hovered.as_ref() {
            *glow = hovered.clone().map(|id| (id, std::time::Instant::now()));
        }
        let seconds = glow
            .as_ref()
            .map_or(0., |(_, start)| start.elapsed().as_secs_f32());
        let light = (seconds / 0.14).min(1.) * (0.93 + 0.07 * (seconds * 3.).sin());
        let hint = match target {
            CanvasPick::Compare { .. } => "点击画布图片进入对比 · Esc 取消",
            CanvasPick::NodeRef { .. } => "点击画布图片添加为参考 · Esc 取消",
            CanvasPick::AgentRef => "点击画布素材添加为参考 · Esc 取消",
        };
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .min_h_0()
            .min_w_0()
            .child(
                div()
                    .id("canvas-pick-mask")
                    .on_hover(cx.listener(|_, _: &bool, _, cx| cx.notify()))
                    .absolute()
                    .inset_0()
                    .overflow_hidden()
                    .min_w_0()
                    .min_h_0()
                    .bg(rgba(0x06080da8))
                    .occlude()
                    .on_mouse_down_out(cx.listener(|s, _, _, cx| {
                        if s.board.cancel_canvas_pick() {
                            s.end_drag();
                            cx.notify()
                        }
                    }))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::pick_down))
                    .on_mouse_down(MouseButton::Right, cx.listener(Self::pick_down))
                    .on_mouse_down(MouseButton::Middle, cx.listener(Self::pick_down))
                    .on_scroll_wheel(cx.listener(Self::zoom_canvas))
                    .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                        cx.stop_propagation();
                        let st = &s.board;
                        if !st.space
                            && st.drag.is_none()
                            && let (Some(b), Some(target)) = (&st.active, &st.canvas_pick)
                        {
                            let next = target
                                .hit(b, &s.library, st.view.world(st.local(e.position)))
                                .map(|(i, _)| i.id.as_str());
                            if next != hovered.as_deref() {
                                cx.notify();
                            }
                        }
                    }))
                    .when_some(hit, |d, (i, _)| {
                        d.cursor_pointer().child(
                            div()
                                .absolute()
                                .left(coord(i.x * v.k + v.x))
                                .top(coord(i.y * v.k + v.y))
                                .w(coord(i.width * v.k))
                                .h(coord(i.height * v.k))
                                .border_2()
                                .border_color(rgba(0x38bdf800 | (255. * light) as u32))
                                .bg(rgba(0x90dcff00 | (56. * light) as u32)),
                        )
                    })
                    .child(
                        bar()
                            .absolute()
                            .top(px(12.))
                            .w_full()
                            .justify_center()
                            .child(
                                div()
                                    .max_w_full()
                                    .truncate()
                                    .rounded_full()
                                    .px_3()
                                    .py_1()
                                    .text_xs()
                                    .bg(rgba(0x181c24ee))
                                    .text_color(rgb(0xe0f2fe))
                                    .child(hint),
                            ),
                    ),
            )
    }
}

#[core::prelude::v1::test]
fn pick_modes_and_cancellation() {
    let mut i = external::item("image", String::new(), 50., 50.);
    let compare = CanvasPick::Compare {
        first_id: i.id.clone(),
        first_asset: Arc::new(media::local_record(
            std::path::Path::new("a"),
            "a".into(),
            "image",
            "PNG".into(),
            0,
        )),
    };
    let node = CanvasPick::NodeRef {
        node_id: "generator".into(),
    };
    assert!(!compare.accepts(&i));
    i.id = "second".into();
    for kind in [
        "image", "video", "doc", "note", "stroke", "audio", "model3d",
    ] {
        i.kind = kind.into();
        assert_eq!(compare.accepts(&i), kind == "image");
        assert_eq!(node.accepts(&i), kind == "image");
        assert_eq!(
            CanvasPick::AgentRef.accepts(&i),
            matches!(kind, "image" | "video" | "doc" | "note")
        );
    }
    let mut st = CanvasState::default();
    st.panel = "参考图";
    st.graph.picker = Some(node);
    st.start_canvas_pick();
    assert!(st.panel.is_empty() && st.graph.picker.is_none());
    assert!(!st.escape_canvas_pick("space"));
    assert!(st.picking());
    assert!(st.escape_canvas_pick("escape"));
    assert!(!st.picking());
    assert!(!st.cancel_canvas_pick());
}

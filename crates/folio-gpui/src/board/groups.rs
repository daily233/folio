use super::*;
use folio_core::models::BoardGroup;

impl CanvasState {
    pub(crate) fn grouped(&self) -> bool {
        self.active.as_ref().is_some_and(|b| {
            b.groups.iter().any(|g| {
                g.members
                    .iter()
                    .any(|id| self.selected.ids.contains(id) || self.graph.selected.contains(id))
            })
        })
    }
    pub(super) fn expand_groups(&mut self) {
        let Some(b) = &self.active else { return };
        for group in &b.groups {
            if group
                .members
                .iter()
                .any(|id| self.selected.ids.contains(id) || self.graph.selected.contains(id))
            {
                for id in &group.members {
                    if b.nodes.iter().any(|n| n.id == *id) {
                        self.graph.selected.insert(id.clone());
                    } else {
                        self.selected.ids.insert(id.clone());
                        if self.selected.current.is_none() {
                            self.selected.current = Some(id.clone())
                        }
                    }
                }
            }
        }
    }
    fn frame_stroke(&self, p: Point<Pixels>) -> bool {
        let pos = self.view.world(self.local(p));
        self.active
            .iter()
            .flat_map(|b| &b.items)
            .any(|i| paint::hit(i, pos, 4. / self.view.k))
    }
    pub(super) fn select_frame(&mut self, id: &str, multi: bool) -> bool {
        let Some(b) = &self.active else { return false };
        let Some(group) = b.groups.iter().find(|g| g.id == id) else {
            return false;
        };
        self.collapse = None;
        self.grading = None;
        self.graph.edges.clear();
        let full = group
            .members
            .iter()
            .all(|m| self.selected.ids.contains(m) || self.graph.selected.contains(m));
        if !multi {
            self.selected = Default::default();
            self.graph.selected.clear();
        }
        for m in &group.members {
            if multi && full {
                self.selected.ids.remove(m);
                self.graph.selected.remove(m);
            } else if b.nodes.iter().any(|n| n.id == *m) {
                self.graph.selected.insert(m.clone());
            } else if b.items.iter().any(|i| i.id == *m) {
                self.selected.ids.insert(m.clone());
            }
        }
        self.selected.current = b
            .items
            .iter()
            .rev()
            .find(|i| self.selected.ids.contains(&i.id))
            .map(|i| i.id.clone());
        !(multi && full)
    }
    pub(super) fn select_group(&mut self, id: &str, multi: bool, inside: bool) -> bool {
        let Some(group) = self
            .active
            .as_ref()
            .and_then(|b| b.groups.iter().find(|g| g.members.iter().any(|m| m == id)))
        else {
            return false;
        };
        self.collapse = None;
        let selected = self.selected.ids.contains(id) || self.graph.selected.contains(id);
        if inside || (!multi && !selected) {
            self.selected = Default::default();
            self.graph.selected.clear();
            self.graph.edges.clear();
        }
        if inside {
            return false;
        }
        if multi && selected {
            for key in &group.members {
                self.selected.ids.remove(key);
                self.graph.selected.remove(key);
            }
            self.selected.current = self.selected.ids.iter().next().cloned();
        } else {
            if self
                .active
                .as_ref()
                .unwrap()
                .nodes
                .iter()
                .any(|n| n.id == id)
            {
                self.graph.selected.insert(id.into());
            } else {
                self.selected.ids.insert(id.into());
                self.selected.current = Some(id.into())
            }
            self.expand_groups();
        }
        true
    }
    pub(super) fn pick_member(&mut self, id: String, e: &MouseDownEvent) {
        let multi = e.modifiers.control || e.modifiers.shift;
        if !multi {
            self.graph.edges.clear()
        }
        if self.select_group(&id, multi, e.modifiers.alt || e.click_count == 2) {
            if self.selected.ids.contains(&id) {
                self.begin_drag(Gesture::Move, e.position, MouseButton::Left)
            }
        } else {
            self.pick_item(id, multi, e.position)
        }
    }
    pub(super) fn regroup(&mut self, split: bool) -> bool {
        self.expand_groups();
        let ids: HashSet<_> = self
            .selected
            .ids
            .union(&self.graph.selected)
            .cloned()
            .collect();
        let Some(b) = &mut self.active else {
            return false;
        };
        if !split && ids.len() < 2 {
            return false;
        }
        let old = b.groups.len();
        b.groups
            .retain(|g| !g.members.iter().any(|id| ids.contains(id)));
        if split {
            return old != b.groups.len();
        }
        b.groups.push(BoardGroup {
            id: uuid::Uuid::new_v4().to_string(),
            name: format!("分组 {}", b.groups.len() + 1),
            members: ids.into_iter().collect(),
        });
        true
    }
}
impl Studio {
    pub(crate) fn group_action(&mut self, split: bool) {
        self.board.arrange_menu = None;
        if self.board.regroup(split) {
            self.save_board()
        }
    }
    pub(crate) fn finish_group_name(&mut self, cx: &Context<Self>) {
        if let Some(id) = self.board.naming.take()
            && let Some(g) = self
                .board
                .active
                .as_mut()
                .and_then(|b| b.groups.iter_mut().find(|g| g.id == id))
        {
            let text = self.field.read(cx).value();
            if !text.trim().is_empty() {
                g.name = text.trim().to_owned();
                self.save_board()
            }
        }
    }
    pub(super) fn group_frames(&self, mut area: Div, cx: &Context<Self>) -> Div {
        let st = &self.board;
        let b = st.active.as_ref().unwrap();
        let v = st.view;
        for (j, g) in b.groups.iter().enumerate() {
            let mut rects = b
                .items
                .iter()
                .filter(|i| g.members.contains(&i.id))
                .map(|i| (i.x, i.y, i.x + i.width, i.y + i.height))
                .chain(
                    b.nodes
                        .iter()
                        .filter(|n| g.members.contains(&n.id))
                        .map(|n| (n.x, n.y, n.x + n.w, n.y + n.h)),
                );
            let Some(first) = rects.next() else { continue };
            let (x, y, r, d) = rects.fold(first, |a, p| {
                (a.0.min(p.0), a.1.min(p.1), a.2.max(p.2), a.3.max(p.3))
            });
            let interactive =
                st.ink.tool == Tool::Off && st.draft.is_none() && st.naming.as_ref() != Some(&g.id);
            let bind = |d: Div, title: bool| {
                let key = g.id.clone();
                let right = key.clone();
                let name = g.name.clone();
                d.when(interactive, |d| {
                    d.cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                                if s.board.drawing_active()
                                    || s.board.draft.is_some()
                                    || (!title
                                        && !s.board.space
                                        && s.board.frame_stroke(e.position))
                                {
                                    return;
                                }
                                cx.stop_propagation();
                                s.finish_note();
                                w.focus(&s.focus);
                                let st = &mut s.board;
                                st.graph.close_menus();
                                st.panel = "";
                                st.point = st.local(e.position);
                                let multi = e.modifiers.control || e.modifiers.shift;
                                if st.space {
                                    st.begin_drag(Gesture::Pan, e.position, MouseButton::Left);
                                } else if title && e.click_count == 2 {
                                    st.naming = Some(key.clone());
                                    s.edit(name.clone(), w, cx);
                                } else if !title
                                    && st.click_edge(st.view.world(st.point), multi, false)
                                {
                                    // Connections are painted above the frame.
                                } else if st.select_frame(&key, multi) {
                                    st.begin_drag(Gesture::Move, e.position, MouseButton::Left);
                                }
                                cx.notify();
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                                if s.board.drawing_active()
                                    || s.board.draft.is_some()
                                    || (!title
                                        && !s.board.space
                                        && s.board.frame_stroke(e.position))
                                {
                                    return;
                                }
                                cx.stop_propagation();
                                s.finish_note();
                                w.focus(&s.focus);
                                s.board.panel = "";
                                s.board.graph.close_menus();
                                s.board.point = s.board.local(e.position);
                                if !title
                                    && s.board.click_edge(
                                        s.board.view.world(s.board.point),
                                        false,
                                        true,
                                    )
                                {
                                    s.menu("连线", None, String::new(), e.position, w, cx);
                                } else if s.board.select_frame(&right, false) {
                                    s.menu(
                                        "画布项",
                                        s.selected_asset(),
                                        String::new(),
                                        e.position,
                                        w,
                                        cx,
                                    );
                                }
                                cx.notify();
                            }),
                        )
                })
            };
            let key = g.id.clone();
            let name = g.name.clone();
            let label = if st.naming.as_ref() == Some(&key) {
                div()
                    .w(px(156.))
                    .child(Input::new(&self.field))
                    .into_any_element()
            } else {
                bind(div(), true)
                    .id(("group", j))
                    .rounded_md()
                    .bg(rgb(0x292e39))
                    .px_2()
                    .text_xs()
                    .child(name)
                    .into_any_element()
            };
            area = area.child(
                bind(div(), false)
                    .absolute()
                    .left(coord(x * v.k + v.x - 10.))
                    .top(coord(y * v.k + v.y - 10.))
                    .w(coord((r - x) * v.k + 20.))
                    .h(coord((d - y) * v.k + 20.))
                    .rounded_lg()
                    .border_1()
                    .border_color(rgba(0x829dc366))
                    .bg(rgba(0x35436815))
                    .child(div().absolute().bottom_full().mb_1().child(label)),
            )
        }
        area
    }
}

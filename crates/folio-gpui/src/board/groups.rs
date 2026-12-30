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
            let member = b
                .items
                .iter()
                .find(|i| g.members.contains(&i.id))
                .map(|i| i.id.clone());
            let key = g.id.clone();
            let name = g.name.clone();
            let label = if st.naming.as_ref() == Some(&key) {
                div().w(px(156.)).child(Input::new(&self.field))
            } else {
                div().child(
                    div()
                        .id(("group", j))
                        .cursor_pointer()
                        .rounded_md()
                        .bg(rgb(0x292e39))
                        .px_2()
                        .text_xs()
                        .child(name.clone())
                        .when_some(member, |label, id| {
                            label.on_mouse_down(
                                MouseButton::Right,
                                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    s.board.right = Some((e.position, Some(id.clone())));
                                }),
                            )
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                                cx.stop_propagation();
                                if e.click_count == 2 {
                                    s.board.naming = Some(key.clone());
                                    s.edit(name.clone(), w, cx)
                                }
                                cx.notify()
                            }),
                        ),
                )
            };
            area = area.child(
                div()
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

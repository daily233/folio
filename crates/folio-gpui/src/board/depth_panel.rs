use super::*;
use crate::depth::{Action, DepthModel::*, DepthParams, DepthQuality::*, DepthViewMode::*};

fn range(n: usize) -> (f32, f32) {
    if n == 2 { (0.2, 3.8) } else { (0., 1.) }
}
impl Studio {
    fn edit_depth(&mut self, edit: impl FnOnce(&mut DepthParams)) {
        if let Some(i) = self.board.current_mut() {
            let mut p = DepthParams::parse(i.depth_json.as_deref());
            edit(&mut p);
            i.depth_json = p.encode();
        }
    }
    pub(crate) fn depth_motion(&mut self, pos: Point<Pixels>, reset: bool, cx: &mut Context<Self>) {
        if let Some((n, b)) = self.board.depth_drag {
            let fraction =
                (f32::from(pos.x - b.origin.x) / f32::from(b.size.width).max(1.)).clamp(0., 1.);
            let (min, span) = range(n);
            self.edit_depth(|p| {
                *p.slider(n) = if reset {
                    *DepthParams::default().slider(n)
                } else {
                    min + fraction * span
                }
            });
            cx.notify();
        }
    }
    fn step_depth(&mut self, delta: i32) {
        if let (Some(item), Some(a)) = (self.board.selected.current.clone(), self.selected_asset())
        {
            if self.board.movie.as_ref().is_none_or(|m| m.item != item) {
                self.board.movie = Some(video::Reference::new(item, a));
            }
            if let Some(m) = &mut self.board.movie {
                m.step(delta);
            }
        }
    }
}
fn task(id: &'static str, label: &'static str, op: Action, cx: &Context<Studio>) -> Stateful<Div> {
    button(id, label, cx, move |s, _, _| {
        if let (Some(a), Some(i)) = (s.selected_asset(), s.board.current()) {
            depth::action(op, a, i.clone())
        }
    })
}
pub(super) fn panel(
    i: &BoardItem,
    movie: Option<&video::Reference>,
    cx: &Context<Studio>,
) -> impl IntoElement + use<> {
    let mut p = DepthParams::parse(i.depth_json.as_deref());
    let status = depth::status();
    let mut root = stack()
        .id("depth-panel")
        .w(px(grading::WIDTH))
        .h_full()
        .overflow_y_scroll()
        .flex_shrink_0()
        .bg(rgb(0x1d1d25))
        .p_3()
        .gap_3()
        .text_xs()
        .child(
            bar()
                .justify_between()
                .child(ui::heading("深度贴图"))
                .child(
                    div()
                        .rounded_full()
                        .bg(rgb(0x25415a))
                        .px_2()
                        .py_1()
                        .child(depth::provider(p.model)),
                )
                .child(button("close-depth", "×", cx, |s, _, _| {
                    s.board.grading = None
                })),
        );
    let mut models = bar().gap_1();
    for (id, label, m) in [
        ("base", "Base · 默认推荐", Base),
        ("large", "Large · 影视级高精", Large),
    ] {
        models = models.child(
            button(id, label, cx, move |s, _, _| {
                s.edit_depth(|p| p.model = m);
                s.save_board();
                depth::inspect_cache(m);
            })
            .when(m == p.model, |v| v.bg(rgb(0x285579))),
        );
    }
    root = root.child(models);
    for (id, label, q) in [
        ("fast", "极速 · 等比 518", Fast),
        ("hd", "高清 1K · 等比上限 1036", Hd1k),
        ("fine", "精细 1080p · 默认推荐", Fine1080),
    ] {
        root = root.child(
            button(id, label, cx, move |s, _, _| {
                s.edit_depth(|p| p.quality = q);
                s.save_board();
            })
            .when(q == p.quality, |v| v.bg(rgb(0x285579))),
        );
    }
    if depth::provider(p.model) == "未下载" {
        root = root.child(
            ui::inset()
                .p_2()
                .gap_2()
                .child(match p.model {
                    Base => "Depth Anything V2 Base · 389 MB",
                    Large => "Depth Anything V2 Large · 1.34 GB",
                })
                .child("Windows 运行时另约 220 MB")
                .child(
                    bar()
                        .gap_1()
                        .child(
                            task("get-depth", "下载模型", Action::Download, cx).bg(rgb(0x285579)),
                        )
                        .child(task("import-depth", "导入本地模型", Action::Import, cx)),
                ),
        );
    }
    if !status.text.is_empty() {
        root = root.child(div().text_color(rgb(0xadc5db)).child(status.text));
    }
    if status.busy {
        root = root
            .child(
                div().h(px(4.)).w_full().bg(rgb(0x444452)).child(
                    div()
                        .h_full()
                        .w(relative(status.fraction))
                        .bg(rgb(0x94ddff)),
                ),
            )
            .child(task("cancel-depth", "取消", Action::Cancel, cx));
    }
    let mut modes = bar().justify_between().child(button(
        "enable-depth",
        if p.enabled { "✓ 启用" } else { "启用" },
        cx,
        |s, _, _| {
            s.edit_depth(|p| p.enabled = !p.enabled);
            s.save_board()
        },
    ));
    for (name, mode) in [
        ("纯深度", PureDepth),
        ("叠加", Overlay),
        ("原画面", Original),
    ] {
        modes = modes.child(
            button(name, name, cx, move |s, _, _| {
                s.edit_depth(|p| {
                    p.view = mode;
                    p.enabled = true
                });
                s.save_board()
            })
            .when(p.view == mode, |b| b.bg(rgb(0x285579))),
        );
    }
    root = root.child(modes);
    if i.kind == "video" {
        let t = movie.and_then(|m| m.frame()).map_or(0., |f| f.time);
        root = root.child(
            bar()
                .justify_between()
                .child(format!("{t:.3} s"))
                .child(button("prev-depth", "上一帧", cx, |s, _, _| {
                    s.step_depth(-1)
                }))
                .child(button("pause-depth", "暂停", cx, |s, _, _| {
                    s.step_depth(0)
                }))
                .child(button("next-depth", "下一帧", cx, |s, _, _| {
                    s.step_depth(1)
                })),
        );
    }
    for (n, name) in [
        "近平面 Near",
        "远平面 Far",
        "伽马过渡 Gamma",
        "边缘平滑 Smooth",
        "羽化 Feather",
        "叠加不透明度",
    ]
    .into_iter()
    .enumerate()
    {
        if n == 5 && p.view != Overlay {
            continue;
        }
        let val = *p.slider(n);
        let (min, span) = range(n);
        let region = Region::default();
        let slider = div()
            .relative()
            .cursor_pointer()
            .w_full()
            .h(px(20.))
            .child(measure(region.clone()))
            .child(
                div()
                    .absolute()
                    .top(px(9.))
                    .w_full()
                    .h(px(3.))
                    .bg(rgb(0x535463))
                    .rounded_full(),
            )
            .child(
                div()
                    .absolute()
                    .top(px(5.))
                    .left(relative((val - min) / span))
                    .ml(px(-5.))
                    .size(px(11.))
                    .rounded_full()
                    .bg(rgb(0x94ddff)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    w.focus(&s.focus);
                    s.board.depth_drag = Some((n, region.get()));
                    s.depth_motion(e.position, e.click_count == 2, cx)
                }),
            );
        root = root.child(
            stack()
                .flex_shrink_0()
                .child(
                    bar()
                        .justify_between()
                        .child(name)
                        .child(format!("{val:.2}")),
                )
                .child(slider),
        );
    }
    root = root
        .child(button(
            "invert-depth",
            if p.invert {
                "✓ 反相 · 远白近黑"
            } else {
                "反相 · 近白远黑"
            },
            cx,
            |s, _, _| {
                s.edit_depth(|p| p.invert = !p.invert);
                s.save_board()
            },
        ))
        .child(button("reset-depth", "重置参数", cx, |s, _, _| {
            s.edit_depth(|p| {
                *p = DepthParams {
                    enabled: p.enabled,
                    ..Default::default()
                }
            });
            s.save_board()
        }));
    if i.kind == "video" {
        root.child(task("seq-depth", "导出深度 PNG 序列", Action::Sequence, cx))
            .child(task("mp4-depth", "导出深度视频 (MP4)", Action::Mp4, cx))
    } else {
        root.child(task("copy-depth", "复制原分辨率深度图", Action::Copy, cx))
            .child(task("png-depth", "导出深度 PNG", Action::Png, cx))
    }
}

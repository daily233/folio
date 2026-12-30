use super::*;
use crate::depth::{Action, DepthModel::*, DepthParams, DepthQuality::*, DepthViewMode::*};
use studio_panel::{badge, card, cta, segment, segments};

pub(super) fn range(n: usize) -> (f32, f32) {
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
        if let Some(i) = self.board.current()
            && let Some(a) = external::resolve(i, &self.library)
        {
            let item = i.id.clone();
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
        if let Some(i) = s.board.current()
            && let Some(a) = external::resolve(i, &s.library)
        {
            depth::action(op, s.done.clone(), a, i.clone())
        } else {
            s.toast = Some(("找不到源素材", std::time::Instant::now()));
        }
    })
}
pub(super) fn panel(
    scroll: &ScrollHandle,
    i: &BoardItem,
    numeric: Option<&studio_panel::Numeric>,
    movie: Option<&video::Reference>,
    cx: &Context<Studio>,
) -> impl IntoElement + use<> {
    let mut p = DepthParams::parse(i.depth_json.as_deref());
    let status = depth::status();

    let provider = depth::provider(p.model);
    let dot = match provider {
        "DirectML GPU" => 0x34d399,
        "CPU" => 0xfbbf24,
        _ => 0x8e93a6,
    };
    let header = bar()
        .child(studio_panel::title("depth", "深度贴图"))
        .child(
            bar()
                .rounded_full()
                .bg(rgb(0x14151a))
                .px_2()
                .py_1()
                .child(div().size(px(6.)).rounded_full().bg(rgb(dot)))
                .child(provider),
        )
        .child(
            button("close-depth", "", cx, |s, _, _| s.board.grading = None).child(icon("close")),
        );
    let mut root = card("模型与推理精度");
    let mut models = segments();
    for (id, label, m) in [
        ("small", "极速视频 (47MB)", SmallFp16),
        ("base", "Base", Base),
        ("large", "Large", Large),
    ] {
        if m == SmallFp16 && i.kind != "video" {
            continue;
        }
        models = models.child(segment(
            button(id, label, cx, move |s, _, _| {
                depth::select_model(m);
                s.edit_depth(|p| p.model = m);
                s.save_board();
                depth::inspect_cache(m);
            }),
            m == p.model,
        ));
    }
    root = root.child(models);
    let mut qualities = segments();
    for (id, label, q) in [
        ("fast", "极速 518", Fast),
        (
            "hd",
            if i.kind == "video" {
                "高清 756"
            } else {
                "高清 1K"
            },
            Hd1k,
        ),
        ("fine", "精细 1080p", Fine1080),
    ] {
        qualities = qualities.child(segment(
            button(id, label, cx, move |s, _, _| {
                s.edit_depth(|p| p.quality = q);
                s.save_board();
            }),
            q == p.quality,
        ));
    }
    root = root.child(qualities);
    if provider == "未下载" {
        root = root.child(
            ui::inset()
                .p_2()
                .gap_2()
                .child(match p.model {
                    SmallFp16 => "极速视频 (Small FP16) · 47.3 MB",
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
    let body = stack().child(root);
    let mut root = card("预览模式").child(
        button("enable-depth", "启用深度贴图", cx, |s, _, _| {
            s.edit_depth(|p| p.enabled = !p.enabled);
            s.save_board()
        })
        .justify_between()
        .child(studio_panel::toggle(p.enabled)),
    );
    let mut modes = segments();
    for (name, mode) in [
        ("纯深度", PureDepth),
        ("叠加", Overlay),
        ("原画面", Original),
    ] {
        modes = modes.child(segment(
            button(name, name, cx, move |s, _, _| {
                s.edit_depth(|p| {
                    p.view = mode;
                    p.enabled = true
                });
                s.save_board()
            }),
            p.view == mode,
        ));
    }
    root = root.child(modes);
    if i.kind == "video" {
        let t = movie.and_then(|m| m.frame()).map_or(0., |f| f.time);
        root = root.child(
            segments()
                .justify_between()
                .child(badge(format!("{t:.3} s")))
                .child(button("prev-depth", "", cx, |s, _, _| s.step_depth(-1)).child(icon("left")))
                .child(
                    button("pause-depth", "", cx, |s, _, _| s.step_depth(0)).child(icon("pause")),
                )
                .child(
                    button("next-depth", "", cx, |s, _, _| s.step_depth(1)).child(icon("right")),
                ),
        );
    }
    let body = body.child(root);
    let mut root = card("深度范围与边缘");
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
        let slider = studio_panel::track(
            div()
                .relative()
                .cursor_pointer()
                .child(measure(region.clone())),
            (val - min) / span,
            false,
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
                        .child(studio_panel::number(
                            numeric,
                            true,
                            n,
                            format!("{val:.2}"),
                            cx,
                        )),
                )
                .child(slider),
        );
    }
    root = root
        .child(
            button(
                "invert-depth",
                "反相（近白远黑 ⇄ 远白近黑）",
                cx,
                |s, _, _| {
                    s.edit_depth(|p| p.invert = !p.invert);
                    s.save_board()
                },
            )
            .justify_between()
            .child(studio_panel::toggle(p.invert)),
        )
        .child(button("reset-depth", "重置参数", cx, |s, _, _| {
            s.edit_depth(|p| {
                *p = DepthParams {
                    enabled: p.enabled,
                    model: p.model,
                    quality: p.quality,
                    ..Default::default()
                }
            });
            s.save_board()
        }));

    let buttons = if i.kind == "video" {
        bar()
            .child(cta(
                task("seq-depth", "", Action::Sequence, cx),
                "film",
                "导出 PNG 序列",
                true,
            ))
            .child(cta(
                task("mp4-depth", "", Action::Mp4, cx),
                "video",
                "导出 MP4",
                false,
            ))
    } else {
        bar()
            .child(cta(
                task("copy-depth", "", Action::Copy, cx),
                "copy",
                "复制无损深度图",
                true,
            ))
            .child(cta(
                task("png-depth", "", Action::Png, cx),
                "export",
                "导出 PNG",
                false,
            ))
    };
    let mut footer = stack();
    if !status.text.is_empty() {
        footer = footer.child(div().text_color(rgb(0xadc5db)).child(status.text));
    }
    if status.busy {
        footer = footer
            .child(
                div()
                    .rounded_full()
                    .overflow_hidden()
                    .h(px(4.))
                    .w_full()
                    .bg(rgb(0x444452))
                    .child(
                        div()
                            .h_full()
                            .w(relative(status.fraction))
                            .bg(rgb(0x94ddff)),
                    ),
            )
            .child(task("cancel-depth", "取消", Action::Cancel, cx));
    }
    if i.kind == "video" && cfg!(windows) {
        footer = footer.child(video::codecs::control(1, cx));
    }
    let footer = footer.child(buttons);
    studio_panel::shell(scroll, header, body.child(root), footer, "depth-panel")
}

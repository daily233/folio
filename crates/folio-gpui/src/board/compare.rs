use super::*;
pub(crate) struct Compare {
    pics: [Arc<Asset>; 2],
    fx: [media::Effects; 2],
    split: f32,
    side: bool,
    zoom: f32,
    pan: Point<Pixels>,
    drag: Option<(bool, Point<Pixels>)>,
}
impl Compare {
    pub(super) fn new(a: Arc<Asset>, b: Arc<Asset>) -> Self {
        Self {
            pics: [a, b],
            fx: Default::default(),
            split: 0.5,
            side: false,
            zoom: 1.,
            pan: Default::default(),
            drag: None,
        }
    }
    pub(super) fn edits(mut self, board: &Board, ids: [Option<&str>; 2]) -> Self {
        for (slot, id) in self.fx.iter_mut().zip(ids) {
            if let Some(item) = board.items.iter().find(|i| Some(i.id.as_str()) == id) {
                *slot = media::Effects::from_item(item, board.global_grayscale)
            }
        }
        self
    }
    fn swap(&mut self) {
        self.fx.swap(0, 1);
        self.pics.swap(0, 1)
    }
    fn toggle(&mut self) {
        self.side ^= true;
        self.drag = None
    }
}
impl Studio {
    pub(crate) fn compare_view(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        let v = self.board.graph.compare.as_ref().unwrap();
        let size = w.viewport_size();
        const BAR_H: f32 = 48.;
        let width = f32::from(size.width).max(1.);
        let height = (f32::from(size.height) - BAR_H).max(1.);
        let name = |i: usize| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(v.pics[i].name.clone())
        };
        let header = bar()
            .flex_shrink_0()
            .w_full()
            .h(px(BAR_H))
            .px_3()
            .bg(rgb(0x14161c))
            .border_b_1()
            .border_color(rgba(0xffffff14))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(name(0))
            .child(button("swap", "左右互换", cx, |s, _, _| {
                s.board.graph.compare.as_mut().unwrap().swap()
            }))
            .child(button(
                "mode",
                if v.side { "卷帘" } else { "并排" },
                cx,
                |s, _, _| s.board.graph.compare.as_mut().unwrap().toggle(),
            ))
            .child(name(1))
            .child(button("dismiss", "×", cx, |s, _, _| {
                s.board.graph.compare = None
            }));
        let mut stage = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if let Some(v) = &mut s.board.graph.compare {
                        v.drag = Some((
                            !v.side && (f32::from(e.position.x) - width * v.split).abs() < 16.,
                            e.position,
                        ));
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    cx.stop_propagation();
                    if let Some(v) = &mut s.board.graph.compare {
                        v.drag = None
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                if let Some(v) = &mut s.board.graph.compare
                    && let Some((split, last)) = &mut v.drag
                {
                    if e.pressed_button != Some(MouseButton::Left) {
                        v.drag = None;
                        return;
                    }
                    if *split {
                        v.split = (f32::from(e.position.x) / width).clamp(0.01, 0.99)
                    } else {
                        v.pan += e.position - *last
                    }
                    *last = e.position;
                    cx.notify()
                }
            }))
            .on_scroll_wheel(cx.listener(|s, e: &ScrollWheelEvent, _, cx| {
                cx.stop_propagation();
                if let Some(v) = &mut s.board.graph.compare {
                    v.zoom = (v.zoom * (f32::from(e.delta.pixel_delta(px(20.)).y) * 0.003).exp())
                        .clamp(0.25, 8.);
                    cx.notify()
                }
            }));
        let pane = if v.side { width / 2. } else { width };
        for i in [1, 0] {
            let mut layer = div()
                .absolute()
                .overflow_hidden()
                .top_0()
                .bottom_0()
                .left(px(if v.side && i == 1 { pane } else { 0. }))
                .w(px(if i == 0 && !v.side {
                    width * v.split
                } else {
                    pane
                }));
            if let Some(media::Media::Picture(pic)) =
                self.decoder
                    .effects(&v.pics[i], media::Tier::High, v.fx[i].clone())
            {
                layer = layer.child(
                    img(pic)
                        .absolute()
                        .object_fit(ObjectFit::Contain)
                        .w(px(pane * v.zoom))
                        .h(px(height * v.zoom))
                        .left(px(pane * (1. - v.zoom) / 2.) + v.pan.x)
                        .top(px(height * (1. - v.zoom) / 2.) + v.pan.y),
                )
            }
            stage = stage.child(layer)
        }
        if !v.side {
            stage = stage.child(
                div()
                    .absolute()
                    .left(px(width * v.split - 1.))
                    .w(px(2.))
                    .h_full()
                    .bg(rgb(0xbae6fd))
                    .cursor(CursorStyle::ResizeLeftRight)
                    .child(
                        div()
                            .absolute()
                            .top(relative(0.5))
                            .left(px(-15.))
                            .rounded_full()
                            .p_2()
                            .bg(rgb(0x284b65))
                            .child("↔"),
                    ),
            )
        }
        stack()
            .absolute()
            .inset_0()
            .bg(rgba(0x090a0df8))
            .occlude()
            .overflow_hidden()
            .child(header)
            .child(stage)
    }
}

impl CanvasState {
    pub(super) fn compare_pair(&mut self, a: Arc<Asset>, b: Arc<Asset>, ids: [Option<&str>; 2]) {
        if let Some(board) = self.active.as_ref() {
            self.graph.compare = Some(Compare::new(a, b).edits(board, ids));
        }
    }
    pub(crate) fn close_compare(&mut self, key: &str) -> bool {
        key == "escape" && self.graph.compare.take().is_some()
    }
}
#[core::prelude::v1::test]
fn curtain_and_side_by_side() {
    let asset = |id: &str| {
        Arc::new(media::local_record(
            std::path::Path::new(id),
            id.into(),
            "image",
            "PNG".into(),
            10,
        ))
    };
    let mut st = CanvasState::default();
    let mut board: Board = serde_json::from_value(
        json!({"id":"b","name":"test","viewport_json":"{}","global_grayscale":false,"items":[]}),
    )
    .unwrap();
    let mut item = external::item("image", String::new(), 10., 20.);
    item.flip_y = true;
    board.items.push(item);
    st.graph.compare = Some(
        Compare::new(asset("first"), asset("second"))
            .edits(&board, [Some(board.items[0].id.as_str()), None]),
    );
    let view = st.graph.compare.as_mut().unwrap();
    assert!(!view.side);
    assert_eq!(view.split, 0.5);
    view.swap();
    view.toggle();
    assert_eq!(view.pics[0].name, "second");
    let src = image::RgbaImage::from_fn(1, 2, |_, y| image::Rgba([y as u8, 0, 0, 255]));
    assert_eq!(
        view.fx[0].geometry(src.clone().into()).into_rgba8()[(0, 0)][0],
        0
    );
    assert_eq!(view.fx[1].geometry(src.into()).into_rgba8()[(0, 0)][0], 1);
    assert!(view.side);
    assert!(!st.close_compare("left"));
    assert!(st.close_compare("escape"));
    assert!(st.graph.compare.is_none());
}

#[core::prelude::v1::test]
fn canvas_pick_preserves_both_edits() {
    let mut b: Board = serde_json::from_value(
        json!({"id":"b","name":"test","viewport_json":"{}","global_grayscale":true,"items":[]}),
    )
    .unwrap();
    let mut lib = Library {
        root: Default::default(),
        assets: vec![],
        folders: vec![],
        index: vec![],
    };
    for (name, z) in [
        ("base", 12),
        ("under", 2),
        ("top", 9),
        ("behind", 3),
        ("missing", 10),
    ] {
        let mut i = external::item("image", String::new(), 80., 60.);
        i.id = name.into();
        i.asset_id = Some(name.into());
        i.z_index = z;
        i.flip_x = name == "base";
        i.flip_y = name == "top";
        i.crop_json = Some(format!("crop-{name}"));
        i.grade_json = Some(format!("grade-{name}"));
        b.items.push(i);
        if name != "missing" {
            lib.assets.push(Arc::new(media::local_record(
                std::path::Path::new(name),
                name.into(),
                "image",
                "PNG".into(),
                0,
            )));
        }
    }
    let expected = [
        media::Effects::from_item(&b.items[0], true),
        media::Effects::from_item(&b.items[2], true),
    ];
    let mut st = CanvasState {
        active: Some(b),
        ..Default::default()
    };
    let target = CanvasPick::Compare {
        first_id: "base".into(),
        first_asset: lib.assets[0].clone(),
    };
    st.graph.picker = Some(target.clone());
    st.start_canvas_pick();
    assert!(st.take_pick(&lib, (81., 30.)).is_none());
    assert!(!st.picking());
    st.graph.picker = Some(target);
    st.start_canvas_pick();
    let Some((
        CanvasPick::Compare {
            first_id,
            first_asset,
        },
        second_id,
        second_asset,
    )) = st.take_pick(&lib, (15., 30.))
    else {
        panic!("missing comparison target")
    };
    assert!(!st.picking());
    assert_eq!(second_id, "top");
    st.compare_pair(
        first_asset,
        second_asset,
        [Some(&first_id), Some(&second_id)],
    );
    let view = st.graph.compare.unwrap();
    assert_eq!(view.pics[0].id, "base");
    assert_eq!(view.pics[1].id, "top");
    assert_eq!(view.fx, expected);
}

use super::*;
use std::time::Instant;

pub(super) struct Scrub {
    item: String,
    bounds: Bounds<Pixels>,
    fraction: f32,
    last: Option<(Instant, f32)>,
}
impl Studio {
    pub(crate) fn scrub_board(&mut self, x: Pixels, finish: bool, cx: &mut Context<Self>) {
        let Some(scrub) = &mut self.board.scrub else {
            return;
        };
        let Some(movie) = self.board.movie.as_mut().filter(|m| m.item == scrub.item) else {
            return;
        };
        let b = scrub.bounds;
        scrub.fraction =
            (f32::from(x - b.origin.x) / f32::from(b.size.width).max(1.)).clamp(0., 1.);
        if scrub
            .last
            .is_none_or(|(t, f)| f != scrub.fraction && (finish || t.elapsed().as_millis() >= 85))
        {
            movie.seek_fraction(scrub.fraction);
            scrub.last = Some((Instant::now(), scrub.fraction));
        }
        cx.notify();
    }
}

pub(super) fn controls(
    i: &BoardItem,
    a: &Arc<Asset>,
    st: &CanvasState,
    width: f64,
    cx: &Context<Studio>,
) -> Div {
    let movie = st.movie.as_ref().filter(|m| m.item == i.id);
    let running = movie.is_some_and(|m| !m.paused);
    let duration = movie.map_or_else(|| a.duration_sec.unwrap_or(0.), video::Reference::duration);
    let position = movie.map_or(0., video::Reference::position);
    let rate = movie.map_or_else(|| video::fps(a), video::Reference::rate);
    let fraction = st.scrub.as_ref().filter(|s| s.item == i.id).map_or_else(
        || {
            if duration > 0. {
                (position / duration).clamp(0., 1.) as f32
            } else {
                0.
            }
        },
        |s| s.fraction,
    );
    let key = i.id.clone();
    let asset = a.clone();
    let toggle = button(
        SharedString::from(format!("movie-{key}")),
        "",
        cx,
        move |s, _, _| {
            if let Some(m) = s.board.movie.as_mut().filter(|m| m.item == key) {
                if m.paused { m.resume() } else { m.step(0) }
            } else {
                s.board.movie = Some(video::Reference::new(key.clone(), asset.clone()));
            }
        },
    )
    .size(px(24.))
    .px_0()
    .justify_center()
    .child(icon(if running { "pause" } else { "play" }).size(px(14.)));
    let mut track = div()
        .relative()
        .w_full()
        .h(px(4.))
        .rounded_full()
        .bg(rgb(0x414553));
    for (start, end) in depth::cached_segments(a, i, duration * rate) {
        track = track.child(
            div()
                .absolute()
                .top(px(-4.))
                .left(relative(start))
                .w(relative(end - start))
                .min_w(px(1.))
                .h(px(2.))
                .rounded_full()
                .bg(rgba(0x60a5faaa)),
        );
    }
    track = track
        .child(
            div()
                .absolute()
                .h_full()
                .w(relative(fraction))
                .rounded_full()
                .bg(rgb(0x38bdf8)),
        )
        .child(
            div()
                .absolute()
                .top(px(-2.))
                .left(relative(fraction))
                .ml(px(-4.))
                .size(px(8.))
                .rounded_full()
                .bg(rgb(0xe0f2fe)),
        );
    let region = Region::default();
    let key = i.id.clone();
    let asset = a.clone();
    let slider = div()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .mx_1()
        .flex()
        .items_center()
        .cursor_pointer()
        .child(measure(region.clone()))
        .child(track)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                cx.stop_propagation();
                w.focus(&s.focus);
                if s.board.movie.as_ref().is_none_or(|m| m.item != key) {
                    let mut m = video::Reference::new(key.clone(), asset.clone());
                    m.paused = true;
                    s.board.movie = Some(m);
                }
                s.board.scrub = Some(Scrub {
                    item: key.clone(),
                    bounds: region.get(),
                    fraction: 0.,
                    last: None,
                });
                s.scrub_board(e.position.x, false, cx);
            }),
        );
    bar()
        .absolute()
        .occlude()
        .bottom(px(10.))
        .left(px(10.))
        .right(px(10.))
        .h(px(28.))
        .px_1()
        .gap_1()
        .rounded_lg()
        .border_1()
        .border_color(rgba(0xffffff1a))
        .bg(rgba(0x121219d8))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(toggle)
        .child(slider)
        .when(width >= 200., |bar| {
            bar.child(
                div()
                    .pr_1()
                    .flex_shrink_0()
                    .font_family("Consolas")
                    .text_size(px(11.))
                    .text_color(rgb(0xe2e8f0))
                    .child(format!(
                        "{} / {}",
                        video::clock(fraction as f64 * duration),
                        video::clock(duration)
                    )),
            )
        })
}
pub(super) fn ahead(movie: Option<&video::Reference>) -> Option<video::Frame> {
    movie
        .filter(|m| !m.paused)
        .and_then(video::Reference::upcoming)
}

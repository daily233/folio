use super::*;
#[derive(Clone)]
pub struct Originals(pub Vec<Arc<Asset>>);
pub struct Badge(pub usize);
impl Render for Badge {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(0x30343f))
            .rounded_md()
            .p_2()
            .child(format!("{} 项", self.0))
    }
}
#[cfg(windows)]
pub fn native(e: &DragMoveEvent<Originals>, w: &mut Window, cx: &mut App) {
    let p = e.event.position;
    let size = w.viewport_size();
    if p.x > px(5.) && p.y > px(5.) && p.x < size.width - px(5.) && p.y < size.height - px(5.) {
        return;
    }
    let paths = e
        .drag(cx)
        .0
        .iter()
        .map(|a| std::path::PathBuf::from(&a.abs_path))
        .filter(|p| p.is_absolute() && p.is_file())
        .collect::<Vec<_>>();
    if paths.is_empty() || !cx.stop_active_drag(w) {
        return;
    }
    let icon = drag::Image::Raw(include_bytes!("../../../src-tauri/icons/32x32.png").to_vec());
    let _ = drag::start_drag(
        &*w,
        drag::DragItem::Files(paths),
        icon,
        |_, _| {},
        drag::Options {
            mode: drag::DragMode::Copy,
            skip_animatation_on_cancel_or_failure: false,
        },
    );
}

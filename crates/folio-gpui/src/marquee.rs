use super::*;
use gpui_component::scroll::ScrollbarHandle;
use interaction::{Pos, content, hits, merge};

pub(crate) struct Marquee {
    start: Pos,
    origin: Point<Pixels>,
    pointer: Point<Pixels>,
    end: Option<Pos>,
    base: Selection,
    view: ViewMode,
    cols: usize,
    height: f32,
}

impl Studio {
    fn local_point(&self, p: Point<Pixels>) -> Pos {
        let area = self.asset_region.get();
        let local = p - area.origin;
        (
            f32::from(local.x).clamp(0., area.size.width.into()),
            f32::from(local.y).clamp(0., area.size.height.into()),
        )
    }
    fn list_available(&self) -> bool {
        self.board.active.is_none()
            && !self.cg.open
            && !self.preview
            && !self.player.compare
            && self.popup.is_none()
            && self.settings.is_none()
            && self.confirm.is_none()
            && self.lightbox.is_none()
            && self.folder_edit.is_none()
            && self.batch.is_none()
            && self.notes_expanded.is_none()
            && !self.board_modal_open()
    }
    pub(crate) fn begin_marquee(&mut self, e: &MouseDownEvent, w: &Window) {
        if !self.list_available() {
            return;
        }
        let base = if e.modifiers.control || e.modifiers.shift {
            self.selection.clone()
        } else {
            Selection::default()
        };
        self.marquee = Some(Marquee {
            start: content(self.local_point(e.position), self.scroll.offset().y.into()),
            origin: e.position,
            pointer: e.position,
            end: None,
            base,
            view: self.view,
            cols: self.grid_columns(w),
            height: self.view.height(self.zoom_step),
        });
    }
    pub(crate) fn marquee_tick(&mut self, w: &Window) -> bool {
        let Some(m) = &self.marquee else { return false };
        #[cfg(windows)]
        let released = unsafe {
            use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
            GetAsyncKeyState(VK_LBUTTON.0 as i32) >= 0
        };
        #[cfg(not(windows))]
        let released = false;
        if !w.is_window_active()
            || !self.list_available()
            || self.view != m.view
            || self.grid_columns(w) != m.cols
            || self.view.height(self.zoom_step) != m.height
        {
            self.marquee = None;
            return true;
        }
        if released {
            self.finish_marquee(m.pointer);
            return true;
        }
        self.update_marquee(m.pointer, true)
    }
    pub(crate) fn update_marquee(&mut self, p: Point<Pixels>, scroll: bool) -> bool {
        let local = self.local_point(p);
        let Some(m) = &mut self.marquee else {
            return false;
        };
        m.pointer = p;
        let d = p - m.origin;
        if m.end.is_none() && f32::from(d.x).hypot(d.y.into()) <= 4. {
            return false;
        }
        let size = self.asset_region.get().size;
        let h = f32::from(size.height);
        let mut offset = self.scroll.offset();
        if scroll {
            let speed = ((32. - local.1).max(0.) - (32. - h + local.1).max(0.)) * 0.45;
            let limit = (f32::from(self.scroll.content_size().height) - h).max(0.);
            offset.y = px((f32::from(offset.y) + speed).clamp(-limit, 0.));
            self.scroll.set_offset(offset);
        }
        let end = content(local, offset.y.into());
        if m.end == Some(end) {
            return false;
        }
        m.end = Some(end);
        let indices = hits(
            m.start,
            end,
            size.width.into(),
            m.height,
            m.cols,
            self.visible.len(),
        );
        let (ids, last) = merge(
            &m.base.ids,
            indices.map(|i| &self.library.assets[self.visible[i]].id),
        );
        self.selection.ids = ids;
        self.selection.current = last.clone().or_else(|| m.base.current.clone());
        self.selection.anchor = last.or_else(|| m.base.anchor.clone());
        self.single = false;
        true
    }
    pub(crate) fn finish_marquee(&mut self, p: Point<Pixels>) {
        self.update_marquee(p, false);
        if let Some(m) = self.marquee.take()
            && m.end.is_none()
        {
            self.selection = m.base;
        }
    }
    pub(crate) fn marquee_box(&self) -> Option<Div> {
        let m = self.marquee.as_ref()?;
        let (x, y) = m.start;
        let (u, v) = m.end?;
        Some(
            div()
                .absolute()
                .left(px(x.min(u)))
                .top(px(y.min(v)) + self.scroll.offset().y)
                .w(px((x - u).abs()))
                .h(px((y - v).abs()))
                .bg(rgba(0x38bdf826))
                .border_1()
                .border_color(rgb(0x38bdf8)),
        )
    }
}

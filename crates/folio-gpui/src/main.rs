#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod media;
mod ui;
use folio_core::{delete::LocalDeleteMode, import::ImportMode, models::Asset};
use folio_gpui::{backend::*, *};
use gpui::{prelude::*, *};
use gpui_component::{
    Root, Theme, ThemeMode,
    input::{InputEvent, InputState},
};
use media::Decoder;
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, mpsc::Sender},
    time::Duration,
};

struct Studio {
    tx: Sender<Command>,
    modes: Modes,
    library: Library,
    visible: Vec<usize>,
    counts: HashMap<String, usize>,
    filter: Filter,
    title: String,
    collapsed: HashSet<String>,
    selection: Selection,
    left: bool,
    right: bool,
    list: bool,
    preview: bool,
    confirm: bool,
    input: Entity<InputState>,
    focus: FocusHandle,
    query: String,
    decoder: Decoder,
    status: Option<(String, usize, usize)>,
}
impl Studio {
    fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus);
        let input = cx.new(|cx| InputState::new(w, cx).placeholder("搜索 · 拼音 / #标签"));
        cx.subscribe(&input, |s, input, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                s.query = input.read(cx).value().to_lowercase();
                s.refresh();
                cx.notify();
            }
        })
        .detach();
        let (tx, events) = backend::start();
        cx.spawn(async move |view, cx| {
            loop {
                Timer::after(Duration::from_millis(40)).await;
                if view
                    .update(cx, |s, cx| {
                        let mut changed = s.decoder.poll(cx);
                        for event in events.try_iter() {
                            changed = true;
                            match event {
                                Event::Data(lib) => {
                                    s.library = lib;
                                    s.refresh();
                                }
                                Event::Settings(m) => s.modes = m,
                                Event::Progress(label, n, total) => {
                                    s.status = Some((label, n, total))
                                }
                                Event::Error(msg) => s.status = Some((msg, 0, 0)),
                                Event::Idle => s.status = None,
                            }
                        }
                        if changed {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Self {
            tx,
            modes: Modes::default(),
            library: Library {
                assets: vec![],
                folders: vec![],
                index: vec![],
            },
            visible: vec![],
            counts: HashMap::new(),
            filter: Filter::All,
            title: "全部".into(),
            collapsed: HashSet::new(),
            selection: Selection::default(),
            left: true,
            right: true,
            list: false,
            preview: false,
            confirm: false,
            input,
            focus,
            query: String::new(),
            decoder: Decoder::new(),
            status: Some(("扫描资产库".into(), 0, 0)),
        }
    }
    fn refresh(&mut self) {
        self.visible.clear();
        self.counts.clear();
        let mut selected = HashSet::new();
        for (i, a) in self.library.assets.iter().enumerate() {
            if !self.library.index[i].matches(&self.query) {
                continue;
            }
            for k in ["*", a.file_type.as_str()] {
                *self.counts.entry(k.into()).or_default() += 1;
            }
            if a.folder_id.is_empty() {
                *self.counts.entry("".into()).or_default() += 1;
            }
            for (n, _) in a.relative_path.match_indices('/') {
                *self
                    .counts
                    .entry(format!("/{}", &a.relative_path[..n]))
                    .or_default() += 1;
            }
            if self.filter.accepts(a) {
                self.visible.push(i);
                if self.selection.ids.contains(&a.id) {
                    selected.insert(a.id.clone());
                }
            }
        }
        self.selection.ids = selected;
        if !self
            .selection
            .current
            .as_ref()
            .is_some_and(|id| self.selection.ids.contains(id))
        {
            self.selection.current = self.selection.ids.iter().next().cloned();
            self.preview = false;
        }
        self.confirm = false;
    }
    fn current(&self) -> Option<usize> {
        let id = self.selection.current.as_ref()?;
        self.visible
            .iter()
            .position(|i| self.library.assets[*i].id == *id)
    }
    fn send(&mut self, cmd: Command) {
        let msg = if self.tx.send(cmd).is_ok() {
            "处理中…"
        } else {
            "资产库不可用"
        };
        self.status = Some((msg.into(), 0, 0));
    }
    fn import(&mut self, paths: &[std::path::PathBuf]) {
        self.send(Command::Import(
            self.filter.target(),
            paths
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            self.modes.0,
        ));
    }
    fn delete(&mut self) {
        if self.selection.ids.is_empty() {
            return;
        }
        if self.modes.1 == LocalDeleteMode::Permanent && !self.confirm {
            self.confirm = true;
            return;
        }
        self.confirm = false;
        self.send(Command::Delete(self.selection.ids.clone(), self.modes.1));
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(w) {
            return;
        }
        match e.keystroke.key.as_str() {
            "escape" => {
                self.preview = false;
                self.confirm = false;
            }
            "space" => self.preview = !self.preview && self.current().is_some(),
            "f5" => self.send(Command::Scan),
            "delete" if !e.is_held && !self.confirm => self.delete(),
            "left" | "right" if !self.visible.is_empty() => {
                let pos = self.current().unwrap_or(0);
                let i = if e.keystroke.key == "left" {
                    pos.saturating_sub(1)
                } else {
                    (pos + 1).min(self.visible.len() - 1)
                };
                self.selection
                    .select(self.library.assets[self.visible[i]].id.clone(), false);
                self.confirm = false;
            }
            _ => return,
        }
        cx.notify();
    }
}
fn main() {
    Application::new().run(|cx| {
        gpui_component::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1380.), px(880.)), cx);
        cx.open_window(
            WindowOptions {
                window_decorations: Some(WindowDecorations::Client),
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1050.), px(600.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Folio".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            |w, cx| {
                let view = cx.new(|cx| Studio::new(w, cx));
                cx.new(|cx| Root::new(view, w, cx))
            },
        )
        .expect("Folio window");
        cx.activate(true);
    });
}

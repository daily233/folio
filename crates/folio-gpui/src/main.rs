#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod annotations;
mod audio;
mod batch;
mod cloud;
mod controls;
#[cfg(any(windows, test))]
mod crop;
mod drag_out;
mod drawer;
mod icons;
mod ime;
mod interaction;
mod marquee;
#[cfg(windows)]
mod mf;
mod updater;
use icons::icon;
mod navigation;
mod settings_ai;
mod shortcuts;
use navigation::NavSnapshot;
mod board;
mod depth;
mod discover_ui;
mod grade;
mod media;
mod pdf;
mod selectable;
mod selection;
mod video;
mod viewer;
mod viewer_math;
type Completion = Box<dyn FnOnce(&mut Studio, &mut Context<Studio>) + Send>;
use folio_core::db::VaultDb;
use gpui_component::input::Input;
use ui::{bar, button, stack};

mod generation;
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

struct PendingDelete {
    ids: HashSet<String>,
    folder: Option<String>,
    mode: LocalDeleteMode,
    boards: usize,
}
struct Studio {
    marks: annotations::Editor,
    annotation_index: HashMap<String, Vec<folio_core::db::annotations::Annotation>>,
    viewer: viewer::Viewer,
    effort_drag: Option<ui::EffortDrag>,
    batch: Option<batch::Panel>,
    lightbox: Option<generation::Lightbox>,
    nav_back: Vec<NavSnapshot>,
    nav_forward: Vec<NavSnapshot>,
    nav_current: Option<NavSnapshot>,
    #[cfg(windows)]
    pinned: bool,
    external: Option<String>,
    cache: Option<folio_core::thumbnails::Info>,
    update: updater::Update,
    services: cloud::Panel,
    keys: shortcuts::Keys,
    settings: Option<usize>,
    agent: board::agent::Panel,
    ai: settings_ai::Panel,
    zoom_step: i32,
    grips: [(bool, f32); 2],
    folder_edit: Option<FolderChange>,
    folder_name: Entity<InputState>,
    single: bool,
    notice: Option<std::time::Instant>,
    popup: Option<controls::Menu>,
    doc_filter: Entity<InputState>,
    find: Entity<InputState>,
    filters: controls::Filters,
    cloud: bool,
    bars: ui::Scrolls,
    asset_region: board::Region,
    marquee: Option<marquee::Marquee>,
    scroll: UniformListScrollHandle,
    reveal: bool,
    folio_export: Option<board::archive::ExportState>,
    toast_message: String,
    toast: Option<(&'static str, std::time::Instant)>,
    name: Entity<InputState>,
    tag: Entity<InputState>,
    notes: Entity<InputState>,
    notes_expanded: Option<Entity<InputState>>,
    prompt_expanded: Option<Entity<InputState>>,
    details: drawer::Details,
    pending_ratings: HashMap<String, interaction::PendingRating>,
    editing: String,

    done: Sender<Completion>,
    pending_folios: Vec<std::path::PathBuf>,
    db: Option<VaultDb>,
    tag_colors: HashMap<String, usize>,
    note_input: Entity<InputState>,
    note_style: Option<String>,
    board_name: Entity<InputState>,
    board: board::CanvasState,
    reader: pdf::Reader,
    player: video::Player,
    cg: discover_ui::Explore,
    field: Entity<InputState>,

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
    view: ViewMode,
    preview: bool,
    confirm: Option<PendingDelete>,
    input: Entity<InputState>,
    focus: FocusHandle,
    query: String,
    decoder: Decoder,
    status: Option<(String, usize, usize)>,
}
impl Studio {
    fn new(w: &mut Window, cx: &mut Context<Self>, note_style: Option<String>) -> Self {
        cx.observe_window_activation(w, |s, w, cx| {
            if !w.is_window_active() {
                s.finish_slider();
                s.viewer.cancel();
                s.player.cancel_gesture();
                s.marks.drag = None;
                if let Some(v) = &mut s.board.graph.compare {
                    v.cancel_drag()
                }
                s.board.note_popup.dismiss();
                cx.notify();
            }
        })
        .detach();
        cx.on_release(|s, cx| {
            s.close_explore_preview(cx);
            s.finish_note();
            s.end_drag();
            s.flush_view()
        })
        .detach();
        cx.on_app_quit(|s, cx| {
            s.close_batch();
            folio_core::ai::shutdown_comfy_runtime();
            s.close_explore_preview(cx);
            s.finish_note();
            s.end_drag();
            s.flush_view();
            async {}
        })
        .detach();
        let focus = cx.focus_handle();
        w.focus(&focus);
        let input = cx.new(|cx| InputState::new(w, cx).placeholder("搜索文件名 / 拼音 / #标签"));
        cx.subscribe(&input, |s, input, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                s.query = input.read(cx).value().to_lowercase();
                s.refresh();
                cx.notify();
            }
        })
        .detach();
        let field = cx.new(|cx| InputState::new(w, cx).placeholder("输入关键词"));
        cx.subscribe(&field, |s, _, e: &InputEvent, cx| {
            if s.board.naming.is_some()
                && matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur)
            {
                s.finish_group_name(cx);
            }
            if matches!(e, InputEvent::Change) && matches!(s.board.panel, "搜索" | "参考图") {
                s.bars.picker = Default::default();
            }
            if s.cg.open && matches!(e, InputEvent::PressEnter { .. }) {
                s.explore(cx)
            }
            cx.notify()
        })
        .detach();
        let note_input = cx.new(|cx| {
            // AutoGrow keeps a one-line cursor margin even beyond 24 rows.
            InputState::new(w, cx)
                .auto_grow(1, usize::MAX)
                .soft_wrap(true)
        });
        // Marked IME text notifies observers without emitting Change. Only
        // invalidate on text changes (the editor also notifies after paint).
        let mut last_note_text = String::new();
        cx.observe_in(&note_input, w, move |s, input, _, cx| {
            if s.board.editing.is_some() {
                let value = input.read(cx).value();
                if last_note_text.as_str() != value.as_ref() {
                    last_note_text = value.to_string();
                    cx.notify();
                }
            }
        })
        .detach();
        cx.subscribe_in(&note_input, w, |s, input, event: &InputEvent, w, cx| {
            match event {
                InputEvent::Change => {
                    let text = input.read(cx).value().to_string();
                    // The observer above invalidates once for committed and marked text.
                    s.note_changed(text, w, cx);
                    return;
                }
                InputEvent::Blur => s.finish_note(),
                _ => return,
            }
            cx.notify()
        })
        .detach();
        let doc_filter = cx.new(|cx| InputState::new(w, cx).placeholder("筛选正文"));
        cx.subscribe(&doc_filter, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        let find = cx.new(|cx| InputState::new(w, cx).placeholder("搜索..."));
        cx.subscribe_in(&find, w, |s, _, e: &InputEvent, w, cx| {
            if matches!(e, InputEvent::Change) {
                s.bars.peers = Default::default();
                s.bars.menu = Default::default();
            }
            if matches!(e, InputEvent::PressEnter { .. }) {
                s.submit_name(cx);
                if s.popup.is_none() {
                    w.focus(&s.focus)
                }
            }
            cx.notify()
        })
        .detach();
        let folder_name = cx.new(|cx| InputState::new(w, cx).placeholder("分类名称"));
        cx.subscribe_in(&folder_name, w, |s, _, e: &InputEvent, w, cx| {
            if matches!(e, InputEvent::PressEnter { .. }) {
                s.submit_folder(w, cx)
            }
            cx.notify()
        })
        .detach();
        let name = cx.new(|cx| InputState::new(w, cx));
        let tag = cx.new(|cx| InputState::new(w, cx).placeholder("+ 标签"));
        let notes = cx.new(|cx| board::mentions::prompt_state(w, cx).placeholder("备注"));
        for (kind, field) in [name.clone(), tag.clone(), notes.clone()]
            .into_iter()
            .enumerate()
        {
            cx.subscribe_in(&field, w, move |s, input, e: &InputEvent, w, cx| {
                let enter = matches!(e, InputEvent::PressEnter { .. });
                if !(kind != 2 && enter || kind != 1 && matches!(e, InputEvent::Blur)) {
                    return;
                }
                let Some(a) = s.library.assets.iter().find(|a| a.id == s.editing).cloned() else {
                    return;
                };
                let v = input.read(cx).value().to_string();
                match kind {
                    0 => {
                        s.end_rename(true, cx);
                        if enter {
                            w.focus(&s.focus)
                        }
                    }
                    2 if !s.details.expanded => s.save_notes(cx),
                    1 if !v.trim().is_empty() => {
                        let mut tags = a.tags.clone();
                        if !tags.contains(&v) {
                            tags.push(v);
                            s.send(Command::Meta(a.id.clone(), Some(tags), None, None));
                        }
                        input.update(cx, |i, cx| i.set_value("", w, cx));
                    }
                    _ => {}
                }
                if enter && kind == 1 {
                    w.focus(&s.focus)
                }
            })
            .detach();
        }
        let (done, completed) = std::sync::mpsc::channel::<Completion>();
        let (tx, events) = backend::start();
        cx.spawn_in(w, async move |view, cx| {
            loop {
                Timer::after(Duration::from_millis(12)).await;
                if view
                    .update_in(cx, |s, w, cx| {
                        let mut changed = s.decoder.poll(cx);
                        changed |= s.viewer.tick();
                        changed |= s.marks.tick();
                        changed |= s.details.tick();
                        changed |= s.marquee_tick(w);
                        changed |= s.batch.as_mut().is_some_and(batch::Panel::poll);
                        changed |= video::codecs::changed();
                        changed |= depth::changed(cx, s.board.active.as_ref());
                        for f in completed.try_iter() {
                            f(s, cx);
                            changed = true;
                        }
                        changed |= s.player.poll(cx);
                        changed |= s.board.animate_view();
                        changed |= s.board.animate_pick();
                        changed |= s.effort_drag.is_some() || !s.ai.sliders.is_empty();
                        s.ai.sliders.retain(|_, anim| anim.running());
                        changed |= !s.ai.running.is_empty()
                            || s.agent.animating_slider()
                            || s.board.graph.animating_slider()
                            || s.settings == Some(5);
                        if s.board
                            .dirty
                            .is_some_and(|i| i.elapsed() > Duration::from_millis(300))
                        {
                            s.flush_view()
                        }
                        if let Some(movie) = &mut s.board.movie {
                            changed |= movie.poll(cx)
                        }
                        for (hover, opacity) in &mut s.grips {
                            let next = (*opacity + if *hover { 0.12 } else { -0.12 }).clamp(0., 1.);
                            if next != *opacity {
                                *opacity = next;
                                changed = true;
                            }
                        }
                        if s.notice.is_some_and(|t| t.elapsed().as_secs() >= 6) {
                            s.status = None;
                            s.notice = None;
                            changed = true;
                        }
                        if s.toast.is_some_and(|(_, t)| t.elapsed().as_secs() >= 2) {
                            s.toast = None;
                            changed = true;
                        }
                        for event in events.try_iter() {
                            changed = true;
                            match event {
                                Event::Changed(root, paths) => {
                                    let _ = s.tx.send(Command::Changed(root, paths));
                                }
                                Event::Mirror(root, job) => {
                                    if let Err(e) =
                                        s.services.queue.send(root, cloud::Job::Sync(job))
                                    {
                                        s.error(e)
                                    }
                                }
                                Event::Data(lib) => {
                                    s.serve();
                                    s.cloud = backend::config()
                                        .ok()
                                        .and_then(|v| v["cloudFirstIngest"].as_bool())
                                        .unwrap_or(false);
                                    if s.library.root != lib.root {
                                        s.pending_ratings.clear();
                                        s.close_batch();
                                        s.agent.reset(w, cx);
                                        s.leave();
                                        s.db = None;
                                        s.annotation_index.clear();
                                        s.marks = Default::default();
                                        s.cache = None;
                                        s.board = Default::default();
                                        s.filter = Filter::All;
                                        s.title = "全部".into();
                                        s.folder_edit = None;
                                        s.cg = Default::default();
                                        s.nav_back.clear();
                                        s.nav_forward.clear();
                                        s.nav_current = None;
                                        s.selection = Default::default();
                                        s.scroll = Default::default();
                                        s.services.login_error = None;
                                        s.services.busy = false;
                                        s.services.transfer = None;
                                        s.settings = None;
                                        s.popup = None;
                                    }
                                    if s.db.is_none() {
                                        match VaultDb::open(&lib.root.join(".folio/folio.db")) {
                                            Ok(db) => {
                                                s.tag_colors = db.tag_colors().unwrap_or_default();
                                                match db.annotation_index() {
                                                    Ok(rows) => s.annotation_index = rows,
                                                    Err(e) => s.error(e),
                                                }
                                                s.db = Some(db);
                                                s.boards();
                                            }
                                            Err(e) => s.error(e),
                                        }
                                    }
                                    if !s.editing.is_empty()
                                        && lib
                                            .assets
                                            .iter()
                                            .find(|a| a.id == s.editing)
                                            .map(|a| (&a.name, &a.note))
                                            != s.library
                                                .assets
                                                .iter()
                                                .find(|a| a.id == s.editing)
                                                .map(|a| (&a.name, &a.note))
                                    {
                                        if !s.details.expanded
                                            && !s.details.renaming
                                            && s.notes.read(cx).value().as_ref()
                                                == s.details.saved.as_str()
                                        {
                                            s.editing.clear();
                                            s.details = Default::default();
                                        }
                                    }
                                    if let Filter::Folder(path) = &s.filter {
                                        let id =
                                            controls::node(&s.library.folders, path).map(|f| &f.id);
                                        if let Some(id) = id {
                                            let mut queue: Vec<_> = lib.folders.iter().collect();
                                            let mut next = None;
                                            while let Some(f) = queue.pop() {
                                                if &f.id == id {
                                                    next = Some(f.relative_path.clone());
                                                    break;
                                                }
                                                queue.extend(&f.children);
                                            }
                                            s.filter = next.map(Filter::Folder).unwrap_or_default();
                                            s.title = if let Filter::Folder(p) = &s.filter {
                                                p.replace('/', "  /  ")
                                            } else {
                                                "全部".into()
                                            };
                                        }
                                    }
                                    // Snapshots cover trash, permanent deletion, folder removal and watcher events.
                                    if s.library.root == lib.root {
                                        let kept = lib
                                            .assets
                                            .iter()
                                            .map(|a| (&a.id, &a.abs_path))
                                            .collect::<std::collections::HashSet<_>>();
                                        let mut removed = depth::Purge::default();
                                        for a in &s.library.assets {
                                            if !kept.contains(&(&a.id, &a.abs_path)) {
                                                s.decoder.invalidate(&a.id, cx);
                                                removed.add(a);
                                            }
                                        }
                                        if s.board
                                            .movie
                                            .as_ref()
                                            .is_some_and(|m| m.matches(&removed))
                                        {
                                            s.board.movie = None;
                                        }
                                        if let Some(db) = &s.db {
                                            s.board.refresh_deleted(db, &lib);
                                        }
                                        depth::purge(removed);
                                    }
                                    s.agent.refresh_assets(&lib);
                                    s.library = lib;
                                    if s.db.is_some() && !s.pending_folios.is_empty() {
                                        let paths = std::mem::take(&mut s.pending_folios);
                                        s.import_fols(paths);
                                    }
                                    s.refresh();
                                }
                                Event::RatingFinished(id) => {
                                    if let Some(pending) = s.pending_ratings.get_mut(&id)
                                        && pending.finish()
                                    {
                                        s.pending_ratings.remove(&id);
                                    }
                                }
                                Event::Settings(m) => s.modes = m,
                                Event::Progress(label, n, total) => {
                                    s.notice = None;
                                    s.status = Some((label, n, total))
                                }
                                Event::Analyzed(ok, renamed) => {
                                    let mut message = format!("已为 {ok} 张图片更新 AI 标签与摘要");
                                    if renamed > 0 {
                                        message.push_str(&format!("，重命名 {renamed} 张"))
                                    }
                                    s.show_message(message)
                                }
                                Event::Error(msg) => s.error(msg),
                                Event::BoardImported(id, links) => s.imported_board(id, links),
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
        let mut studio = Self {
            #[cfg(windows)]
            pinned: false,
            nav_back: vec![],
            nav_forward: vec![],
            nav_current: None,
            external: None,
            cache: None,
            update: Default::default(),
            services: cloud::Panel::new(done.clone(), w, cx),
            keys: shortcuts::Keys::load(),
            settings: None,
            lightbox: None,
            marks: Default::default(),
            annotation_index: Default::default(),
            viewer: Default::default(),
            effort_drag: None,
            agent: board::agent::Panel::new(w, cx),
            ai: settings_ai::Panel::new(done.clone(), w, cx),
            zoom_step: 0,
            grips: [(false, 0.); 2],
            folder_edit: None,
            folder_name,
            single: false,
            notice: None,
            popup: None,
            batch: None,
            doc_filter,
            find,
            filters: Default::default(),
            cloud: false,
            bars: Default::default(),
            asset_region: Default::default(),
            marquee: None,
            scroll: Default::default(),
            reveal: false,
            folio_export: None,
            toast_message: String::new(),
            toast: None,
            name,
            tag,
            notes,
            notes_expanded: None,
            prompt_expanded: None,
            details: Default::default(),
            pending_ratings: Default::default(),
            editing: String::new(),
            done,
            pending_folios: std::env::args_os()
                .skip(1)
                .map(std::path::PathBuf::from)
                .filter(|p| board::archive::is_fol(p) && p.is_file())
                .collect(),
            db: None,
            tag_colors: Default::default(),
            note_input,
            note_style,
            board_name: cx.new(|cx| InputState::new(w, cx).placeholder("画布名称")),
            board: Default::default(),
            reader: Default::default(),
            player: Default::default(),
            cg: Default::default(),
            field,
            tx,
            modes: Modes::default(),
            library: Library {
                root: Default::default(),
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
            view: ViewMode::LargeGrid,
            preview: false,
            confirm: None,
            input,
            focus,
            query: String::new(),
            decoder: Decoder::new(),
            status: Some(("扫描资产库".into(), 0, 0)),
        };
        studio.check_update();
        studio
    }
    fn show_message(&mut self, message: String) {
        self.toast_message = message;
        self.toast = Some(("", std::time::Instant::now()));
    }
    fn error(&mut self, e: impl ToString) {
        self.notice = Some(std::time::Instant::now());
        self.status = Some((e.to_string(), 0, 0));
    }
    fn background<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> Result<T, String> + Send + 'static,
        apply: impl FnOnce(&mut Studio, T, &mut Context<Studio>) + Send + 'static,
    ) {
        let tx = self.done.clone();
        std::thread::spawn(move || {
            let result = job();
            let _ = tx.send(Box::new(move |s, cx| match result {
                Ok(v) => apply(s, v, cx),
                Err(e) => s.error(e),
            }));
        });
    }
    fn edit(&self, value: String, w: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |i, cx| {
            i.set_placeholder(
                if self.board.panel == "参考图" {
                    "搜索图片 / 拼音 / #标签"
                } else if self.board.panel == "搜索" {
                    "搜索图片/视频（输入 @ 检索全部类型）"
                } else {
                    "输入关键词"
                },
                w,
                cx,
            );
            i.set_value(value, w, cx);
            i.focus(w, cx);
        });
    }
    fn value(&self, cx: &Context<Self>) -> String {
        self.field.read(cx).value().to_string()
    }
    fn browse_folders(&self) -> &[folio_core::models::FolderNode] {
        if !self.query.trim().is_empty() || self.filters.active() {
            return &[];
        }
        match &self.filter {
            Filter::All => &self.library.folders,
            Filter::Folder(path) => {
                controls::node(&self.library.folders, path).map_or(&[], |f| f.children.as_slice())
            }
            _ => &[],
        }
    }
    fn refresh(&mut self) {
        self.marquee = None;
        let recursive = !self.query.trim().is_empty() || self.filters.active();
        self.visible.clear();
        self.counts.clear();
        let mut selected = HashSet::new();
        for (i, a) in self.library.assets.iter().enumerate() {
            if !self.filters.accepts(a) || !self.library.index[i].matches(&self.query) {
                continue;
            }
            if recursive || a.folder_id.is_empty() {
                *self.counts.entry("*".into()).or_default() += 1
            }
            *self.counts.entry(a.file_type.clone()).or_default() += 1;
            if a.folder_id.is_empty() {
                *self.counts.entry("".into()).or_default() += 1;
            }
            for (n, _) in a.relative_path.match_indices('/') {
                *self
                    .counts
                    .entry(format!("/{}", &a.relative_path[..n]))
                    .or_default() += 1;
            }
            let visible = if recursive {
                self.filter.accepts_recursive(a)
            } else {
                self.filter.accepts(a)
            };
            if visible {
                self.visible.push(i);
                if self.selection.ids.contains(&a.id) {
                    selected.insert(a.id.clone());
                }
            }
        }
        if let Some(f) = self.filters.color {
            self.visible
                .sort_by_cached_key(|&i| f.score(&self.library.assets[i].palette));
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
        self.confirm = None;
    }
    fn current(&self) -> Option<usize> {
        let id = self.selection.current.as_ref()?;
        self.visible
            .iter()
            .position(|i| self.library.assets[*i].id == *id)
    }
    fn send(&mut self, cmd: Command) {
        if self.tx.send(cmd).is_err() {
            self.error("资产库不可用");
            return;
        }
        self.notice = None;
        self.status = Some(("处理中…".into(), 0, 0));
    }
    fn import(&mut self, paths: &[std::path::PathBuf]) {
        self.import_to(paths, self.filter.target())
    }
    fn import_to(&mut self, paths: &[std::path::PathBuf], target: String) {
        self.send(Command::Import(
            target,
            paths
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            self.modes.0,
        ));
    }
    fn delete(&mut self) {
        self.request_delete(self.selection.ids.clone(), None)
    }
    fn request_delete(&mut self, ids: HashSet<String>, folder: Option<String>) {
        self.request_delete_mode(ids, folder, self.modes.1)
    }
    fn request_delete_mode(
        &mut self,
        mut ids: HashSet<String>,
        folder: Option<String>,
        mode: LocalDeleteMode,
    ) {
        if let Some(rel) = &folder {
            ids = self
                .library
                .assets
                .iter()
                .filter(|a| std::path::Path::new(&a.relative_path).starts_with(rel))
                .map(|a| a.id.clone())
                .collect()
        } else if ids.is_empty() {
            return;
        }
        let Some(db) = &self.db else {
            self.error("资产库不可用");
            return;
        };
        let boards = match db.boards_using_assets(&ids.iter().cloned().collect::<Vec<_>>()) {
            Ok(n) => n,
            Err(e) => {
                self.error(e);
                return;
            }
        };
        let immediate = boards == 0 && mode == LocalDeleteMode::Trash && folder.is_none();
        self.confirm = Some(PendingDelete {
            ids,
            folder,
            mode,
            boards,
        });
        if immediate {
            self.finish_delete(false)
        }
    }
    fn finish_delete(&mut self, keep: bool) {
        let Some(p) = self.confirm.take() else { return };
        let policy = if p.boards == 0 {
            BoardPolicy::Check
        } else if keep {
            BoardPolicy::Keep(board::external::preserve)
        } else {
            BoardPolicy::Remove
        };
        self.send(if let Some(path) = p.folder {
            Command::RemoveFolder(path, p.mode, policy)
        } else {
            Command::Delete(p.ids, p.mode, policy)
        })
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.board.graph.expanded.is_some() || self.board.graph.compare.is_some() {
            return;
        }
        if e.keystroke.key == "escape" {
            if self.marks.drawing
                && self.popup.is_none()
                && self.settings.is_none()
                && self.lightbox.is_none()
            {
                self.marks.stop();
                w.focus(&self.focus);
                cx.notify();
                return;
            }
            if self.marquee.take().is_some() {
                cx.notify();
                return;
            }
            if self.board.cancel_numeric() {
                w.focus(&self.focus);
                cx.notify();
                return;
            }
            if self.popup.take().is_none()
                && self.folder_edit.take().is_none()
                && self.settings.take().is_none()
                && self.confirm.take().is_none()
            {
                if self.board.editing.is_some() {
                    self.finish_note()
                } else if !self.board.panel.is_empty() {
                    self.cancel_board_panel()
                } else if matches!(
                    self.folio_export,
                    Some(
                        board::archive::ExportState::Saved(..)
                            | board::archive::ExportState::Failed(_)
                    )
                ) {
                    self.folio_export = None;
                } else if self.board.active.is_some() {
                    if self.board.grading.take().is_some() {
                        self.end_drag();
                        cx.notify();
                        return;
                    }
                    if self.board.drawing_active() {
                        self.drawing(board::Tool::Off);
                        cx.notify();
                        return;
                    }
                    self.end_drag();
                    self.board.cancel_drag();
                    if self.board.draft.take().is_none() {
                        self.board.selected = Default::default()
                    }
                } else if self.cg.open {
                    self.cg.detail = None;
                } else if self.player.compare {
                    self.player.compare = false;
                } else {
                    self.preview = false;
                }
            }
            w.focus(&self.focus);
            cx.notify();
            return;
        }
        if self.board_modal_open() || self.folder_edit.is_some() {
            return;
        }
        if self.settings.is_some() || self.popup.is_some() {
            return;
        }
        if !self.focus.is_focused(w) {
            return;
        }
        let board = self.board.active.is_some();
        if board && e.keystroke.modifiers.control && e.keystroke.key == "g" {
            if !e.is_held {
                self.group_action(e.keystroke.modifiers.shift)
            }
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if board && !self.board.panel.is_empty() {
            return;
        }
        if board && self.board.editing.is_none() && e.keystroke.unparse() == "ctrl-v" {
            if !e.is_held {
                self.stage_board(None, w);
            }
            cx.stop_propagation();
            return;
        }
        let key = self
            .keys
            .action(&e.keystroke)
            .or_else(|| (e.keystroke.unparse() == "backspace").then_some("delete"));
        if board && self.board.draft.is_some() && key != Some("crop") {
            return;
        }
        if let Some(action) = key {
            if e.is_held {
                return;
            }
            match action {
                "focus" => {
                    if board {
                        self.pick(w, cx)
                    } else if self.cg.open {
                        self.field.update(cx, |i, cx| i.focus(w, cx))
                    } else {
                        self.input.update(cx, |i, cx| i.focus(w, cx))
                    }
                }
                "rename" if !board && !self.cg.open => {
                    if let Some(a) = self.selected_asset() {
                        self.menu("重命名", Some(a), String::new(), w.mouse_position(), w, cx)
                    }
                }
                "copy" | "path" if !self.cg.open => {
                    if let Some(a) = self.selected_asset() {
                        if action == "path" {
                            cx.write_to_clipboard(ClipboardItem::new_string(a.abs_path.clone()));
                            self.toast = Some(("已复制文件路径", std::time::Instant::now()))
                        } else {
                            self.copy_asset(&a, true)
                        }
                    }
                }
                "preview" if board => self.board.space = true,
                "preview" if self.player.has_video() => self.player.toggle(),
                "preview" if !self.cg.open => {
                    self.preview = !self.preview && self.current().is_some()
                }
                "refresh" => self.send(Command::Scan),
                "delete" if board => {
                    if !self.board.graph.edges.is_empty()
                        || !self.board.graph.selected.is_empty()
                        || !self.board.selected.ids.is_empty()
                    {
                        self.action("移除", w, cx)
                    }
                }
                "delete" if !self.cg.open && self.confirm.is_none() => self.delete(),
                "note"
                    if board && self.board.editing.is_none() && self.keys.recording.is_none() =>
                {
                    self.action("便签", w, cx)
                }
                "pen" if board => self.drawing(board::Tool::Pen),
                "erase" if board => self.drawing(board::Tool::Erase),
                "undo" | "redo" if board => self.history(action == "redo"),
                "pack" if board => self.action("自动排布", w, cx),
                "gray" if board => self.action("灰度", w, cx),
                "flip" if board => self.action("翻转", w, cx),
                "crop" if board => self.action("裁切", w, cx),
                _ => return,
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if board || self.cg.open || e.keystroke.modifiers.modified() {
            return;
        }
        match e.keystroke.key.as_str() {
            "left" | "right"
                if self.preview
                    && !self.player.compare
                    && self
                        .selected_asset()
                        .is_some_and(|a| a.file_type == "image") =>
            {
                self.step_image(if e.keystroke.key == "left" { -1 } else { 1 })
            }
            "left" | "right" | "up" | "down" if !self.visible.is_empty() => {
                self.reveal = true;
                let pos = self.current().unwrap_or(0);
                let stride = self.grid_columns(w);
                let i = match e.keystroke.key.as_str() {
                    "up" => pos.saturating_sub(stride),
                    "down" => (pos + stride).min(self.visible.len() - 1),
                    "left" => pos.saturating_sub(1),
                    _ => (pos + 1).min(self.visible.len() - 1),
                };
                self.selection
                    .select(self.library.assets[self.visible[i]].id.clone(), false);
                self.confirm = None;
            }
            _ => return,
        }
        cx.notify();
    }
}
fn main() {
    #[cfg(windows)]
    updater::refresh_icons();
    let note_style = backend::load_note_style().unwrap_or_default();
    Application::new().with_assets(icons::Icons).run(move |cx| {
        gpui_component::init(cx);
        Theme::change(ThemeMode::Dark, None, cx);
        let theme = Theme::global_mut(cx);
        theme.colors.scrollbar = rgba(0x18181d80).into();
        theme.colors.scrollbar_thumb = rgb(0x545460).into();
        theme.colors.scrollbar_thumb_hover = rgb(0x9393a5).into();
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                folio_core::ai::shutdown_comfy_runtime();
                // X11 still holds the client borrow during the native close event.
                cx.spawn(async move |cx| {
                    let _ = cx.update(|cx| cx.quit());
                })
                .detach();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1380.), px(880.)), cx);
        cx.open_window(
            WindowOptions {
                is_movable: true,
                is_resizable: true,
                #[cfg(not(windows))]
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
            move |w, cx| {
                #[cfg(windows)]
                ime::install(w);
                let view = cx.new(|cx| Studio::new(w, cx, note_style));
                cx.new(|cx| Root::new(view, w, cx))
            },
        )
        .expect("Folio window");
        cx.activate(true);
    });
    folio_core::ai::stop_all_managed_comfy();
}

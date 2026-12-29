mod playback;
use super::*;
use folio_core::{
    clip::Clip,
    discover::{self, Item},
};
const SOURCES: [(&str, &str); 6] = [
    ("wallhaven", "Wallhaven"),
    ("pinterest", "Pinterest"),
    ("bilibili", "Bilibili"),
    ("sketchfab", "Sketchfab"),
    ("artic", "Artic"),
    ("civitai", "Civitai"),
];
fn columns(width: f32) -> usize {
    ((width / 240.).floor() as usize).clamp(3, 6)
}
#[core::prelude::v1::test]
fn responsive_columns() {
    assert_eq!([520., 960., 1200., 1820.].map(columns), [3, 4, 5, 6]);
}
#[derive(Default)]
pub struct Explore {
    playback: Option<playback::Preview>,
    pub open: bool,
    pub detail: Option<usize>,
    scroll: UniformListScrollHandle,
    statuses: Vec<(String, String)>,
    searching: bool,
    items: Arc<Vec<Item>>,
    zoom: Zoom,
    thumbnails: HashMap<String, Option<Arc<RenderImage>>>,
    loading: HashSet<String>,
    min: Option<u32>,
    translated: String,
    epoch: u64,
    pub folder: String,
    pending: HashSet<String>,
    offline: bool,
    disabled: HashSet<String>,
    page: u32,
    pub query: String,
    recent: std::collections::VecDeque<String>,
    cursors: HashMap<String, String>,
    show_sites: bool,
}
#[derive(Clone, Default)]
pub(super) struct ResultsView {
    pub query: String,
    items: Arc<Vec<Item>>,
    cursors: HashMap<String, String>,
    page: u32,
    translated: String,
    statuses: Vec<(String, String)>,
    scroll: UniformListScrollHandle,
    folder: String,
    disabled: HashSet<String>,
    min: Option<u32>,
}
struct Zoom {
    percent: i32,
    native: bool,
    pan: Point<Pixels>,
    drag: Option<Point<Pixels>>,
}
impl Default for Zoom {
    fn default() -> Self {
        Self {
            percent: 100,
            native: false,
            pan: Default::default(),
            drag: None,
        }
    }
}
impl Explore {
    pub(super) fn results_view(&self) -> ResultsView {
        ResultsView {
            query: self.query.clone(),
            items: self.items.clone(),
            cursors: self.cursors.clone(),
            page: self.page,
            translated: self.translated.clone(),
            statuses: self.statuses.clone(),
            scroll: self.scroll.clone(),
            folder: self.folder.clone(),
            disabled: self.disabled.clone(),
            min: self.min,
        }
    }
    pub(super) fn restore(&mut self, v: ResultsView, detail: Option<usize>) {
        self.open = true;
        self.folder = v.folder;
        if self.query != v.query || self.disabled != v.disabled || self.min != v.min {
            self.epoch += 1;
            self.searching = false;
            self.query = v.query;
            self.items = v.items;
            self.cursors = v.cursors;
            self.page = v.page;
            self.translated = v.translated;
            self.statuses = v.statuses;
            self.scroll = v.scroll;
            self.disabled = v.disabled;
            self.min = v.min;
        }
        self.detail = detail.filter(|i| *i < self.items.len());
    }
    pub(super) fn reset_zoom(&mut self) {
        self.zoom = Zoom::default()
    }
    fn scale(&mut self, delta: i32) {
        self.zoom.native = false;
        self.zoom.percent = (self.zoom.percent + delta).clamp(50, 500);
        if self.zoom.percent <= 100 {
            self.zoom.pan = Default::default()
        }
    }

    pub fn empty(&self) -> bool {
        self.items.is_empty() && !self.searching
    }
}
fn runtime() -> Result<&'static tokio::runtime::Runtime, String> {
    static RT: std::sync::OnceLock<Result<tokio::runtime::Runtime, String>> =
        std::sync::OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(3)
            .max_blocking_threads(8)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())
    })
    .as_ref()
    .map_err(Clone::clone)
}
fn run<T>(f: impl std::future::Future<Output = Result<T, String>>) -> Result<T, String> {
    runtime()?.block_on(f)
}
impl Studio {
    pub fn explore(&mut self, cx: &Context<Self>) {
        self.load_page(1, cx)
    }
    fn load_page(&mut self, page: u32, cx: &Context<Self>) {
        let q = self.value(cx);
        let page = if q != self.cg.query { 1 } else { page };
        if page == 1 {
            self.cg.items = Default::default();
            self.cg.cursors.clear();
            self.cg.page = 0;
        }
        self.cg.query = q.clone();
        let sources = SOURCES
            .iter()
            .filter(|(id, _)| !self.cg.disabled.contains(*id))
            .map(|(id, _)| id.to_string())
            .collect();
        let cursors = self.cg.cursors.clone();
        let min = self.cg.min.unwrap_or_default();
        let online = !self.cg.offline;
        self.cg.detail = None;
        self.cg.searching = true;
        if page == 1 {
            self.cg.statuses.clear();
        }
        self.cg.epoch += 1;
        let epoch = self.cg.epoch;
        self.cg.translated = "检索中…".into();
        self.background(
            move || {
                Ok((
                    q.clone(),
                    run(discover::search_page(
                        q.clone(),
                        sources,
                        min,
                        online,
                        page,
                        cursors,
                    )),
                ))
            },
            move |s, (q, result), cx| {
                if s.cg.epoch != epoch {
                    return;
                }
                s.cg.searching = false;
                s.cg.detail = None;
                if page == 1 {
                    s.cg.scroll = Default::default();
                }
                let mut result = result.unwrap_or_else(|_| discover::Results {
                    items: vec![],
                    status: vec![("探索".into(), "连接失败".into())],
                    translated_query: None,
                    translation_status: q,
                    cursors: Default::default(),
                });
                if let Some(db) = &s.db {
                    for item in &mut result.items {
                        item.saved = item.clip.existing(db).ok().flatten().is_some()
                    }
                }
                s.cg.translated = result.translation_status;
                s.cg.page = page;
                s.cg.cursors = result.cursors;
                for (id, msg) in result.status {
                    s.cg.statuses.retain(|(k, _)| *k != id);
                    s.cg.statuses.push((id, msg));
                }
                if page > 1 {
                    let mut seen: HashSet<_> =
                        s.cg.items
                            .iter()
                            .map(|i| i.clip.image_url.clone())
                            .collect();
                    Arc::make_mut(&mut s.cg.items).extend(
                        result
                            .items
                            .into_iter()
                            .filter(|i| seen.insert(i.clip.image_url.clone())),
                    );
                    return;
                }
                s.cg.recent.clear();
                for (_, pic) in s.cg.thumbnails.drain() {
                    if let Some(pic) = pic {
                        cx.drop_image(pic, None);
                    }
                }
                s.cg.items = Arc::new(result.items);
            },
        );
    }
    fn collect_clip(&mut self, mut clip: Clip) {
        if self.cg.pending.len() >= 4 {
            self.error("已有 4 个并发任务");
            return;
        }
        clip.folder_id = self.cg.folder.clone();
        let url = clip.image_url.clone();
        if !self.cg.pending.insert(url.clone()) {
            return;
        }
        let root = self.library.root.clone();
        let queue = self.services.queue.clone();
        self.background(
            move || Ok(run(queue.ingest(root, clip)).map(|_| ())),
            move |s, res, _| {
                s.cg.pending.remove(&url);
                match res {
                    Ok(()) => {
                        for item in Arc::make_mut(&mut s.cg.items) {
                            if item.clip.image_url == url {
                                item.saved = true
                            }
                        }
                    }
                    Err(e) => s.error(e),
                }
            },
        );
    }
    fn thumbnail(&mut self, url: String, native_scale: Option<f32>, cx: &Context<Self>) -> Div {
        let large = native_scale.is_some();
        let panel = bar()
            .justify_center()
            .w_full()
            .when(large, |d| d.h_full().gap_0())
            .when(!large, |d| d.h(px(210.)))
            .flex_shrink_0()
            .rounded_md()
            .overflow_hidden()
            .bg(rgb(0x15151a));
        let key = format!("{large}:{url}");
        if let Some(pic) = self.cg.thumbnails.get(&key) {
            if !large {
                self.cg.recent.retain(|k| k != &key);
                self.cg.recent.push_back(key.clone());
            }
            return match pic {
                Some(pic) if large => {
                    let z = &self.cg.zoom;
                    let factor = relative(z.percent as f32 / 100.);
                    let size = pic.size(0);
                    let scale = native_scale.unwrap_or(1.);
                    let picture = img(pic.clone())
                        .flex_shrink_0()
                        .object_fit(ObjectFit::Contain)
                        .when(z.native, |im| {
                            im.w(px(i32::from(size.width) as f32 / scale))
                                .h(px(i32::from(size.height) as f32 / scale))
                        })
                        .when(!z.native, |im| im.w(factor).h(factor))
                        .relative()
                        .left(z.pan.x)
                        .top(z.pan.y);
                    panel.child(picture)
                }
                Some(pic) => panel.child(img(pic.clone()).size_full().object_fit(ObjectFit::Cover)),
                None => {
                    let cached = self
                        .cg
                        .detail
                        .filter(|_| large)
                        .and_then(|i| self.cg.items.get(i))
                        .and_then(|item| self.cg.thumbnails.get(&format!("false:{}", item.preview)))
                        .and_then(|v| v.clone());
                    panel
                        .relative()
                        .when_some(cached, |d, pic| {
                            d.child(img(pic).size_full().object_fit(ObjectFit::Contain))
                        })
                        .child(
                            button(
                                SharedString::from(key.clone()),
                                "预览失败 · 重试",
                                cx,
                                move |s, _, _| {
                                    s.cg.thumbnails.remove(&key);
                                },
                            )
                            .absolute()
                            .bottom_2()
                            .bg(rgb(0x16161a))
                            .text_color(rgb(0x7dd3fc)),
                        )
                }
            };
        }
        if self.cg.loading.len() < (if large { 6 } else { 5 })
            && self.cg.loading.insert(key.clone())
        {
            let epoch = self.cg.epoch;
            let Ok(rt) = runtime() else {
                self.cg.loading.remove(&key);
                return panel.child("网络服务不可用");
            };
            let done = self.done.clone();
            rt.spawn(async move {
                let bytes = if large {
                    folio_core::clip::detail_bytes(&url).await
                } else {
                    folio_core::clip::preview_bytes(&url).await
                }
                .ok();
                let pic = tokio::task::spawn_blocking(move || {
                    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes?))
                        .with_guessed_format()
                        .ok()?;
                    let mut limits = image::Limits::default();
                    limits.max_alloc = Some(if large { 384 << 20 } else { 128 << 20 });
                    reader.limits(limits);
                    let decoded = reader.decode().ok()?;
                    let mut pixels = if large {
                        decoded
                    } else {
                        decoded.thumbnail(512, 512)
                    }
                    .into_rgba8();
                    for p in pixels.pixels_mut() {
                        p.0.swap(0, 2)
                    }
                    Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
                })
                .await
                .ok()
                .flatten();
                let _ =
                    done.send(Box::new(move |s, cx| {
                        s.cg.loading.remove(&key);
                        if s.cg.epoch == epoch {
                            if large {
                                if !s.cg.detail.and_then(|i| s.cg.items.get(i)).is_some_and(
                                    |item| {
                                        s.cg.playback
                                            .as_ref()
                                            .map_or(&item.detail_preview, |p| &p.cover)
                                            == &url
                                    },
                                ) {
                                    return;
                                }
                                let stale: Vec<_> = s
                                    .cg
                                    .thumbnails
                                    .keys()
                                    .filter(|k| {
                                        k.starts_with("true:")
                                            && s.cg.thumbnails.get(*k).is_some_and(Option::is_some)
                                    })
                                    .cloned()
                                    .collect();
                                for old in stale {
                                    if let Some(Some(old)) = s.cg.thumbnails.remove(&old) {
                                        cx.drop_image(old, None);
                                    }
                                }
                            }
                            if !large {
                                s.cg.recent.retain(|k| k != &key);
                                s.cg.recent.push_back(key.clone());
                                if s.cg.recent.len() > 128
                                    && let Some(old) = s.cg.recent.pop_front()
                                    && let Some(Some(old)) = s.cg.thumbnails.remove(&old)
                                {
                                    cx.drop_image(old, None);
                                }
                            }
                            s.cg.thumbnails.insert(key, pic);
                        }
                    }));
            });
        }
        if large
            && let Some(item) = self.cg.detail.and_then(|i| self.cg.items.get(i))
            && let Some(Some(pic)) = self.cg.thumbnails.get(&format!("false:{}", item.preview))
        {
            return panel
                .relative()
                .child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain))
                .child(
                    div()
                        .absolute()
                        .bottom_2()
                        .bg(rgb(0x16161a))
                        .px_2()
                        .child("加载高清图…"),
                );
        }
        panel
            .child(icon("image").size(px(22.)))
            .child(ui::heading("加载中…"))
    }
    fn detail_view(&mut self, i: usize, scale: f32, cx: &mut Context<Self>) -> Div {
        let resolved = self.explore_video().and_then(|a| {
            self.player
                .frame(&a.id)
                .map(|f| (f.w, f.h))
                .or_else(|| a.width.zip(a.height))
        });
        if let Some((w, h)) = resolved
            && (w, h) != (self.cg.items[i].clip.width, self.cg.items[i].clip.height)
        {
            let clip = &mut Arc::make_mut(&mut self.cg.items)[i].clip;
            clip.width = w;
            clip.height = h;
        }
        let item = &self.cg.items[i];
        let c = item.clip.clone();
        let busy = self.cg.pending.contains(&c.image_url);
        let saved = item.saved;
        let video = item.is_video;
        let url = self
            .cg
            .playback
            .as_ref()
            .map_or_else(|| item.detail_preview.clone(), |p| p.cover.clone());
        let page = c.page_url.clone();
        let ingest = c.clone();
        let mut info = ui::inset()
            .w_full()
            .whitespace_normal()
            .child(
                bar()
                    .child(
                        div()
                            .rounded_full()
                            .px_2()
                            .bg(rgb(0x24394a))
                            .text_color(rgb(0x7dd3fc))
                            .child(c.source_site),
                    )
                    .child(div().flex_1().truncate().child(c.author))
                    .child(if c.width > 0 && c.height > 0 {
                        format!("{} × {}", c.width, c.height)
                    } else {
                        self.cg
                            .thumbnails
                            .get(&format!("true:{url}"))
                            .and_then(Option::as_ref)
                            .map(|pic| {
                                let size = pic.size(0);
                                format!("{} × {}", i32::from(size.width), i32::from(size.height))
                            })
                            .unwrap_or_else(|| "读取中…".into())
                    }),
            )
            .child(div().text_lg().child(c.title));
        if !item.description.trim().is_empty() && item.clip.source_site != "civitai" {
            info = info.child(ui::heading("作品介绍")).child(
                div()
                    .w_full()
                    .whitespace_normal()
                    .child(item.description.clone()),
            );
        }
        let mut palette = bar();
        for color in &item.colors {
            if let Ok(hex) = u32::from_str_radix(color.trim_start_matches('#'), 16) {
                palette = palette.child(div().size(px(24.)).rounded_md().bg(rgb(hex)));
            }
        }
        if !item.colors.is_empty() {
            info = info.child(palette)
        }
        if !c.prompt.is_empty() {
            let prompt = c.prompt.clone();
            info = info
                .child(
                    bar()
                        .justify_between()
                        .child(ui::heading("Prompt"))
                        .child(button(
                            "copy-prompt",
                            "复制 Prompt",
                            cx,
                            move |s, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(prompt.clone()));
                                s.toast = Some(("已复制 Prompt", std::time::Instant::now()))
                            },
                        )),
                )
                .child(c.prompt);
        }
        for (label, text) in [
            ("Negative Prompt", c.negative_prompt),
            ("Model", c.model),
            ("Sampler", c.sampler),
            ("Seed", c.seed),
        ] {
            if !text.is_empty() {
                info = info.child(stack().gap_1().child(ui::heading(label)).child(text));
            }
        }
        let mut tags = bar().flex_wrap();
        for (n, tag) in c.tags.into_iter().enumerate() {
            tags = tags.child(
                button(("cg-tag", n), tag.clone(), cx, move |s, w, cx| {
                    s.edit(tag.clone(), w, cx);
                    s.explore(cx);
                })
                .rounded_full()
                .bg(rgb(0x24394a))
                .text_xs()
                .max_w_full()
                .truncate(),
            );
        }
        let stage = if let Some(asset) = self.explore_video() {
            self.cinema(vec![asset], cx).size_full()
        } else if discover::video_extension(&url).is_some() {
            bar().size_full().justify_center().child(icon("video"))
        } else {
            self.thumbnail(url, Some(scale), cx)
                .on_scroll_wheel(cx.listener(|s, e: &ScrollWheelEvent, _, cx| {
                    let delta = f32::from(e.delta.pixel_delta(px(20.)).y);
                    if delta != 0. {
                        s.cg.scale(if delta > 0. { 10 } else { -10 });
                        cx.notify()
                    }
                    cx.stop_propagation();
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, e: &MouseDownEvent, _, cx| {
                        if e.click_count == 2 {
                            let zoomed = s.cg.zoom.percent > 100 || s.cg.zoom.native;
                            s.cg.reset_zoom();
                            if !zoomed {
                                s.cg.scale(100)
                            }
                        } else if s.cg.zoom.percent > 100 || s.cg.zoom.native {
                            s.cg.zoom.drag = Some(e.position)
                        }
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                    let z = &mut s.cg.zoom;
                    if e.pressed_button != Some(MouseButton::Left) {
                        z.drag = None
                    }
                    if let Some(last) = z.drag {
                        z.pan += e.position - last;
                        z.drag = Some(e.position);
                        cx.notify()
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|s, _, _, _| s.cg.zoom.drag = None),
                )
        };
        let controls = bar()
            .justify_center()
            .flex_shrink_0()
            .py_1()
            .child(button("cg-fit", "适应", cx, |s, _, _| s.cg.reset_zoom()))
            .child(button("cg-minus", "−", cx, |s, _, _| s.cg.scale(-25)))
            .child(
                div()
                    .w(px(52.))
                    .text_center()
                    .child(if self.cg.zoom.native {
                        "1:1".into()
                    } else {
                        format!("{}%", self.cg.zoom.percent)
                    }),
            )
            .child(button("cg-plus", "+", cx, |s, _, _| s.cg.scale(25)))
            .child(button("cg-native", "1:1 原像素", cx, |s, _, _| {
                s.cg.reset_zoom();
                s.cg.zoom.native = true
            }));
        let actions = bar()
            .flex_wrap()
            .child(
                button("original", "", cx, move |_, _, cx| {
                    if page.starts_with("https://") {
                        cx.open_url(&page)
                    }
                })
                .child(icon("open"))
                .child("在浏览器打开原页"),
            )
            .child(ui::primary(button(
                "collect",
                if saved {
                    "已入库"
                } else if busy {
                    "收录中…"
                } else if self.cloud {
                    "一键入库 · 云盘优先"
                } else {
                    "一键入库"
                },
                cx,
                move |s, _, _| {
                    if !saved && !busy {
                        s.collect_clip(ingest.clone())
                    }
                },
            )));
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap_2()
            .child(
                stack()
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .bg(rgb(0x15151a))
                    .child(div().flex_1().min_h_0().overflow_hidden().child(stage))
                    .child(if video {
                        self.playback_controls(cx)
                    } else {
                        controls
                    }),
            )
            .child(
                stack()
                    .id(("detail", i))
                    .w(px(320.))
                    .h_full()
                    .flex_shrink_0()
                    .overflow_y_scroll()
                    .p_2()
                    .gap_2()
                    .child(actions.flex_shrink_0())
                    .child(info.child(tags)),
            )
    }
    pub fn discover_view(&mut self, width: f32, scale: f32, cx: &mut Context<Self>) -> Div {
        if let Some(i) = self.cg.detail {
            return self.detail_view(i, scale, cx);
        }
        let mut panel = stack()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .p_3()
            .gap_2()
            .child(
                bar()
                    .child(div().flex_1().child(Input::new(&self.field)))
                    .child(ui::primary(
                        button("go", "", cx, |s, _, cx| s.explore(cx))
                            .child(icon("search").text_color(rgb(0x082331)))
                            .child("探索"),
                    ))
                    .child(button(
                        "translate",
                        if self.cg.offline {
                            "☐ 自动英译"
                        } else {
                            "☑ 自动英译"
                        },
                        cx,
                        |s, _, cx| {
                            s.cg.offline ^= true;
                            s.explore(cx)
                        },
                    ))
                    .child(button("sites", "精选外站", cx, |s, _, _| {
                        s.cg.show_sites ^= true
                    })),
            );
        let mut chips = bar().id("themes").flex_1().min_w_0().overflow_x_scroll();
        for (label, q) in [
            ("推荐精选", ""),
            ("赛博朋克", "cyberpunk"),
            ("建筑光影", "architecture lighting"),
            ("UE5 写实", "UE5 photorealistic"),
            ("概念插画", "illustration concept"),
            ("风格化 3D", "stylized 3D"),
            ("MJ & Prompt", "Midjourney prompt"),
            ("概念原画", "concept art"),
            ("角色设计", "character design"),
        ] {
            chips = chips.child(
                button(label, label, cx, move |s, w, cx| {
                    s.edit(q.into(), w, cx);
                    s.explore(cx)
                })
                .rounded_full()
                .bg(rgb(if self.cg.query == q {
                    0x285070
                } else {
                    0x282830
                }))
                .text_xs(),
            );
        }
        if self.cg.show_sites {
            let mut sites = bar()
                .id("sites-grid")
                .flex_wrap()
                .p_2()
                .bg(rgb(0x19191e))
                .rounded_lg()
                .max_h(px(145.))
                .overflow_y_scroll();
            for site in discover::curated_sites().into_iter().flat_map(|g| g.1) {
                let name = site.name;
                sites = sites.child(button(name, name, cx, move |s, _, cx| {
                    let q = s.value(cx);
                    let online = !s.cg.offline;
                    s.background(
                        move || {
                            run(async move {
                                let terms = discover::translate_query(&q, online).await;
                                let site = discover::curated_sites()
                                    .into_iter()
                                    .flat_map(|g| g.1)
                                    .find(|x| x.name == name)
                                    .ok_or("外站不可用")?;
                                Ok(discover::build_site_url(&site, &terms))
                            })
                        },
                        |s, url, _| {
                            if let Err(e) = open::that_detached(url) {
                                s.error(e)
                            }
                        },
                    );
                }));
            }
            panel = panel.child(sites);
        }
        let mut options = bar().w_full().child(chips);
        for (n, label) in [(0, "不限"), (1280, "1280+"), (1920, "1920+")] {
            options = options.child(
                button(label, label, cx, move |s, _, cx| {
                    s.cg.min = Some(n);
                    s.explore(cx)
                })
                .when(self.cg.min.unwrap_or_default() == n, |d| {
                    d.bg(rgb(0x314453))
                }),
            );
        }
        let target = self
            .paths()
            .into_iter()
            .find(|(_, id)| *id == self.cg.folder)
            .map(|(p, _)| p)
            .unwrap_or_default();
        let mut status = bar().flex_wrap();
        for (id, name) in SOURCES {
            let off = self.cg.disabled.contains(id);
            let count = self
                .cg
                .items
                .iter()
                .filter(|v| v.clip.source_site == id)
                .count();
            let error = self
                .cg
                .statuses
                .iter()
                .any(|(k, m)| k == id && !m.is_empty() && m != "无匹配");
            let color = if off {
                0x848493
            } else if error {
                0xfda4af
            } else if count > 0 {
                0x6ee7b7
            } else {
                0xb1b6c3
            };
            status = status.child(
                button(
                    id,
                    format!(
                        "● {name} {}",
                        if off {
                            "关闭".into()
                        } else {
                            count.to_string()
                        }
                    ),
                    cx,
                    move |s, _, cx| {
                        if !s.cg.disabled.remove(id) {
                            s.cg.disabled.insert(id.into());
                        }
                        s.explore(cx)
                    },
                )
                .rounded_full()
                .text_xs()
                .bg(rgb(0x282830))
                .text_color(rgb(color)),
            );
            if error {
                status = status.child(button(
                    SharedString::from(format!("retry-{id}")),
                    "↻",
                    cx,
                    |s, _, cx| s.explore(cx),
                ));
            }
        }
        if !self.cg.items.is_empty() {
            status = status.child(
                button(
                    "more",
                    if self.cg.searching {
                        "加载中…"
                    } else {
                        "加载更多"
                    },
                    cx,
                    |s, _, cx| {
                        if !s.cg.searching {
                            s.load_page(s.cg.page + 1, cx)
                        }
                    },
                )
                .rounded_full()
                .bg(rgb(0x25465a)),
            );
        }
        panel = panel
            .child(
                options.child(
                    button(
                        "destination",
                        format!(
                            "收录到 {}",
                            if target.is_empty() {
                                "根目录"
                            } else {
                                &target
                            }
                        ),
                        cx,
                        |s, w, cx| {
                            s.menu("收录位置", None, String::new(), w.mouse_position(), w, cx)
                        },
                    )
                    .max_w(px(156.))
                    .truncate(),
                ),
            )
            .child(
                div()
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .bg(rgba(0x38bdf811))
                    .text_xs()
                    .truncate()
                    .text_color(rgb(0xa5d8f6))
                    .child(self.cg.translated.clone()),
            )
            .child(status);
        if self.cg.items.is_empty() {
            return panel.child(ui::inset().items_center().child(icon("search")).child(
                if self.cg.searching {
                    "正在检索精选站点…"
                } else {
                    "没有结果，试试其他关键词或放宽分辨率限制"
                },
            ));
        }
        let cols = columns(width);
        panel.child(
            uniform_list(
                "results",
                self.cg.items.len().div_ceil(cols),
                cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|r| {
                            let mut line = bar().w_full().gap_2().h(px(260.));
                            for i in row(r, cols, s.cg.items.len()) {
                                let item = &s.cg.items[i];
                                let video = item.is_video;
                                let clip = item.clip.clone();
                                let busy = s.cg.pending.contains(&clip.image_url);
                                let saved = item.saved;
                                let label = if saved {
                                    "已入库"
                                } else if busy {
                                    "收录中"
                                } else {
                                    "入库"
                                };
                                line = line.child(
                                    stack()
                                        .id(("result", i))
                                        .cursor_pointer()
                                        .rounded_lg()
                                        .border_1()
                                        .border_color(rgba(0xffffff10))
                                        .hover(|h| h.border_color(rgb(0x38bdf8)))
                                        .on_click(cx.listener(move |s, _, w, cx| {
                                            w.focus(&s.focus);
                                            s.cg.detail = Some(i);
                                            cx.notify()
                                        }))
                                        .w(relative(1. / cols as f32))
                                        .h(px(252.))
                                        .min_w_0()
                                        .overflow_hidden()
                                        .p_1()
                                        .bg(rgb(0x222229))
                                        .child(
                                            div()
                                                .relative()
                                                .w_full()
                                                .child(
                                                    if video
                                                        && discover::video_extension(&item.preview)
                                                            .is_some()
                                                    {
                                                        bar()
                                                            .h(px(210.))
                                                            .w_full()
                                                            .justify_center()
                                                            .child(icon("video"))
                                                    } else {
                                                        s.thumbnail(item.preview.clone(), None, cx)
                                                    },
                                                )
                                                .when(video, |d| {
                                                    d.child(
                                                        div()
                                                            .absolute()
                                                            .bottom_2()
                                                            .left_2()
                                                            .rounded_md()
                                                            .bg(rgba(0x101018dd))
                                                            .px_2()
                                                            .text_xs()
                                                            .child("▶ 视频"),
                                                    )
                                                })
                                                .child(
                                                    bar()
                                                        .absolute()
                                                        .top_1()
                                                        .left_1()
                                                        .right_1()
                                                        .justify_between()
                                                        .child(
                                                            div()
                                                                .rounded_md()
                                                                .px_1()
                                                                .text_xs()
                                                                .bg(rgba(0x101018bb))
                                                                .child(
                                                                    SOURCES
                                                                        .iter()
                                                                        .find(|(id, _)| {
                                                                            *id == clip.source_site
                                                                        })
                                                                        .map_or("", |(_, name)| {
                                                                            *name
                                                                        }),
                                                                ),
                                                        )
                                                        .when(clip.width > 0, |b| {
                                                            b.child(
                                                                div()
                                                                    .rounded_md()
                                                                    .px_1()
                                                                    .bg(rgba(0x101018bb))
                                                                    .text_xs()
                                                                    .child(format!(
                                                                        "{} × {}",
                                                                        clip.width, clip.height
                                                                    )),
                                                            )
                                                        }),
                                                ),
                                        )
                                        .child(
                                            bar()
                                                .child(
                                                    div()
                                                        .min_w_0()
                                                        .flex_1()
                                                        .truncate()
                                                        .px_1()
                                                        .child(clip.title.clone()),
                                                )
                                                .child(button(
                                                    ("save", i),
                                                    label,
                                                    cx,
                                                    move |s, _, _| {
                                                        if !saved && !busy {
                                                            s.collect_clip(clip.clone())
                                                        }
                                                    },
                                                )),
                                        ),
                                );
                            }
                            line
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .size_full()
            .track_scroll(self.cg.scroll.clone())
            .flex_1(),
        )
    }
}
#[core::prelude::v1::test]
fn cloud_guard() {
    assert!(cloud::available(true, &Default::default()).is_err());
    assert!(cloud::available(false, &Default::default()).is_ok());
    assert_eq!(
        discover::curated_sites()
            .iter()
            .map(|g| g.1.len())
            .sum::<usize>(),
        25
    );
}

#[core::prelude::v1::test]
fn detail_scale_limits() {
    let mut cg = Explore::default();
    cg.scale(400);
    assert_eq!(cg.zoom.percent, 500);
    cg.zoom.pan = point(px(20.), px(15.));
    cg.scale(-500);
    assert_eq!(cg.zoom.percent, 50);
    assert_eq!(cg.zoom.pan, Point::default());
    cg.reset_zoom();
    assert_eq!(cg.zoom.percent, 100);
}

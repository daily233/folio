use super::*;
use folio_core::{
    clip::Clip,
    discover::{self, Item},
};
#[derive(Default)]
pub struct Explore {
    pub open: bool,
    pub detail: Option<usize>,
    scroll: UniformListScrollHandle,
    statuses: Vec<(String, String)>,
    searching: bool,
    items: Vec<Item>,
    thumbnails: HashMap<String, Option<Arc<RenderImage>>>,
    loading: HashSet<String>,
    min: Option<u32>,
    translated: String,
    epoch: u64,
    pub folder: String,
    pending: HashSet<String>,
    offline: bool,
    show_sites: bool,
}
impl Explore {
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
        let q = self.value(cx);
        let min = self.cg.min.unwrap_or(1280);
        let online = !self.cg.offline;
        self.cg.detail = None;
        self.cg.searching = true;
        self.cg.statuses.clear();
        self.cg.epoch += 1;
        let epoch = self.cg.epoch;
        self.cg.translated = "检索中…".into();
        self.background(
            move || {
                Ok((
                    q.clone(),
                    run(discover::search_with_options(
                        q.clone(),
                        ["polyhaven", "ambientcg", "civitai", "sketchfab", "lexica"]
                            .map(String::from)
                            .to_vec(),
                        min,
                        online,
                    )),
                ))
            },
            move |s, (q, result), cx| {
                if s.cg.epoch != epoch {
                    return;
                }
                s.cg.searching = false;
                s.cg.detail = None;
                s.cg.scroll = Default::default();
                let mut result = result.unwrap_or_else(|_| discover::Results {
                    items: vec![],
                    status: vec![("探索".into(), "连接失败".into())],
                    translated_query: None,
                });
                if let Some(db) = &s.db {
                    for item in &mut result.items {
                        item.saved = item.clip.existing(db).ok().flatten().is_some()
                    }
                }
                s.cg.translated = result.translated_query.unwrap_or(q);
                s.cg.statuses = result.status;
                for (_, pic) in s.cg.thumbnails.drain() {
                    if let Some(pic) = pic {
                        cx.drop_image(pic, None);
                    }
                }
                s.cg.items = result.items;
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
                        for item in &mut s.cg.items {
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
    fn thumbnail(&mut self, url: String, large: bool, cx: &Context<Self>) -> Div {
        let panel = bar()
            .justify_center()
            .w_full()
            .h(px(if large { 360. } else { 150. }))
            .flex_shrink_0()
            .rounded_md()
            .overflow_hidden()
            .bg(rgb(0x15151a));
        let key = format!("{large}:{url}");
        if let Some(pic) = self.cg.thumbnails.get(&key) {
            return match pic {
                Some(pic) => {
                    panel.child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain))
                }
                None => panel.child(
                    button(
                        SharedString::from(key.clone()),
                        "预览失败 · 重试",
                        cx,
                        move |s, _, _| {
                            s.cg.thumbnails.remove(&key);
                        },
                    )
                    .text_color(rgb(0x7dd3fc)),
                ),
            };
        }
        if self.cg.loading.len() < 5 && self.cg.loading.insert(key.clone()) {
            let epoch = self.cg.epoch;
            let Ok(rt) = runtime() else {
                self.cg.loading.remove(&key);
                return panel.child("网络服务不可用");
            };
            let done = self.done.clone();
            rt.spawn(async move {
                let bytes = folio_core::clip::preview_bytes(&url).await.ok();
                let pic = tokio::task::spawn_blocking(move || {
                    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes?))
                        .with_guessed_format()
                        .ok()?;
                    let mut limits = image::Limits::default();
                    limits.max_alloc = Some(128 << 20);
                    reader.limits(limits);
                    let side = if large { 2048 } else { 512 };
                    let mut pixels = reader.decode().ok()?.thumbnail(side, side).into_rgba8();
                    for p in pixels.pixels_mut() {
                        p.0.swap(0, 2)
                    }
                    Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
                })
                .await
                .ok()
                .flatten();
                let _ = done.send(Box::new(move |s, cx| {
                    s.cg.loading.remove(&key);
                    if s.cg.epoch == epoch {
                        if large {
                            let stale: Vec<_> =
                                s.cg.thumbnails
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
                        s.cg.thumbnails.insert(key, pic);
                    }
                }));
            });
        }
        panel
            .child(icon("image").size(px(22.)))
            .child(ui::heading("加载中…"))
    }
    fn detail_view(&mut self, i: usize, cx: &Context<Self>) -> Div {
        let item = &self.cg.items[i];
        let c = item.clip.clone();
        let busy = self.cg.pending.contains(&c.image_url);
        let saved = item.saved;
        let url = item.detail_preview.clone();
        let thumb = item.preview.clone();
        let url = if matches!(self.cg.thumbnails.get(&format!("true:{url}")), Some(None))
            && url != thumb
        {
            thumb
        } else {
            url
        };
        let page = c.page_url.clone();
        let ingest = c.clone();
        let mut info = ui::inset()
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
                        "分辨率未知".into()
                    }),
            )
            .child(div().text_lg().child(c.title));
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
            ("标签", c.tags.join("  ·  ")),
        ] {
            if !text.is_empty() {
                info = info.child(stack().gap_1().child(ui::heading(label)).child(text));
            }
        }
        stack()
            .flex_1()
            .min_w_0()
            .p_3()
            .gap_2()
            .child(
                bar()
                    .flex_wrap()
                    .child(
                        button("back-cg", "", cx, |s, _, _| s.cg.detail = None)
                            .child(icon("left"))
                            .child("返回"),
                    )
                    .child(div().flex_1())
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
                    ))),
            )
            .child(
                stack()
                    .id(("detail", i))
                    .flex_1()
                    .overflow_y_scroll()
                    .gap_3()
                    .child(self.thumbnail(url, true, cx))
                    .child(info),
            )
    }
    pub fn discover_view(&mut self, cx: &Context<Self>) -> Div {
        if let Some(i) = self.cg.detail {
            return self.detail_view(i, cx);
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
                            "仅离线"
                        } else {
                            "在线补译"
                        },
                        cx,
                        |s, _, _| s.cg.offline ^= true,
                    ))
                    .child(button("sites", "精选外站", cx, |s, _, _| {
                        s.cg.show_sites ^= true
                    })),
            );
        let mut chips = bar().flex_wrap();
        for (label, q) in [
            ("UE5 写实", "UE5 photorealistic"),
            ("PBR & 8K HDRI", "PBR HDRI"),
            ("风格化 3D", "stylized 3D"),
            ("MJ & Prompt", "Midjourney prompt"),
            ("概念原画", "concept art"),
            ("角色雕刻", "character sculpt"),
        ] {
            chips = chips.child(button(label, label, cx, move |s, w, cx| {
                s.edit(q.into(), w, cx);
                s.explore(cx)
            }));
        }
        panel = panel.child(chips);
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
        let mut options = bar().flex_wrap();
        for (n, label) in [(1280, "≥ 1280px"), (1920, "≥ 1920px"), (0, "不限")] {
            options = options.child(
                button(label, label, cx, move |s, _, cx| {
                    s.cg.min = Some(n);
                    s.explore(cx)
                })
                .when(self.cg.min.unwrap_or(1280) == n, |d| d.bg(rgb(0x314453))),
            );
        }
        let target = self
            .paths()
            .into_iter()
            .find(|(_, id)| *id == self.cg.folder)
            .map(|(p, _)| p)
            .unwrap_or_default();
        let mut status = bar().flex_wrap();
        for (source, message) in &self.cg.statuses {
            let good = message.is_empty();
            let source = match source.as_str() {
                "polyhaven" => "Poly Haven",
                "ambientcg" => "ambientCG",
                "sketchfab" => "Sketchfab",
                "civitai" => "Civitai",
                "lexica" => "Lexica",
                v => v,
            };
            status = status.child(
                div()
                    .rounded_full()
                    .bg(rgb(0x282830))
                    .px_2()
                    .text_xs()
                    .text_color(rgb(if good {
                        0x6ee7b7
                    } else if message == "无匹配" {
                        0x9ca3b4
                    } else {
                        0xfda4af
                    }))
                    .child(format!(
                        "{source}  {}",
                        if good { "已连接" } else { message }
                    )),
            );
        }
        if !self.cg.searching
            && (self.cg.items.is_empty()
                || self
                    .cg
                    .statuses
                    .iter()
                    .any(|(_, m)| !m.is_empty() && m != "无匹配"))
        {
            status = status.child(button("retry", "重试", cx, |s, _, cx| s.explore(cx)));
        }
        panel = panel
            .child(
                options
                    .child(button(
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
                    ))
                    .child(if self.cloud {
                        "云盘优先"
                    } else {
                        "本地优先"
                    }),
            )
            .child(
                div()
                    .text_color(rgb(0x999eaa))
                    .child(self.cg.translated.clone()),
            )
            .child(status);
        if self.cg.searching || self.cg.items.is_empty() {
            return panel.child(ui::inset().items_center().child(icon("search")).child(
                if self.cg.searching {
                    "正在检索精选站点…"
                } else {
                    "没有结果，试试其他关键词或放宽分辨率限制"
                },
            ));
        }
        panel.child(
            uniform_list(
                "results",
                self.cg.items.len().div_ceil(3),
                cx.processor(|s, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|r| {
                            let mut line = bar().gap_2().h(px(220.));
                            for i in row(r, 3, s.cg.items.len()) {
                                let item = &s.cg.items[i];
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
                                        .w(relative(1. / 3.))
                                        .min_w_0()
                                        .overflow_hidden()
                                        .p_1()
                                        .bg(rgb(0x222229))
                                        .child(s.thumbnail(item.preview.clone(), false, cx))
                                        .child(div().px_1().truncate().child(clip.title.clone()))
                                        .child(
                                            bar()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .truncate()
                                                        .px_1()
                                                        .text_xs()
                                                        .text_color(rgb(0x9ca3b4))
                                                        .child(clip.source_site.clone()),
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
        24
    );
}

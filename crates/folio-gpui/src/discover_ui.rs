use super::*;
use folio_core::{
    clip::{Clip, Pending, download},
    discover::{self, Item},
    models::DriveConfig,
    upload::{self, Transport, Uploader},
};
use reqwest::{Client, RequestBuilder, Response};
use std::path::Path;

#[derive(Default)]
pub struct Explore {
    pub open: bool,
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
fn run<T>(f: impl std::future::Future<Output = Result<T, String>>) -> Result<T, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?
        .block_on(f)
}
struct Drive {
    token: String,
    parent: String,
}
impl Transport for Drive {
    async fn send(&mut self, r: RequestBuilder) -> Result<Response, String> {
        r.bearer_auth(&self.token)
            .send()
            .await
            .map_err(|_| "Drive 连接失败".into())
    }
}
impl Uploader for Drive {
    async fn upload(&mut self, data: &[u8], name: &str, _: &str) -> Result<String, String> {
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| e.to_string())?;
        upload::upload_bytes(
            &http,
            "https://www.googleapis.com/upload/drive/v3/files",
            data,
            name,
            &self.parent.clone(),
            self,
        )
        .await
    }
}
fn drive(cloud: bool, cfg: DriveConfig, parent: Option<String>) -> Result<Drive, String> {
    let token = cfg.access_token.unwrap_or_default();
    let parent = parent.unwrap_or_default();
    if cloud && (!cfg.enabled || token.trim().is_empty() || parent.trim().is_empty()) {
        return Err("云盘优先已开启，请先连接 Drive 并同步目标文件夹。未写入本地".into());
    }
    Ok(Drive { token, parent })
}
fn protect(root: &Path) -> Result<bool, String> {
    let cfg = backend::config()?;
    if cfg["vault_root"].as_str().map(Path::new) != Some(root) {
        return Err("库路径已变更，已停止收录".into());
    }
    match cfg.get("cloudFirstIngest") {
        None => Ok(false),
        Some(v) => v.as_bool().ok_or("云盘配置异常，拒绝写盘".into()),
    }
}
fn ingest(root: &Path, clip: Clip) -> Result<(), String> {
    let db = VaultDb::open(&root.join(".folio/folio.db"))?;
    if clip.existing(&db)?.is_some() {
        return Ok(());
    }
    let cloud = protect(root)?;
    let folder = clip.folder(&db)?;
    let cfg = db.get_drive_config()?;
    let parent = if folder.is_empty() {
        cfg.root_folder_id.clone()
    } else {
        db.get_folder_by_id(&clip.folder_id)?
            .and_then(|f| f.drive_folder_id)
    };
    let mut client = drive(cloud, cfg, parent)?;
    let pending = run(async {
        let bytes = download(&clip.image_url).await?;
        Pending::prepare(clip, bytes, folder, cloud, &mut client).await
    })?;
    if protect(root)? && !cloud {
        return Err("云盘优先设置已变化，已停止本地写入".into());
    }
    pending.save(root, &db)?;
    Ok(())
}
impl Studio {
    pub fn explore(&mut self, cx: &Context<Self>) {
        let q = self.value(cx);
        let min = self.cg.min.unwrap_or(1280);
        let online = !self.cg.offline;
        self.cg.epoch += 1;
        let epoch = self.cg.epoch;
        self.cg.translated = "检索中…".into();
        self.background(
            move || {
                run(discover::search_with_options(
                    q.clone(),
                    ["polyhaven", "ambientcg", "civitai", "sketchfab", "lexica"]
                        .map(String::from)
                        .to_vec(),
                    min,
                    online,
                ))
                .map(|r| (q, r))
            },
            move |s, (q, mut result), cx| {
                if s.cg.epoch != epoch {
                    return;
                }
                if let Some(db) = &s.db {
                    for item in &mut result.items {
                        item.saved = item.clip.existing(db).ok().flatten().is_some()
                    }
                }
                s.cg.translated = result.translated_query.unwrap_or(q);
                if result.items.is_empty() {
                    s.error(format!("没有结果  {:?}", result.status));
                }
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
        self.background(
            move || Ok(ingest(&root, clip)),
            move |s, res, _| {
                s.cg.pending.remove(&url);
                match res {
                    Ok(()) => {
                        for item in &mut s.cg.items {
                            if item.clip.image_url == url {
                                item.saved = true
                            }
                        }
                        s.send(Command::Scan)
                    }
                    Err(e) => s.error(e),
                }
            },
        );
    }
    fn thumbnail(&mut self, url: String) -> Div {
        let panel = div().w_full().h(px(155.)).bg(rgb(0x18181c));
        if let Some(pic) = self.cg.thumbnails.get(&url) {
            return match pic {
                Some(pic) => {
                    panel.child(img(pic.clone()).size_full().object_fit(ObjectFit::Contain))
                }
                None => panel.child("预览不可用"),
            };
        }
        if self.cg.loading.len() < 5 && self.cg.loading.insert(url.clone()) {
            let src = url.clone();
            let epoch = self.cg.epoch;
            self.background(
                move || {
                    let decoded = (|| {
                        let bytes = run(folio_core::clip::preview_bytes(&src)).ok()?;
                        let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
                            .with_guessed_format()
                            .ok()?;
                        let mut limits = image::Limits::default();
                        limits.max_alloc = Some(96 << 20);
                        reader.limits(limits);
                        let mut pixels = reader.decode().ok()?.thumbnail(400, 310).into_rgba8();
                        for p in pixels.pixels_mut() {
                            p.0.swap(0, 2)
                        }
                        Some(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
                    })();
                    Ok(decoded)
                },
                move |s, pic, _| {
                    s.cg.loading.remove(&url);
                    if s.cg.epoch == epoch {
                        s.cg.thumbnails.insert(url, pic);
                    }
                },
            );
        }
        panel
    }
    pub fn discover_view(&self, cx: &Context<Self>) -> Div {
        let mut panel = stack().flex_1().min_w_0().p_3().gap_2().child(
            bar()
                .child(div().flex_1().child(Input::new(&self.field)))
                .child(button("go", "探索", cx, |s, _, cx| s.explore(cx)))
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
            let mut sites = bar().flex_wrap();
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
        panel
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
            .child(
                uniform_list(
                    "results",
                    self.cg.items.len().div_ceil(3),
                    cx.processor(|s, range: std::ops::Range<usize>, _, cx| {
                        range
                            .map(|r| {
                                let mut line = bar().h(px(215.));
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
                                            .w(relative(1. / 3.))
                                            .p_1()
                                            .bg(rgb(0x222229))
                                            .child(s.thumbnail(item.preview.clone()))
                                            .child(div().truncate().child(clip.title.clone()))
                                            .child(
                                                bar()
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .truncate()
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
                .flex_1(),
            )
    }
}
#[core::prelude::v1::test]
fn cloud_guard() {
    assert!(drive(true, DriveConfig::default(), None).is_err());
    assert!(drive(false, DriveConfig::default(), None).is_ok());
    assert_eq!(
        discover::curated_sites()
            .iter()
            .map(|g| g.1.len())
            .sum::<usize>(),
        24
    );
}

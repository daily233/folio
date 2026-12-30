//! A single writer for account changes, Drive HTTP calls and clip commits.
//! Downloads may overlap, but can never race logout or a token refresh at commit.
use super::*;
use folio_core::{
    clip::{Clip, Pending},
    drive::{self, DriveClient, MemoryDrive, Mirror},
    models::DriveConfig,
};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use tokio::sync::{Semaphore, oneshot};

pub enum Job {
    Credentials(String, String),
    Login(String, String, String),
    Logout,
    Option(usize),
    Root(String),
    Pull,
    SyncNow,
    Sync(Mirror),
    Clip(Clip, Vec<u8>, bool, oneshot::Sender<Result<Value, String>>),
}
#[derive(Clone)]
pub struct Queue {
    tx: Sender<(PathBuf, Job)>,
    downloads: Arc<Semaphore>,
}
pub struct Panel {
    pub queue: Queue,
    pub synced: bool,
    pub port: Option<u16>,
    pub started: bool,
    pub advanced: bool,
    pub name: Entity<InputState>,
    pub id: Entity<InputState>,
    pub secret: Entity<InputState>,
    pub login_error: Option<String>,
    pub busy: bool,
    pub transfer: Option<&'static str>,
}
fn path(root: &Path) -> PathBuf {
    root.join(".folio/folio.db")
}
fn active() -> Result<PathBuf, String> {
    backend::config()?["vault_root"]
        .as_str()
        .map(PathBuf::from)
        .ok_or("尚未选择资产库".into())
}
fn policy(root: &Path) -> Result<bool, String> {
    let v = backend::config()?;
    if v["vault_root"].as_str().map(Path::new) != Some(root) {
        return Err("资产库已变更，停止收录".into());
    }
    ingest_policy(&v)
}
fn ingest_policy(v: &Value) -> Result<bool, String> {
    match v.get("cloudFirstIngest") {
        None => Ok(false),
        Some(v) => v.as_bool().ok_or("云盘配置异常，拒绝写盘".into()),
    }
}
fn show_ingest_warning(connected: bool, enabled: bool) -> bool {
    !connected && enabled
}
#[core::prelude::v1::test]
fn offline_ingest_policy() {
    assert!(!ingest_policy(&json!({})).unwrap());
    assert!(show_ingest_warning(
        false,
        ingest_policy(&json!({"cloudFirstIngest":true})).unwrap()
    ));
    assert!(!show_ingest_warning(true, true));
    assert!(!show_ingest_warning(false, false));
}
pub fn available(cloud: bool, cfg: &DriveConfig) -> Result<(), String> {
    if cloud
        && (!cfg.enabled
            || cfg.access_token.as_deref().unwrap_or("").is_empty()
                && cfg.refresh_token.as_deref().unwrap_or("").is_empty())
    {
        Err("云盘优先已开启，请先登录并启用 Google Drive。未写入本地".into())
    } else {
        Ok(())
    }
}
async fn commit(root: &Path, clip: Clip, bytes: Vec<u8>, required: bool) -> Result<Value, String> {
    let file = path(root);
    let db = VaultDb::open(&file)?;
    if let Some(id) = clip.existing(&db)? {
        return Ok(json!({"assetId":id,"duplicate":true}));
    }
    let cloud = policy(root)? || required;
    let mut cfg = db.get_drive_config()?;
    available(cloud, &cfg)?;
    let folder = clip.folder(&db)?;
    let client = DriveClient::new(&file)?;
    let pending = Pending::prepare(
        root,
        clip,
        bytes,
        folder,
        cloud,
        &mut MemoryDrive(&client, &mut cfg),
    )
    .await?;
    if cloud {
        db.save_drive_config(&cfg)?;
    }
    if policy(root)? && !cloud {
        return Err("已切换云盘优先，未写入本地".into());
    }
    let (id, duplicate) = pending.save(root, &db)?;
    Ok(json!({"assetId":id,"duplicate":duplicate}))
}
fn normalized(root: String) -> String {
    let name = root.trim();
    if name.is_empty() {
        "FolioVault".into()
    } else {
        name.into()
    }
}
async fn execute(root: &Path, job: Job) -> Result<(), String> {
    let file = path(root);
    let db = VaultDb::open(&file)?;
    let mut cfg = db.get_drive_config()?;
    match job {
        Job::Credentials(id, secret) => {
            if cfg.access_token.is_some() {
                return Err("请退出账号后再修改凭据".into());
            }
            cfg.client_id = id.trim().into();
            cfg.client_secret = secret.trim().into();
            db.save_drive_config(&cfg)?;
        }
        Job::Login(id, secret, name) => {
            cfg.client_id = id.trim().into();
            cfg.client_secret = secret.trim().into();
            cfg.root_folder_name = normalized(name);
            let auth = drive::Authorization::new(&cfg)?;
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .map_err(|e| e.to_string())?;
            let redirect = format!(
                "http://{}/callback",
                listener.local_addr().map_err(|e| e.to_string())?
            );
            open::that_detached(auth.url(&redirect)).map_err(|e| e.to_string())?;
            drive::complete_oauth(
                &file,
                DriveClient::new(&file)?,
                cfg,
                &auth,
                listener,
                redirect,
            )
            .await?;
        }
        Job::Logout => drive::logout(&db)?,
        Job::Root(name) => {
            let name = normalized(name);
            if let Some(id) = cfg.root_folder_id.clone() {
                available(true, &cfg)?;
                DriveClient::new(&file)?
                    .rename_file(&mut cfg, &id, &name)
                    .await?;
            }
            cfg.root_folder_name = name;
            db.save_drive_config(&cfg)?;
        }
        Job::Option(n) => {
            match n {
                0 => cfg.enabled ^= true,
                1 => cfg.sync_deletions ^= true,
                _ => {
                    cfg.delete_mode = if cfg.delete_mode == "trash" {
                        "permanent"
                    } else {
                        "trash"
                    }
                    .into()
                }
            }
            db.save_drive_config(&cfg)?;
        }
        Job::Pull => {
            available(true, &cfg)?;
            drive::pull_missing(root).await?;
        }
        Job::Sync(job) => drive::mirror(root, job).await?,
        Job::SyncNow => drive::mirror(root, Mirror::default()).await?,
        Job::Clip(..) => unreachable!(),
    }
    Ok(())
}
impl Queue {
    pub fn import_generated(
        &self,
        root: PathBuf,
        id: &str,
        prompt: &str,
        bytes: Vec<u8>,
        original: Option<Clip>,
    ) -> Result<Asset, String> {
        let clip = original.unwrap_or_else(|| Clip {
            image_url: format!("folio:generated/{id}"),
            prompt: prompt.into(),
            source_site: "Folio".into(),
            ..Default::default()
        });
        let (tx, rx) = oneshot::channel();
        self.send(root.clone(), Job::Clip(clip, bytes, policy(&root)?, tx))?;
        let response = rx.blocking_recv().map_err(|_| "收录服务已停止")??;
        VaultDb::open(&path(&root))?
            .get_asset(response["assetId"].as_str().ok_or("入库失败")?)?
            .ok_or("无法读取生成素材".into())
    }

    pub fn send(&self, root: PathBuf, job: Job) -> Result<(), String> {
        self.tx
            .send((root, job))
            .map_err(|_| "Drive 工作线程已停止".into())
    }
    async fn collect(
        &self,
        ui: Sender<Completion>,
        root: PathBuf,
        mut clip: Clip,
    ) -> Result<Value, String> {
        if clip.target != folio_core::clip::Target::ActiveBoard {
            return self.ingest(root, clip).await;
        }
        let (tx, rx) = oneshot::channel();
        let vault = root.clone();
        ui.send(Box::new(move |s, _| {
            let _ = tx.send(if s.library.root == vault {
                Ok(s.board.active.as_ref().map(|b| b.id.clone()))
            } else {
                Err("素材库已切换，请重试")
            });
        }))
        .map_err(|_| "窗口已关闭")?;
        let Some(id) = rx.await.map_err(|_| "窗口已关闭")?? else {
            clip.target = folio_core::clip::Target::Library;
            return self.ingest(root, clip).await;
        };
        let _permit = self
            .downloads
            .try_acquire()
            .map_err(|_| "正在收录，请稍后再试")?;
        let bytes = clip.bytes().await?;
        let vault = root.clone();
        let item = tokio::task::spawn_blocking(move || {
            let dir = media::cache_child("board-external").ok_or("画布缓存目录不可用")?;
            board::external::stage_clip(&dir, &vault, clip, &bytes)
                .map_err(|e| format!("剪藏暂存失败：{e}"))
        })
        .await
        .map_err(|e| e.to_string())??;
        let (tx, rx) = oneshot::channel();
        ui.send(Box::new(move |s, cx| {
            s.apply_when_idle(
                Box::new(move |s, cx| {
                    let result = if s.library.root == root {
                        s.receive_clip(&id, item)
                    } else {
                        Err("素材库已切换，请重试".into())
                    };
                    let _ = tx.send(result);
                    cx.notify();
                }),
                cx,
            )
        }))
        .map_err(|_| "窗口已关闭")?;
        rx.await.map_err(|_| "画布已切换，请重试")?
    }
    pub async fn ingest(&self, root: PathBuf, clip: Clip) -> Result<Value, String> {
        let _permit = self
            .downloads
            .try_acquire()
            .map_err(|_| "正在收录，请稍后再试")?;
        let cloud = policy(&root)?;
        {
            let db = VaultDb::open(&path(&root))?;
            if let Some(id) = clip.existing(&db)? {
                return Ok(json!({"assetId":id,"duplicate":true}));
            }
            clip.folder(&db)?;
            available(cloud, &db.get_drive_config()?)?;
        }
        let mut clip = clip;
        let bytes = clip.bytes().await?;
        let (tx, rx) = oneshot::channel();
        self.send(root, Job::Clip(clip, bytes, cloud, tx))?;
        rx.await.map_err(|_| "收录服务已停止")?
    }
    fn start(done: Sender<Completion>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            else {
                return;
            };
            for (root, job) in rx {
                let root: PathBuf = root;
                let pull = matches!(job, Job::Pull);
                let manual = matches!(job, Job::SyncNow);
                let saving = matches!(job, Job::Credentials(..));
                let login = matches!(job, Job::Login(..));
                let mut clipped = false;
                let mut follow = false;
                let result = if let Job::Clip(clip, bytes, required, reply) = job {
                    let result = rt.block_on(commit(&root, clip, bytes, required));
                    clipped = result.as_ref().is_ok_and(|v| v["duplicate"] == false);
                    follow = clipped && !required && policy(&root) == Ok(false);
                    let status = result.as_ref().map(|_| ()).map_err(Clone::clone);
                    let _ = reply.send(result);
                    status
                } else {
                    rt.block_on(execute(&root, job))
                };
                if let Err(e) = &result {
                    if let Ok(db) = VaultDb::open(&path(&root)) {
                        let _ = db.append_sync_log("drive", e, "error");
                    }
                }
                let _ = done.send(Box::new(move |s, _| {
                    if s.library.root != root {
                        return;
                    }
                    if pull || manual {
                        s.services.transfer = None;
                    }
                    if login {
                        s.services.busy = false;
                        s.services.login_error = result
                            .as_ref()
                            .err()
                            .map(|e| format!("Google 登录失败，请检查网络和 OAuth 凭据。{e}"));
                    }
                    if let Err(e) = result {
                        s.error(e);
                        return;
                    }
                    if saving {
                        s.toast = Some(("凭据已保存", std::time::Instant::now()));
                    }
                    if manual {
                        s.toast = Some(("同步完成", std::time::Instant::now()));
                    }
                    if pull {
                        s.toast = Some(("已拉取云端新增文件", std::time::Instant::now()));
                    }
                    if clipped {
                        s.toast = Some(("已收录网络素材", std::time::Instant::now()));
                    }
                    if follow
                        && s.db
                            .as_ref()
                            .and_then(|db| db.get_drive_config().ok())
                            .is_some_and(|c| c.enabled)
                    {
                        s.drive(Job::Sync(Mirror::default()));
                    }
                    let _ = s.tx.send(Command::Refresh);
                }));
            }
        });
        Self {
            tx,
            downloads: Arc::new(Semaphore::new(4)),
        }
    }
}
impl Panel {
    pub fn new(done: Sender<Completion>, w: &mut Window, cx: &mut Context<Studio>) -> Self {
        Self {
            queue: Queue::start(done),
            advanced: false,
            started: false,
            login_error: None,
            busy: false,
            transfer: None,
            synced: false,
            port: None,
            name: cx.new(|cx| InputState::new(w, cx).placeholder("云端根目录名")),
            id: cx.new(|cx| InputState::new(w, cx).placeholder("Client ID（留空使用内置凭据）")),
            secret: cx.new(|cx| {
                InputState::new(w, cx)
                    .masked(true)
                    .placeholder("Client Secret")
            }),
        }
    }
}
impl Studio {
    pub fn drive(&mut self, job: Job) {
        let transfer = match job {
            Job::Pull => Some("正在拉取…"),
            Job::SyncNow => Some("正在同步…"),
            _ => None,
        };
        if transfer.is_some() && self.services.transfer.is_some() {
            return;
        }
        if transfer.is_some() {
            self.services.transfer = transfer;
        }
        if let Err(e) = self.services.queue.send(self.library.root.clone(), job) {
            self.services.transfer = None;
            self.services.busy = false;
            self.error(e)
        }
    }
    pub fn serve(&mut self) {
        if self.services.started {
            return;
        }
        let queue = self.services.queue.clone();
        let done = self.done.clone();
        self.services.started = true;
        std::thread::spawn(move || {
            let run = || -> Result<(), String> {
                let token = backend::config()?["clipperToken"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("缺少剪藏令牌")?
                    .to_owned();
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| e.to_string())?;
                rt.block_on(async {
                    use tokio::net::TcpListener;
                    let socket = match TcpListener::bind(("127.0.0.1",41595)).await {
                        Ok(socket) => socket,
                        Err(e) if e.kind()==std::io::ErrorKind::AddrInUse => {
                            TcpListener::bind(("127.0.0.1",0)).await.map_err(|e|e.to_string())?
                        }
                        Err(e) => return Err(e.to_string()),
                    };
                    let port=socket.local_addr().map_err(|e|e.to_string())?.port();
                    let sync=clipper_dir().and_then(|dir|sync_extension(&dir,port,&token));
                    let synced=matches!(sync,Ok(true));
                    let ui=done.clone();
                    let routes=folio_core::clipper_server::router(
                        token,
                        move || {
                            let root=active()?;
                            let db=VaultDb::open(&path(&root))?;
                            Ok(json!({
                                "autoUpdateDir":clipper_dir().is_ok_and(|dir|dir.join("manifest.json").is_file()),
                                "version":env!("CARGO_PKG_VERSION"),
                                "library":root.file_name().unwrap_or_default().to_string_lossy(),
                                "folders":db.list_folder_tree()?,
                                "cloudFirstIngest":policy(&root)?
                            }))
                        },
                        move|clip|{
                            let q=queue.clone();
                            let ui=ui.clone(); async move { q.collect(ui,active()?,clip).await }
                        }
                    );
                    let _ = done.send(Box::new(move |s, _| {
                        s.services.port = Some(port);
                        s.services.synced = synced;
                        if let Err(e) = sync {
                            s.error(e)
                        }
                    }));
                    axum::serve(socket,routes).await.map_err(|e|e.to_string())
                })
            };
            if let Err(e) = run() {
                let _ = done.send(Box::new(move |s, _| {
                    s.services.synced = false;
                    s.services.port = None;
                    s.services.started = false;
                    s.error(e)
                }));
            }
        });
    }
    pub fn settings_tab(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.keys.recording = None;
        if self.settings != Some(i) {
            self.ai.close();
        }
        self.bars.settings = Default::default();
        self.settings = Some(i);
        if i == 0 {
            self.cache_action(folio_core::thumbnails::Action::Inspect)
        }
        if i == 2 {
            if let Some(c) = self.db.as_ref().and_then(|db| db.get_drive_config().ok()) {
                for (field, v) in [
                    (&self.services.name, c.root_folder_name),
                    (&self.services.id, c.client_id),
                    (&self.services.secret, c.client_secret),
                ] {
                    field.update(cx, |i, cx| i.set_value(v, w, cx));
                }
            }
        }
    }
    pub fn google(&self, cx: &Context<Self>) -> Div {
        let Some(db) = self.db.as_ref() else {
            return ui::inset().child(ui::heading("正在打开资产库"));
        };
        let Ok(cfg) = db.get_drive_config() else {
            return ui::inset().child(ui::heading("读取 Drive 配置失败"));
        };
        let connected = cfg.access_token.is_some();
        let account = ui::inset()
            .child(ui::heading("Google Drive"))
            .child(badge(
                connected,
                cfg.account_email
                    .as_deref()
                    .map(mask_email)
                    .unwrap_or_else(|| "尚未连接".into()),
            ))
            .child(
                bar()
                    .child(ui::primary(button(
                        "google",
                        if self.services.busy {
                            "等待浏览器授权…"
                        } else if cfg.access_token.is_some() {
                            "切换 Google 账号"
                        } else {
                            "使用 Google 账号登录"
                        },
                        cx,
                        |s, _, cx| {
                            if s.services.busy {
                                return;
                            }
                            let value = |i: &Entity<InputState>| i.read(cx).value().to_string();
                            s.services.login_error = None;
                            s.services.busy = true;
                            s.drive(Job::Login(
                                value(&s.services.id),
                                value(&s.services.secret),
                                value(&s.services.name),
                            ));
                        },
                    )))
                    .when(connected, |b| {
                        b.child(
                            button("logout", "退出登录", cx, |s, _, _| s.drive(Job::Logout))
                                .text_color(rgb(0xfb7185)),
                        )
                    }),
            );
        let safety = ui::inset().child(ui::toggle(
            "cloud",
            "公司防锁安全入库（先传云盘再写本地）",
            "仅用于网络收录，云盘上传失败时取消入库。",
            self.cloud,
            cx,
            |s, _, _| s.send(Command::Cloud(!s.cloud)),
        ));
        let safety = safety.when(show_ingest_warning(connected, self.cloud), |d| {
            d.child(
                div()
                    .text_color(rgb(0xfda4af))
                    .child("未登录会拦截网络收录。请在此关闭开关或先登录 Google Drive。"),
            )
        });
        let mut sync = ui::inset().child(ui::heading("镜像同步")).child(
            bar()
                .child(div().flex_1().child(Input::new(&self.services.name)))
                .child(
                    button("save-root", "保存根目录名", cx, |s, _, cx| {
                        s.drive(Job::Root(s.services.name.read(cx).value().to_string()))
                    })
                    .bg(rgb(0x282830)),
                ),
        );
        for (i, (title, hint, on)) in [
            ("启用同步", "同步本地文件及文件夹结构", cfg.enabled),
            ("同步删除", "本地删除时同步移除云端副本", cfg.sync_deletions),
            (
                "云端回收站",
                "关闭后将永久删除云端文件",
                cfg.delete_mode == "trash",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            sync = sync.child(ui::toggle(
                ("drive", i),
                title,
                hint,
                on,
                cx,
                move |s, _, _| s.drive(Job::Option(i)),
            ));
        }
        sync = sync.child(
            bar()
                .child(ui::primary(button(
                    "sync",
                    "立即同步",
                    cx,
                    |s, _, _| s.drive(Job::SyncNow),
                )))
                .child(
                    button("pull", "拉取新增文件", cx, |s, _, _| {
                        s.drive(Job::Pull)
                    })
                    .bg(rgb(0x30303a)),
                )
                .child(ui::heading(
                    self.services.transfer.unwrap_or("保留本地同名文件"),
                )),
        );
        let mut advanced = ui::inset().child(
            button("custom", "", cx, |s, _, _| s.services.advanced ^= true)
                .child(icon(if self.services.advanced {
                    "down"
                } else {
                    "right"
                }))
                .child("高级 · 自定义 OAuth 凭据"),
        );
        if self.services.advanced {
            advanced = advanced
                .child(Input::new(&self.services.id))
                .child(Input::new(&self.services.secret))
                .child(ui::primary(button(
                    "save-auth",
                    "保存凭据",
                    cx,
                    |s, _, cx| {
                        s.drive(Job::Credentials(
                            s.services.id.read(cx).value().to_string(),
                            s.services.secret.read(cx).value().to_string(),
                        ))
                    },
                )));
        }
        let mut page = stack()
            .flex_shrink_0()
            .gap_3()
            .child(safety)
            .child(account)
            .when_some(self.services.login_error.clone(), |d, e| {
                d.child(div().text_color(rgb(0xfb7185)).child(e))
            })
            .when(connected, |d| d.child(sync))
            .when(!connected, |d| d.child(advanced));
        let logs = db.list_sync_logs().unwrap_or_default();
        if connected && !logs.is_empty() {
            let mut log_card = ui::inset().child(ui::heading("同步动态"));
            for log in logs.into_iter().take(10) {
                log_card = log_card.child(
                    div()
                        .text_xs()
                        .child(format!("{}  {}  {}", log.timestamp, log.status, log.detail)),
                );
            }
            page = page.child(log_card);
        }
        page
    }
    pub fn clipper(&self, cx: &Context<Self>) -> Div {
        let port = self.services.port;
        let service = ui::inset()
            .child(ui::heading("本地剪藏服务"))
            .child(
                bar()
                    .child(badge(
                        port.is_some(),
                        port.map_or("未启动".into(), |p| format!("运行中 :{p}")),
                    ))
                    .child(div().flex_1())
                    .child(
                        button("token", "复制 Token", cx, |s, _, cx| match token() {
                            Ok(t) => {
                                cx.write_to_clipboard(ClipboardItem::new_string(t));
                                s.toast = Some(("已复制 Token", std::time::Instant::now()));
                            }
                            Err(e) => s.error(e),
                        })
                        .bg(rgb(0x292932)),
                    ),
            )
            .child(ui::heading(if self.cloud {
                "安全入库已开启 · 先传云盘再写本地"
            } else {
                "本地优先 · 可在谷歌硬盘页开启安全入库"
            }));
        let mut guide = ui::inset()
            .child(ui::heading("Chrome  /  Edge"))
            .child(
                div()
                    .text_color(rgb(0x7dd3fc))
                    .child(if self.services.synced {
                        format!("已开启自动同步 · v{}", env!("CARGO_PKG_VERSION"))
                    } else {
                        "释放到固定目录后开启自动同步".into()
                    }),
            )
            .child("从固定目录加载一次，今后升级自动同步并重载（最长约 30 分钟）。")
            .child(
                bar()
                    .child(ui::primary(button(
                        "extract",
                        "一键释放插件并复制路径",
                        cx,
                        |s, _, cx| {
                            let result = (|| -> anyhow::Result<PathBuf> {
                                let path = clipper_dir()?;
                                extract(
                                    &path,
                                    s.services
                                        .port
                                        .ok_or_else(|| anyhow::anyhow!("剪藏服务未启动"))?,
                                    &token().map_err(anyhow::Error::msg)?,
                                )?;
                                Ok(path)
                            })();
                            match result {
                                Ok(path) => {
                                    s.services.synced = true;
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        path.display().to_string(),
                                    ));
                                    s.toast =
                                        Some(("已配置插件并复制路径", std::time::Instant::now()));
                                }
                                Err(e) => s.error(e),
                            }
                        },
                    )))
                    .child(button("show-ext", "打开目录", cx, |s, _, _| {
                        if let Err(e) = clipper_dir().and_then(|p| Ok(open::that_detached(p)?)) {
                            s.error(e)
                        }
                    })),
            )
            .child(ui::heading(
                "目录含本机访问令牌，请勿分享。旧版首次升级或连接配置变更后，请手动重载一次。",
            ));
        for (n, text) in [
            "在地址栏输入 edge://extensions 或 chrome://extensions",
            "开启右上角的「开发者模式」",
            "选择「加载已解压的扩展程序」，粘贴路径并确认",
        ]
        .into_iter()
        .enumerate()
        {
            guide = guide.child(
                bar()
                    .gap_3()
                    .child(
                        bar()
                            .size(px(24.))
                            .rounded_full()
                            .justify_center()
                            .bg(rgb(0x253946))
                            .text_color(rgb(0x7dd3fc))
                            .child((n + 1).to_string()),
                    )
                    .child(text),
            );
        }
        stack().flex_shrink_0().gap_3().child(service).child(guide)
    }
}
fn badge(active: bool, label: String) -> Div {
    bar()
        .gap_2()
        .rounded_full()
        .bg(rgb(0x25252e))
        .px_3()
        .py_1()
        .child(
            div()
                .size(px(7.))
                .rounded_full()
                .bg(rgb(if active { 0x34d399 } else { 0x757684 })),
        )
        .child(div().truncate().child(label))
}
fn token() -> Result<String, String> {
    backend::config()?["clipperToken"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "缺少剪藏令牌".into())
}
fn clipper_dir() -> anyhow::Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .ok_or_else(|| anyhow::anyhow!("未找到应用数据目录"))?
        .join("Folio/Folio-Clipper"))
}
fn sync_extension(dir: &Path, port: u16, token: &str) -> anyhow::Result<bool> {
    let manifest = dir.join("manifest.json");
    if !manifest.try_exists()? {
        return Ok(false);
    }
    let current = std::fs::read(manifest)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let configured = |name: &str| {
        std::fs::read_to_string(dir.join(name))
            .ok()
            .and_then(|js| {
                let line = js
                    .lines()
                    .find_map(|l| l.trim().strip_prefix("const config = "))?;
                serde_json::from_str::<Value>(line.strip_suffix(';')?).ok()
            })
            .is_some_and(|c| c["port"] == port && c["token"] == token)
    };
    if !current.is_some_and(|m| m["version"] == env!("CARGO_PKG_VERSION"))
        || !configured("background.js")
        || !configured("popup.js")
    {
        extract(dir, port, token)?;
    }
    Ok(true)
}

#[core::prelude::v1::test]
fn automatic_extension_sync() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    assert!(!sync_extension(dir, 41595, "one").unwrap());
    extract(dir, 41595, "one").unwrap();
    let script = || std::fs::read_to_string(dir.join("background.js")).unwrap();
    let old = script();
    assert!(sync_extension(dir, 41595, "one").unwrap());
    assert_eq!(script(), old);
    std::fs::write(dir.join("manifest.json"), r#"{"version":"0.4.2"}"#).unwrap();
    sync_extension(dir, 41595, "one").unwrap();
    assert_ne!(script(), old);
    sync_extension(dir, 41596, "one").unwrap();
    assert!(script().contains("port: 41596"));
    sync_extension(dir, 41596, "two").unwrap();
    assert!(script().contains("token: \"two\""));
}
fn extract(dir: &Path, port: u16, token: &str) -> anyhow::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let put = |name: &str, bytes: &[u8]| -> anyhow::Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(bytes)?;
        tmp.persist(dir.join(name))?;
        Ok(())
    };
    macro_rules! asset {
        ($name:literal) => {
            include_bytes!(concat!("../../../extensions/folio-clipper/", $name))
        };
    }
    put("icon.png", asset!("icon.png"))?;
    put("content.js", asset!("content.js"))?;
    put("popup.html", asset!("popup.html"))?;
    // Existing unpacked installs retain chrome.storage.local across reloads.
    // Provision once per extraction, preserving later manual edits and folder preferences.
    let revision = uuid::Uuid::new_v4();
    for (name, data) in [
        ("background.js", asset!("background.js").as_slice()),
        ("popup.js", asset!("popup.js").as_slice()),
    ] {
        let source = std::str::from_utf8(data)?;
        anyhow::ensure!(
            source.contains("port: 41595") && source.contains(r#"token: """#),
            "插件配置模板不匹配"
        );
        let configured = source
            .replacen("port: 41595", &format!("port: {port}"), 1)
            .replacen(
                r#"token: """#,
                &format!("token: {}", serde_json::to_string(token)?),
                1,
            );
        let config = json!({"folioRevision":revision.to_string(),"port":port,"token":token});
        let bootstrap = format!(
            r#"const folioProvision = async () => {{
  const config = {config};
  const saved = await chrome.storage.local.get("folioRevision");
  if (saved.folioRevision !== config.folioRevision) await chrome.storage.local.set(config);
}};
"#
        );
        let marker = if name == "popup.js" {
            "async function load() {"
        } else {
            "async function call(clip) {"
        };
        anyhow::ensure!(configured.contains(marker), "插件初始化模板不匹配");
        let script = bootstrap
            + &configured.replacen(marker, &format!("{marker}\n  await folioProvision();"), 1);
        put(name, script.as_bytes())?;
    }
    let mut manifest: Value = serde_json::from_slice(asset!("manifest.json"))?;
    manifest["version"] = json!(env!("CARGO_PKG_VERSION"));
    put("manifest.json", &serde_json::to_vec_pretty(&manifest)?)
}
#[core::prelude::v1::test]
fn embedded_extension() {
    let dir = tempfile::tempdir().unwrap();
    extract(dir.path(), 43123, "secret-test").unwrap();
    extract(dir.path(), 43124, "updated-test").unwrap();
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 6);
    let content = std::fs::read_to_string(dir.path().join("content.js")).unwrap();
    assert!(content.contains("imageBase64") && content.contains("midlibrary.io"));
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("manifest.json")).unwrap()).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        manifest["commands"]["capture-video-frame"]["suggested_key"]["default"],
        "Alt+Shift+F"
    );
    for name in ["popup.js", "background.js"] {
        let js = std::fs::read_to_string(dir.path().join(name)).unwrap();
        assert!(
            js.contains("port: 43124")
                && js.contains("updated-test")
                && js.contains("await folioProvision();")
                && !js.contains("secret-test")
        );
    }
    assert!(
        !std::fs::read_to_string(dir.path().join("content.js"))
            .unwrap()
            .contains("secret-test")
    );
}

fn mask_email(email: &str) -> String {
    let (user, domain) = email.trim().split_once('@').unwrap_or((email.trim(), ""));
    let mut out = format!(
        "{}****",
        user.chars()
            .take(if user.chars().count() <= 2 { 1 } else { 2 })
            .collect::<String>()
    );
    if let Some((host, tld)) = domain.rsplit_once('.')
        && !host.contains('@')
        && !tld.is_empty()
        && tld.len() <= 12
        && tld.chars().all(|c| c.is_ascii_alphabetic())
        && let Some(first) = host.chars().next()
    {
        out.push_str(&format!("@{first}***.{tld}"))
    }
    out
}
#[core::prelude::v1::test]
fn masked_accounts() {
    assert_eq!(mask_email("daily233@gmail.com"), "da****@g***.com");
    assert_eq!(mask_email("我@a.cn"), "我****@a***.cn");
    assert_eq!(mask_email("broken"), "br****");
    assert_eq!(mask_email(""), "****");
}

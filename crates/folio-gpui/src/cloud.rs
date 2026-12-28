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
    Login(String, String, String),
    Logout,
    Option(usize),
    Root(String),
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
    pub port: Option<u16>,
    pub started: bool,
    pub advanced: bool,
    pub name: Entity<InputState>,
    pub id: Entity<InputState>,
    pub secret: Entity<InputState>,
    pub busy: bool,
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
    match v.get("cloudFirstIngest") {
        None => Ok(false),
        Some(v) => v.as_bool().ok_or("云盘配置异常，拒绝写盘".into()),
    }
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
        Job::Sync(job) => drive::mirror(root, job).await?,
        Job::Clip(..) => unreachable!(),
    }
    Ok(())
}
impl Queue {
    pub fn send(&self, root: PathBuf, job: Job) -> Result<(), String> {
        self.tx
            .send((root, job))
            .map_err(|_| "Drive 工作线程已停止".into())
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
        let bytes = folio_core::clip::download(&clip.image_url).await?;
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
                    if login {
                        s.services.busy = false
                    }
                    if let Err(e) = result {
                        s.error(e);
                        return;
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
            busy: false,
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
        if let Err(e) = self.services.queue.send(self.library.root.clone(), job) {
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
            let run =
                || -> Result<(), String> {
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
                    let routes=folio_core::clipper_server::router(
                        token,
                        || {
                            let root=active()?;
                            let db=VaultDb::open(&path(&root))?;
                            Ok(json!({
                                "version":env!("CARGO_PKG_VERSION"),
                                "library":root.file_name().unwrap_or_default().to_string_lossy(),
                                "folders":db.list_folder_tree()?,
                                "cloudFirstIngest":policy(&root)?
                            }))
                        },
                        move|clip|{
                            let q=queue.clone();
                            async move { q.ingest(active()?,clip).await }
                        }
                    );
                    let _=done.send(Box::new(move|s,_|s.services.port=Some(port)));
                    axum::serve(socket,routes).await.map_err(|e|e.to_string())
                })
                };
            if let Err(e) = run() {
                let _ = done.send(Box::new(move |s, _| {
                    s.services.port = None;
                    s.services.started = false;
                    s.error(e)
                }));
            }
        });
    }
    pub fn settings_tab(&mut self, i: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.settings = Some(i);
        if i == 1 {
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
            return div().child("正在打开资产库");
        };
        let Ok(cfg) = db.get_drive_config() else {
            return div().child("读取 Drive 配置失败");
        };
        let mut page = stack()
            .gap_2()
            .flex_shrink_0()
            .child(
                cfg.account_email
                    .clone()
                    .unwrap_or_else(|| "尚未连接 Google Drive".into()),
            )
            .child(
                bar()
                    .child(
                        button(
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
                                s.services.busy = true;
                                s.drive(Job::Login(
                                    value(&s.services.id),
                                    value(&s.services.secret),
                                    value(&s.services.name),
                                ));
                            },
                        )
                        .text_color(rgb(0x38bdf8)),
                    )
                    .child(button("logout", "退出登录", cx, |s, _, _| {
                        s.drive(Job::Logout)
                    }))
                    .child(button("sync", "立即同步", cx, |s, _, _| {
                        s.drive(Job::Sync(Mirror::default()))
                    })),
            )
            .child(
                bar()
                    .child(div().flex_1().child(Input::new(&self.services.name)))
                    .child(button("save-root", "保存根目录名", cx, |s, _, cx| {
                        s.drive(Job::Root(s.services.name.read(cx).value().to_string()))
                    })),
            );
        let mut options = bar();
        for (i, label) in [
            if cfg.enabled {
                "同步已启用"
            } else {
                "同步已关闭"
            },
            if cfg.sync_deletions {
                "同步删除"
            } else {
                "仅本地删除"
            },
            if cfg.delete_mode == "trash" {
                "云端回收站"
            } else {
                "云端永久删除"
            },
        ]
        .into_iter()
        .enumerate()
        {
            options = options.child(button(("drive", i), label, cx, move |s, _, _| {
                s.drive(Job::Option(i))
            }));
        }
        page = page.child(options).child(button(
            "custom",
            "高级 · 自定义 OAuth 凭据",
            cx,
            |s, _, _| s.services.advanced ^= true,
        ));
        if self.services.advanced {
            page = page
                .child(Input::new(&self.services.id))
                .child(Input::new(&self.services.secret));
        }
        page = page.child("同步动态");
        for log in db.list_sync_logs().unwrap_or_default().into_iter().take(15) {
            page = page.child(
                div()
                    .text_xs()
                    .child(format!("{}  {}  {}", log.timestamp, log.status, log.detail)),
            );
        }
        page
    }
    pub fn clipper(&self, cx: &Context<Self>) -> Div {
        stack()
            .gap_3()
            .child(self.services.port.map_or_else(
                || "剪藏服务未启动".into(),
                |p| format!("运行中  ·  127.0.0.1:{p}"),
            ))
            .child(
                bar()
                    .child(button("token", "复制 Token", cx, |s, _, cx| {
                        if let Ok(v) = backend::config() {
                            if let Some(token) = v["clipperToken"].as_str() {
                                cx.write_to_clipboard(ClipboardItem::new_string(token.into()));
                                s.toast = Some(("已复制 Token", std::time::Instant::now()));
                            }
                        }
                    }))
                    .child(button("folder-ext", "打开扩展目录", cx, |s, _, _| {
                        let mut dir = std::env::current_exe().unwrap_or_default();
                        dir.pop();
                        for p in [
                            dir.join("extensions/folio-clipper"),
                            dir.join("folio-clipper"),
                            dir.join(format!(
                                "Folio-Clipper-Extension_{}/folio-clipper",
                                env!("CARGO_PKG_VERSION")
                            )),
                            PathBuf::from("extensions/folio-clipper"),
                        ] {
                            if p.join("manifest.json").is_file() {
                                if let Err(e) = open::that_detached(p) {
                                    s.error(e)
                                }
                                return;
                            }
                        }
                        s.error("请将剪藏扩展 ZIP 解压到程序旁的 folio-clipper 目录");
                    })),
            )
            .child(button(
                "cloud",
                format!(
                    "网络收录优先直传云盘（零落盘防加密）  {}",
                    if self.cloud { "开" } else { "关" }
                ),
                cx,
                |s, _, _| s.send(Command::Cloud(!s.cloud)),
            ))
    }
}

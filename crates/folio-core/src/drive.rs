use crate::models::DriveConfig;
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;
use std::path::Path;
use std::time::Duration;
use tokio::time::timeout;

const DRIVE_API_BASE: &str = "https://www.googleapis.com/drive/v3";
const DRIVE_UPLOAD_BASE: &str = "https://www.googleapis.com/upload/drive/v3";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: i64,
    refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DriveFileResp {
    id: String,
}

#[derive(Debug, Deserialize)]
struct DriveFileList {
    files: Vec<DriveFileResp>,
}

#[derive(Debug, Deserialize)]
struct DriveAboutUser {
    #[serde(rename = "emailAddress")]
    email_address: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DriveAbout {
    user: Option<DriveAboutUser>,
}

use crate::db::VaultDb;
use std::path::PathBuf;
pub trait TokenStore: Sync {
    fn persist(&self, previous: &str, cfg: &DriveConfig) -> Result<(), String>;
}
impl TokenStore for PathBuf {
    fn persist(&self, previous: &str, cfg: &DriveConfig) -> Result<(), String> {
        let db = VaultDb::open(self)?;
        persist_token(&db, previous, cfg)
    }
}
pub fn persist_token<C: crate::db::Cleanup>(
    db: &crate::db::Database<C>,
    previous: &str,
    cfg: &DriveConfig,
) -> Result<(), String> {
    db.batch(|| {
        let mut current = db.get_drive_config()?;
        if current.refresh_token.as_deref() != Some(previous) {
            return Err("授权已变更".into());
        }
        current.access_token = cfg.access_token.clone();
        current.refresh_token = cfg.refresh_token.clone();
        current.token_expires_at = cfg.token_expires_at;
        db.save_drive_config(&current)
    })
}
pub async fn complete_oauth(
    path: &Path,
    client: DriveClient<'_>,
    mut cfg: DriveConfig,
    auth: &Authorization,
    listener: tokio::net::TcpListener,
    redirect: String,
) -> Result<(), String> {
    auth.receive(listener, |code| async move {
        client
            .exchange_auth_code(&mut cfg, &code, &redirect, &auth.verifier)
            .await?;
        let db = VaultDb::open(path)?;
        let old = db.get_drive_config()?;
        let reset = old.root_folder_id != cfg.root_folder_id
            || (old.account_email.is_some() && old.account_email != cfg.account_email);
        let email = cfg.account_email.clone().ok_or("缺少账号")?;
        db.commit_drive_config(&cfg, reset, || {
            db.append_sync_log("oauth", &format!("已连接 {email}"), "ok")
        })?;
        Ok(((), email))
    })
    .await
}
pub fn logout(db: &VaultDb) -> Result<(), String> {
    let mut cfg = db.get_drive_config()?;
    cfg.enabled = false;
    cfg.access_token = None;
    cfg.refresh_token = None;
    cfg.token_expires_at = None;
    cfg.account_email = None;
    cfg.connected = false;
    cfg.last_page_token = None;
    db.commit_drive_config(&cfg, false, || {
        db.append_sync_log("oauth", "已退出 Google Drive", "ok")
            .map(|_| ())
    })
}

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};

pub fn builtin() -> Option<(String, String)> {
    let runtime = std::env::var("FOLIO_GOOGLE_CLIENT_ID").unwrap_or_default();
    let (id, secret) = if runtime.trim().is_empty() {
        (
            option_env!("FOLIO_GOOGLE_CLIENT_ID")
                .unwrap_or_default()
                .to_owned(),
            option_env!("FOLIO_GOOGLE_CLIENT_SECRET")
                .unwrap_or_default()
                .to_owned(),
        )
    } else {
        (
            runtime,
            std::env::var("FOLIO_GOOGLE_CLIENT_SECRET").unwrap_or_default(),
        )
    };
    (!id.trim().is_empty()).then(|| (id.trim().into(), secret.trim().into()))
}

fn credentials(cfg: &DriveConfig) -> Result<(String, String), String> {
    if !cfg.client_id.trim().is_empty() {
        return Ok((cfg.client_id.clone(), cfg.client_secret.clone()));
    }
    builtin().ok_or_else(|| "请填写 Google Desktop Client ID".into())
}

pub struct Authorization {
    id: String,
    pub verifier: String,
    state: String,
}
fn random_value() -> Result<String, String> {
    let mut bytes = [0; 32];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "无法生成登录随机数")?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, verifier.as_bytes()))
}
impl Authorization {
    pub fn new(cfg: &DriveConfig) -> Result<Self, String> {
        Ok(Self {
            id: credentials(cfg)?.0,
            verifier: random_value()?,
            state: random_value()?,
        })
    }
    pub fn url(&self, redirect: &str) -> String {
        let mut url = reqwest::Url::parse("https://accounts.google.com/o/oauth2/v2/auth").unwrap();
        url.query_pairs_mut().extend_pairs([
            ("client_id", self.id.as_str()),
            ("redirect_uri", redirect),
            ("response_type", "code"),
            ("scope", "https://www.googleapis.com/auth/drive"),
            ("access_type", "offline"),
            ("prompt", "consent select_account"),
            ("code_challenge", &challenge(&self.verifier)),
            ("code_challenge_method", "S256"),
            ("state", &self.state),
        ]);
        url.into()
    }
    fn parse(&self, line: &str) -> Result<String, &'static str> {
        let path = line
            .strip_prefix("GET /callback?")
            .and_then(|p| p.split_whitespace().next())
            .ok_or("无效的登录回调")?;
        let url = reqwest::Url::parse(&format!("http://localhost/?{path}"))
            .map_err(|_| "回调格式错误")?;
        let param = |key: &str| {
            url.query_pairs()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.into_owned())
        };
        if param("state").as_deref() != Some(self.state.as_str()) {
            return Err("登录状态校验失败，请重新登录");
        }
        if let Some(err) = param("error") {
            return Err(if err == "access_denied" {
                "已取消 Google 授权"
            } else {
                "Google 授权失败，请检查 OAuth 配置"
            });
        }
        param("code")
            .filter(|s| !s.is_empty())
            .ok_or("未收到 Google 授权码")
    }
    pub async fn receive<T, F>(
        &self,
        listener: tokio::net::TcpListener,
        finish: impl FnOnce(String) -> F,
    ) -> Result<T, String>
    where
        F: std::future::Future<Output = Result<(T, String), String>>,
    {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        let (mut stream,line) = timeout(Duration::from_secs(120), async {
            loop {
                let (mut stream, _) = listener.accept().await.map_err(|e| format!("接收登录回调失败：{e}"))?;
                let mut line = String::new();
                let mut reader = BufReader::new((&mut stream).take(16384));
                if !matches!(timeout(Duration::from_secs(3), reader.read_line(&mut line)).await, Ok(Ok(n)) if n>0) { continue; }
                if line.split_whitespace().nth(1).and_then(|target|target.split('?').next()) == Some("/callback") {
                    break Ok::<_,String>((stream,line));
                }
                let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
            }
        }).await.map_err(|_|"Google 登录超时，请重试")??;
        let result = match self.parse(&line) {
            Ok(code) => finish(code).await,
            Err(e) => Err(e.to_owned()),
        };
        let (status, message) = match &result {
            Ok((_, email)) => (
                "200 OK",
                format!("登录成功，已连接 {email}，可以关闭此页面。"),
            ),
            Err(e) => (
                "400 Bad Request",
                format!("登录失败：{e}。请返回 Folio 重试。"),
            ),
        };
        let safe = message
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let html=format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n<body style='background:#18181b;color:white;text-align:center;padding:20vh'><h2>{safe}</h2></body>");
        let _ = timeout(Duration::from_secs(2), stream.write_all(html.as_bytes())).await;
        result.map(|(value, _)| value)
    }
}

fn usable(cfg: &DriveConfig, now: i64) -> bool {
    cfg.access_token.as_ref().is_some_and(|t| !t.is_empty())
        && cfg
            .token_expires_at
            .map_or(cfg.refresh_token.is_none(), |end| end > now + 60)
}

pub struct DriveClient<'a> {
    http: Client,
    token_url: String,
    api_base: String,
    authorizing: bool,
    state: &'a dyn TokenStore,
}
pub struct MemoryDrive<'a, 'b>(pub &'a DriveClient<'b>, pub &'a mut DriveConfig);
impl crate::upload::Transport for MemoryDrive<'_, '_> {
    async fn send(
        &mut self,
        request: reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, String> {
        self.0
            .request(self.1, || request.try_clone().expect("in-memory request"))
            .await
    }
}
impl crate::upload::Uploader for MemoryDrive<'_, '_> {
    async fn upload(&mut self, bytes: &[u8], name: &str, folder: &str) -> Result<String, String> {
        self.0.upload_bytes(self.1, bytes, name, folder).await
    }
}
impl<'a> DriveClient<'a> {
    pub fn new(state: &'a dyn TokenStore) -> Result<Self, String> {
        Ok(Self {
            http: Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .read_timeout(Duration::from_secs(60))
                .pool_idle_timeout(Duration::from_secs(15))
                .build()
                .map_err(|e| format!("创建 Drive 客户端失败：{e}"))?,
            api_base: DRIVE_API_BASE.into(),
            authorizing: false,
            token_url: GOOGLE_TOKEN_URL.into(),
            state,
        })
    }
    async fn token(
        &self,
        cfg: &mut DriveConfig,
        mut fields: Vec<(&str, &str)>,
    ) -> Result<String, String> {
        let (id, secret) = credentials(cfg)?;
        let request = {
            let mut form = vec![("client_id", id.as_str())];
            if !secret.is_empty() {
                form.push(("client_secret", &secret))
            }
            form.append(&mut fields);
            self.http.post(&self.token_url).form(&form)
        };
        let resp = request.send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!(
                "Google 授权失败（{}），请检查凭据或重新登录",
                resp.status()
            ));
        }
        let token: TokenResponse = resp.json().await.map_err(|e| e.to_string())?;
        cfg.access_token = Some(token.access_token.clone());
        cfg.token_expires_at = Some(chrono::Utc::now().timestamp() + token.expires_in);
        if token.refresh_token.is_some() {
            cfg.refresh_token = token.refresh_token
        }
        Ok(token.access_token)
    }
    async fn refresh_access_token(&self, cfg: &mut DriveConfig) -> Result<String, String> {
        let refresh = cfg.refresh_token.clone().ok_or("请重新登录 Google Drive")?;
        let token = self
            .token(
                cfg,
                vec![("grant_type", "refresh_token"), ("refresh_token", &refresh)],
            )
            .await?;
        if self.authorizing {
            return Ok(token);
        }
        self.state.persist(&refresh, cfg)?;
        Ok(token)
    }
    async fn request(
        &self,
        cfg: &mut DriveConfig,
        build: impl Fn() -> reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, String> {
        let token = self.get_valid_token(cfg).await?;
        let send = |t: String| build().bearer_auth(t).send();
        let resp = send(token).await.map_err(|e| e.to_string())?;
        if resp.status() != reqwest::StatusCode::UNAUTHORIZED {
            return Ok(resp);
        }
        send(self.refresh_access_token(cfg).await?)
            .await
            .map_err(|e| e.to_string())
    }
    // Only retry idempotent reads. A new response and sink are used on every attempt.
    async fn read_get<T, F: std::future::Future<Output = Result<T, String>>>(
        &self,
        cfg: &mut DriveConfig,
        build: impl Fn() -> reqwest::RequestBuilder,
        read: impl Fn(reqwest::Response) -> F,
    ) -> Result<T, String> {
        for attempt in 0..=3 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(200 << (attempt - 1))).await;
            }
            let result = match self.request(cfg, &build).await {
                Ok(r) if r.status().is_success() => read(r).await,
                Ok(r) if r.status().is_server_error() || r.status().as_u16() == 429 => {
                    Err(format!("Drive 暂不可用（{}）", r.status()))
                }
                Ok(r) => return Err(format!("Drive 请求失败（{}）", r.status())),
                Err(e) => Err(e),
            };
            if result.is_ok() || attempt == 3 {
                return result;
            }
        }
        unreachable!()
    }
    pub async fn exchange_auth_code(
        mut self,
        cfg: &mut DriveConfig,
        code: &str,
        redirect: &str,
        verifier: &str,
    ) -> Result<(), String> {
        self.authorizing = true;
        cfg.refresh_token = None;
        self.token(
            cfg,
            vec![
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", redirect),
                ("code_verifier", verifier),
            ],
        )
        .await
        .map_err(|e| format!("换取 Google 令牌失败，请检查代理与凭据：{e}"))?;
        let about = self
            .request(cfg, || {
                self.http
                    .get(format!("{}/about?fields=user(emailAddress)", self.api_base))
            })
            .await?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .json::<DriveAbout>()
            .await
            .map_err(|e| e.to_string())?;
        cfg.account_email = Some(
            about
                .user
                .and_then(|u| u.email_address)
                .filter(|v| !v.is_empty())
                .ok_or("未获取到 Google 账号邮箱")?,
        );
        cfg.root_folder_id = None;
        cfg.last_page_token = None;
        self.ensure_nested_folder(cfg, "")
            .await
            .map_err(|e| format!("初始化云端根目录失败：{e}"))?;
        cfg.enabled = true;
        Ok(())
    }
    pub async fn ensure_nested_folder(
        &self,
        cfg: &mut DriveConfig,
        relative_folder_path: &str,
    ) -> Result<String, String> {
        let mut parent_id = match cfg.root_folder_id.clone() {
            Some(id) if !id.is_empty() => id,
            _ => {
                let id = self
                    .find_or_create_folder(cfg, &cfg.root_folder_name.clone(), None)
                    .await?;
                cfg.root_folder_id = Some(id.clone());
                id
            }
        };

        for segment in relative_folder_path
            .split('/')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parent_id = self
                .find_or_create_folder(cfg, segment, Some(&parent_id))
                .await?;
        }
        Ok(parent_id)
    }

    async fn find_or_create_folder(
        &self,
        cfg: &mut DriveConfig,
        name: &str,
        parent_id: Option<&str>,
    ) -> Result<String, String> {
        let escaped = name.replace('\'', "\\'");
        let mut q = format!(
            "mimeType='application/vnd.google-apps.folder' and name='{escaped}' and trashed=false"
        );
        if let Some(pid) = parent_id {
            q.push_str(&format!(" and '{pid}' in parents"));
        }

        let list_url = format!(
            "{}/files?q={}&fields=files(id)&pageSize=1",
            self.api_base,
            urlencoding::encode(&q)
        );
        let list = self
            .read_get(
                cfg,
                || self.http.get(&list_url),
                |r| async move {
                    r.json::<DriveFileList>()
                        .await
                        .map_err(|_| "读取云端目录失败".to_string())
                },
            )
            .await?;
        if let Some(found) = list.files.into_iter().next() {
            return Ok(found.id);
        }
        let mut meta = json!({
            "name": name,
            "mimeType": "application/vnd.google-apps.folder"
        });
        if let Some(pid) = parent_id {
            meta["parents"] = json!([pid]);
        }

        let create_resp = self
            .request(cfg, || {
                self.http
                    .post(format!("{}/files?fields=id", self.api_base))
                    .json(&meta)
            })
            .await?;
        if !create_resp.status().is_success() {
            let body = create_resp.text().await.unwrap_or_default();
            return Err(format!("drive create folder failed: {body}"));
        }
        let created: DriveFileResp = create_resp.json().await.map_err(|e| e.to_string())?;
        Ok(created.id)
    }

    pub async fn upload_bytes(
        &self,
        cfg: &mut DriveConfig,
        bytes: &[u8],
        file_name: &str,
        relative_folder_path: &str,
    ) -> Result<String, String> {
        let parent = self.ensure_nested_folder(cfg, relative_folder_path).await?;
        crate::upload::upload_bytes(
            &self.http,
            &format!("{DRIVE_UPLOAD_BASE}/files"),
            bytes,
            file_name,
            &parent,
            &mut MemoryDrive(self, cfg),
        )
        .await
    }
    pub async fn upload_file(
        &self,
        cfg: &mut DriveConfig,
        local_path: &Path,
        file_name: &str,
        relative_folder_path: &str,
        existing_drive_id: Option<&str>,
    ) -> Result<String, String> {
        let parent_id = self.ensure_nested_folder(cfg, relative_folder_path).await?;
        use tokio::io::AsyncReadExt;
        let mut file = tokio::fs::File::open(local_path)
            .await
            .map_err(|e| e.to_string())?;
        let total = file.metadata().await.map_err(|e| e.to_string())?.len();
        let meta_part = if existing_drive_id.is_some() {
            json!({ "name": file_name })
        } else {
            json!({ "name": file_name, "parents": [parent_id] })
        };

        if total > 5 * 1024 * 1024 {
            let url = match existing_drive_id {
                Some(id) => format!("{DRIVE_UPLOAD_BASE}/files/{id}"),
                None => format!("{DRIVE_UPLOAD_BASE}/files"),
            };
            let method = if existing_drive_id.is_some() {
                reqwest::Method::PATCH
            } else {
                reqwest::Method::POST
            };
            return self
                .resumable(cfg, file, total, || {
                    self.http.request(method.clone(), &url).json(&meta_part)
                })
                .await;
        }
        let mut bytes = vec![0; total as usize];
        file.read_exact(&mut bytes)
            .await
            .map_err(|e| e.to_string())?;
        let bytes = bytes::Bytes::from(bytes);
        let resp = self
            .request(cfg, || {
                let form = reqwest::multipart::Form::new()
                    .part(
                        "metadata",
                        reqwest::multipart::Part::text(meta_part.to_string())
                            .mime_str("application/json")
                            .unwrap(),
                    )
                    .part(
                        "file",
                        reqwest::multipart::Part::stream(bytes.clone())
                            .file_name(file_name.to_owned())
                            .mime_str("application/octet-stream")
                            .unwrap(),
                    );
                let req = match existing_drive_id {
                    Some(fid) => self.http.patch(format!(
                        "{DRIVE_UPLOAD_BASE}/files/{fid}?uploadType=multipart&fields=id"
                    )),
                    None => self.http.post(format!(
                        "{DRIVE_UPLOAD_BASE}/files?uploadType=multipart&fields=id"
                    )),
                };
                req.multipart(form)
            })
            .await?;
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("drive upload failed: {body}"));
        }
        let created: DriveFileResp = resp.json().await.map_err(|e| e.to_string())?;
        Ok(created.id)
    }

    async fn resumable(
        &self,
        cfg: &mut DriveConfig,
        mut file: tokio::fs::File,
        total: u64,
        start: impl Fn() -> reqwest::RequestBuilder,
    ) -> Result<String, String> {
        use tokio::io::{AsyncReadExt, AsyncSeekExt};
        const CHUNK: u64 = 4 * 1024 * 1024;
        const MIME: &str = "application/octet-stream";
        let response = self
            .request(cfg, || {
                start()
                    .query(&[("uploadType", "resumable"), ("fields", "id")])
                    .header("X-Upload-Content-Length", total)
                    .header("X-Upload-Content-Type", MIME)
            })
            .await?
            .error_for_status()
            .map_err(|e| e.to_string())?;
        let session = response
            .headers()
            .get("location")
            .and_then(|h| h.to_str().ok())
            .ok_or("缺少上传会话地址")?;
        // Do not forward the bearer token to a different origin.
        let session = reqwest::Url::parse(session).map_err(|e| e.to_string())?;
        if session.origin() != response.url().origin() {
            return Err("上传会话来源无效".into());
        }
        let mut offset = 0;
        while offset < total {
            let end = (offset + CHUNK).min(total);
            let mut buf = vec![0; (end - offset) as usize];
            file.read_exact(&mut buf).await.map_err(|e| e.to_string())?;
            let body = bytes::Bytes::from(buf);
            let resp = self
                .request(cfg, || {
                    self.http
                        .put(session.clone())
                        .header("Content-Type", MIME)
                        .header(
                            "Content-Range",
                            format!("bytes {offset}-{}/{total}", end - 1),
                        )
                        .body(body.clone())
                })
                .await?;
            match resp.status().as_u16() {
                200 | 201 if end == total => {
                    return resp
                        .json::<DriveFileResp>()
                        .await
                        .map(|v| v.id)
                        .map_err(|e| e.to_string())
                }
                308 => {
                    let next = resp
                        .headers()
                        .get("range")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|v| v.strip_prefix("bytes=0-"))
                        .and_then(|v| v.parse::<u64>().ok())
                        .and_then(|n| n.checked_add(1))
                        .filter(|n| *n > offset && *n <= end)
                        .ok_or("上传确认范围无效")?;
                    if next != end {
                        file.seek(std::io::SeekFrom::Start(next))
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                    offset = next;
                }
                status => return Err(format!("分片上传失败 HTTP {status}")),
            }
        }
        Err("未收到上传完成确认".into())
    }

    pub async fn move_file(
        &self,
        cfg: &mut DriveConfig,
        drive_file_id: &str,
        new_relative_folder: &str,
    ) -> Result<(), String> {
        let new_parent = self.ensure_nested_folder(cfg, new_relative_folder).await?;

        // Retrieve current parents
        let cur = self
            .request(cfg, || {
                self.http.get(format!(
                    "{DRIVE_API_BASE}/files/{drive_file_id}?fields=parents"
                ))
            })
            .await?
            .error_for_status()
            .map_err(|e| e.to_string())?;
        let cur_json: serde_json::Value = cur.json().await.unwrap_or_default();
        let remove_parents = cur_json["parents"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();

        let url = format!(
            "{DRIVE_API_BASE}/files/{drive_file_id}?addParents={new_parent}&removeParents={remove_parents}"
        );
        let resp = self
            .request(cfg, || self.http.patch(&url).json(&json!({})))
            .await?;
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("drive move failed: {body}"));
        }
        Ok(())
    }

    pub async fn rename_file(
        &self,
        cfg: &mut DriveConfig,
        drive_file_id: &str,
        new_name: &str,
    ) -> Result<(), String> {
        let resp = self
            .request(cfg, || {
                self.http
                    .patch(format!("{DRIVE_API_BASE}/files/{drive_file_id}"))
                    .json(&json!({"name":new_name}))
            })
            .await?;
        if !resp.status().is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("drive rename failed: {body}"));
        }
        Ok(())
    }

    /// Real-time deletion sync: moves to Google Drive Trash (default safety net) or permanently deletes.
    pub async fn delete_file(
        &self,
        cfg: &mut DriveConfig,
        drive_file_id: &str,
    ) -> Result<(), String> {
        if !cfg.sync_deletions {
            return Ok(());
        }

        let permanent = cfg.delete_mode == "permanent";
        let url = format!("{DRIVE_API_BASE}/files/{drive_file_id}");
        let resp = self
            .request(cfg, || {
                if permanent {
                    self.http.delete(&url)
                } else {
                    self.http.patch(&url).json(&json!({"trashed":true}))
                }
            })
            .await?;
        if !resp.status().is_success() && resp.status().as_u16() != 404 {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("drive delete failed: {body}"));
        }
        Ok(())
    }

    async fn get_valid_token(&self, cfg: &mut DriveConfig) -> Result<String, String> {
        if usable(cfg, chrono::Utc::now().timestamp()) {
            return Ok(cfg.access_token.clone().unwrap());
        }
        self.refresh_access_token(cfg).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pkce_and_callback() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let auth = Authorization::new(&DriveConfig {
            client_id: "a&b".into(),
            ..Default::default()
        })
        .unwrap();
        let url = reqwest::Url::parse(&auth.url("http://localhost/callback")).unwrap();
        let params = url
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(params["client_id"], "a&b");
        assert_eq!(params["code_challenge_method"], "S256");
        assert_eq!(params["code_challenge"], challenge(&auth.verifier));
        assert_eq!(params["state"], auth.state);
        assert!(auth
            .parse("GET /callback?state=wrong&code=a HTTP/1.1")
            .is_err());
        let line = format!("GET /callback?state={}&", auth.state);
        assert_eq!(
            auth.parse(&format!("{line}code=a%2Bb HTTP/1.1")).unwrap(),
            "a+b"
        );
        assert_eq!(
            auth.parse(&format!("{line}error=access_denied HTTP/1.1"))
                .unwrap_err(),
            "已取消 Google 授权"
        );
    }
    #[tokio::test]
    async fn callback_skips_favicon_and_commits_only_after_drive_setup() {
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };

        for outcome in ["success", "denied", "bad_state", "db_failure"] {
            let dir = tempfile::tempdir().unwrap();
            let state = dir.path().join("test.db");
            let cfg = DriveConfig {
                client_id: "desktop".into(),
                access_token: Some("old".into()),
                ..Default::default()
            };
            let db = VaultDb::open(&dir.path().join("test.db")).unwrap();
            db.save_drive_config(&cfg).unwrap();
            if outcome == "db_failure" {
                rusqlite::Connection::open(dir.path().join("test.db")).unwrap().execute_batch("CREATE TRIGGER reject_login BEFORE INSERT ON sync_logs BEGIN SELECT RAISE(ABORT, 'disk failure'); END;").unwrap();
            }

            let api = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let mut client = DriveClient::new(&state).unwrap();
            client.http = Client::builder().no_proxy().build().unwrap();
            client.api_base = format!("http://{}", api.local_addr().unwrap());
            client.token_url = format!("{}/token", client.api_base);
            let server = tokio::spawn(async move {
                if outcome == "bad_state" {
                    return;
                }
                for body in [
                    r#"{"access_token":"new","expires_in":3600}"#,
                    r#"{"user":{"emailAddress":"user@example.org"}}"#,
                    r#"{"files":[{"id":"root"}]}"#,
                ] {
                    let (mut stream, _) = api.accept().await.unwrap();
                    let mut data = vec![0; 8192];
                    stream.read(&mut data).await.unwrap();
                    let status = if outcome == "denied" {
                        "403 Forbidden"
                    } else {
                        "200 OK"
                    };
                    stream.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
                    if outcome == "denied" {
                        return;
                    }
                }
            });
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}", listener.local_addr().unwrap());
            let redirect = format!("{base}/callback");
            let auth = Authorization::new(&cfg).unwrap();
            let browser = async {
                let http = Client::builder().no_proxy().build().unwrap();
                assert_eq!(
                    http.get(format!("{base}/favicon.ico"))
                        .send()
                        .await
                        .unwrap()
                        .status(),
                    404
                );
                let nonce = if outcome == "bad_state" {
                    "wrong"
                } else {
                    &auth.state
                };
                let response = http
                    .get(format!("{base}/callback?code=x&state={nonce}"))
                    .send()
                    .await
                    .unwrap();
                let success = outcome == "success";
                assert_eq!(response.status(), if success { 200 } else { 400 });
                let page = response.text().await.unwrap();
                assert!(
                    page.contains(match outcome {
                        "success" => "user@example.org",
                        "denied" => "403",
                        "bad_state" => "状态校验",
                        _ => "disk failure",
                    }),
                    "{page}"
                );
                let saved = db.get_drive_config().unwrap();
                assert_eq!(
                    saved.access_token.as_deref(),
                    Some(if success { "new" } else { "old" })
                );
                assert_eq!(saved.root_folder_id.as_deref(), success.then_some("root"));
            };
            let (result, (), _) = timeout(Duration::from_secs(10), async {
                tokio::join!(
                    complete_oauth(&state, client, cfg, &auth, listener, redirect),
                    browser,
                    server
                )
            })
            .await
            .unwrap();
            assert_eq!(result.is_ok(), outcome == "success");
        }
    }

    #[test]
    fn expiry() {
        let mut cfg = DriveConfig {
            access_token: Some("token".into()),
            refresh_token: Some("refresh".into()),
            ..Default::default()
        };
        assert!(!usable(&cfg, 100));
        cfg.token_expires_at = Some(161);
        assert!(usable(&cfg, 100));
        assert!(!usable(&cfg, 101));
        assert!(!usable(&cfg, 200));
    }

    #[tokio::test]
    async fn resumable_upload() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let state = PathBuf::new();
        let client = DriveClient::new(&state).unwrap();
        let mut cfg = DriveConfig {
            access_token: Some("test".into()),
            token_expires_at: Some(i64::MAX),
            ..Default::default()
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let url = format!("{base}/files");
        let server = tokio::spawn(async move {
            for step in 0..3 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut data = vec![];
                while !data.ends_with(b"\r\n\r\n") {
                    data.push(socket.read_u8().await.unwrap());
                }
                let headers = String::from_utf8(data).unwrap().to_lowercase();
                let len = headers
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: "))
                    .unwrap()
                    .parse::<usize>()
                    .unwrap();
                let mut body = vec![0; len];
                socket.read_exact(&mut body).await.unwrap();
                let (status, extra, result) = match step {
                    0 => {
                        assert!(headers.starts_with("post /files?uploadtype=resumable&fields=id"));
                        assert!(headers.contains("x-upload-content-length: 6291456"));
                        ("200 OK", format!("Location: {base}/session\r\n"), "")
                    }
                    1 => {
                        assert!(headers.starts_with("put /session"));
                        assert!(headers.contains("content-range: bytes 0-4194303/6291456"));
                        assert_eq!(len, 4194304);
                        (
                            "308 Resume Incomplete",
                            "Range: bytes=0-4194303\r\n".into(),
                            "",
                        )
                    }
                    _ => {
                        assert!(headers.contains("content-range: bytes 4194304-6291455/6291456"));
                        assert_eq!(len, 2097152);
                        ("200 OK", String::new(), r#"{"id":"done"}"#)
                    }
                };
                socket.write_all(format!("HTTP/1.1 {status}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{result}",result.len()).as_bytes()).await.unwrap();
            }
        });
        let f = tempfile::tempfile().unwrap();
        f.set_len(6291456).unwrap();
        let id = client
            .resumable(&mut cfg, tokio::fs::File::from_std(f), 6291456, || {
                client.http.post(&url).json(&json!({"name":"video"}))
            })
            .await
            .unwrap();
        server.await.unwrap();
        assert_eq!(id, "done");
    }

    #[tokio::test]
    async fn memory_upload_replays_body_after_401() {
        use axum::{
            body::Bytes,
            http::{HeaderMap, StatusCode},
            routing::post,
            Router,
        };
        use std::sync::{Arc, Mutex};
        let state = PathBuf::new();
        let mut client = DriveClient::new(&state).unwrap();
        client.authorizing = true;
        client.http = Client::builder().no_proxy().build().unwrap();
        let mut cfg = DriveConfig {
            client_id: "desktop".into(),
            access_token: Some("old".into()),
            refresh_token: Some("refresh".into()),
            token_expires_at: Some(i64::MAX),
            ..Default::default()
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        client.token_url = format!("{base}/token");
        let bodies = Arc::new(Mutex::new(vec![]));
        let recorded = bodies.clone();
        let routes = Router::new()
            .route(
                "/files",
                post(move |headers: HeaderMap, bytes: Bytes| {
                    recorded.lock().unwrap().push(bytes);
                    async move {
                        if headers["authorization"] == "Bearer old" {
                            return (StatusCode::UNAUTHORIZED, "");
                        }
                        assert_eq!(headers["authorization"], "Bearer new");
                        (StatusCode::OK, r#"{"id":"clean"}"#)
                    }
                }),
            )
            .route(
                "/token",
                post(|| async { r#"{"access_token":"new","expires_in":3600}"# }),
            );
        let server = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
        let id = crate::upload::upload_bytes(
            &client.http,
            &format!("{base}/files"),
            b"clean",
            "f.png",
            "parent",
            &mut MemoryDrive(&client, &mut cfg),
        )
        .await
        .unwrap();
        assert_eq!(id, "clean");
        let requests = bodies.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0], requests[1]);
        server.abort();
    }

    #[tokio::test]
    async fn retry_unauthorized_once_and_persist() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("folio.db");
        let mut cfg = DriveConfig {
            client_id: "desktop".into(),
            access_token: Some("old".into()),
            refresh_token: Some("refresh".into()),
            token_expires_at: Some(i64::MAX),
            ..Default::default()
        };
        let db = VaultDb::open(&dir.path().join("folio.db")).unwrap();
        db.save_drive_config(&cfg).unwrap();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let mut client = DriveClient::new(&state).unwrap();
        client.token_url = format!("{base}/token");
        let server = tokio::spawn(async move {
            for expected in ["Bearer old", "POST /token", "Bearer new"] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut data = Vec::new();
                while !data.ends_with(b"\r\n\r\n") {
                    data.push(socket.read_u8().await.unwrap());
                }
                let headers = String::from_utf8(data).unwrap();
                assert!(headers.contains(expected));
                let (status, body) = if expected == "POST /token" {
                    let len = headers
                        .to_ascii_lowercase()
                        .lines()
                        .find_map(|l| {
                            l.strip_prefix("content-length: ")
                                .and_then(|v| v.parse::<usize>().ok())
                        })
                        .unwrap();
                    let mut data = vec![0; len];
                    socket.read_exact(&mut data).await.unwrap();
                    let form = String::from_utf8(data).unwrap();
                    assert!(
                        form.contains("grant_type=refresh_token")
                            && !form.contains("client_secret")
                    );
                    ("200 OK", r#"{"access_token":"new","expires_in":3600}"#)
                } else {
                    ("401 Unauthorized", "")
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });
        let response = client
            .request(&mut cfg, || client.http.get(&base))
            .await
            .unwrap();
        assert_eq!(response.status(), 401);
        server.await.unwrap();
        let saved = db.get_drive_config().unwrap();
        assert_eq!(saved.access_token.as_deref(), Some("new"));
        assert!(usable(&saved, chrono::Utc::now().timestamp()));
    }
}

#[derive(Default)]
pub struct Mirror {
    pub removed: Vec<String>,
    pub moved: Vec<String>,
    pub changed: Vec<String>,
}
fn parent(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |p| p.0)
}
/// Only the serial worker calls this. No transaction is held during HTTP requests.
pub async fn mirror(root: &Path, job: Mirror) -> Result<(), String> {
    let path = root.join(".folio/folio.db");
    let db = VaultDb::open(&path)?;
    let mut cfg = db.get_drive_config()?;
    if !cfg.enabled {
        return Err("请先启用 Drive 同步".into());
    }
    let client = DriveClient::new(&path)?;
    let mut errors = Vec::new();
    for id in job.removed {
        if let Err(e) = client.delete_file(&mut cfg, &id).await {
            errors.push(e);
        }
    }
    // Replay offline renames before resolving descendant paths. A concurrent
    // newer rename must not be acknowledged by an earlier Drive response.
    let renames = {
        let mut stmt=db.conn.prepare("SELECT p.id,p.name,f.drive_folder_id FROM pending_folder_names p JOIN folders f ON p.id=f.id").map_err(|e|e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?
    };
    for (id, name, remote) in renames {
        if let Some(remote) = remote {
            client.rename_file(&mut cfg, &remote, &name).await?;
        }
        db.conn
            .execute(
                "DELETE FROM pending_folder_names WHERE id=?1 AND name=?2",
                rusqlite::params![id, name],
            )
            .map_err(|e| e.to_string())?;
    }
    let mut folders = db.list_folder_tree()?;
    while let Some(f) = folders.pop() {
        folders.extend(f.children);
        if f.drive_folder_id.is_none() && db.get_folder_by_id(&f.id)?.is_some() {
            let remote = client
                .ensure_nested_folder(&mut cfg, &f.relative_path)
                .await?;
            db.set_folder_drive_id(&f.id, &remote)?;
            if db.get_folder_by_id(&f.id)?.is_none() {
                client.delete_file(&mut cfg, &remote).await?;
            }
        }
    }
    let mut count = 0;
    for a in db.list_assets()? {
        let moved = job.moved.contains(&a.id) || a.sync_status == "moving";
        let changed = job.changed.contains(&a.id) || a.sync_status == "modified";
        if a.drive_file_id.is_some() && !moved && !changed {
            continue;
        }
        let Some(a) = db.get_asset(&a.id)? else {
            continue;
        };
        let sync = async {
            let folder = parent(&a.relative_path);
            if let Some(remote) = &a.drive_file_id {
                if moved {
                    client.move_file(&mut cfg, remote, folder).await?;
                    client.rename_file(&mut cfg, remote, &a.name).await?;
                }
                if !changed {
                    return Ok(remote.clone());
                }
            }
            let local = root.join(&a.relative_path);
            let resolved = local.canonicalize().map_err(|e| e.to_string())?;
            let base = root.canonicalize().map_err(|e| e.to_string())?;
            if !resolved.starts_with(&base)
                || resolved.starts_with(base.join(".folio"))
                || !resolved.is_file()
                || local.is_symlink()
            {
                return Err("上传路径无效".to_string());
            }
            client
                .upload_file(
                    &mut cfg,
                    &local,
                    &a.name,
                    folder,
                    a.drive_file_id.as_deref(),
                )
                .await
        }
        .await;
        match sync {
            Ok(remote) => {
                if let Some(now) = db.get_asset(&a.id)? {
                    let status = if now.relative_path != a.relative_path {
                        "moving"
                    } else if now.modified_at != a.modified_at {
                        "modified"
                    } else {
                        "synced"
                    };
                    db.set_asset_drive_state(&a.id, Some(&remote), status)?;
                    count += 1;
                } else {
                    client.delete_file(&mut cfg, &remote).await?
                }
            }
            Err(e) => {
                db.set_asset_drive_state(
                    &a.id,
                    None,
                    if moved {
                        "moving"
                    } else if changed {
                        "modified"
                    } else {
                        "error"
                    },
                )?;
                errors.push(e);
            }
        }
    }
    db.save_drive_config(&cfg)?;
    if let Some(first) = errors.first() {
        return Err(format!("同步失败 {} 项：{}", errors.len(), first));
    }
    db.append_sync_log("sync", &format!("同步完成，更新 {count} 个文件"), "ok")?;
    Ok(())
}

// Drive names are untrusted single path components, even on non-Windows hosts.
pub fn valid_component(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();
    !stem.is_empty()
        && !name.ends_with([' ', '.'])
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(char::is_control)
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.chars().count() == 4
            && stem.ends_with(|c: char| c.is_numeric()))
}

/// Explicit, additive pull. Never replace local files or follow shortcuts.
pub async fn pull_missing(root: &Path) -> Result<(), String> {
    let path = root.join(".folio/folio.db");
    pull_from(root, DriveClient::new(&path)?).await
}
async fn pull_from(root: &Path, client: DriveClient<'_>) -> Result<(), String> {
    use crate::scanner::{normalize_rel_path, scan_import};
    use std::{collections::HashSet, io::Write};
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Page {
        files: Vec<Entry>,
        next_page_token: Option<String>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Entry {
        id: String,
        name: String,
        mime_type: String,
        size: Option<String>,
    }
    let path = root.join(".folio/folio.db");
    let db = VaultDb::open(&path)?;
    let mut cfg = db.get_drive_config()?;
    let mut pending = vec![(
        cfg.root_folder_id
            .clone()
            .filter(|v| !v.is_empty())
            .ok_or("请先连接云端根目录")?,
        PathBuf::new(),
    )];
    let mut seen: HashSet<_> = db
        .list_assets()?
        .into_iter()
        .filter_map(|v| v.drive_file_id)
        .collect();
    let base = root.canonicalize().map_err(|e| e.to_string())?;
    let mut count = 0;
    let mut failed = 0;
    while let Some((parent, dir)) = pending.pop() {
        if !seen.insert(parent.clone()) {
            continue;
        }
        let mut token = String::new();
        loop {
            let url = format!("{}/files", client.api_base);
            let query = format!(
                "'{}' in parents and trashed=false",
                parent.replace('\'', "\\'")
            );
            let page = client
                .read_get(
                    &mut cfg,
                    || {
                        let req = client.http.get(&url).query(&[
                            ("q", query.as_str()),
                            ("fields", "nextPageToken,files(id,name,mimeType,size)"),
                            ("pageSize", "100"),
                        ]);
                        if token.is_empty() {
                            req
                        } else {
                            req.query(&[("pageToken", &token)])
                        }
                    },
                    |r| async move {
                        r.json::<Page>()
                            .await
                            .map_err(|_| "云端目录读取中断".to_string())
                    },
                )
                .await?;
            for entry in page.files {
                if !valid_component(&entry.name) || seen.contains(&entry.id) {
                    continue;
                }
                let rel = dir.join(&entry.name);
                let dest = root.join(&rel);
                if dest.parent().and_then(|p| p.canonicalize().ok()) != Some(base.join(&dir)) {
                    continue;
                }
                let paths = HashSet::from([normalize_rel_path(&rel)]);
                if entry.mime_type == "application/vnd.google-apps.folder" {
                    if !dest.try_exists().map_err(|e| e.to_string())? {
                        std::fs::create_dir(&dest).map_err(|e| e.to_string())?;
                    }
                    if dest.is_dir() && dest.canonicalize().ok() == Some(base.join(&rel)) {
                        scan_import(root, &db, &paths)?;
                        let folder: String = db
                            .conn
                            .query_row(
                                "SELECT id FROM folders WHERE relative_path=?1",
                                [normalize_rel_path(&rel)],
                                |r| r.get(0),
                            )
                            .map_err(|e| e.to_string())?;
                        if let Some(f) = db.get_folder_by_id(&folder)? {
                            if f.drive_folder_id.as_ref().is_some_and(|id| id != &entry.id) {
                                continue;
                            }
                            db.set_folder_drive_id(&folder, &entry.id)?;
                        }
                        pending.push((entry.id, rel));
                    }
                    continue;
                }
                if entry.mime_type.starts_with("application/vnd.google-apps.")
                    || dest.exists()
                    || !db.assets_at(&paths)?.is_empty()
                {
                    continue;
                }
                let Some(size) = entry.size.and_then(|s| s.parse::<u64>().ok()) else {
                    continue;
                };
                let url = format!(
                    "{}/files/{}?alt=media",
                    client.api_base,
                    urlencoding::encode(&entry.id)
                );
                let file_result = async {
                    let tmp = client
                        .read_get(
                            &mut cfg,
                            || client.http.get(&url),
                            |mut response| async move {
                                let mut tmp = tempfile::NamedTempFile::new_in(root.join(".folio"))
                                    .map_err(|e| e.to_string())?;
                                let mut remaining = size;
                                while let Some(buf) =
                                    response.chunk().await.map_err(|e| e.to_string())?
                                {
                                    remaining = remaining
                                        .checked_sub(buf.len() as u64)
                                        .ok_or("云端文件大小已变化")?;
                                    tmp.write_all(&buf).map_err(|e| e.to_string())?;
                                }
                                if remaining != 0 {
                                    return Err("云端文件下载不完整".into());
                                }
                                Ok(tmp)
                            },
                        )
                        .await
                        .map_err(|reason| {
                            if reason.starts_with("Drive ") {
                                reason
                            } else {
                                "网络中断或超时，可稍后重试".to_string()
                            }
                        })?;
                    if dest.parent().and_then(|p| p.canonicalize().ok()) != Some(base.join(&dir)) {
                        return Err("目录已变化".into());
                    }
                    tmp.persist_noclobber(dest).map_err(|e| e.to_string())?;
                    scan_import(root, &db, &paths)?;
                    let assets = db.assets_at(&paths)?;
                    let asset = assets.first().ok_or("文件未能入库")?;
                    db.set_asset_drive_state(&asset.id, Some(&entry.id), "synced")?;
                    Ok::<_, String>(())
                }
                .await;
                match file_result {
                    Ok(()) => {
                        seen.insert(entry.id);
                        count += 1;
                    }
                    Err(reason) => {
                        failed += 1;
                        db.append_sync_log(
                            "pull",
                            &format!("拉取失败：{}（{}）", entry.name, reason),
                            "error",
                        )?;
                    }
                }
            }
            let Some(next) = page.next_page_token else {
                break;
            };
            token = next;
        }
    }
    db.append_sync_log(
        "pull",
        &format!(
            "拉取成功 {count} 个文件，失败 {failed} 个{}",
            if failed > 0 {
                "，请查看失败记录并稍后重试"
            } else {
                ""
            }
        ),
        if failed > 0 { "error" } else { "ok" },
    )?;
    Ok(())
}
#[test]
fn drive_components() {
    for name in [
        "..", "../a", ".folio", "a/b", "a:b", "a\\b", "NUL.txt", "COM1", "abc.",
    ] {
        assert!(!valid_component(name));
    }
    assert!(valid_component("参考 01.png"));
}

#[tokio::test]
async fn pull_preserves_local_and_indexes_new_files() {
    use axum::{routing::get, Router};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join(".folio")).unwrap();
    std::fs::write(root.join("existing.txt"), "keep").unwrap();
    let path = root.join(".folio/folio.db");
    let db = VaultDb::open(&path).unwrap();
    db.save_drive_config(&DriveConfig {
        enabled: true,
        root_folder_id: Some("root".into()),
        access_token: Some("test".into()),
        token_expires_at: Some(i64::MAX),
        ..Default::default()
    })
    .unwrap();
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut client = DriveClient::new(&path).unwrap();
    client.api_base = format!("http://{}", socket.local_addr().unwrap());
    let attempts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = attempts.clone();
    let pages = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let page_counter = pages.clone();
    let app = Router::new()
        .route(
            "/files",
            get(move || {
                let page = page_counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                async move {
                    use axum::http::StatusCode;
                    match page {
                        0 => return (StatusCode::TOO_MANY_REQUESTS, String::new()),
                        1 => return (StatusCode::BAD_GATEWAY, String::new()),
                        2 => return (StatusCode::OK, "{".to_string()),
                        _ => {}
                    }
                    (
                        StatusCode::OK,
                        json!({"files":[
                            {"id":"a","name":"existing.txt","size":"3","mimeType":"text/plain"},
                            {"id":"fail","name":"bad.txt","size":"3","mimeType":"text/plain"},
                            {"id":"b","name":"new.txt","size":"3","mimeType":"text/plain"}
                        ]})
                        .to_string(),
                    )
                }
            }),
        )
        .route(
            "/files/fail",
            get(move || {
                counter.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                async { "x" }
            }),
        )
        .route("/files/b", get(|| async { "new" }));
    let server = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
    pull_from(root, client).await.unwrap();
    server.abort();
    assert_eq!(attempts.load(std::sync::atomic::Ordering::Relaxed), 4);
    assert!(!root.join("bad.txt").exists());
    assert_eq!(pages.load(std::sync::atomic::Ordering::Relaxed), 4);
    let logs = db.list_sync_logs().unwrap();
    assert!(logs.iter().any(|l| l.detail.contains("拉取失败：bad.txt")));
    assert!(logs
        .iter()
        .any(|l| l.detail.contains("成功 1 个文件，失败 1 个")));
    assert_eq!(
        std::fs::read_to_string(root.join("existing.txt")).unwrap(),
        "keep"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("new.txt")).unwrap(),
        "new"
    );
    assert_eq!(
        db.list_assets().unwrap()[0].drive_file_id.as_deref(),
        Some("b")
    );
}

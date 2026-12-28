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

use crate::commands::AppState;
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
    state: &'a AppState,
}
pub struct MemoryDrive<'a, 'b>(pub &'a DriveClient<'b>, pub &'a mut DriveConfig);
impl folio_core::upload::Transport for MemoryDrive<'_, '_> {
    async fn send(
        &mut self,
        request: reqwest::RequestBuilder,
    ) -> Result<reqwest::Response, String> {
        self.0
            .request(self.1, || request.try_clone().expect("in-memory request"))
            .await
    }
}
impl folio_core::upload::Uploader for MemoryDrive<'_, '_> {
    async fn upload(&mut self, bytes: &[u8], name: &str, folder: &str) -> Result<String, String> {
        self.0.upload_bytes(self.1, bytes, name, folder).await
    }
}
impl<'a> DriveClient<'a> {
    pub fn new(state: &'a AppState) -> Result<Self, String> {
        Ok(Self {
            http: Client::builder()
                .connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(60))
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
        let guard = self.state.runtime.lock().map_err(|e| e.to_string())?;
        let db = &guard.as_ref().ok_or("库尚未初始化")?.db;
        // During account switching the new login is committed only after Drive setup.
        if db.get_drive_config()?.refresh_token.as_deref() == Some(&refresh) {
            db.save_drive_config(cfg)?;
        }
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
            .request(cfg, || self.http.get(&list_url))
            .await?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .json::<DriveFileList>()
            .await
            .map_err(|e| e.to_string())?;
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
        folio_core::upload::upload_bytes(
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
        use crate::{
            commands::{complete_oauth, VaultRuntime},
            db::VaultDb,
        };
        use tokio::{
            io::{AsyncReadExt, AsyncWriteExt},
            net::TcpListener,
        };

        for outcome in ["success", "denied", "bad_state", "db_failure"] {
            let dir = tempfile::tempdir().unwrap();
            let state = AppState::new();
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
            *state.runtime.lock().unwrap() = Some(VaultRuntime {
                db,
                root_path: dir.path().into(),
                _watcher: None,
            });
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
                let saved = state
                    .runtime
                    .lock()
                    .unwrap()
                    .as_ref()
                    .unwrap()
                    .db
                    .get_drive_config()
                    .unwrap();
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
            if let Ok(snapshot) = result {
                assert!(snapshot.drive_config.connected);
            }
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
        let state = AppState::new();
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
        let state = AppState::new();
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
        let id = folio_core::upload::upload_bytes(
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
        use crate::{commands::VaultRuntime, db::VaultDb};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new();
        let mut cfg = DriveConfig {
            client_id: "desktop".into(),
            access_token: Some("old".into()),
            refresh_token: Some("refresh".into()),
            token_expires_at: Some(i64::MAX),
            ..Default::default()
        };
        let db = VaultDb::open(&dir.path().join("folio.db")).unwrap();
        db.save_drive_config(&cfg).unwrap();
        *state.runtime.lock().unwrap() = Some(VaultRuntime {
            db,
            root_path: dir.path().into(),
            _watcher: None,
        });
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
        let saved = state
            .runtime
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .db
            .get_drive_config()
            .unwrap();
        assert_eq!(saved.access_token.as_deref(), Some("new"));
        assert!(usable(&saved, chrono::Utc::now().timestamp()));
    }
}

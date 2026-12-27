use crate::models::DriveConfig;
use reqwest::Client;
use serde::Deserialize;
use serde_json::json;
use std::path::Path;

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
    pub async fn receive(&self, listener: tokio::net::TcpListener) -> Result<String, String> {
        use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
        let (mut stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new((&mut stream).take(16384))
            .read_line(&mut line)
            .await
            .map_err(|e| e.to_string())?;
        let result = self.parse(&line);
        let msg = result
            .as_ref()
            .map(|_| "已收到授权，请返回 Folio 查看登录结果")
            .unwrap_or_else(|e| *e);
        let html=format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close\r\n\r\n<body style='background:#18181b;color:white;text-align:center;padding:20vh'><h2>{msg}</h2>可以关闭此页面。</body>");
        let _ = stream.write_all(html.as_bytes()).await;
        result.map_err(String::from)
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
    state: &'a AppState,
}
impl<'a> DriveClient<'a> {
    pub fn new(state: &'a AppState) -> Self {
        Self {
            http: Client::new(),
            token_url: GOOGLE_TOKEN_URL.into(),
            state,
        }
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
        &self,
        cfg: &mut DriveConfig,
        code: &str,
        redirect: &str,
        verifier: &str,
    ) -> Result<(), String> {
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
        .await?;
        let about = self
            .request(cfg, || {
                self.http
                    .get(format!("{DRIVE_API_BASE}/about?fields=user(emailAddress)"))
            })
            .await?
            .error_for_status()
            .map_err(|e| e.to_string())?
            .json::<DriveAbout>()
            .await
            .map_err(|e| e.to_string())?;
        cfg.account_email = about.user.and_then(|u| u.email_address);
        cfg.root_folder_id = None;
        cfg.last_page_token = None;
        self.ensure_nested_folder(cfg, "").await?;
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
            "{DRIVE_API_BASE}/files?q={}&fields=files(id)&pageSize=1",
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
                    .post(format!("{DRIVE_API_BASE}/files?fields=id"))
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
        let client = DriveClient::new(&state);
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
        let mut client = DriveClient::new(&state);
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

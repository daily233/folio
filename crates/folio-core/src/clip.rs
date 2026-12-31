use crate::db::{Cleanup, Database};
use reqwest::Url;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::{io::Write, net::IpAddr, path::Path, time::Duration};

#[derive(Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    #[default]
    Library,
    ActiveBoard,
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Clip {
    pub target: Target,
    pub image_url: String,
    pub video: bool,
    #[serde(skip_serializing, alias = "dataUrl")]
    pub image_base64: Option<String>,
    pub page_url: String,
    pub title: String,
    pub author: String,
    pub prompt: String,
    pub negative_prompt: String,
    pub sref: String,
    #[serde(default)]
    pub palette: Vec<String>,
    pub tags: Vec<String>,
    pub folder_id: String,
    pub source_site: String,
    pub model: String,
    pub sampler: String,
    pub seed: String,
    pub width: u32,
    pub height: u32,
}
fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => !matches!(
            ip.octets(),
            [0 | 10 | 127, ..]
                | [100, 64..=127, ..]
                | [169, 254, ..]
                | [172, 16..=31, ..]
                | [192, 0 | 168 | 88, ..]
                | [198, 18 | 19 | 51, ..]
                | [203, 0, 113, _]
                | [224..=255, ..]
        ),
        IpAddr::V6(ip) => {
            matches!(ip.segments(), [0x2000..=0x3fff, ..])
                && !matches!(
                    ip.segments(),
                    [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002 | 0x3fff, ..]
                )
        }
    }
}
// Resolve at connect time. Direct connections use exactly the addresses checked here.
// When a system proxy resolves the destination, only the configured proxy itself
// is looked up locally (often localhost on Windows).
struct DestinationDns {
    host: String,
    https: bool,
}
fn allowed_dns(ip: IpAddr, https: bool) -> bool {
    public(ip) || (https && matches!(ip,IpAddr::V4(v) if matches!(v.octets(),[198,18|19,..])))
}
impl reqwest::dns::Resolve for DestinationDns {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let target = name
            .as_str()
            .trim_end_matches('.')
            .eq_ignore_ascii_case(self.host.trim_end_matches('.'));
        let https = self.https;
        Box::pin(async move {
            let addrs: Vec<_> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            if addrs.is_empty()
                || (target && addrs.iter().any(|addr| !allowed_dns(addr.ip(), https)))
            {
                return Err("禁止访问非公网地址".into());
            }
            Ok(Box::new(addrs.into_iter()) as reqwest::dns::Addrs)
        })
    }
}
pub async fn download(raw: &str) -> Result<Vec<u8>, String> {
    if raw.starts_with("https://api.polyhaven.com/files/") {
        let manifest = fetch(raw, 2 * 1024 * 1024).await?;
        let data = serde_json::from_slice(&manifest).map_err(|_| "素材清单无效")?;
        let url =
            crate::discover::poly_file(&data).ok_or("无可直传的单文件，请从来源页查看完整资源")?;
        return fetch(&url, 200 * 1024 * 1024).await;
    }
    fetch(raw, 200 * 1024 * 1024).await
}
/// Use the same public-address and redirect checks as ingestion, with a smaller memory budget.
pub async fn preview_bytes(url: &str) -> Result<Vec<u8>, String> {
    fetch(url, 8 * 1024 * 1024).await
}
pub async fn detail_bytes(url: &str) -> Result<Vec<u8>, String> {
    fetch(url, 64 << 20).await
}
/// The caller supplies a fresh client builder so system proxy settings (or
/// an explicitly configured proxy) apply independently on every redirect.
pub async fn video_response(
    url: &str,
    page: &str,
    head: bool,
    range: Option<&str>,
    builder: impl Fn() -> reqwest::ClientBuilder,
) -> Result<reqwest::Response, String> {
    request(
        url,
        page,
        builder,
        RequestMode {
            head,
            range,
            video: true,
            limit: None,
        },
    )
    .await
}
struct RequestMode<'a> {
    limit: Option<usize>,
    video: bool,
    head: bool,
    range: Option<&'a str>,
}
async fn fetch(raw: &str, limit: usize) -> Result<Vec<u8>, String> {
    fetch_with(raw, limit, "", reqwest::Client::builder).await
}
async fn fetch_with(
    raw: &str,
    limit: usize,
    page: &str,
    client_builder: impl Fn() -> reqwest::ClientBuilder,
) -> Result<Vec<u8>, String> {
    fetch_media(raw, limit, page, client_builder, false).await
}
async fn fetch_media(
    raw: &str,
    limit: usize,
    page: &str,
    client_builder: impl Fn() -> reqwest::ClientBuilder,
    video: bool,
) -> Result<Vec<u8>, String> {
    let mut res = request(
        raw,
        page,
        client_builder,
        RequestMode {
            limit: Some(limit),
            video,
            head: false,
            range: None,
        },
    )
    .await?;
    let mut bytes = vec![];
    while let Some(chunk) = res.chunk().await.map_err(|_| "下载中断")? {
        if bytes.len() + chunk.len() > limit {
            return Err(format!("素材超过 {} MiB", limit / 1024 / 1024));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}
async fn request(
    raw: &str,
    page: &str,
    client_builder: impl Fn() -> reqwest::ClientBuilder,
    mode: RequestMode<'_>,
) -> Result<reqwest::Response, String> {
    let mut url = Url::parse(raw).map_err(|_| "无效网址")?;
    for _ in 0..5 {
        if !matches!(url.scheme(), "https" | "http")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("仅支持公网 HTTP(S)".into());
        }
        let host = url.host_str().ok_or("缺少域名")?;

        let name = host.trim_end_matches('.');
        let literal = name.trim_matches(['[', ']']).parse::<IpAddr>().ok();
        if literal.is_some_and(|ip| !public(ip))
            || (literal.is_none()
                && (!name.contains('.')
                    || name.ends_with(".localhost")
                    || name.ends_with(".local")))
        {
            return Err("禁止访问本地地址".into());
        }
        let client = client_builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .connect_timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .dns_resolver(std::sync::Arc::new(DestinationDns {host:host.to_owned(), https:url.scheme()=="https"}));
        let client = match mode.limit {
            Some(limit) => client.timeout(Duration::from_secs(if limit <= 8 * 1024 * 1024 {
                18
            } else {
                90
            })),
            None => client.read_timeout(Duration::from_secs(20)),
        }
        .build()
        .map_err(|e| e.to_string())?;
        let method = if mode.head {
            reqwest::Method::HEAD
        } else {
            reqwest::Method::GET
        };
        let res = client
            .request(method, url.clone())
            .headers({
                let mut headers = image_headers(page, &url);
                if mode.video {
                    headers.insert(
                        "accept-encoding",
                        reqwest::header::HeaderValue::from_static("identity"),
                    );
                    if let Some(range) = mode.range {
                        headers.insert("range", range.parse().map_err(|_| "无效范围")?);
                    }
                    headers.insert(
                        "sec-fetch-dest",
                        reqwest::header::HeaderValue::from_static("video"),
                    );
                    headers.insert(
                        "accept",
                        reqwest::header::HeaderValue::from_static("video/*,*/*;q=0.8"),
                    );
                }
                headers
            })
            .send()
            .await
            .map_err(|_| "下载失败")?;
        if res.status().is_redirection() {
            url = res
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| url.join(v).ok())
                .ok_or("无效跳转")?;
            continue;
        }
        if !res.status().is_success() {
            return Err(format!("下载失败 {}", res.status()));
        }
        return Ok(res);
    }
    Err("重定向过多".into())
}
fn image_headers(page: &str, url: &Url) -> reqwest::header::HeaderMap {
    use reqwest::header::*;
    let origin = Url::parse(page)
        .ok()
        .filter(|p| {
            matches!(p.scheme(), "http" | "https")
                && p.has_host()
                && p.username().is_empty()
                && p.password().is_none()
        })
        .unwrap_or_else(|| url.clone())
        .origin()
        .ascii_serialization();
    let mut headers = HeaderMap::new();
    if let Ok(value) = format!("{origin}/").parse() {
        headers.insert(REFERER, value);
    }
    headers.insert(
        ACCEPT,
        HeaderValue::from_static("image/avif,image/webp,image/apng,image/*,*/*;q=0.8"),
    );
    headers.insert(
        ACCEPT_LANGUAGE,
        HeaderValue::from_static("zh-CN,zh;q=0.9,en;q=0.8"),
    );
    headers.insert("sec-fetch-dest", HeaderValue::from_static("image"));
    headers.insert("sec-fetch-mode", HeaderValue::from_static("no-cors"));
    headers
}
pub fn clean_palette(values: &[String]) -> Vec<String> {
    let mut colors = Vec::new();
    for value in values {
        if value.len() == 7
            && value.starts_with('#')
            && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
        {
            let color = value.to_ascii_lowercase();
            if !colors.contains(&color) {
                colors.push(color);
                if colors.len() == 8 {
                    break;
                }
            }
        }
    }
    colors
}

impl Clip {
    pub async fn bytes(&mut self) -> Result<Vec<u8>, String> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        if self.video {
            let url = if self
                .image_url
                .starts_with("https://www.bilibili.com/video/BV")
            {
                crate::discover::bili_progressive(&self.image_url)
                    .await?
                    .video_url
            } else {
                self.image_url.clone()
            };
            return fetch_media(
                &url,
                200 << 20,
                &self.page_url,
                reqwest::Client::builder,
                true,
            )
            .await;
        }
        if let Some(encoded) = self.image_base64.take() {
            const MAX: usize = 32 * 1024 * 1024;
            let url = Url::parse(&self.image_url).map_err(|_| "无效图片网址")?;
            if !matches!(url.scheme(), "http" | "https") {
                return Err("无效图片网址".into());
            }
            let raw = if encoded.starts_with("data:") {
                let (mime, data) = encoded.split_once(";base64,").ok_or("无效图片数据")?;
                if !mime.starts_with("data:image/") {
                    return Err("无效图片类型".into());
                }
                data
            } else {
                &encoded
            };
            if raw.len() > MAX.div_ceil(3) * 4 {
                return Err("图片超过 32 MiB".into());
            }
            let bytes = STANDARD.decode(raw).map_err(|_| "无效 Base64")?;
            if bytes.len() > MAX {
                return Err("图片超过 32 MiB".into());
            }
            let format = image::guess_format(&bytes).map_err(|_| "无效图片")?;
            image::ImageReader::with_format(std::io::Cursor::new(&bytes), format)
                .into_dimensions()
                .map_err(|_| "图片尺寸无效")?;
            return Ok(bytes);
        }
        if self
            .image_url
            .starts_with("https://api.polyhaven.com/files/")
        {
            return download(&self.image_url).await;
        }
        fetch_with(
            &self.image_url,
            200 * 1024 * 1024,
            &self.page_url,
            reqwest::Client::builder,
        )
        .await
    }

    pub fn existing<C: Cleanup>(&self, db: &Database<C>) -> Result<Option<String>, String> {
        db.conn
            .query_row(
                "SELECT id FROM assets WHERE source_url=?",
                [&self.image_url],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())
    }
    pub fn note(&self) -> String {
        // The synthetic URL is a deduplication key, not a browser attribution.
        if self.image_url.starts_with("folio:generated/") && self.source_site == "Folio" {
            return self.prompt.trim().to_owned();
        }
        let mut parts = vec![];
        for (k, v) in [
            ("标题", &self.title),
            ("Prompt", &self.prompt),
            ("Negative Prompt", &self.negative_prompt),
            ("--sref", &self.sref),
            ("Model", &self.model),
            ("Sampler", &self.sampler),
            ("Seed", &self.seed),
            ("作者", &self.author),
            ("来源", &self.page_url),
            ("原图", &self.image_url),
        ] {
            if !v.is_empty() {
                parts.push(format!("{k} {v}"))
            }
        }
        if self.width > 0 {
            parts.push(format!("{} × {}", self.width, self.height))
        }
        parts.join("\n")
    }
    pub(crate) fn annotate<C: Cleanup>(
        &self,
        db: &Database<C>,
        id: &str,
        drive: Option<&str>,
    ) -> Result<(), String> {
        db.save_palette(id, &self.palette)?;
        let mut tags = self.tags.clone();
        tags.push(self.source_site.clone());
        tags.retain(|s| !s.is_empty());
        let mut seen = std::collections::HashSet::new();
        tags.retain(|tag| seen.insert(tag.clone()));
        db.conn
            .execute(
                "UPDATE assets SET source_url=? WHERE id=?",
                (&self.image_url, id),
            )
            .map_err(|e| e.to_string())?;
        db.update_asset_meta(
            id,
            None,
            None,
            None,
            Some(&tags),
            Some(&self.note()),
            None,
            None,
        )?;
        if drive.is_some() {
            db.set_asset_drive_state(id, drive, "synced")?
        }
        Ok(())
    }
    pub fn folder<C: Cleanup>(&self, db: &Database<C>) -> Result<String, String> {
        if self.folder_id.is_empty() {
            return Ok(String::new());
        }
        db.get_folder_by_id(&self.folder_id)?
            .map(|f| f.relative_path)
            .ok_or("目标文件夹不存在".into())
    }
}
pub fn clip_stem(clip: &Clip) -> String {
    for (source, limit) in [
        (&clip.title, 64),
        (&clip.prompt, 48),
        (&clip.source_site, 64),
    ] {
        let clean: String = source
            .chars()
            .map(|c| {
                if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut stem = String::new();
        for c in clean.trim_matches([' ', '.']).chars().take(limit) {
            // Leave room for the extension and collision suffix on byte-limited filesystems.
            if stem.len() + c.len_utf8() > 232 {
                break;
            }
            stem.push(c);
        }
        let stem = stem.trim_end_matches([' ', '.']);
        let device = stem
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        if stem.is_empty()
            || matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || matches!(
                device.as_bytes(),
                [b'C', b'O', b'M', b'1'..=b'9'] | [b'L', b'P', b'T', b'1'..=b'9']
            )
        {
            continue;
        }
        return stem.to_owned();
    }
    "Folio".into()
}

fn clip_name(stem: &str, ext: &str, n: u32) -> String {
    if n == 1 {
        format!("{stem}.{ext}")
    } else {
        format!("{stem} ({n}).{ext}")
    }
}

pub struct Pending {
    clip: Clip,
    bytes: Vec<u8>,
    folder: String,
    stem: String,
    ext: &'static str,
    number: u32,
    drive: Option<String>,
}
fn video_format(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x1a\x45\xdf\xa3")
        && bytes.len() >= 8
        && bytes[..bytes.len().min(256)]
            .windows(4)
            .any(|w| w == b"webm")
    {
        return Some("webm");
    }
    if bytes.get(4..8)? != b"ftyp" {
        return None;
    }
    match bytes.get(8..12)? {
        b"qt  " => Some("mov"),
        b"isom" | b"mp41" | b"mp42" | b"avc1" | b"M4V " | b"MSNV" | b"dash" | b"3gp4" => {
            Some("mp4")
        }
        brand if brand.starts_with(b"iso") && brand[3].is_ascii_digit() => Some("mp4"),
        _ => None,
    }
}
impl Pending {
    pub async fn prepare(
        root: &Path,
        clip: Clip,
        bytes: Vec<u8>,
        folder: String,
        cloud: bool,
        cloud_client: &mut impl crate::upload::Uploader,
    ) -> Result<Self, String> {
        let poly = clip
            .image_url
            .starts_with("https://api.polyhaven.com/files/");
        let ext = if let Some(ext) = video_format(&bytes) {
            ext
        } else if clip.video {
            return Err("该视频为加密/分片流无法直接下载，请使用「抓取视频当前帧」".into());
        } else if poly && bytes.starts_with(b"glTF") {
            "glb"
        } else if poly && bytes.starts_with(b"Kaydara FBX Binary") {
            "fbx"
        } else if poly && bytes.starts_with(b"BLENDER") {
            "blend"
        } else if clip
            .image_url
            .starts_with("https://ambientcg.com/get?file=")
            && bytes.starts_with(b"PK\x03\x04")
        {
            "zip"
        } else {
            let fmt = image::guess_format(&bytes).map_err(|_| "素材格式不支持或原图不可访问")?;
            image::ImageReader::with_format(std::io::Cursor::new(&bytes), fmt)
                .into_dimensions()
                .map_err(|_| "图片无效或格式不支持")?;
            *fmt.extensions_str().first().ok_or("未知格式")?
        };
        let stem = clip_stem(&clip);
        let mut number = 1u32;
        let drive = if cloud {
            // Cloud-first ingest must not reserve a file on disk before upload.
            let dir = root.join(&folder);
            let name = loop {
                let name = clip_name(&stem, ext, number);
                match dir.join(&name).symlink_metadata() {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => break name,
                    Err(e) => return Err(e.to_string()),
                    Ok(_) => number = number.checked_add(1).ok_or("同名文件过多")?,
                }
            };
            let id = cloud_client
                .upload(&bytes, &name, &folder)
                .await
                .map_err(|e| format!("云盘直传失败，未保存本地文件：{e}"))?;
            if id.trim().is_empty() {
                return Err("云盘未返回文件 ID".into());
            }
            Some(id)
        } else {
            None
        };
        Ok(Self {
            clip,
            bytes,
            folder,
            stem,
            ext,
            number,
            drive,
        })
    }
    pub fn save<C: Cleanup>(
        &self,
        root: &Path,
        db: &Database<C>,
    ) -> Result<(String, bool), String> {
        if let Some(id) = self.clip.existing(db)? {
            return Ok((id, true));
        }
        let dir = root.join(&self.folder);
        if self.clip.folder(db)? != self.folder
            || !dir
                .canonicalize()
                .map_err(|e| e.to_string())?
                .starts_with(root.canonicalize().map_err(|e| e.to_string())?)
        {
            return Err("目标目录无效".into());
        }
        let mut number = self.number;
        let (path, mut file) = loop {
            let path = dir.join(clip_name(&self.stem, self.ext, number));
            match std::fs::File::create_new(&path) {
                Ok(file) => break (path, file),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    number = number.checked_add(1).ok_or("同名文件过多")?;
                }
                Err(e) => return Err(e.to_string()),
            }
        };
        let result = file.write_all(&self.bytes).map_err(|e| e.to_string());
        drop(file);
        let result = result
            .and_then(|_| {
                crate::scanner::index(
                    root,
                    db,
                    vec![path.clone()],
                    false,
                    Some((&self.clip, self.drive.as_deref())),
                )
            })
            .and_then(|v| {
                v.first()
                    .map(|a| (a.id.clone(), false))
                    .ok_or("索引失败".into())
            });
        if result.is_err() {
            let _ = std::fs::remove_file(path);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::VaultDb;
    use axum::{
        body::Bytes,
        extract::DefaultBodyLimit,
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::{post, put},
        Router,
    };
    #[test]
    fn palette_input() {
        assert!(serde_json::from_str::<Clip>("{}")
            .unwrap()
            .palette
            .is_empty());
        let mut values = vec![
            "#ABCDEF".into(),
            "#abcdef".into(),
            "#ghi123".into(),
            "#fff".into(),
            "1234567".into(),
        ];
        values.extend((0..10).map(|n| format!("#{n:06x}")));
        let colors = clean_palette(&values);
        assert_eq!(colors.len(), 8);
        assert_eq!(colors[0], "#abcdef");
        assert_eq!(colors[7], "#000006");
    }
    #[test]
    fn fake_ip_only_for_https_dns() {
        for ip in ["198.18.0.1", "198.19.255.255"] {
            let ip = ip.parse().unwrap();
            assert!(allowed_dns(ip, true));
            assert!(!allowed_dns(ip, false));
            assert!(!public(ip));
        }
        for ip in [
            "10.0.0.1",
            "169.254.169.254",
            "127.0.0.1",
            "100.64.1.2",
            "::ffff:10.0.0.1",
            "::1",
            "fc00::1",
            "fe80::1",
        ] {
            assert!(!allowed_dns(ip.parse().unwrap(), true));
        }
    }
    #[tokio::test]
    async fn private_urls() {
        for u in [
            "file:///etc/passwd",
            "https://localhost",
            "http://host.local.",
            "https://user:pw@example.org",
            "https://198.18.0.1",
            "https://x.localhost",
            "http://127.0.0.1",
            "http://169.254.169.254",
            "https://[::1]",
            "http://[::ffff:127.0.0.1]",
            "http://2130706433",
            "http://100.64.0.1",
            "http://192.168.1.2",
            "http://10.0.0.3",
        ] {
            assert!(download(u).await.is_err(), "{u}");
            assert!(video_response(
                u,
                "https://www.bilibili.com/",
                false,
                None,
                reqwest::Client::builder
            )
            .await
            .is_err());
        }
        assert!(public("8.8.8.8".parse().unwrap()))
    }
    #[tokio::test]
    async fn proxy_preview_rechecks_redirects() {
        use axum::{response::Redirect, routing::get};
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy = format!("http://{}", socket.local_addr().unwrap());
        let app = Router::new()
            .route(
                "/preview",
                get(|headers: HeaderMap| async move {
                    assert!(headers["accept"].to_str().unwrap().contains("image/"));
                    let ua = headers["user-agent"].to_str().unwrap();
                    assert!(ua.contains("Chrome/") && !ua.contains("Folio"));
                    assert_eq!(headers["referer"], "https://midlibrary.io/");
                    assert_eq!(headers["sec-fetch-mode"], "no-cors");
                    assert!(headers.contains_key("accept-language"));
                    "picture"
                }),
            )
            .route(
                "/movie",
                get(|headers: HeaderMap| async move {
                    assert_eq!(headers["referer"], "https://www.bilibili.com/");
                    assert_eq!(headers["sec-fetch-dest"], "video");
                    if let Some(range) = headers.get("range") {
                        assert_eq!(range, "bytes=0-4");
                    }
                    "movie"
                }),
            )
            .route(
                "/redirect",
                get(|| async { Redirect::temporary("http://127.0.0.1/private") }),
            );
        let server = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let builder = || reqwest::Client::builder().proxy(reqwest::Proxy::all(&proxy).unwrap());
        assert_eq!(
            fetch_with(
                "http://cdn.invalid/preview",
                32,
                "https://midlibrary.io/library?page=10",
                builder
            )
            .await
            .unwrap(),
            b"picture"
        );
        assert_eq!(
            fetch_with(
                "http://cdn.invalid/redirect",
                32,
                "https://midlibrary.io/library?page=10",
                builder
            )
            .await
            .unwrap_err(),
            "禁止访问本地地址"
        );
        let page = "https://www.bilibili.com/video/BV123";
        assert_eq!(
            fetch_media("http://cdn.invalid/movie", 5, page, builder, true)
                .await
                .unwrap(),
            b"movie"
        );
        assert!(
            fetch_media("http://cdn.invalid/movie", 4, page, builder, true)
                .await
                .is_err()
        );
        assert_eq!(
            video_response(
                "http://cdn.invalid/movie",
                page,
                false,
                Some("bytes=0-4"),
                builder
            )
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap()
            .as_ref(),
            b"movie"
        );
        assert!(
            video_response("http://cdn.invalid/redirect", page, true, None, builder)
                .await
                .is_err()
        );
        server.abort();
    }
    fn png() -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(vec![]);
        image::DynamicImage::new_rgba8(3, 2)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }
    struct MockDrive {
        client: reqwest::Client,
        endpoint: String,
    }
    impl crate::upload::Transport for MockDrive {
        async fn send(
            &mut self,
            req: reqwest::RequestBuilder,
        ) -> Result<reqwest::Response, String> {
            req.send().await.map_err(|e| e.to_string())
        }
    }
    impl crate::upload::Uploader for MockDrive {
        async fn upload(&mut self, bytes: &[u8], name: &str, _: &str) -> Result<String, String> {
            assert!(!self.endpoint.is_empty());
            crate::upload::upload_bytes(
                &self.client.clone(),
                &self.endpoint.clone(),
                bytes,
                name,
                "parent",
                self,
            )
            .await
        }
    }
    #[tokio::test]
    async fn video_before_disk() {
        struct Drive(bool);
        impl crate::upload::Uploader for Drive {
            async fn upload(&mut self, data: &[u8], name: &str, _: &str) -> Result<String, String> {
                assert!(name.ends_with(video_format(data).unwrap()));
                if self.0 {
                    Ok("remote".into())
                } else {
                    Err("offline".into())
                }
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        for (data, ext) in [
            (b"\x00\x00\x00\x14ftypisom0000mp41".as_slice(), "mp4"),
            (b"\x00\x00\x00\x14ftypqt  0000qt  ", "mov"),
            (b"\x1a\x45\xdf\xa3\x42\x82\x84webm", "webm"),
        ] {
            let clip = Clip {
                video: true,
                image_url: "https://cdn.example/shot".into(),
                ..Default::default()
            };
            assert!(Pending::prepare(
                tmp.path(),
                clip.clone(),
                data.into(),
                String::new(),
                true,
                &mut Drive(false)
            )
            .await
            .is_err());
            let pending = Pending::prepare(
                tmp.path(),
                clip,
                data.into(),
                String::new(),
                true,
                &mut Drive(true),
            )
            .await
            .unwrap();
            assert_eq!(pending.ext, ext);
            assert_eq!(pending.drive.as_deref(), Some("remote"));
            assert_eq!(pending.bytes, data);
        }
        assert_eq!(video_format(b"0000ftypavif"), None);
        let mut local = Clip {
            video: true,
            image_url: "http://127.0.0.1/a.mp4".into(),
            ..Default::default()
        };
        assert!(local.bytes().await.unwrap_err().contains("本地"));
    }
    #[tokio::test]
    async fn drive_before_disk() {
        for (large, fail) in [(false, false), (true, false), (false, true), (true, true)] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().join("vault");
            std::fs::create_dir(&root).unwrap();
            let db = VaultDb::open(&temp.path().join("db")).unwrap();
            let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = format!("http://{}/files", socket.local_addr().unwrap());
            let session = format!("{endpoint}/session");
            let mut data = png();
            if large {
                data.resize(6 * 1024 * 1024, 4)
            }
            let first = root.clone();
            let second = root.clone();
            let router = Router::new()
                .route(
                    "/files",
                    post(move |h: HeaderMap, b: Bytes| async move {
                        assert_eq!(std::fs::read_dir(first).unwrap().count(), 0);
                        if large {
                            return (StatusCode::OK, [("Location", session)]).into_response();
                        }
                        assert!(h["content-type"]
                            .to_str()
                            .unwrap()
                            .starts_with("multipart/related"));
                        assert!(b.windows(8).any(|s| s == &png()[..8]));
                        if fail {
                            return StatusCode::FORBIDDEN.into_response();
                        }
                        r#"{"id":"drive"}"#.into_response()
                    }),
                )
                .route(
                    "/files/session",
                    put(move |h: HeaderMap, b: Bytes| {
                        let dir = second.clone();
                        async move {
                            assert_eq!(std::fs::read_dir(dir).unwrap().count(), 0);
                            if h["content-range"] == "bytes 0-4194303/6291456" {
                                assert_eq!(b.len(), 4194304);
                                return (
                                    StatusCode::PERMANENT_REDIRECT,
                                    [("Range", "bytes=0-4194303")],
                                )
                                    .into_response();
                            }
                            assert_eq!(h["content-range"], "bytes 4194304-6291455/6291456");
                            assert_eq!(b.len(), 2097152);
                            if fail {
                                return StatusCode::FORBIDDEN.into_response();
                            }
                            r#"{"id":"drive"}"#.into_response()
                        }
                    }),
                )
                .layer(DefaultBodyLimit::max(8 * 1024 * 1024));
            let task = tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
            let client = reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(8))
                .build()
                .unwrap();
            let clip = Clip {
                image_url: "https://example.org/a".into(),
                prompt: "sky".into(),
                sref: "12".into(),
                source_site: "MidLibrary".into(),
                palette: vec!["#CC625A".into(), "#cc625a".into(), "bad".into()],
                ..Default::default()
            };
            let result = Pending::prepare(
                &root,
                clip,
                data.clone(),
                String::new(),
                true,
                &mut MockDrive { client, endpoint },
            )
            .await;
            task.abort();
            assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
            if fail {
                assert!(result.is_err());
                assert!(db.list_assets().unwrap().is_empty());
                continue;
            }
            let pending = result.unwrap();
            let (id, duplicate) = pending.save(&root, &db).unwrap();
            assert!(!duplicate);
            let a = db.get_asset(&id).unwrap().unwrap();
            assert_eq!(a.drive_file_id.as_deref(), Some("drive"));
            assert_eq!(a.sync_status, "synced");
            assert_eq!(std::fs::read(a.abs_path).unwrap(), data);
            assert!(a.note.contains("Prompt sky\n--sref 12"));
            assert_eq!(a.tags, ["MidLibrary"]);
            assert_eq!(a.palette, ["#cc625a"]);
            crate::enrichment::enrich(&db, &mut db.list_assets().unwrap(), |_| {}).unwrap();
            assert_eq!(db.get_asset(&id).unwrap().unwrap().palette, ["#cc625a"]);
            assert_eq!(pending.save(&root, &db).unwrap(), (id, true));
            assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1)
        }
    }
    #[test]
    fn staged_notes() {
        let mut clip = Clip {
            image_url: "folio:generated/1".into(),
            source_site: "Folio".into(),
            ..Default::default()
        };
        assert!(clip.note().is_empty());
        clip.prompt = "夜色".into();
        assert_eq!(clip.note(), "夜色");
        clip.image_url = "https://example.org/image".into();
        clip.author = "作者名".into();
        assert!(clip.note().contains("Prompt 夜色\n作者 作者名"));
    }
    #[test]
    fn readable_stems() {
        let mut clip = Clip::default();
        assert_eq!(clip_stem(&clip), "Folio");
        clip.source_site = "site".into();
        assert_eq!(clip_stem(&clip), "site");
        clip.prompt = "海".repeat(80);
        assert_eq!(clip_stem(&clip), "海".repeat(48));
        for name in ["con", "PRN", "NUL.txt", "AUX", "com1", "LPT9", "..."] {
            clip.title = name.into();
            assert_eq!(clip_stem(&clip), "海".repeat(48));
        }
        clip.title = " ...春\\/:*?\"<>|\n 风  . ".into();
        assert_eq!(clip_stem(&clip), "春 风");
        clip.title = "风".repeat(200);
        assert_eq!(clip_stem(&clip), "风".repeat(64));
    }

    #[tokio::test]
    async fn cloud_name_and_late_collision() {
        struct Drive;
        impl crate::upload::Uploader for Drive {
            async fn upload(&mut self, _: &[u8], name: &str, _: &str) -> Result<String, String> {
                assert_eq!(name, "云海 (2).png");
                Ok("drive".into())
            }
        }
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let db = VaultDb::open(&root.join("db")).unwrap();
        let clip = Clip {
            title: "云海".into(),
            image_url: "https://example.org/cloud".into(),
            ..Default::default()
        };
        std::fs::write(root.join("云海.png"), b"first").unwrap();
        let pending = Pending::prepare(root, clip, png(), String::new(), true, &mut Drive)
            .await
            .unwrap();
        let second = root.join("云海 (2).png");
        assert!(!second.exists());
        std::fs::write(&second, b"second").unwrap();
        pending.save(root, &db).unwrap();
        assert_eq!(std::fs::read(second).unwrap(), b"second");
        assert_eq!(std::fs::read(root.join("云海 (3).png")).unwrap(), png());
    }

    #[tokio::test]
    async fn same_title_distinct_sources() {
        let tmp = tempfile::tempdir().unwrap();
        let db = VaultDb::open(&tmp.path().join("db")).unwrap();
        let mut drive = MockDrive {
            client: reqwest::Client::new(),
            endpoint: String::new(),
        };
        for n in 1..=3 {
            let clip = Clip {
                image_url: format!("https://example.org/{n}"),
                title: "春风".into(),
                ..Default::default()
            };
            let mut bytes = png();
            bytes.push(n);
            let pending =
                Pending::prepare(tmp.path(), clip, bytes, String::new(), false, &mut drive)
                    .await
                    .unwrap();
            assert!(!pending.save(tmp.path(), &db).unwrap().1);
        }
        for (i, name) in ["春风.png", "春风 (2).png", "春风 (3).png"]
            .iter()
            .enumerate()
        {
            assert_eq!(
                std::fs::read(tmp.path().join(name)).unwrap().last(),
                Some(&(i as u8 + 1))
            );
        }
    }

    #[tokio::test]
    async fn local_first() {
        let tmp = tempfile::tempdir().unwrap();
        let db = VaultDb::open(&tmp.path().join("db")).unwrap();
        let p = Pending::prepare(
            tmp.path(),
            Clip::default(),
            png(),
            String::new(),
            false,
            &mut MockDrive {
                client: reqwest::Client::new(),
                endpoint: String::new(),
            },
        )
        .await
        .unwrap();
        let (id, _) = p.save(tmp.path(), &db).unwrap();
        assert_eq!(db.get_asset(&id).unwrap().unwrap().sync_status, "local");
    }
}

#[test]
fn browser_headers() {
    let url = Url::parse("https://cdn.example.org/x").unwrap();
    let h = image_headers("https://midlibrary.io/library?page=10#topshelf", &url);
    assert_eq!(h["referer"], "https://midlibrary.io/");
    assert_eq!(h["sec-fetch-dest"], "image");
    assert_eq!(
        image_headers("", &url)["referer"],
        "https://cdn.example.org/"
    );
}

#[tokio::test]
async fn raw_base64_validates_before_upload() {
    use base64::Engine;
    let image = include_bytes!("../../../src-tauri/icons/32x32.png");
    let mut clip = Clip {
        image_url: "https://cdn.example.org/a".into(),
        image_base64: Some(base64::engine::general_purpose::STANDARD.encode(image)),
        ..Default::default()
    };
    assert_eq!(clip.bytes().await.unwrap(), image);
    assert!(clip.image_base64.is_none());
    for raw in [
        "data:text/plain;base64,AA==",
        "invalid!",
        "iVBORw0KGgo=",
        "AA==",
    ] {
        clip.image_base64 = Some(raw.into());
        assert!(clip.bytes().await.is_err());
    }
}

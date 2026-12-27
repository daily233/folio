use crate::commands::VaultRuntime;
use axum::{
    body::Body,
    extract::{Path, RawQuery, State},
    http::{header, HeaderMap, Method, Response, StatusCode},
    routing::get,
    Router,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

pub type Runtime = Arc<Mutex<Option<VaultRuntime>>>;
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    base_url: String,
    token: String,
    #[serde(skip)]
    targets: Arc<RwLock<Targets>>,
}

pub fn start(runtime: Runtime) -> std::io::Result<Info> {
    let socket = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    socket.set_nonblocking(true)?;
    let info = Info {
        base_url: format!("http://{}", socket.local_addr()?),
        targets: Default::default(),
        token: uuid::Uuid::new_v4().simple().to_string(),
    };
    let router = Router::new()
        .route("/media/{id}", get(stream))
        .route("/thumb/{id}", get(thumb))
        .with_state((
            runtime,
            format!("token={}", info.token),
            info.targets.clone(),
        ));
    tauri::async_runtime::spawn(async move {
        if let Ok(listener) = tokio::net::TcpListener::from_std(socket) {
            let _ = axum::serve(listener, router).await;
        }
    });
    Ok(info)
}

async fn thumb(
    State((runtime, key, _)): State<ServerState>,
    Path(id): Path<String>,
    RawQuery(query): RawQuery,
) -> Result<Response<Body>, StatusCode> {
    let mut fields = query.as_deref().unwrap_or_default().split('&');
    if fields.next() != Some(key.as_str()) || fields.any(|s| !s.starts_with("v=")) {
        return Err(StatusCode::FORBIDDEN);
    }
    // Bound concurrent decodes of large originals independently of media streams.
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let permit = SLOTS
        .acquire()
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let path = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        crate::thumbnails::thumbnail(&runtime, &id)
    })
    .await
    .ok()
    .flatten()
    .ok_or(StatusCode::NOT_FOUND)?;
    let mime = match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    };
    let file = tokio::fs::File::open(path)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    let len = file
        .metadata()
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?
        .len();
    Ok(Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::CONTENT_LENGTH, len)
        .body(Body::from_stream(ReaderStream::new(file)))
        .unwrap())
}

fn mime(format: &str) -> &'static str {
    match format {
        "MP4" | "M4V" => "video/mp4",
        "MOV" => "video/quicktime",
        "WEBM" => "video/webm",
        "MKV" => "video/x-matroska",
        "AVI" => "video/x-msvideo",
        "WMV" => "video/x-ms-wmv",
        "FLV" => "video/x-flv",
        "TS" => "video/mp2t",
        "MP3" => "audio/mpeg",
        "WAV" => "audio/wav",
        "AAC" => "audio/aac",
        "M4A" => "audio/mp4",
        "FLAC" => "audio/flac",
        "OGG" => "audio/ogg",
        "AIFF" => "audio/aiff",
        _ => "application/octet-stream",
    }
}

// Half-open byte interval. Reject multipart requests and empty ranges.
fn interval(value: &str, len: u64) -> Option<(u64, u64)> {
    let (a, b) = value.strip_prefix("bytes=")?.split_once('-')?;
    let number = |s: &str| {
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse::<u64>().ok())
            .flatten()
    };
    let (start, end) = if a.is_empty() {
        (len.saturating_sub(number(b)?), len)
    } else {
        (
            number(a)?,
            if b.is_empty() {
                len
            } else {
                number(b)?.saturating_add(1).min(len)
            },
        )
    };
    (start < end).then_some((start, end))
}

type ServerState = (Runtime, String, Arc<RwLock<Targets>>);

#[derive(Default)]
struct Targets {
    epoch: u64,
    entries: HashMap<String, Arc<StreamTarget>>,
}

struct StreamTarget {
    path: PathBuf,
    mime: &'static str,
    identity: (u64, u64),
}

impl Info {
    // Called with the vault mutex held, before changing paths or replacing the vault.
    pub(crate) fn invalidate(&self) {
        let mut cache = self.targets.write().unwrap();
        cache.epoch = cache.epoch.wrapping_add(1);
        cache.entries.clear();
    }
}

// Check the opened handle, so replacing a cached path with a link cannot
// silently redirect later ranges to a different file outside the vault.
#[cfg(unix)]
fn identity(_: &File, meta: &std::fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((meta.dev(), meta.ino()))
}

#[cfg(windows)]
fn identity(file: &File, _: &std::fs::Metadata) -> Option<(u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: file owns a live handle and info is writable for the duration of the call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return None;
    }
    let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
    (index != 0).then_some((info.dwVolumeSerialNumber as u64, index))
}

async fn open_file(path: &std::path::Path) -> Result<(File, std::fs::Metadata), StatusCode> {
    let file = File::open(path).await.map_err(|_| StatusCode::NOT_FOUND)?;
    let meta = file.metadata().await.map_err(|_| StatusCode::NOT_FOUND)?;
    if !meta.is_file() {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok((file, meta))
}

async fn open_media(
    runtime: Runtime,
    targets: Arc<RwLock<Targets>>,
    id: String,
) -> Result<(File, u64, &'static str), StatusCode> {
    let cached = targets.read().unwrap().entries.get(&id).cloned();
    if let Some(target) = cached {
        let is_current = |cache: &Targets| {
            cache
                .entries
                .get(&id)
                .is_some_and(|v| Arc::ptr_eq(v, &target))
        };
        if let Ok((file, meta)) = open_file(&target.path).await {
            if identity(&file, &meta) == Some(target.identity)
                && is_current(&targets.read().unwrap())
            {
                return Ok((file, meta.len(), target.mime));
            }
        }
        let mut cache = targets.write().unwrap();
        if is_current(&cache) {
            cache.entries.remove(&id);
        }
    }

    // One cold lookup, also used to recover from a stale or missing file.
    // Never hold a cache lock while waiting for SQLite or filesystem I/O.
    let lookup = targets.clone();
    let (id, epoch, path, content_type) = tokio::task::spawn_blocking(move || {
        let (root, asset, epoch) = {
            let guard = runtime
                .lock()
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let rt = guard.as_ref().ok_or(StatusCode::NOT_FOUND)?;
            let asset = rt
                .db
                .get_asset(&id)
                .ok()
                .flatten()
                .ok_or(StatusCode::NOT_FOUND)?;
            (rt.root_path.clone(), asset, lookup.read().unwrap().epoch)
        };
        if !matches!(asset.file_type.as_str(), "video" | "audio") {
            return Err(StatusCode::NOT_FOUND);
        }
        let path = std::fs::canonicalize(asset.abs_path).map_err(|_| StatusCode::NOT_FOUND)?;
        let root = root.canonicalize().map_err(|_| StatusCode::NOT_FOUND)?;
        if !path.starts_with(root) {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok((id, epoch, path, mime(&asset.format)))
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)??;
    let (file, meta) = open_file(&path).await?;
    let file_id = identity(&file, &meta);
    let mut cache = targets.write().unwrap();
    // A concurrent rescan or vault switch must not resurrect the old target.
    if cache.epoch != epoch {
        return Err(StatusCode::NOT_FOUND);
    }
    if let Some(identity) = file_id {
        if cache.entries.len() >= 512 {
            cache.entries.clear();
        }
        cache.entries.insert(
            id,
            Arc::new(StreamTarget {
                path,
                mime: content_type,
                identity,
            }),
        );
    }
    Ok((file, meta.len(), content_type))
}

async fn stream(
    State((runtime, key, targets)): State<ServerState>,
    Path(id): Path<String>,
    RawQuery(query): RawQuery,
    method: Method,
    headers: HeaderMap,
) -> Result<Response<Body>, StatusCode> {
    if query.as_ref() != Some(&key) {
        return Err(StatusCode::FORBIDDEN);
    }
    let (mut file, len, content_type) = open_media(runtime, targets, id).await?;
    let mut response = Response::builder()
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::CONTENT_TYPE, content_type);
    let (start, end) = if let Some(range) = headers.get(header::RANGE) {
        let Some((a, b)) = range
            .to_str()
            .ok()
            .and_then(|v| interval(v, len))
            .filter(|_| headers.get_all(header::RANGE).iter().count() == 1)
        else {
            return Ok(response
                .status(416)
                .header(header::CONTENT_RANGE, format!("bytes */{len}"))
                .body(Body::empty())
                .unwrap());
        };
        response = response
            .status(206)
            .header(header::CONTENT_RANGE, format!("bytes {a}-{}/{len}", b - 1));
        (a, b)
    } else {
        (0, len)
    };
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        if start > 0 {
            file.seek(std::io::SeekFrom::Start(start))
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        }
        Body::from_stream(ReaderStream::with_capacity(
            file.take(end - start),
            512 * 1024,
        ))
    };
    Ok(response
        .header(header::CONTENT_LENGTH, end - start)
        .body(body)
        .unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (tempfile::TempDir, Runtime, Info, String) {
        let tmp = tempfile::tempdir().unwrap();
        let db = crate::db::VaultDb::open(&tmp.path().join("db")).unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("test.mp4"), b"0123456789").unwrap();
        crate::scanner::scan_vault(&root, &db).unwrap();
        let id = db.list_assets().unwrap()[0].id.clone();
        let runtime = Arc::new(Mutex::new(Some(VaultRuntime {
            root_path: root,
            db,
            _watcher: None,
        })));
        let info = start(runtime.clone()).unwrap();
        (tmp, runtime, info, id)
    }

    #[tokio::test]
    async fn ranges_reuse_target_and_refresh_length_until_invalidated() {
        let (tmp, runtime, info, id) = setup();
        let url = format!("{}/media/{id}?token={}", info.base_url, info.token);
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let range = || client.get(&url).header("Range", "bytes=1-3");
        assert_eq!(range().send().await.unwrap().text().await.unwrap(), "123");
        let first = info.targets.read().unwrap().entries[&id].clone();
        let path = tmp.path().join("vault/test.mp4");
        std::fs::write(&path, b"0123456789abc").unwrap();
        for _ in 0..32 {
            let resp = range().send().await.unwrap();
            assert_eq!(resp.status(), 206);
            assert_eq!(resp.headers()["cache-control"], "no-store");
            assert_eq!(resp.headers()["content-range"], "bytes 1-3/13");
            assert_eq!(resp.text().await.unwrap(), "123");
            assert!(Arc::ptr_eq(
                &first,
                &info.targets.read().unwrap().entries[&id]
            ));
        }
        {
            let guard = runtime.lock().unwrap();
            info.invalidate();
            let db = &guard.as_ref().unwrap().db;
            db.delete_rows(&db.list_assets().unwrap()).unwrap();
        }
        // The old file is deliberately still readable, but is no longer indexed.
        assert!(path.is_file());
        assert_eq!(range().send().await.unwrap().status(), 404);
        assert!(info.targets.read().unwrap().entries.is_empty());
    }

    #[tokio::test]
    async fn missing_cached_file_retries_index_once_and_evicts_on_delete() {
        let (tmp, runtime, info, id) = setup();
        let url = format!("{}/media/{id}?token={}", info.base_url, info.token);
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        assert_eq!(client.head(&url).send().await.unwrap().status(), 200);
        let moved = tmp.path().join("vault/moved.mp4");
        std::fs::rename(tmp.path().join("vault/test.mp4"), &moved).unwrap();
        runtime
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .db
            .update_asset_meta(
                &id,
                Some("moved.mp4"),
                Some("moved.mp4"),
                moved.to_str(),
                None,
                None,
                None,
                None,
            )
            .unwrap();
        let resp = client
            .get(&url)
            .header("Range", "bytes=2-3")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.text().await.unwrap(), "23");
        assert_eq!(
            info.targets.read().unwrap().entries[&id].path,
            moved.canonicalize().unwrap()
        );
        std::fs::remove_file(moved).unwrap();
        assert_eq!(client.get(&url).send().await.unwrap().status(), 404);
        assert!(info.targets.read().unwrap().entries.is_empty());
    }

    #[tokio::test]
    async fn switching_vault_does_not_serve_previous_files() {
        let (tmp, runtime, info, id) = setup();
        let url = format!("{}/media/{id}?token={}", info.base_url, info.token);
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        assert_eq!(client.head(&url).send().await.unwrap().status(), 200);
        let root = tmp.path().join("other");
        std::fs::create_dir(&root).unwrap();
        let db = crate::db::VaultDb::open(&tmp.path().join("other-db")).unwrap();
        {
            let mut guard = runtime.lock().unwrap();
            info.invalidate();
            *guard = Some(VaultRuntime {
                root_path: root,
                db,
                _watcher: None,
            });
        }
        assert_eq!(client.get(&url).send().await.unwrap().status(), 404);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn replaced_cached_path_cannot_redirect_outside_vault() {
        let (tmp, _runtime, info, id) = setup();
        let url = format!("{}/media/{id}?token={}", info.base_url, info.token);
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        assert_eq!(client.head(&url).send().await.unwrap().status(), 200);
        let path = tmp.path().join("vault/test.mp4");
        let outside = tmp.path().join("outside.mp4");
        std::fs::write(&outside, b"outside").unwrap();
        std::fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(outside, path).unwrap();
        assert_eq!(client.get(&url).send().await.unwrap().status(), 403);
        assert!(info.targets.read().unwrap().entries.is_empty());
    }

    #[tokio::test]
    async fn authenticated_stream() {
        let (_tmp, _runtime, info, id) = setup();
        let url = format!("{}/media/{id}?token={}", info.base_url, info.token);
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        assert_eq!(
            client.get(format!("{url}x")).send().await.unwrap().status(),
            403
        );
        let head = client.head(&url).send().await.unwrap();
        assert_eq!(head.headers()["content-length"], "10");
        assert_eq!(head.headers()["content-type"], "video/mp4");
        let full = client.get(&url).send().await.unwrap();
        assert_eq!(full.status(), 200);
        assert_eq!(full.text().await.unwrap(), "0123456789");
        for (range, expected, content) in [
            ("2-4", "234", "2-4"),
            ("8-", "89", "8-9"),
            ("-3", "789", "7-9"),
            ("6-99", "6789", "6-9"),
        ] {
            let resp = client
                .get(&url)
                .header("Range", format!("bytes={range}"))
                .send()
                .await
                .unwrap();
            assert_eq!(resp.status(), 206);
            assert_eq!(
                resp.headers()["content-range"],
                format!("bytes {content}/10")
            );
            assert_eq!(resp.text().await.unwrap(), expected);
        }
        assert_eq!(
            client
                .get(url)
                .header("Range", "bytes=10-")
                .send()
                .await
                .unwrap()
                .status(),
            416
        );
    }
}

use crate::commands::VaultRuntime;
use axum::{
    body::Body,
    extract::{Path, RawQuery, State},
    http::{header, HeaderMap, Method, Response, StatusCode},
    routing::get,
    Router,
};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

pub type Runtime = Arc<Mutex<Option<VaultRuntime>>>;
#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    base_url: String,
    token: String,
}

pub fn start(runtime: Runtime) -> std::io::Result<Info> {
    let socket = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    socket.set_nonblocking(true)?;
    let info = Info {
        base_url: format!("http://{}", socket.local_addr()?),
        token: uuid::Uuid::new_v4().simple().to_string(),
    };
    let router = Router::new()
        .route("/media/{id}", get(stream))
        .route("/thumb/{id}", get(thumb))
        .with_state((runtime, format!("token={}", info.token)));
    tauri::async_runtime::spawn(async move {
        if let Ok(listener) = tokio::net::TcpListener::from_std(socket) {
            let _ = axum::serve(listener, router).await;
        }
    });
    Ok(info)
}

async fn thumb(
    State((runtime, key)): State<(Runtime, String)>,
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

async fn stream(
    State((runtime, key)): State<(Runtime, String)>,
    Path(id): Path<String>,
    RawQuery(query): RawQuery,
    method: Method,
    headers: HeaderMap,
) -> Result<Response<Body>, StatusCode> {
    if query.as_ref() != Some(&key) {
        return Err(StatusCode::FORBIDDEN);
    }
    let (root, asset) = tokio::task::spawn_blocking(move || {
        let guard = runtime.lock().ok()?;
        let rt = guard.as_ref()?;
        Some((rt.root_path.clone(), rt.db.get_asset(&id).ok()??))
    })
    .await
    .ok()
    .flatten()
    .ok_or(StatusCode::NOT_FOUND)?;
    if !matches!(asset.file_type.as_str(), "video" | "audio") {
        return Err(StatusCode::NOT_FOUND);
    }
    let path = tokio::fs::canonicalize(asset.abs_path)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    if !path.starts_with(
        tokio::fs::canonicalize(root)
            .await
            .map_err(|_| StatusCode::NOT_FOUND)?,
    ) {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    let meta = file.metadata().await.map_err(|_| StatusCode::NOT_FOUND)?;
    if !meta.is_file() {
        return Err(StatusCode::NOT_FOUND);
    }
    let len = meta.len();
    let mut response = Response::builder()
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::CONTENT_TYPE, mime(&asset.format));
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
            256 * 1024,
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
    #[tokio::test]
    async fn authenticated_stream() {
        let tmp = tempfile::tempdir().unwrap();
        let db = crate::db::VaultDb::open(&tmp.path().join("db")).unwrap();
        let root = tmp.path().join("vault");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("test.mp4"), b"0123456789").unwrap();
        crate::scanner::scan_vault(&root, &db).unwrap();
        let id = db.list_assets().unwrap()[0].id.clone();
        let info = start(Arc::new(Mutex::new(Some(VaultRuntime {
            root_path: root,
            db,
            _watcher: None,
        }))))
        .unwrap();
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

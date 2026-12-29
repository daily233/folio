use crate::{media, video};
use axum::{
    Router,
    body::{Body, Bytes},
    extract::State,
    http::{HeaderMap, Method, StatusCode, header::*},
    response::Response,
    routing::get,
};
use folio_core::{clip, discover};
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct Source {
    pub url: String,
    pub page: String,
    #[cfg(test)]
    pub proxy: Option<reqwest::Proxy>,
}
impl Source {
    async fn request(&self, head: bool, range: Option<&str>) -> Result<reqwest::Response, String> {
        clip::video_response(&self.url, &self.page, head, range, || {
            let builder = reqwest::Client::builder();
            #[cfg(test)]
            if let Some(proxy) = &self.proxy {
                return builder.proxy(proxy.clone());
            }
            builder
        })
        .await
    }
}

struct Stream {
    source: Source,
    mime: String,
    size: u64,
    prefix: Bytes,
    seekable: bool,
}
pub(super) struct Server {
    pub audio: Option<video::StreamUrl>,
    _url: video::StreamUrl,
    _stop: tokio::sync::oneshot::Sender<()>,
}

fn content_range(headers: &HeaderMap) -> Option<(u64, u64, u64)> {
    let (span, total) = headers
        .get(CONTENT_RANGE)?
        .to_str()
        .ok()?
        .strip_prefix("bytes ")?
        .split_once('/')?;
    let (first, last) = span.split_once('-')?;
    let (first, last, total) = (first.parse().ok()?, last.parse().ok()?, total.parse().ok()?);
    (first <= last && last < total).then_some((first, last, total))
}
pub(super) fn range(value: &str, size: u64) -> Option<(u64, u64)> {
    let (a, b) = value.strip_prefix("bytes=")?.split_once('-')?;
    let first = if a.is_empty() {
        size.saturating_sub(b.parse().ok()?)
    } else {
        a.parse().ok()?
    };
    let last = if a.is_empty() || b.is_empty() {
        size - 1
    } else {
        b.parse::<u64>().ok()?.min(size - 1)
    };
    (first <= last).then_some((first, last))
}
pub(super) fn format(bytes: &[u8], url: &str) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return Some(("webm", "video/webm"));
    }
    if bytes.len() < 12
        || !matches!(
            bytes.get(4..8),
            Some(b"ftyp" | b"moov" | b"mdat" | b"free" | b"wide")
        )
    {
        return None;
    }
    if bytes.get(8..12) == Some(b"qt  ") || discover::video_extension(url) == Some("mov") {
        Some(("mov", "video/quicktime"))
    } else {
        Some(("mp4", "video/mp4"))
    }
}
fn length(headers: &HeaderMap) -> Option<u64> {
    headers.get(CONTENT_LENGTH)?.to_str().ok()?.parse().ok()
}
async fn prepare(source: Source, audio: bool) -> Result<(Arc<Stream>, &'static str), String> {
    let mut response = source.request(false, Some("bytes=0-65535")).await?;
    let invalid = "站点未返回可播放的视频";
    let (size, count, seekable) = match response.status() {
        StatusCode::PARTIAL_CONTENT => {
            let (0, end, total) = content_range(response.headers()).ok_or(invalid)? else {
                return Err(invalid.into());
            };
            if end >= 65536 {
                return Err(invalid.into());
            }
            (total, end + 1, true)
        }
        StatusCode::OK => {
            let size = length(response.headers()).ok_or(invalid)?;
            (size, size.min(65536), false)
        }
        _ => return Err(invalid.into()),
    };
    let mut prefix = Vec::with_capacity(count as usize);
    while prefix.len() < count as usize {
        let chunk = response
            .chunk()
            .await
            .map_err(|_| "视频读取中断")?
            .ok_or(invalid)?;
        prefix.extend_from_slice(&chunk[..chunk.len().min(count as usize - prefix.len())]);
    }
    let (ext, default) = format(&prefix, &source.url).ok_or(invalid)?;
    let mime = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .filter(|v| v.starts_with("video/"))
        .unwrap_or(default)
        .to_owned();
    let state = Arc::new(Stream {
        source,
        mime: if audio { "audio/mp4".into() } else { mime },
        size,
        prefix: prefix.into(),
        seekable,
    });
    Ok((state, ext))
}
pub(super) async fn open(
    source: Source,
    audio_url: Option<String>,
    title: String,
) -> Result<(Arc<folio_core::models::Asset>, Server), String> {
    let audio = audio_url.map(|url| Source {
        url,
        ..source.clone()
    });
    let (state, ext) = prepare(source, false).await?;
    let size = state.size;
    let token = uuid::Uuid::new_v4();
    let path = if ext == "webm" {
        format!("/{token}/video.webm")
    } else {
        format!("/{token}/video")
    };

    let socket = std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    socket.set_nonblocking(true).map_err(|e| e.to_string())?;
    let addr = socket.local_addr().map_err(|e| e.to_string())?;
    let url = format!("http://{addr}{path}");
    let mut asset = media::local_record(
        std::path::Path::new(&format!("{token}.{ext}")),
        title,
        "video",
        ext.to_uppercase(),
        size,
    );
    asset.abs_path = url.clone();
    let mut router = Router::new().route(&path, get(serve).with_state(state));
    let audio = if let Some(source) = audio {
        let (audio, _) = prepare(source, true).await?;
        let path = format!("/{token}/audio");
        router = router.route(&path, get(serve).with_state(audio));
        Some(video::StreamUrl::register(format!("http://{addr}{path}")))
    } else {
        None
    };
    let (stop, closed) = tokio::sync::oneshot::channel();
    // Axum spawns a task per connection. Dropping this private runtime also
    // cancels established readers, including blocked upstream body reads.
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    std::thread::Builder::new()
        .name("explore-stream".into())
        .spawn(move || {
            rt.block_on(async move {
                let Ok(listener) = tokio::net::TcpListener::from_std(socket) else {
                    return;
                };
                tokio::select! {
                    _=closed=>{},
                    _=axum::serve(listener,router)=>{},
                }
            });
        })
        .map_err(|e| e.to_string())?;
    Ok((
        Arc::new(asset),
        Server {
            _url: video::StreamUrl::register(url),
            audio,
            _stop: stop,
        },
    ))
}

async fn serve(
    State(s): State<Arc<Stream>>,
    method: Method,
    headers: HeaderMap,
) -> Result<Response, StatusCode> {
    let head = method == Method::HEAD;
    let bad = StatusCode::BAD_GATEWAY;
    let requested = if s.seekable
        && let Some(value) = headers.get(RANGE)
    {
        let Some(span) = value.to_str().ok().and_then(|v| range(v, s.size)) else {
            return Ok(Response::builder()
                .status(416)
                .header(CONTENT_RANGE, format!("bytes */{}", s.size))
                .body(Body::empty())
                .unwrap());
        };
        Some(span)
    } else {
        None
    };
    let mut out = Response::builder()
        .header(CONTENT_TYPE, &s.mime)
        .header(ACCEPT_RANGES, if s.seekable { "bytes" } else { "none" })
        .header(CACHE_CONTROL, "no-store");
    let (first, last) = requested.unwrap_or((0, s.size - 1));
    let mut span = requested;
    let body = if last < s.prefix.len() as u64 {
        if head {
            Body::empty()
        } else {
            Body::from(s.prefix.slice(first as usize..=last as usize))
        }
    } else {
        let value = requested.map(|_| format!("bytes={first}-{last}"));
        let upstream = s
            .source
            .request(head, value.as_deref())
            .await
            .map_err(|_| bad)?;
        let expected = match upstream.status() {
            StatusCode::PARTIAL_CONTENT => {
                let (a, b, total) = content_range(upstream.headers()).ok_or(bad)?;
                if requested.is_none() || a != first || b > last || total != s.size {
                    return Err(bad);
                }
                span = Some((a, b));
                b - a + 1
            }
            StatusCode::OK => {
                span = None;
                s.size
            }
            _ => return Err(bad),
        };
        if length(upstream.headers()).is_some_and(|n| n != expected) {
            return Err(bad);
        }
        if head {
            Body::empty()
        } else {
            Body::from_stream(upstream.bytes_stream())
        }
    };
    let len = if let Some((a, b)) = span {
        out = out
            .status(206)
            .header(CONTENT_RANGE, format!("bytes {a}-{b}/{}", s.size));
        b - a + 1
    } else {
        s.size
    };
    out.header(CONTENT_LENGTH, len).body(body).map_err(|_| bad)
}

use super::*;
use reqwest::{header, Client, RequestBuilder};
use std::time::Instant;
use tokio::sync::Mutex;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
#[derive(Clone)]
struct Session {
    cookie: String,
    csrf: String,
}
type Cache = Mutex<Option<(Instant, Session)>>;
static BILI: Cache = Mutex::const_new(None);
static PIN: Cache = Mutex::const_new(None);

async fn session(http: &Client, bili: bool) -> Result<Session, String> {
    let url = if bili {
        "https://api.bilibili.com/x/frontend/finger/spi"
    } else {
        "https://www.pinterest.com/ideas/"
    };
    let mut cache = if bili { &BILI } else { &PIN }.lock().await;
    if let Some((at, s)) = &*cache {
        if at.elapsed() < Duration::from_secs(900) {
            return Ok(s.clone());
        }
    }
    let s = bootstrap(http, url, bili).await?;
    *cache = Some((Instant::now(), s.clone()));
    Ok(s)
}
async fn bootstrap(http: &Client, url: &str, bili: bool) -> Result<Session, String> {
    let r = http
        .get(url)
        .header(header::USER_AGENT, UA)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "会话连接失败")?;
    let s = if bili {
        let v = r.json::<Value>().await.map_err(|_| "会话无效")?;
        let id = |key: &str| {
            v["data"][key]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("缺少设备标识")
        };
        Session {
            cookie: format!("buvid3={}; buvid4={}", id("b_3")?, id("b_4")?),
            csrf: String::new(),
        }
    } else {
        let cookies: Vec<_> = r
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|h| h.to_str().ok()?.split(';').next())
            .collect();
        let csrf = cookies
            .iter()
            .find_map(|s| s.strip_prefix("csrftoken="))
            .ok_or("缺少 CSRF 令牌")?
            .into();
        Session {
            cookie: cookies.join("; "),
            csrf,
        }
    };
    Ok(s)
}
pub(super) async fn request(
    http: &Client,
    url: &str,
    bili: bool,
    q: &str,
    page: u32,
    cursor: Option<&str>,
) -> Result<RequestBuilder, String> {
    let s = session(http, bili).await?;
    Ok(search_request(http, url, bili, q, page, cursor, s))
}
fn search_request(
    http: &Client,
    url: &str,
    bili: bool,
    q: &str,
    page: u32,
    cursor: Option<&str>,
    s: Session,
) -> RequestBuilder {
    let req = http
        .get(url)
        .header(header::USER_AGENT, UA)
        .header(header::COOKIE, s.cookie);
    if bili {
        return req
            .header(header::REFERER, "https://search.bilibili.com/")
            .query(&[("keyword", q)])
            .query(&[("page", page)]);
    }
    let mut data =
        serde_json::json!({"options":{"query":q,"scope":"pins","page_size":25},"context":{}});
    if let Some(c) = cursor {
        data["options"]["bookmarks"] = serde_json::json!([c]);
    }
    req.header(
        header::ACCEPT,
        "application/json, text/javascript, */*; q=0.01",
    )
    .header("X-Requested-With", "XMLHttpRequest")
    .header("X-Pinterest-AppState", "active")
    .header("X-Pinterest-PWS-Handler", "www/search/[scope].js")
    .header(header::REFERER, "https://www.pinterest.com/")
    .header("X-CSRFToken", s.csrf)
    .query(&[
        (
            "source_url",
            format!("/search/pins/?q={}", urlencoding::encode(q)),
        ),
        ("data", data.to_string()),
    ])
}
pub(super) fn bookmark(v: &Value) -> Option<String> {
    v["resource_response"]["bookmark"]
        .as_str()
        .filter(|s| !s.is_empty() && *s != "-end-")
        .map(str::to_owned)
}
pub(super) fn plain(v: &Value) -> String {
    let mut text = String::new();
    let mut tag = false;
    for ch in string(v).chars() {
        match ch {
            '<' => tag = true,
            '>' if tag => tag = false,
            _ if !tag => text.push(ch),
            _ => (),
        }
    }
    text.trim()
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}
pub(super) fn first(values: &[&Value]) -> String {
    values
        .iter()
        .map(|v| string(v))
        .find(|s| !s.trim().is_empty())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn video() {
        let data = json!({"data":{"result":[{"title":"<em class='keyword'>绘画</em> &amp; CG","bvid":"BV1","pic":"//i.example/a.jpg@320w","tag":"a,b,a","play":12,"description":"过程","duration":"3:30"}]}});
        let i = parse("bilibili", &data, "绘画", 0).unwrap().pop().unwrap();
        assert!(i.is_video);
        assert_eq!(i.clip.page_url, "https://www.bilibili.com/video/BV1");
        assert_eq!(i.clip.title, "绘画 & CG");
        assert_eq!(i.clip.tags, ["a", "b"]);
        assert_eq!(i.detail_preview, "https://i.example/a.jpg");
        assert_eq!(i.description, "过程\n播放 12 · 时长 3:30");
    }
    #[test]
    fn pins() {
        let mut pin = json!({"id":"234","images":{"orig":{"url":"https://example/a","width":1234,"height":567},"474x":{"url":"https://example/b"}},"seo_alt_text":"sky","board":{"name":"Art"}});
        let mut data = json!({"resource_response":{"bookmark":"next","data":{"results":[pin]}}});
        pin["is_promoted"] = json!(true);
        pin["images"]["orig"]["url"] = json!("https://example/ad");
        data["resource_response"]["data"]["results"]
            .as_array_mut()
            .unwrap()
            .push(pin);
        let items = parse("pinterest", &data, "", 0).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].clip.width, 1234);
        assert_eq!(items[0].preview, "https://example/b");
        assert_eq!(items[0].detail_preview, "https://example/a");
        data["resource_response"]["data"]["results"][0]["videos"] = json!({"video_list":{"small":{"width":240,"url":"https://example/v.mp4"},"large":{"width":720,"url":"https://example/hd.mp4"}}});
        let video = parse("pinterest", &data, "", 0).unwrap();
        assert!(video[0].is_video);
        assert_eq!(
            video[0].video_url.as_deref(),
            Some("https://example/hd.mp4")
        );
        assert_eq!(items[0].description, "sky\n画板 · Art");
        assert_eq!(bookmark(&data).as_deref(), Some("next"));
        data["resource_response"]["bookmark"] = json!("-end-");
        assert_eq!(bookmark(&data), None);
    }

    #[tokio::test]
    async fn session_and_queries() {
        use axum::{routing::get, Router};
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", socket.local_addr().unwrap());
        let app = Router::new().route(
            "/",
            get(|| async {
                (
                    axum::response::AppendHeaders([
                        (header::SET_COOKIE, "csrftoken=test; Path=/"),
                        (header::SET_COOKIE, "_pinterest_sess=session; Secure"),
                    ]),
                    axum::Json(json!({"data":{"b_3":"abc","b_4":"def"}})),
                )
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let http = Client::builder().no_proxy().build().unwrap();
        for bili in [true, false] {
            let session = bootstrap(&http, &url, bili).await.unwrap();
            let endpoint = SOURCES
                .iter()
                .find(|(k, _)| *k == if bili { "bilibili" } else { "pinterest" })
                .unwrap()
                .1;
            for (page, cursor) in [(1, None), (2, Some("next+"))] {
                let req = search_request(
                    &http,
                    endpoint,
                    bili,
                    "绘画 & CG",
                    page,
                    cursor,
                    session.clone(),
                )
                .build()
                .unwrap();
                let params: std::collections::HashMap<_, _> = req.url().query_pairs().collect();
                let h = req.headers();
                assert!(h[header::USER_AGENT].to_str().unwrap().contains("Chrome/"));
                if bili {
                    assert_eq!(h[header::COOKIE], "buvid3=abc; buvid4=def");
                    assert_eq!(params["keyword"], "绘画 & CG");
                    assert_eq!(params["page"], page.to_string());
                    assert_eq!(params["page_size"], "24");
                    assert_eq!(h[header::REFERER], "https://search.bilibili.com/");
                } else {
                    assert_eq!(h[header::COOKIE], "csrftoken=test; _pinterest_sess=session");
                    assert_eq!(h["X-CSRFToken"], "test");
                    assert_eq!(h["X-Pinterest-PWS-Handler"], "www/search/[scope].js");
                    assert_eq!(
                        params["source_url"],
                        "/search/pins/?q=%E7%BB%98%E7%94%BB%20%26%20CG"
                    );
                    let data: Value = serde_json::from_str(&params["data"]).unwrap();
                    assert_eq!(data["options"]["query"], "绘画 & CG");
                    assert_eq!(
                        data["options"].get("bookmarks").cloned(),
                        cursor.map(|v| json!([v]))
                    );
                }
            }
        }
        task.abort();
    }
}

fn view_data(v: &Value) -> Result<(u64, String), String> {
    let d = &v["data"];
    let cid = d["cid"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or("无法读取视频编号")?;
    Ok((cid, full_cover(&string(&d["pic"]))))
}
fn progressive(v: &Value) -> Result<String, String> {
    let url = string(&v["data"]["durl"][0]["url"]);
    if url.starts_with("https://") || url.starts_with("http://") {
        Ok(url)
    } else {
        Err("站点未提供可播放的 MP4".into())
    }
}
async fn bili_json(request: RequestBuilder) -> Result<Value, String> {
    let mut r = request
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| "哔哩哔哩连接失败")?;
    let mut bytes = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|_| "响应中断")? {
        if bytes.len() + chunk.len() > 2 << 20 {
            return Err("视频信息过大".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| "视频信息不可用".into())
}

#[derive(Default)]
pub struct BiliStream {
    pub video_url: String,
    pub audio_url: Option<String>,
    pub width: u32,
    pub height: u32,
}
fn dimensions(v: &Value) -> Option<(u32, u32)> {
    let w = u32::try_from(v["width"].as_u64()?).ok()?;
    let h = u32::try_from(v["height"].as_u64()?).ok()?;
    (w > 0 && h > 0).then_some((w, h))
}
fn view_dimensions(data: &Value, index: usize) -> (u32, u32) {
    dimensions(&data["pages"][index]["dimension"])
        .or_else(|| dimensions(&data["dimension"]))
        .unwrap_or_default()
}
fn dash_stream(d: &Value, fallback: (u32, u32)) -> Option<BiliStream> {
    fn tracks(v: &Value) -> impl Iterator<Item = (&Value, &str, &str)> {
        v.as_array().into_iter().flatten().filter_map(|t| {
            let url = ["baseUrl", "base_url"]
                .into_iter()
                .filter_map(|k| t[k].as_str())
                .find(|u| {
                    reqwest::Url::parse(u)
                        .is_ok_and(|u| matches!(u.scheme(), "https" | "http") && u.host().is_some())
                })?;
            Some((t, t["codecs"].as_str()?, url))
        })
    }
    let (v, _, video) = tracks(&d["video"])
        .filter(|(_, c, _)| ["avc1", "hev1", "av01"].iter().any(|p| c.starts_with(p)))
        .max_by_key(|(v, c, _)| {
            let (w, h) = dimensions(v).unwrap_or_default();
            (
                c.starts_with("avc1"),
                u64::from(w) * u64::from(h),
                v["id"].as_u64(),
                v["bandwidth"].as_u64(),
            )
        })?;
    let (_, _, audio) = tracks(&d["audio"])
        .filter(|(_, c, _)| c.starts_with("mp4a"))
        .max_by_key(|(v, _, _)| v["bandwidth"].as_u64())?;
    let (width, height) = dimensions(v).unwrap_or(fallback);
    Some(BiliStream {
        video_url: video.into(),
        audio_url: Some(audio.into()),
        width,
        height,
    })
}
pub async fn bili_video(page: &str, cover: impl FnOnce(String)) -> Result<BiliStream, String> {
    resolve_video(page, cover, true).await
}
pub async fn bili_progressive(page: &str) -> Result<BiliStream, String> {
    resolve_video(page, |_| {}, false).await
}
async fn resolve_video(
    page: &str,
    cover: impl FnOnce(String),
    dash: bool,
) -> Result<BiliStream, String> {
    let bvid = page
        .strip_prefix("https://www.bilibili.com/video/")
        .and_then(|s| s.split(['?', '/', '#']).next())
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric()))
        .ok_or("视频链接无效")?;
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "无法连接")?;
    let s = session(&client, true).await?;
    let req = |api: &str| {
        client
            .get(format!("https://api.bilibili.com/x/{api}"))
            .header(header::USER_AGENT, UA)
            .header(header::COOKIE, &s.cookie)
            .header(
                header::REFERER,
                format!("https://www.bilibili.com/video/{bvid}"),
            )
            .query(&[("bvid", bvid)])
    };
    let data = bili_json(req("web-interface/view")).await?;
    let (mut cid, pic) = view_data(&data)?;
    let part = reqwest::Url::parse(page)
        .ok()
        .and_then(|url| {
            url.query_pairs()
                .find(|(k, _)| k == "p")
                .and_then(|(_, v)| v.parse::<usize>().ok())
        })
        .unwrap_or(1)
        .max(1);
    if part > 1 {
        cid = data["data"]["pages"]
            .get(part - 1)
            .and_then(|p| p["cid"].as_u64())
            .filter(|id| *id > 0)
            .ok_or("找不到视频分集")?;
    }
    if pic.starts_with("https://") {
        cover(pic);
    }
    let (width, height) = view_dimensions(&data["data"], part - 1);
    let play = || {
        req("player/playurl")
            .query(&[("cid", cid)])
            .query(&[("qn", "80")])
    };
    if dash {
        let response = bili_json(play().query(&[("fnval", "16"), ("try_look", "1")])).await;
        if let Some(stream) = response
            .ok()
            .and_then(|v| dash_stream(&v["data"]["dash"], (width, height)))
        {
            return Ok(stream);
        }
    }
    let v = bili_json(play().query(&[("fnval", "1"), ("high_quality", "1")])).await?;
    single_stream(&v, (width, height))
}
fn single_stream(v: &Value, (width, height): (u32, u32)) -> Result<BiliStream, String> {
    Ok(BiliStream {
        video_url: progressive(v)?,
        audio_url: None,
        width,
        height,
    })
}
#[test]
fn video_detail_responses() {
    let (cid, pic) =
        view_data(&serde_json::json!({"data":{"cid":123,"pic":"//i.example/a.jpg@200w"}})).unwrap();
    assert_eq!((cid, pic), (123, "https://i.example/a.jpg".into()));
    assert_eq!(
        progressive(&serde_json::json!({"data":{"durl":[{"url":"https://cdn.example/a.mp4"}]}}))
            .unwrap(),
        "https://cdn.example/a.mp4"
    );
    assert!(progressive(&serde_json::json!({"code":-403})).is_err());
}

#[test]
fn dash_selection() {
    use serde_json::json;
    let view = json!({"dimension":{"width":640,"height":480},"pages":[{},{"dimension":{"width":1280,"height":720}}]});
    assert_eq!(view_dimensions(&view, 0), (640, 480));
    assert_eq!(view_dimensions(&view, 1), (1280, 720));
    let mut d = json!({"video":[
 {"baseUrl":"https://cdn/720","codecs":"avc1","width":1280,"height":720},
 {"base_url":"https://cdn/1080","codecs":"avc1.64","width":1920,"height":1080},
 {"baseUrl":"https://cdn/4k","codecs":"hev1","width":3840,"height":2160}],
 "audio":[{"baseUrl":"https://cdn/high","codecs":"mp4a.40","bandwidth":200},{"baseUrl":"https://cdn/low","codecs":"mp4a","bandwidth":50}]});
    let s = dash_stream(&d, (0, 0)).unwrap();
    assert_eq!((s.width, s.height), (1920, 1080));
    assert_eq!(s.video_url, "https://cdn/1080");
    assert_eq!(s.audio_url.as_deref(), Some("https://cdn/high"));
    d["audio"] = json!([]);
    assert!(dash_stream(&d, (0, 0)).is_none());
    let fallback = single_stream(
        &json!({"data":{"durl":[{"url":"https://cdn/mp4"}]}}),
        view_dimensions(&view, 1),
    )
    .unwrap();
    assert_eq!(fallback.video_url, "https://cdn/mp4");
    assert_eq!((fallback.width, fallback.height), (1280, 720));
    assert!(fallback.audio_url.is_none());
}

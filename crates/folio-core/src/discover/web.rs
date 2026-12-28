use super::*;
use reqwest::{header, Client, RequestBuilder};
use std::time::Instant;
use tokio::sync::Mutex;

const UA:&str="Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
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
        let data = json!({"data":{"result":[{"title":"<em class='keyword'>绘画</em> &amp; CG","bvid":"BV1","pic":"//i.example/a.jpg","tag":"a,b,a","play":12,"description":"过程","duration":"3:30"}]}});
        let i = parse("bilibili", &data, "绘画", 0).unwrap().pop().unwrap();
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

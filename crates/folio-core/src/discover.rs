use crate::clip::Clip;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

mod translation;
pub use translation::{offline_query, translate_query};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CuratedSite {
    pub name: &'static str,
    pub url: &'static str,
    pub search_url_template: Option<String>,
}

fn site(name: &'static str, url: &'static str, template: &str) -> CuratedSite {
    CuratedSite {
        name,
        url,
        search_url_template: Some(template.into()),
    }
}

pub fn build_site_url(site: &CuratedSite, query: &str) -> String {
    use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
    const COMPONENT: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'.')
        .remove(b'_')
        .remove(b'~');
    let query = query.trim();
    if let Some(template) = site
        .search_url_template
        .as_ref()
        .filter(|_| !query.is_empty())
    {
        return template.replace(
            "{query}",
            &utf8_percent_encode(query, COMPONENT).to_string(),
        );
    }
    site.url.to_owned()
}

pub fn curated_sites() -> Vec<(&'static str, Vec<CuratedSite>)> {
    vec![
        (
            "虚幻引擎 / 3D / 材质",
            vec![
                site(
                    "Fab (UE 商城)",
                    "https://www.fab.com/",
                    "https://www.fab.com/search?q={query}",
                ),
                site(
                    "ArtStation Unreal",
                    "https://www.artstation.com/search?query=unreal",
                    "https://www.artstation.com/search?sort_by=relevance&query={query}",
                ),
                site(
                    "80 Level",
                    "https://80.lv/",
                    "https://80.lv/articles/?search={query}",
                ),
                site(
                    "Poly Haven",
                    "https://polyhaven.com/",
                    "https://polyhaven.com/all?s={query}",
                ),
                site(
                    "ambientCG",
                    "https://ambientcg.com/",
                    "https://ambientcg.com/list?q={query}",
                ),
                site(
                    "Quixel Megascans",
                    "https://www.fab.com/sellers/Quixel",
                    "https://www.fab.com/sellers/Quixel?q={query}",
                ),
                site(
                    "Sketchfab Staff Picks",
                    "https://sketchfab.com/models/staffpicks",
                    "https://sketchfab.com/search?q={query}&type=models&staffpicked=true",
                ),
                site(
                    "TextureCan",
                    "https://www.texturecan.com/",
                    "https://www.texturecan.com/search/{query}/",
                ),
                site(
                    "BlenderKit",
                    "https://www.blenderkit.com/",
                    "https://www.blenderkit.com/asset-gallery?query={query}",
                ),
                site(
                    "CGTrader",
                    "https://www.cgtrader.com/",
                    "https://www.cgtrader.com/3d-models?keywords={query}",
                ),
            ],
        ),
        (
            "MJ / 提示词 & Sref",
            vec![
                site(
                    "Midjourney Explore",
                    "https://www.midjourney.com/explore",
                    "https://www.midjourney.com/explore?tab=top&search={query}",
                ),
                site(
                    "Midlibrary",
                    "https://midlibrary.io/",
                    "https://midlibrary.io/search?q={query}",
                ),
                site(
                    "PromptHero",
                    "https://prompthero.com/",
                    "https://prompthero.com/search?q={query}",
                ),
                site(
                    "OpenArt",
                    "https://openart.ai/",
                    "https://openart.ai/search/{query}",
                ),
                site(
                    "Lexica",
                    "https://lexica.art/",
                    "https://lexica.art/?q={query}",
                ),
                site(
                    "Civitai",
                    "https://civitai.com/",
                    "https://civitai.com/images?query={query}",
                ),
            ],
        ),
        (
            "概念原画 / 视觉 / 影视",
            vec![
                site(
                    "Behance",
                    "https://www.behance.net/",
                    "https://www.behance.net/search/projects/{query}",
                ),
                site(
                    "Cosmos.so",
                    "https://www.cosmos.so/",
                    "https://www.cosmos.so/search?q={query}",
                ),
                site(
                    "Savee.it",
                    "https://savee.it/",
                    "https://savee.it/search/?q={query}",
                ),
                site(
                    "Are.na",
                    "https://www.are.na/",
                    "https://www.are.na/search/{query}",
                ),
                site(
                    "Pinterest",
                    "https://www.pinterest.com/",
                    "https://www.pinterest.com/search/pins/?q={query}",
                ),
                site(
                    "FilmGrab",
                    "https://film-grab.com/",
                    "https://film-grab.com/?s={query}",
                ),
                site(
                    "ShotDeck",
                    "https://shotdeck.com/",
                    "https://shotdeck.com/browse/stills#/s/{query}",
                ),
                site(
                    "Character Design References",
                    "https://characterdesignreferences.com/",
                    "https://characterdesignreferences.com/search?q={query}",
                ),
            ],
        ),
    ]
}
#[derive(Serialize)]
pub struct Item {
    #[serde(flatten)]
    pub clip: Clip,
    pub preview: String,
    #[serde(skip)]
    pub detail_preview: String,
    pub saved: bool,
}
#[derive(Serialize)]
pub struct Results {
    #[serde(rename = "translatedQuery")]
    pub translated_query: Option<String>,
    pub items: Vec<Item>,
    pub status: Vec<(String, String)>,
}
fn string(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
fn dimension(v: &Value) -> u32 {
    string(v).parse().unwrap_or_default()
}
fn list(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            if x.is_object() {
                string(&x["name"])
            } else {
                string(x)
            }
        })
        .collect()
}
fn size(c: &mut Clip, v: &Value) {
    c.width = dimension(&v["width"]);
    c.height = dimension(&v["height"])
}
// Select the largest advertised JPG texture set that fits the memory budget.
fn material_zip(v: &Value) -> Option<(String, u32)> {
    let downloads = v
        .pointer("/downloadFolders/default/downloadFiletypeCategories/zip/downloads")?
        .as_array()?;
    downloads
        .iter()
        .filter_map(|d| {
            let size = match d["attribute"].as_str()? {
                "8K-JPG" => 8192,
                "4K-JPG" => 4096,
                _ => return None,
            };
            let link = d["downloadLink"].as_str()?;
            (link.starts_with("https://ambientcg.com/get?file=")
                && link.ends_with(".zip")
                && d["size"].as_u64()? <= 200 * 1024 * 1024)
                .then(|| (link.to_string(), size))
        })
        .max_by_key(|(_, size)| *size)
}

// Poly Haven supplies a manifest per asset. Never guess a CDN file name.
pub(crate) fn poly_file(v: &Value) -> Option<String> {
    for (category, format) in [
        ("hdri", "hdr"),
        ("glb", "glb"),
        ("fbx", "fbx"),
        ("blend", "blend"),
        ("Diffuse", "jpg"),
        ("Diffuse", "png"),
    ] {
        for resolution in ["8k", "4k", "2k", "1k"] {
            let entry = &v[category][resolution][format];
            if entry["size"]
                .as_u64()
                .is_some_and(|n| n > 200 * 1024 * 1024)
            {
                continue;
            }
            if let Some(url) = entry["url"].as_str().filter(|s| s.starts_with("https://")) {
                return Some(url.to_owned());
            }
        }
    }
    None
}
// Poly Haven and Civitai filter locally. Terms may be separated by tags or punctuation.
fn matches_terms(text: &str, query: &str) -> bool {
    let text = text.to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|term| text.contains(term))
}
fn parse(source: &str, data: &Value, q: &str, min: u32) -> Result<Vec<Item>, String> {
    let mut rows: Vec<(&str, &Value)> = if source == "polyhaven" {
        let mut v = data
            .as_object()
            .ok_or("数据格式异常")?
            .iter()
            .map(|(k, v)| (k.as_str(), v))
            .collect::<Vec<_>>();
        v.sort_by_key(|(_, v)| std::cmp::Reverse(v["download_count"].as_u64().unwrap_or_default()));
        v
    } else {
        data[match source {
            "ambientcg" => "foundAssets",
            "sketchfab" => "results",
            "civitai" => "items",
            _ => "images",
        }]
        .as_array()
        .ok_or("数据格式异常")?
        .iter()
        .map(|v| ("", v))
        .collect()
    };
    let mut out = vec![];
    let mut seen = std::collections::HashSet::new();
    for (id, v) in rows.drain(..) {
        let mut c = Clip {
            source_site: source.into(),
            title: string(&v["name"]),
            tags: list(&v["tags"]),
            ..Default::default()
        };
        let mut thumb = String::new();
        let mut detail = String::new();
        size(&mut c, v);
        match source {
            "polyhaven" => {
                c.tags.extend(list(&v["categories"]));
                let haystack = format!(
                    "{id} {} {} {}",
                    c.title,
                    c.tags.join(" "),
                    string(&v["description"])
                )
                .to_lowercase();
                let matches = match q {
                    "PBR HDRI" => matches!(v["type"].as_u64(), Some(0 | 1)),
                    "environment" => v["type"] == 0 || haystack.contains(q),
                    _ => matches_terms(&haystack, q),
                };
                if !matches {
                    continue;
                }
                c.author = v["authors"]
                    .as_object()
                    .map(|a| a.keys().cloned().collect::<Vec<_>>().join(", "))
                    .unwrap_or_default();
                c.page_url = format!("https://polyhaven.com/a/{id}");
                thumb = format!("https://cdn.polyhaven.com/asset_img/thumbs/{id}.png?width=640");
                detail = thumb.replace("width=640", "width=1920");
                c.image_url = format!("https://api.polyhaven.com/files/{id}");
                c.tags.push(
                    match v["type"].as_u64() {
                        Some(0) => "HDRI",
                        Some(1) => "PBR",
                        _ => "3D",
                    }
                    .into(),
                );
                c.width = dimension(&v["max_resolution"][0]);
                c.height = dimension(&v["max_resolution"][1]);
            }
            "ambientcg" => {
                let id = string(&v["assetId"]);
                c.title = id.clone();
                c.page_url = format!("https://ambientcg.com/view?id={id}");
                c.tags.extend(list(&v["tagsEn"]));
                let previews = &v["previewImage"];
                detail = ["2048-PNG", "1024-PNG", "2048-JPG", "1024-JPG"]
                    .into_iter()
                    .map(|k| string(&previews[k]))
                    .find(|s| s.starts_with("https://"))
                    .unwrap_or_default();
                thumb = string(&previews["512-PNG"]);
                if thumb.is_empty() {
                    thumb = detail.clone()
                }
                if let Some((url, res)) = material_zip(v) {
                    c.image_url = url;
                    c.width = res;
                    c.height = res;
                    c.tags.push("PBR ZIP".into());
                } else if let Some(size) = [2048, 1024, 512, 256]
                    .into_iter()
                    .find(|n| previews[format!("{n}-PNG")].is_string())
                {
                    c.image_url = string(&previews[format!("{size}-PNG")]);
                    c.width = size;
                    c.height = size;
                    c.tags.push("预览".into());
                } else {
                    continue;
                }
                if thumb.is_empty() {
                    thumb = format!("https://ambientcg.com/get?file={id}-PREVIEW.png")
                }
            }
            "sketchfab" => {
                if v["staffpicked"] == false || v["isStaffPicked"] == false || v["isNsfw"] == true {
                    continue;
                }
                let Some(images) = v["thumbnails"]["images"].as_array() else {
                    continue;
                };
                let Some(best) = images.iter().max_by_key(|i| dimension(&i["width"])) else {
                    continue;
                };
                size(&mut c, best);
                if let Some(small) = images
                    .iter()
                    .filter(|im| dimension(&im["width"]) >= 480)
                    .min_by_key(|im| dimension(&im["width"]))
                {
                    thumb = string(&small["url"])
                }
                c.image_url = string(&best["url"]);
                c.tags.push("渲染预览".into());
                c.author = string(&v["user"]["displayName"]);
                c.page_url = string(&v["viewerUrl"]);
            }
            "civitai" => {
                if !(v["nsfw"] == false || v["nsfw"] == "None")
                    || !matches!(v["nsfwLevel"].as_str(), None | Some("None"))
                    || v["nsfwLevel"].as_u64().is_some_and(|x| x > 1)
                {
                    continue;
                }
                let meta = &v["meta"];
                c.prompt = string(&meta["prompt"]);
                c.negative_prompt = string(&meta["negativePrompt"]);
                c.model = string(&meta["Model"]);
                if c.model.is_empty() {
                    c.model = string(&meta["model"])
                }
                c.sampler = string(&meta["sampler"]);
                c.seed = string(&meta["seed"]);
                c.author = string(&v["username"]);
                c.image_url = string(&v["url"]);
                c.page_url = format!("https://civitai.com/images/{}", string(&v["id"]));
                if c.image_url.starts_with("https://image.civitai.com/") {
                    thumb = c.image_url.replace("/original=true/", "/width=640/");
                }
                if !matches!(q, "concept art" | "Midjourney prompt")
                    && !matches_terms(&format!("{} {}", c.prompt, c.model), q)
                {
                    continue;
                }
            }
            "lexica" => {
                if v["nsfw"] == true {
                    continue;
                }
                c.prompt = string(&v["prompt"]);
                c.negative_prompt = string(&v["negativePrompt"]);
                c.seed = string(&v["seed"]);
                c.model = string(&v["model"]);
                c.image_url = string(&v["src"]);
                thumb = string(&v["srcSmall"]);
                c.page_url = format!("https://lexica.art/p/{}", string(&v["id"]));
            }
            _ => continue,
        }
        if (c.width.max(c.height) < min
            && !(source == "polyhaven" && c.width.max(c.height) == 0 && min <= 1280))
            || !c.image_url.starts_with("https://")
        {
            continue;
        }
        if !seen.insert(c.image_url.clone()) {
            continue;
        }
        if !thumb.starts_with("https://") {
            thumb = c.image_url.clone()
        }
        if c.title.trim().is_empty() {
            c.title = if c.prompt.trim().is_empty() {
                format!("{source} · {}", string(&v["id"]))
            } else {
                c.prompt.chars().take(72).collect()
            };
        }
        if !detail.starts_with("https://") {
            detail = if source == "ambientcg" {
                thumb.clone()
            } else {
                c.image_url.clone()
            };
        }
        out.push(Item {
            detail_preview: detail,
            clip: c,
            preview: thumb,
            saved: false,
        });
        if out.len() == 36 {
            break;
        }
    }
    Ok(out)
}
const SOURCES:[(&str,&str);5]=[
 ("polyhaven","https://api.polyhaven.com/assets"),
 ("ambientcg","https://ambientcg.com/api/v2/full_json?type=Material&include=previewData,downloadData&sort=Popular&limit=36"),
 ("sketchfab","https://api.sketchfab.com/v3/search?type=models&staffpicked=true&sort_by=-likeCount"),
 ("civitai","https://civitai.com/api/v1/images?nsfw=None&sort=Most%20Reactions&limit=100"),
 ("lexica","https://lexica.art/api/v1/search")];
async fn source_data(
    source: &str,
    req: reqwest::RequestBuilder,
) -> Result<std::sync::Arc<Value>, String> {
    use std::{sync::Arc, time::Instant};
    static CATALOG: tokio::sync::Mutex<Option<(Instant, Arc<Value>)>> =
        tokio::sync::Mutex::const_new(None);
    let mut cache = None;
    if source == "polyhaven" {
        let guard = CATALOG.lock().await;
        if let Some((time, data)) = &*guard {
            if time.elapsed() < Duration::from_secs(900) {
                return Ok(data.clone());
            }
        }
        cache = Some(guard);
    }
    let response = req.send().await.map_err(|_| "连接失败")?;
    if !response.status().is_success() {
        return Err(format!("服务返回 {}", response.status().as_u16()));
    }
    let data = Arc::new(response.json::<Value>().await.map_err(|_| "响应无效")?);
    if let Some(mut guard) = cache {
        if data.as_object().is_some_and(|m| !m.is_empty()) {
            *guard = Some((Instant::now(), data.clone()));
        }
    }
    Ok(data)
}
pub async fn search(query: String, sources: Vec<String>, min: u32) -> Result<Results, String> {
    search_with_options(query, sources, min, true).await
}
pub async fn search_with_options(
    query: String,
    sources: Vec<String>,
    min: u32,
    online: bool,
) -> Result<Results, String> {
    let translated = translate_query(&query, online).await;
    let translated_query = (translated != query.trim()).then(|| translated.clone());
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(18))
        .user_agent("Folio/0.4.1 (https://github.com/daily233/folio)")
        .build()
        .map_err(|e| e.to_string())?;
    let mut tasks = tokio::task::JoinSet::new();
    for (source, url) in SOURCES {
        if !sources.iter().any(|s| s == source) {
            continue;
        }
        let q = translated.clone();
        let mut req = http
            .get(url)
            .header(reqwest::header::ACCEPT, "application/json");
        if source == "ambientcg" && !q.is_empty() && q != "PBR HDRI" {
            req = req.query(&[("q", &q)])
        }
        if (source == "sketchfab" && !q.is_empty()) || source == "lexica" {
            req = req.query(&[(
                "q",
                if q.is_empty() && source == "lexica" {
                    "concept art"
                } else {
                    &q
                },
            )])
        }
        tasks.spawn(async move {
            let result = async {
                let v = source_data(source, req).await?;
                parse(source, &v, &q, min)
            }
            .await;
            (source, result)
        });
    }
    let mut results = Results {
        translated_query,
        items: vec![],
        status: vec![],
    };
    let mut groups = vec![];
    while let Some(joined) = tasks.join_next().await {
        let Ok((source, result)) = joined else {
            continue;
        };
        let status = match result {
            Ok(rows) if rows.is_empty() => "无匹配".to_owned(),
            Ok(rows) => {
                groups.push(rows.into_iter());
                String::new()
            }
            Err(e) => e,
        };
        results.status.push((source.into(), status))
    }
    for _ in 0..36 {
        results
            .items
            .extend(groups.iter_mut().filter_map(Iterator::next))
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn mixed_query_matches_non_adjacent_terms() {
        let q = offline_query("赛博朋克雨夜");
        let data = json!({"items":[{"nsfw":false,"url":"https://example.org/city","meta":{"prompt":"Night skyline, cyberpunk, rain"}},{"nsfw":false,"url":"https://example.org/day","meta":{"prompt":"rainy day"}}]});
        assert_eq!(parse("civitai", &data, &q, 0).unwrap().len(), 1);
    }
    #[test]
    fn encoded_site_queries() {
        let sites = curated_sites();
        for site in sites.iter().flat_map(|g| &g.1) {
            assert_eq!(build_site_url(site, "   "), site.url);
            let link = build_site_url(site, "UE5 +&/#?雪%");
            assert!(link.contains("UE5%20%2B%26%2F%23%3F%E9%9B%AA%25"), "{link}");
            assert_eq!(
                reqwest::Url::parse(&link).unwrap().host_str(),
                reqwest::Url::parse(site.url).unwrap().host_str()
            );
        }
        assert_eq!(
            build_site_url(&sites[0].1[1], "a b"),
            "https://www.artstation.com/search?sort_by=relevance&query=a%20b"
        );
        assert_eq!(
            build_site_url(&sites[2].1[0], "a/b"),
            "https://www.behance.net/search/projects/a%2Fb"
        );
    }
    #[tokio::test]
    async fn query_response() {
        let r = search("赛博朋克雨夜".into(), vec![], 1280).await.unwrap();
        assert_eq!(json!(r)["translatedQuery"], "cyberpunk rain night");
        assert!(search("UE5".into(), vec![], 0)
            .await
            .unwrap()
            .translated_query
            .is_none());
    }
    #[test]
    fn picks_original_files_within_ceiling() {
        let v = json!({"hdri":{"8k":{"hdr":{"url":"https://test/8","size":220000000}},"4k":{"hdr":{"url":"https://test/4"}}}});
        assert_eq!(poly_file(&v).as_deref(), Some("https://test/4"));
        let zip = "https://ambientcg.com/get?file=Clay_4K-JPG.zip";
        let material = json!({"downloadFolders":{"default":{"downloadFiletypeCategories":{"zip":{"downloads":[{"size":42000,"attribute":"4K-JPG","downloadLink":zip}]}}}}});
        assert_eq!(material_zip(&material), Some((zip.into(), 4096)));
    }
    #[tokio::test]
    async fn catalog_shared_between_queries() {
        use axum::{routing::get, Router};
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", socket.local_addr().unwrap());
        let app = Router::new().route(
            "/",
            get(|| async { r#"{"sky":{"name":"Blue Sky","max_resolution":[2048,1024]}}"# }),
        );
        let server = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let http = reqwest::Client::new();
        let first = source_data("polyhaven", http.get(&url)).await.unwrap();
        server.abort();
        let second = source_data("polyhaven", http.get(&url)).await.unwrap();
        assert!(std::sync::Arc::ptr_eq(&first, &second));
        assert_eq!(parse("polyhaven", &second, "sky", 1280).unwrap().len(), 1);
        assert!(parse("polyhaven", &second, "wood", 1280)
            .unwrap()
            .is_empty());
    }
    #[test]
    fn open_api_fixtures() {
        let cases = [
            (
                "polyhaven",
                json!({"sky":{"name":"Sky","max_resolution":[8192,4096]}}),
            ),
            (
                "ambientcg",
                json!({"foundAssets":[{"assetId":"rock","previewImage":{"2048-PNG":"https://a.com/x"}}]}),
            ),
            (
                "sketchfab",
                json!({"results":[{"thumbnails":{"images":[{"url":"https://a.com/x","width":2000},{"width":20}]}}]}),
            ),
            (
                "civitai",
                json!({"items":[{"width":2048,"url":"https://a.com/x","nsfw":false,"meta":{"Model":"test","seed":7,"prompt":"cat"}},{"width":2048,"url":"https://a.com/y","nsfw":true},{"width":2048,"url":"https://a.com/z","nsfw":false,"nsfwLevel":"X"}]}),
            ),
            (
                "lexica",
                json!({"images":[{"width":"2048","src":"https://a.com/x","prompt":"stars"},{"width":511,"src":"https://a.com/y"}]}),
            ),
        ];
        for (name, data) in cases {
            let v = parse(name, &data, "", 1920).unwrap();
            assert_eq!(v.len(), 1, "{name}");
            assert!(parse(name, &data, "", 9000).unwrap().is_empty());
            if name == "civitai" {
                assert_eq!(v[0].clip.seed, "7");
                assert_eq!(v[0].clip.model, "test")
            }
        }
        assert_eq!(curated_sites().iter().map(|s| s.1.len()).sum::<usize>(), 24)
    }
}

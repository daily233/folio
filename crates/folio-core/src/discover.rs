use crate::clip::Clip;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

pub fn curated_sites() -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    vec![
        (
            "虚幻引擎 / 3D / 材质",
            vec![
                ("Fab (UE 商城)", "https://www.fab.com/"),
                (
                    "ArtStation Unreal",
                    "https://www.artstation.com/search?query=unreal",
                ),
                ("80 Level", "https://80.lv/"),
                ("Poly Haven", "https://polyhaven.com/"),
                ("ambientCG", "https://ambientcg.com/"),
                ("Quixel Megascans", "https://www.fab.com/sellers/Quixel"),
                (
                    "Sketchfab Staff Picks",
                    "https://sketchfab.com/models/staffpicks",
                ),
                ("TextureCan", "https://www.texturecan.com/"),
                ("BlenderKit", "https://www.blenderkit.com/"),
                ("CGTrader", "https://www.cgtrader.com/"),
            ],
        ),
        (
            "MJ / 提示词 & Sref",
            vec![
                ("Midjourney Explore", "https://www.midjourney.com/explore"),
                ("Midlibrary", "https://midlibrary.io/"),
                ("PromptHero", "https://prompthero.com/"),
                ("OpenArt", "https://openart.ai/"),
                ("Lexica", "https://lexica.art/"),
                ("Civitai", "https://civitai.com/"),
            ],
        ),
        (
            "概念原画 / 视觉 / 影视",
            vec![
                ("Behance", "https://www.behance.net/"),
                ("Cosmos.so", "https://www.cosmos.so/"),
                ("Savee.it", "https://savee.it/"),
                ("Are.na", "https://www.are.na/"),
                ("Pinterest", "https://www.pinterest.com/"),
                ("FilmGrab", "https://film-grab.com/"),
                ("ShotDeck", "https://shotdeck.com/"),
                (
                    "Character Design References",
                    "https://characterdesignreferences.com/",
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
    pub saved: bool,
}
#[derive(Serialize)]
pub struct Results {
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
                    _ => haystack.contains(&q.to_lowercase()),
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
                thumb = string(&previews["512-PNG"]);
                if thumb.is_empty() {
                    thumb = string(&previews["2048-PNG"])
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
                if !format!("{} {}", c.prompt, c.model)
                    .to_lowercase()
                    .contains(&q.to_lowercase())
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
        if c.width.max(c.height) < min || !c.image_url.starts_with("https://") {
            continue;
        }
        if !seen.insert(c.image_url.clone()) {
            continue;
        }
        if !thumb.starts_with("https://") {
            thumb = c.image_url.clone()
        }
        out.push(Item {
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
pub async fn search(query: String, sources: Vec<String>, min: u32) -> Result<Results, String> {
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("Folio/0.4.0 (https://github.com/daily233/folio)")
        .build()
        .map_err(|e| e.to_string())?;
    let mut tasks = tokio::task::JoinSet::new();
    for (source, url) in SOURCES {
        if !sources.iter().any(|s| s == source) {
            continue;
        }
        let q = query.trim().to_owned();
        let mut req = http.get(url);
        if source == "ambientcg" && q != "PBR HDRI" {
            req = req.query(&[("q", &q)])
        }
        if source == "sketchfab" || source == "lexica" {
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
                let r = req.send().await.map_err(|_| "连接失败".to_owned())?;
                if !r.status().is_success() {
                    return Err(format!("HTTP {}", r.status()));
                }
                let v = r.json::<Value>().await.map_err(|_| "响应无效".to_owned())?;
                parse(source, &v, &q, min)
            }
            .await;
            (source, result)
        });
    }
    let mut results = Results {
        items: vec![],
        status: vec![],
    };
    let mut groups = vec![];
    while let Some(joined) = tasks.join_next().await {
        let Ok((source, result)) = joined else {
            continue;
        };
        let status = match result {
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
    fn picks_original_files_within_ceiling() {
        let v = json!({"hdri":{"8k":{"hdr":{"url":"https://test/8","size":220000000}},"4k":{"hdr":{"url":"https://test/4"}}}});
        assert_eq!(poly_file(&v).as_deref(), Some("https://test/4"));
        let zip = "https://ambientcg.com/get?file=Clay_4K-JPG.zip";
        let material = json!({"downloadFolders":{"default":{"downloadFiletypeCategories":{"zip":{"downloads":[{"size":42000,"attribute":"4K-JPG","downloadLink":zip}]}}}}});
        assert_eq!(material_zip(&material), Some((zip.into(), 4096)));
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

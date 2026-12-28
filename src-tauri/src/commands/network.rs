use super::*;
use axum::{
    extract::{Request, State as HttpState},
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use folio_core::{
    clip::{download, Clip, Pending},
    discover,
};
use serde_json::{json, Value};
use std::sync::OnceLock;
static PORT: OnceLock<u16> = OnceLock::new();

fn config(app: &AppHandle) -> Result<AppConfig, String> {
    let bytes = std::fs::read(config_path(app)?).map_err(|_| "无法读取网络采集设置")?;
    serde_json::from_slice(&bytes).map_err(|_| "网络采集设置无效".into())
}
fn settings(app: &AppHandle, state: &AppState, cloud: Option<bool>) -> Result<AppConfig, String> {
    let path = config_path(app)?;
    let mut cfg = if path.try_exists().map_err(|e| e.to_string())? {
        config(app)?
    } else {
        AppConfig::default()
    };
    if cfg.clipper_token.is_empty() || cloud.is_some() {
        if cfg.clipper_token.is_empty() {
            cfg.clipper_token = uuid::Uuid::new_v4().simple().to_string()
        }
        if let Some(enabled) = cloud {
            cfg.cloud_first_ingest = enabled
        }
        state.read(|rt| cfg.select(&path, &rt.root_path).map_err(|e| e.to_string()))?;
    }
    Ok(cfg)
}
#[tauri::command]
pub async fn network_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    cloud: Option<bool>,
) -> Result<Value, String> {
    let _lock = state.operations.lock().await;
    let cfg = settings(&app, &state, cloud)?;
    Ok(
        json!({"cloud":cfg.cloud_first_ingest,"port":PORT.get(),"token":cfg.clipper_token,"sites":discover::curated_sites()}),
    )
}
#[tauri::command]
pub async fn site_search_url(name: String, query: String, online: bool) -> Result<String, String> {
    let site = discover::curated_sites()
        .into_iter()
        .flat_map(|g| g.1)
        .find(|s| s.name == name)
        .ok_or("未知外站")?;
    let terms = discover::translate_query(&query, online).await;
    Ok(discover::build_site_url(&site, &terms))
}
#[tauri::command]
pub async fn discover(
    state: State<'_, AppState>,
    query: String,
    sources: Vec<String>,
    min_dimension: u32,
    online: Option<bool>,
) -> Result<discover::Results, String> {
    let mut results =
        discover::search_with_options(query, sources, min_dimension, online.unwrap_or(true))
            .await?;
    state.read(|rt| {
        for row in &mut results.items {
            row.saved = row.clip.existing(&rt.db)?.is_some()
        }
        Ok(results)
    })
}
#[tauri::command]
pub async fn ingest(app: AppHandle, clip: Clip) -> Result<Value, String> {
    let state = app.state::<AppState>();
    let _lock = state.operations.lock().await;
    if let Some(id) = state.read(|rt| clip.existing(&rt.db))? {
        return Ok(json!({"duplicate":true,"assetId":id}));
    }
    let cloud = config(&app)?.cloud_first_ingest;
    if cloud {
        state.drive.drain().await?
    }
    let (folder, mut cfg) =
        state.read(|rt| Ok((clip.folder(&rt.db)?, rt.db.get_drive_config()?)))?;
    if cloud && (!cfg.enabled || cfg.access_token.is_none()) {
        return Err("请先连接并启用 Google Drive，未保存本地文件".into());
    }
    let site = clip.source_site.clone();
    let image_url = clip.image_url.clone();
    let bytes = download(&clip.image_url).await?;
    let client = DriveClient::new(&state)?;
    let pending = Pending::prepare(
        clip,
        bytes,
        folder,
        cloud,
        &mut crate::drive_sync::MemoryDrive(&client, &mut cfg),
    )
    .await?;
    let (id, duplicate) = state
        .disk(&app, "clip", move |rt, app, _| {
            let (id, duplicate) = pending.save(&rt.root_path, &rt.db)?;
            if !duplicate {
                if let Some(asset) = rt.db.get_asset(&id)? {
                    if !cloud && cfg.enabled {
                        enqueue(app, DriveJob::Index([asset.relative_path.clone()].into()))?
                    }
                    jobs::schedule(app, rt.root_path.clone(), vec![asset])?;
                }
            }
            Ok((id, duplicate))
        })
        .await?;
    if !duplicate {
        let suffix = if cloud { "（已直传云盘）" } else { "" };
        let message = format!("✓ 已收录来自 {site} 的素材{suffix}");
        let _ = app.emit(
            "folio://clipped",
            json!({"imageUrl":image_url,"message":message}),
        );
    }
    Ok(json!({"assetId":id,"duplicate":duplicate}))
}

async fn authorize(HttpState(token): HttpState<String>, req: Request, next: Next) -> Response {
    let origin = req.headers().get("origin").cloned();
    if let Some(o) = &origin {
        let valid = o
            .to_str()
            .ok()
            .and_then(|s| s.split_once("://"))
            .is_some_and(|(scheme, id)| {
                matches!(
                    scheme,
                    "chrome-extension" | "edge-extension" | "moz-extension"
                ) && !id.is_empty()
                    && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            });
        if !valid {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    let mut response = if req.method() == "OPTIONS" {
        StatusCode::NO_CONTENT.into_response()
    } else if token.is_empty()
        || req
            .headers()
            .get("x-folio-token")
            .is_none_or(|v| v.as_bytes() != token.as_bytes())
    {
        StatusCode::UNAUTHORIZED.into_response()
    } else {
        next.run(req).await
    };
    if let Some(o) = origin {
        let h = response.headers_mut();
        h.insert("access-control-allow-origin", o);
        h.insert(
            "access-control-allow-methods",
            "GET, POST, OPTIONS".parse().unwrap(),
        );
        h.insert(
            "access-control-allow-headers",
            "Content-Type, X-Folio-Token".parse().unwrap(),
        );
    }
    response
}
fn router<F, G, Fut>(token: String, status: F, save: G) -> Router
where
    F: Fn() -> Result<Value, String> + Clone + Send + Sync + 'static,
    G: Fn(Clip) -> Fut + Clone + Send + Sync + 'static,
    Fut: std::future::Future<Output = Result<Value, String>> + Send + 'static,
{
    let respond = |r: Result<Value, String>| {
        r.map(Json)
            .map_err(|error| (StatusCode::BAD_REQUEST, Json(json!({"error":error}))))
    };
    Router::new()
        .route(
            "/api/clip/status",
            get(move || async move { respond(status()) }),
        )
        .route(
            "/api/clip",
            post(move |Json(input): Json<Clip>| async move { respond(save(input).await) }),
        )
        .layer(axum::extract::DefaultBodyLimit::max(128 * 1024))
        .layer(middleware::from_fn_with_state(token, authorize))
}
pub(super) fn start(state: &AppState, app: &AppHandle) {
    if PORT.get().is_some() {
        return;
    }
    let Ok(cfg) = settings(app, state, None) else {
        return;
    };
    let Ok(socket) = std::net::TcpListener::bind(("127.0.0.1", 41595))
        .or_else(|_| std::net::TcpListener::bind(("127.0.0.1", 0)))
    else {
        return;
    };
    if socket.set_nonblocking(true).is_err() {
        return;
    }
    let Ok(listener) = tokio::net::TcpListener::from_std(socket) else {
        return;
    };
    let Ok(addr) = listener.local_addr() else {
        return;
    };
    let status_app = app.clone();
    let sender = app.clone();
    let routes = router(
        cfg.clipper_token,
        move || {
            let cloud = config(&status_app)?.cloud_first_ingest;
            status_app.state::<AppState>().read(|rt| {
                let name = rt
                    .root_path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                Ok(json!({
                    "version":env!("CARGO_PKG_VERSION"),
                    "library":name,
                    "cloudFirstIngest":cloud,
                    "folders":rt.db.list_folder_tree()?
                }))
            })
        },
        move |clip| ingest(sender.clone(), clip),
    );
    if PORT.set(addr.port()).is_ok() {
        tauri::async_runtime::spawn(async move {
            let _ = axum::serve(listener, routes).await;
        });
    }
}

#[tokio::test]
async fn loopback_routes() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api/clip", listener.local_addr().unwrap());
    // Use a fixed media response and Drive acknowledgement. Exercise the actual
    // HTTP transport, JSON contract, folder lookup, SQLite and local file writes.
    struct TestDrive;
    impl folio_core::upload::Uploader for TestDrive {
        async fn upload(&mut self, _: &[u8], _: &str, folder: &str) -> Result<String, String> {
            assert_eq!(folder, "CG");
            Ok("remote".into())
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().to_owned();
    std::fs::create_dir(root.join("CG")).unwrap();
    let db = VaultDb::open(&root.join(".folio/folio.db")).unwrap();
    db.upsert_folder("target", None, "CG", "CG", "", "")
        .unwrap();
    let folders = db.list_folder_tree().unwrap();
    let save_root = root.clone();
    let routes = router(
        "secret".into(),
        move || {
            Ok(
                json!({"version":env!("CARGO_PKG_VERSION"),"library":"test","folders":folders,"cloudFirstIngest":true}),
            )
        },
        move |clip| {
            let path = save_root.clone();
            async move {
                let db = VaultDb::open(&path.join(".folio/folio.db"))?;
                let folder = clip.folder(&db)?;
                if let Some(id) = clip.existing(&db)? {
                    return Ok(json!({"assetId":id,"duplicate":true}));
                }
                let bytes = include_bytes!("../../icons/32x32.png").to_vec();
                let pending = Pending::prepare(clip, bytes, folder, true, &mut TestDrive).await?;
                let (id, duplicate) = pending.save(&path, &db)?;
                Ok(json!({"assetId":id,"duplicate":duplicate}))
            }
        },
    );
    let task = tokio::spawn(async move { axum::serve(listener, routes).await.unwrap() });
    let http = reqwest::Client::builder().no_proxy().build().unwrap();
    let url = format!("{base}/status");
    assert_eq!(http.get(&url).send().await.unwrap().status(), 401);
    assert_eq!(
        http.post(&base)
            .header("X-Folio-Token", "bad")
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    assert_eq!(
        http.get(&url)
            .header("X-Folio-Token", "secret")
            .header("Origin", "https://evil.example")
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let origin = "chrome-extension://abcdefgh";
    let options = http
        .request(reqwest::Method::OPTIONS, &base)
        .header("Origin", origin)
        .send()
        .await
        .unwrap();
    assert_eq!(options.status(), 204);
    assert_eq!(options.headers()["access-control-allow-origin"], origin);
    let status = http
        .get(url)
        .header("X-Folio-Token", "secret")
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(status["cloudFirstIngest"], true);
    assert_eq!(status["folders"][0]["id"], "target");
    let mut id = String::new();
    for duplicate in [false, true] {
        let result=http.post(&base)
            .header("Origin",origin)
            .header("X-Folio-Token","secret")
            .json(&json!({"imageUrl":"https://example.org/a.jpg","folderId":"target","prompt":"ocean","sourceSite":"MJ"}))
            .send().await.unwrap().error_for_status().unwrap().json::<Value>().await.unwrap();
        assert_eq!(result["duplicate"], duplicate);
        if duplicate {
            assert_eq!(result["assetId"], id)
        }
        id = result["assetId"].as_str().unwrap().to_owned();
    }
    let asset = db.get_asset(&id).unwrap().unwrap();
    assert_eq!(asset.drive_file_id.as_deref(), Some("remote"));
    assert_eq!(asset.folder_id, "target");
    assert!(asset.note.contains("Prompt ocean"));
    assert_eq!(std::fs::read_dir(root.join("CG")).unwrap().count(), 1);
    task.abort();
}

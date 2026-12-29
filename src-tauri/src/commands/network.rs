use super::*;
use folio_core::clipper_server::router;
use folio_core::{
    clip::{Clip, Pending},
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
    let (root, folder, mut cfg) = state.read(|rt| {
        Ok((
            rt.root_path.clone(),
            clip.folder(&rt.db)?,
            rt.db.get_drive_config()?,
        ))
    })?;
    if cloud && (!cfg.enabled || cfg.access_token.is_none()) {
        return Err("请先连接并启用 Google Drive，未保存本地文件".into());
    }
    let site = clip.source_site.clone();
    let image_url = clip.image_url.clone();
    let mut clip = clip;
    let bytes = clip.bytes().await?;
    let client = DriveClient::new(&*state)?;
    let pending = Pending::prepare(
        &root,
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

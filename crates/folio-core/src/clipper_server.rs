use crate::clip::Clip;
#[cfg(test)]
use crate::{clip::Pending, db::VaultDb};
use axum::{
    extract::{Request, State as HttpState},
    http::StatusCode,
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde_json::{json, Value};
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
pub fn router<F, G, Fut>(token: String, status: F, save: G) -> Router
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
            post(move |Json(input): Json<Clip>| async move {
                let board = input.target == crate::clip::Target::ActiveBoard;
                respond(save(input).await.map(|v| receipt(board, v)))
            }),
        )
        .layer(axum::extract::DefaultBodyLimit::max(48 * 1024 * 1024))
        .layer(middleware::from_fn_with_state(token, authorize))
}
fn receipt(board: bool, mut result: Value) -> Value {
    if board && result["target"] != "active_board" {
        result["fallback"] = json!("library");
        result["message"] = json!("未打开画布，已收录到素材库");
    }
    result
}
#[test]
fn destinations() {
    use crate::clip::Target;
    let old: Clip = serde_json::from_str("{}").unwrap();
    assert!(old.target == Target::Library);
    let direct: Clip = serde_json::from_value(json!({"target":"active_board"})).unwrap();
    assert!(direct.target == Target::ActiveBoard);
    let saved = json!({"assetId":"a"});
    assert_eq!(receipt(false, saved.clone()), saved);
    assert_eq!(receipt(true, saved)["fallback"], "library");
    assert!(receipt(true, json!({"target":"active_board"}))["fallback"].is_null());
}
#[tokio::test]
async fn loopback_routes() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/api/clip", listener.local_addr().unwrap());
    // Use a fixed media response and Drive acknowledgement. Exercise the actual
    // HTTP transport, JSON contract, folder lookup, SQLite and local file writes.
    struct TestDrive;
    impl crate::upload::Uploader for TestDrive {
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
        move |mut clip| {
            let path = save_root.clone();
            async move {
                let db = VaultDb::open(&path.join(".folio/folio.db"))?;
                let folder = clip.folder(&db)?;
                if let Some(id) = clip.existing(&db)? {
                    return Ok(json!({"assetId":id,"duplicate":true}));
                }
                let bytes = clip.bytes().await?;
                let pending =
                    Pending::prepare(&path, clip, bytes, folder, true, &mut TestDrive).await?;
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
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD
        .encode(include_bytes!("../../../src-tauri/icons/32x32.png"));
    let mut id = String::new();
    for duplicate in [false, true] {
        let result=http.post(&base)
            .header("Origin",origin)
            .header("X-Folio-Token","secret")
            .json(&json!({"imageBase64":format!("data:image/png;base64,{encoded}"),"imageUrl":"https://example.org/a.jpg","folderId":"target","prompt":"ocean","sourceSite":"MJ","tags":["02:15","黑神话 P2"]}))
            .send().await.unwrap().error_for_status().unwrap().json::<Value>().await.unwrap();
        assert_eq!(result["duplicate"], duplicate);
        if duplicate {
            assert_eq!(result["assetId"], id)
        }
        id = result["assetId"].as_str().unwrap().to_owned();
    }
    let response=http.post(&base).header("X-Folio-Token","secret")
        .json(&json!({"target":"active_board","imageUrl":"https://example.org/a.jpg","folderId":"target"}))
        .send().await.unwrap().error_for_status().unwrap().json::<Value>().await.unwrap();
    assert_eq!(response["fallback"], "library");
    assert_eq!(response["assetId"], id);
    let asset = db.get_asset(&id).unwrap().unwrap();
    assert_eq!(asset.drive_file_id.as_deref(), Some("remote"));
    assert_eq!(asset.folder_id, "target");
    assert!(!asset.note.contains(&encoded));
    assert_eq!(
        asset.source_url.as_deref(),
        Some("https://example.org/a.jpg")
    );
    assert!(asset.note.contains("Prompt ocean"));
    assert_eq!(asset.tags, ["02:15", "黑神话 P2", "MJ"]);
    assert_eq!(std::fs::read_dir(root.join("CG")).unwrap().count(), 1);
    task.abort();
}

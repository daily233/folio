use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub id: String,
    pub name: String,
    pub relative_path: String,
    pub abs_path: String,
    pub folder_id: String,
    pub file_type: String,
    pub format: String,
    pub size_bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_sec: Option<f64>,
    pub fps: Option<String>,
    pub codec: Option<String>,
    /// Half-star units, from 0 (unrated) through 10 (five stars).
    pub rating: u8,
    pub pinned: bool,
    pub tags: Vec<String>,
    pub note: String,
    #[serde(default)]
    pub source_url: Option<String>,
    pub palette: Vec<String>,
    pub cover_path: Option<String>,
    pub drive_file_id: Option<String>,
    pub sync_status: String,
    #[serde(default)]
    pub created_at: String,
    pub modified_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub relative_path: String,
    pub icon: String,
    pub color: String,
    pub drive_folder_id: Option<String>,
    pub cover_asset_id: Option<String>,
    pub children: Vec<FolderNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveConfig {
    pub enabled: bool,
    pub sync_deletions: bool,
    pub delete_mode: String, // "trash" | "permanent"
    pub client_id: String,
    pub client_secret: String,
    #[serde(default)]
    pub token_expires_at: Option<i64>,
    #[serde(default)]
    pub connected: bool,
    #[serde(default, rename = "hasBuiltInOAuth")]
    pub has_builtin_oauth: bool,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub root_folder_id: Option<String>,
    pub root_folder_name: String,
    pub account_email: Option<String>,
    pub last_page_token: Option<String>,
}

impl Default for DriveConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            sync_deletions: true,
            delete_mode: "trash".to_string(),
            client_id: String::new(),
            client_secret: String::new(),
            token_expires_at: None,
            connected: false,
            has_builtin_oauth: false,
            access_token: None,
            refresh_token: None,
            root_folder_id: None,
            root_folder_name: "FolioVault".to_string(),
            account_email: None,
            last_page_token: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncLogEntry {
    pub id: String,
    pub timestamp: String,
    pub action: String,
    pub detail: String,
    pub status: String, // "ok" | "syncing" | "error"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySnapshot {
    pub root_path: String,
    pub folders: Vec<FolderNode>,
    pub assets: Vec<Asset>,
    pub drive_config: DriveConfig,
    pub sync_logs: Vec<SyncLogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAssetMetaPayload {
    pub asset_id: String,
    pub name: Option<String>,
    pub tags: Option<Vec<String>>,
    pub note: Option<String>,
    pub rating: Option<u8>,
    pub pinned: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Board {
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    pub annotations: std::collections::HashMap<String, Vec<crate::db::annotations::Annotation>>,
    #[serde(default)]
    pub groups: Vec<BoardGroup>,
    #[serde(default)]
    pub recipes: Vec<BoardNode>,
    #[serde(default)]
    pub defaults: ImageDefaults,
    pub id: String,
    pub name: String,
    pub viewport_json: String,
    pub global_grayscale: bool,
    pub items: Vec<BoardItem>,
    #[serde(default)]
    pub nodes: Vec<BoardNode>,
    #[serde(default)]
    pub edges: Vec<BoardEdge>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BoardGroup {
    pub id: String,
    pub name: String,
    pub members: Vec<String>,
}
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ImageDefaults {
    #[serde(default)]
    pub upscale: crate::ai::ComfyUpscaleOptions,
    pub provider_id: Option<String>,
    pub resolution: String,
    pub aspect_ratio: String,
    pub quality: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BoardItem {
    pub id: String,
    pub kind: String,
    pub asset_id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub z_index: i64,
    pub flip_x: bool,
    #[serde(default)]
    pub flip_y: bool,
    pub grayscale: bool,
    pub crop_json: Option<String>,
    #[serde(default)]
    pub depth_json: Option<String>,
    #[serde(default)]
    pub grade_json: Option<String>,
    pub note_text: String,
}

#[derive(Default)]
pub struct NoteMeta {
    pub title: String,
    pub author: String,
    pub source: String,
    pub original: String,
    pub body: String,
    lines: Vec<String>,
}
pub fn parse_asset_note_meta(note: &str, source_url: Option<&str>) -> NoteMeta {
    let mut meta = NoteMeta::default();
    let mut body = vec![];
    for line in note.split('\n') {
        let Some((key, value)) = line.split_once(' ') else {
            body.push(line);
            continue;
        };
        let field = match key {
            "标题" => &mut meta.title,
            "作者" => &mut meta.author,
            "来源" => &mut meta.source,
            "原图" => &mut meta.original,
            _ => {
                body.push(line);
                continue;
            }
        };
        *field = value.trim().into();
        meta.lines.push(line.into());
    }
    meta.body = body.join("\n");
    if meta.original.is_empty() {
        meta.original = source_url.unwrap_or_default().into();
    }
    meta
}
impl NoteMeta {
    pub fn merge(&self, body: &str) -> String {
        let mut parts = self.lines.clone();
        if !body.is_empty() {
            parts.push(body.into());
        }
        parts.join("\n")
    }
}
#[test]
fn note_roundtrip() {
    let m = parse_asset_note_meta(
        "标题 A B\nPrompt cat\n作者 C\n来源 web\n原图 https://x.org\n\n手写",
        None,
    );
    assert_eq!(m.body, "Prompt cat\n\n手写");
    let n = parse_asset_note_meta(&m.merge("Seed 1"), None);
    assert_eq!(
        (
            n.title.as_str(),
            n.author.as_str(),
            n.source.as_str(),
            n.original.as_str(),
            n.body.as_str()
        ),
        ("A B", "C", "web", "https://x.org", "Seed 1")
    );
    assert_eq!(
        parse_asset_note_meta("", Some("fallback")).original,
        "fallback"
    );
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum NodeKind {
    #[default]
    ImageGen,
    Agent,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BoardNode {
    /// Size sent to the image endpoint, retained on generated recipes only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_size: Option<String>,
    #[serde(default)]
    pub model_label: String,
    #[serde(default)]
    pub model_brand: String,
    #[serde(default)]
    pub upscale: crate::ai::ComfyUpscaleOptions,
    #[serde(default)]
    pub upscale_model: Option<String>,
    pub id: String,
    pub kind: NodeKind,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub title: String,
    pub provider_id: Option<String>,
    #[serde(default)]
    pub use_annotations: bool,
    pub prompt: String,
    pub aspect_ratio: String,
    pub quality: String,
    pub resolution: String,
    pub count: u8,
    pub output_text: String,
    pub output_asset_ids: Vec<String>,
}
impl Default for BoardNode {
    fn default() -> Self {
        Self {
            request_size: None,
            id: String::new(),
            kind: NodeKind::ImageGen,
            model_label: String::new(),
            model_brand: String::new(),
            upscale: Default::default(),
            upscale_model: None,
            x: 0.,
            y: 0.,
            w: 360.,
            h: 330.,
            title: "AI 生图".into(),
            provider_id: None,
            use_annotations: false,
            prompt: String::new(),
            aspect_ratio: "auto".into(),
            quality: "medium".into(),
            resolution: "2K".into(),
            count: 1,
            output_text: String::new(),
            output_asset_ids: vec![],
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum NodeEndpoint {
    ItemOutput { item_id: String },
    NodeRefImageIn { node_id: String },
    NodeTextOut { node_id: String },
    NodePromptIn { node_id: String },
    NodeImageOut { node_id: String },
    ItemInput { item_id: String },
}
impl Default for NodeEndpoint {
    fn default() -> Self {
        Self::ItemOutput {
            item_id: String::new(),
        }
    }
}
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BoardEdge {
    pub id: String,
    pub from: NodeEndpoint,
    pub to: NodeEndpoint,
}

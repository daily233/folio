use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tauri::{AppHandle, Emitter};

const REPO_OWNER: &str = "daily233";
const REPO_NAME: &str = "folio";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_notes: String,
    pub published_at: Option<String>,
    pub release_url: String,
    pub download_url: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub downloaded: u64,
    pub total: u64,
    pub percent: u8,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    body: Option<String>,
    html_url: String,
    published_at: Option<String>,
    assets: Vec<GithubAsset>,
}

pub fn current_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

pub fn parse_semver(raw: &str) -> (u64, u64, u64) {
    let trimmed = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let core = trimmed.split('-').next().unwrap_or(trimmed);
    let mut parts = core.split('.');
    let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    parse_semver(latest) > parse_semver(current)
}

fn pick_platform_asset(assets: &[GithubAsset]) -> Option<&GithubAsset> {
    #[cfg(target_os = "windows")]
    {
        assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".exe"))
            })
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".msi"))
            })
    }
    #[cfg(target_os = "macos")]
    {
        assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".dmg"))
    }
    #[cfg(target_os = "linux")]
    {
        assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".appimage"))
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".deb"))
            })
    }
}

#[tauri::command]
pub fn get_app_version() -> String {
    current_app_version()
}

#[tauri::command]
pub async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    let current = current_app_version();
    let releases_url = format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/releases");
    let api_url = format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest");

    let client = Client::builder()
        .user_agent(format!("Folio/{current}"))
        .build()
        .map_err(|e| format!("init http client: {e}"))?;

    let resp = client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("无法连接更新服务器：{e}"))?;

    // No published release yet -> treat cleanly as up to date
    if resp.status().as_u16() == 404 {
        return Ok(UpdateCheckResult {
            current_version: current.clone(),
            latest_version: current,
            has_update: false,
            release_notes: String::new(),
            published_at: None,
            release_url: releases_url,
            download_url: None,
            asset_name: None,
            asset_size: None,
        });
    }

    if !resp.status().is_success() {
        return Err(format!("检查更新失败（HTTP {}）", resp.status().as_u16()));
    }

    let release: GithubRelease = resp
        .json()
        .await
        .map_err(|e| format!("解析更新信息失败：{e}"))?;

    let latest = release
        .tag_name
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .to_string();
    let has_update = is_newer_version(&current, &latest);
    let picked = pick_platform_asset(&release.assets);

    Ok(UpdateCheckResult {
        current_version: current,
        latest_version: latest,
        has_update,
        release_notes: release.body.unwrap_or_default(),
        published_at: release.published_at,
        release_url: release.html_url,
        download_url: picked.map(|a| a.browser_download_url.clone()),
        asset_name: picked.map(|a| a.name.clone()),
        asset_size: picked.map(|a| a.size),
    })
}

#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    download_url: String,
    asset_name: String,
) -> Result<String, String> {
    if !download_url.starts_with("https://") {
        return Err("无效的更新下载地址".to_string());
    }

    let safe_name = asset_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect::<String>();
    let file_name = if safe_name.is_empty() {
        "Folio-setup.exe".to_string()
    } else {
        safe_name
    };

    let updates_dir = std::env::temp_dir().join("folio-updates");
    std::fs::create_dir_all(&updates_dir).map_err(|e| format!("创建临时更新目录失败：{e}"))?;
    let dest_path = updates_dir.join(&file_name);

    let client = Client::builder()
        .user_agent(format!("Folio/{}", current_app_version()))
        .build()
        .map_err(|e| e.to_string())?;

    let mut resp = client
        .get(&download_url)
        .send()
        .await
        .map_err(|e| format!("下载更新包失败：{e}"))?;

    if !resp.status().is_success() {
        return Err(format!("下载失败（HTTP {}）", resp.status().as_u16()));
    }

    let total = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&dest_path)
        .await
        .map_err(|e| format!("写入更新包失败：{e}"))?;

    let mut downloaded: u64 = 0;
    let mut last_percent: u8 = 255;

    while let Some(chunk) = resp.chunk().await.map_err(|e| format!("读取下载流失败：{e}"))? {
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("写入数据失败：{e}"))?;
        downloaded += chunk.len() as u64;

        let percent = if total > 0 {
            ((downloaded.saturating_mul(100)) / total).min(100) as u8
        } else {
            0
        };
        if percent != last_percent || downloaded == total {
            last_percent = percent;
            let _ = app.emit(
                "folio://update-progress",
                UpdateProgress {
                    downloaded,
                    total,
                    percent,
                },
            );
        }
    }

    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);

    // Launch installer on Windows / reveal on other platforms
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new(&dest_path)
            .spawn()
            .map_err(|e| format!("启动安装程序失败：{e}"))?;
        // Exit Folio cleanly shortly after launching installer so NSIS can replace the binary
        let app_handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(450));
            app_handle.exit(0);
        });
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = crate::commands::open_in_default_app(app, dest_path.to_string_lossy().to_string());
    }

    Ok(dest_path.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison() {
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("0.1.0", "0.1.0"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
    }
}

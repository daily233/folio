use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;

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
    pub stage: String,
    pub message: Option<String>,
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
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        .user_agent(format!("Folio/{current}"))
        .build()
        .map_err(|e| format!("init http client: {e}"))?;

    check_release(&client, &api_url, &releases_url, std::env::consts::OS).await
}

async fn check_release(
    client: &Client,
    api_url: &str,
    releases_url: &str,
    platform: &str,
) -> Result<UpdateCheckResult, String> {
    let current = current_app_version();
    let resp = client
        .get(api_url)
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
            release_url: releases_url.into(),
            download_url: None,
            asset_name: None,
            asset_size: None,
        });
    }

    if matches!(resp.status().as_u16(), 403 | 429) {
        return web_release(client, releases_url, platform).await;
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
    // Never execute a URL or filename supplied solely by the webview.
    let release = check_for_updates().await?;
    if !release.has_update
        || release.download_url.as_ref() != Some(&download_url)
        || release.asset_name.as_ref() != Some(&asset_name)
        || !asset_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
    {
        return Err("更新信息已变化，请重新检查".into());
    }
    let file_name = asset_name;
    let updates_dir = std::env::temp_dir().join("folio-updates");
    std::fs::create_dir_all(&updates_dir).map_err(|e| format!("创建临时更新目录失败：{e}"))?;
    let dest_path = updates_dir.join(&file_name);

    let client = Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60))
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

    let total = release
        .asset_size
        .or_else(|| resp.content_length())
        .filter(|size| *size > 0)
        .ok_or("更新包大小无效")?;
    let part = updates_dir.join(format!("{file_name}.part"));
    let mut file = tokio::fs::File::create(&part)
        .await
        .map_err(|e| format!("写入更新包失败：{e}"))?;
    let mut downloaded = 0;
    let mut last_percent = 0;
    let emit = |percent| {
        let _ = app.emit("folio://update-progress", progress(total, total, percent));
    };
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("读取下载流失败：{e}"))?
    {
        downloaded += chunk.len() as u64;
        if downloaded > total {
            return Err("更新包大小异常".into());
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("写入数据失败：{e}"))?;
        let percent = (downloaded.saturating_mul(90) / total) as u8;
        if percent > last_percent && percent < 90 {
            last_percent = percent;
            let _ = app.emit(
                "folio://update-progress",
                progress(downloaded, total, percent),
            );
        }
    }
    if downloaded != total {
        return Err("更新包下载不完整，请重试".into());
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);
    tokio::fs::rename(&part, &dest_path)
        .await
        .map_err(|e| format!("保存更新包失败：{e}"))?;
    emit(90);

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        emit(95);
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let script = updates_dir.join("apply-update.ps1");
        let body = update_script(
            std::process::id(),
            &dest_path.to_string_lossy(),
            &exe.to_string_lossy(),
        );
        tokio::fs::write(&script, body)
            .await
            .map_err(|e| format!("创建升级脚本失败：{e}"))?;
        std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(script)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("启动静默升级失败：{e}"))?;
        tokio::time::sleep(std::time::Duration::from_millis(180)).await;
        emit(100);
        tokio::time::sleep(std::time::Duration::from_millis(170)).await;
        app.exit(0);
    }

    #[cfg(not(target_os = "windows"))]
    crate::commands::open_in_default_app(app, dest_path.to_string_lossy().to_string())?;

    Ok(dest_path.to_string_lossy().to_string())
}

fn progress(downloaded: u64, total: u64, percent: u8) -> UpdateProgress {
    let installing = percent >= 95;
    UpdateProgress {
        downloaded,
        total,
        percent,
        stage: if installing {
            "installing"
        } else {
            "downloading"
        }
        .into(),
        message: installing.then(|| "正在静默安装更新，完成后将自动重启…".into()),
    }
}

#[cfg(any(target_os = "windows", test))]
fn update_script(pid: u32, installer: &str, exe: &str) -> String {
    // Windows PowerShell 5.1 needs a BOM to read UTF-8 paths.
    let quote = |path: &str| path.replace('\'', "''");
    format!(
        r#"﻿$ErrorActionPreference = 'Stop'
$installer = '{}'
$currentExe = '{}'
try {{
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    while (Get-Process -Id {pid} -ErrorAction SilentlyContinue) {{
        if ([DateTime]::UtcNow -ge $deadline) {{ throw 'Folio exit timeout' }}
        Start-Sleep -Milliseconds 200
    }}
    $setup = Start-Process -FilePath $installer -ArgumentList '/S' -Wait -WindowStyle Hidden -PassThru
    if ($setup.ExitCode -ne 0) {{ throw "NSIS exit code $($setup.ExitCode)" }}
    try {{
        Add-Type -Namespace Folio -Name Shell -MemberDefinition '[System.Runtime.InteropServices.DllImport("shell32.dll")] public static extern void SHChangeNotify(int evt, uint flags, System.IntPtr a, System.IntPtr b);'
        [Folio.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
    }} catch {{}}
    try {{
        $refresh = Start-Process -FilePath "$env:SystemRoot\System32\ie4uinit.exe" -ArgumentList '-show' -WindowStyle Hidden -PassThru
        [void]$refresh.WaitForExit(5000)
    }} catch {{}}
    foreach ($candidate in @($currentExe, "$env:LOCALAPPDATA\Folio\Folio.exe", "$env:LOCALAPPDATA\Programs\Folio\Folio.exe")) {{
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {{
            Start-Process -FilePath $candidate
            break
        }}
    }}
}} catch {{
    $_ | Out-File -LiteralPath "$PSScriptRoot\update-error.log"
}} finally {{
    Remove-Item -LiteralPath $installer, $PSCommandPath -Force -ErrorAction SilentlyContinue
}}
"#,
        quote(installer),
        quote(exe)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_refresh_and_assets() {
        let script = update_script(10, "setup.exe", "folio.exe");
        let refresh = script
            .split_once("$setup.ExitCode")
            .unwrap()
            .1
            .split_once("foreach ($candidate")
            .unwrap()
            .0;
        for source in [refresh, include_str!("../nsis/hooks.nsh")] {
            for token in ["SHChangeNotify", "0x08000000", "ie4uinit.exe", "-show"] {
                assert!(source.contains(token));
            }
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("icons");
        for (name, n) in [
            ("32x32", 32),
            ("128x128", 128),
            ("128x128@2x", 256),
            ("icon", 512),
        ] {
            let img = image::open(dir.join(format!("{name}.png"))).unwrap();
            assert_eq!(img.to_rgba8().dimensions(), (n, n));
        }
        let ico = include_bytes!("../icons/icon.ico");
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 7, 0]);
        for (entry, n) in ico[6..118]
            .chunks_exact(16)
            .zip([16, 24, 32, 48, 64, 128, 256])
        {
            assert_eq!(&entry[..2], &[n as u8; 2]);
            let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let start = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            let img = image::load_from_memory(&ico[start..start + size]).unwrap();
            assert_eq!(img.to_rgba8().dimensions(), (n, n));
        }
    }

    #[test]
    fn silent_install_and_restart() {
        let script = update_script(
            123,
            r"C:\O'Brien\Folio setup.exe",
            r"C:\用户 1\O'Brien\Folio.exe",
        );
        assert!(script.starts_with('\u{feff}'));
        assert!(script.contains(r"$installer = 'C:\O''Brien\Folio setup.exe'"));
        assert!(script.contains(r"$currentExe = 'C:\用户 1\O''Brien\Folio.exe'"));
        for step in [
            "Get-Process -Id 123",
            "AddSeconds(15)",
            "Start-Sleep -Milliseconds 200",
            "-ArgumentList '/S' -Wait -WindowStyle Hidden",
            r"@($currentExe,",
            r"$env:LOCALAPPDATA\Folio\Folio.exe",
            r"$env:LOCALAPPDATA\Programs\Folio\Folio.exe",
            "Start-Process -FilePath $candidate",
            "Remove-Item -LiteralPath $installer, $PSCommandPath",
        ] {
            assert!(script.contains(step), "{step}");
        }
    }

    #[test]
    fn progress_payloads() {
        for percent in [0, 48, 90, 95, 100] {
            let value = serde_json::to_value(progress(10, 10, percent)).unwrap();
            assert_eq!(value["percent"], percent);
            assert_eq!(
                value["stage"],
                if percent <= 90 {
                    "downloading"
                } else {
                    "installing"
                }
            );
            assert_eq!(value["message"].is_string(), percent >= 95);
        }
    }

    #[test]
    fn semver_comparison() {
        assert!(is_newer_version("0.2.2", "v0.2.10"));
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("0.1.0", "0.1.0"));
        assert!(!is_newer_version("0.2.0", "v0.1.9"));
    }
}

fn atom_notes(xml: &str, tag: &str) -> Option<(String, Option<String>)> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    let entry = doc.descendants().find(|entry| {
        entry.has_tag_name("entry")
            && entry.children().any(|n| {
                let link = if n.has_tag_name("link") {
                    n.attribute("href")
                } else if n.has_tag_name("id") {
                    n.text()
                } else {
                    None
                };
                link.is_some_and(|s| {
                    s.ends_with(&format!("/releases/tag/{tag}"))
                        || (n.has_tag_name("id") && s.ends_with(&format!("/{tag}")))
                })
            })
    })?;
    let field = |name: &str| {
        entry
            .children()
            .find(|n| n.has_tag_name(name))
            .and_then(|n| n.text())
    };
    let mut plain = String::new();
    let mut inside = false;
    for c in field("content").unwrap_or_default().chars() {
        match c {
            '<' => inside = true,
            '>' if inside => {
                inside = false;
                plain.push(' ')
            }
            _ if !inside => plain.push(c),
            _ => (),
        }
    }
    let notes = plain
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    Some((notes, field("updated").map(String::from)))
}

async fn web_release(
    client: &Client,
    base: &str,
    platform: &str,
) -> Result<UpdateCheckResult, String> {
    let response = client
        .get(format!("{base}/latest"))
        .header("Accept", "application/json")
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("无法获取最新版本：{e}"))?;
    let redirect = response
        .url()
        .path()
        .rsplit_once("/releases/tag/")
        .map(|(_, t)| t.to_owned());
    let tag = if let Some(tag) = redirect {
        tag
    } else {
        #[derive(Deserialize)]
        struct Latest {
            tag_name: String,
        }
        response
            .json::<Latest>()
            .await
            .map_err(|e| format!("无法解析最新版本：{e}"))?
            .tag_name
    };
    let version = tag.trim_start_matches(['v', 'V']);
    if version.split('.').count() != 3
        || !version.split('.').all(|s| {
            !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<u64>().is_ok()
        })
    {
        return Err("版本号无效".into());
    }
    let feed = async {
        let xml = client
            .get(format!("{base}.atom"))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .text()
            .await
            .ok()?;
        atom_notes(&xml, &tag)
    };
    let name = match platform {
        "windows" => format!("Folio_{version}_x64-setup.exe"),
        "macos" => format!("Folio_{version}_{}.dmg", std::env::consts::ARCH),
        _ => format!("Folio_{version}_amd64.AppImage"),
    };
    let url = format!("{base}/download/{tag}/{name}");
    let (notes, head) = tokio::join!(feed, client.head(&url).send());
    let (release_notes, published_at) = notes.unwrap_or_default();
    let size = head.ok().filter(|r| r.status().is_success()).and_then(|r| {
        r.headers()
            .get("content-length")?
            .to_str()
            .ok()?
            .parse()
            .ok()
    });
    let current = current_app_version();
    Ok(UpdateCheckResult {
        has_update: is_newer_version(&current, version),
        current_version: current,
        latest_version: version.to_owned(),
        release_notes,
        published_at,
        release_url: format!("{base}/tag/{tag}"),
        download_url: Some(url),
        asset_name: Some(name),
        asset_size: size,
    })
}

#[cfg(test)]
#[tokio::test]
async fn rate_limit_web_fallback() {
    use axum::{
        http::StatusCode,
        response::Redirect,
        routing::{get, head},
        Router,
    };
    let app = Router::new()
        .route("/api", get(|| async { StatusCode::FORBIDDEN }))
        .route("/limited", get(|| async { StatusCode::TOO_MANY_REQUESTS }))
        .route(
            "/releases/latest",
            get(|| async { r#"{"tag_name":"v9.8.7"}"# }),
        )
        .route(
            "/web/releases/latest",
            get(|| async { Redirect::temporary("/releases/tag/v9.8.7") }),
        )
        .route("/releases/tag/v9.8.7", get(|| async { "html" }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let mut router = app;
    for prefix in ["", "/web"] {
        router=router.route(&format!("{prefix}/releases.atom"),get(||async{r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry><link href="/releases/tag/v8"/></entry><entry><link href="/releases/tag/v9.8.7"/><content>&lt;p&gt;更新说明&lt;/p&gt;</content><updated>2026-12-27</updated></entry></feed>"#}))
 .route(&format!("{prefix}/releases/download/v9.8.7/Folio_9.8.7_x64-setup.exe"),head(||async{[("content-length","123")]}));
    }
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let client = Client::builder().no_proxy().build().unwrap();
    for (endpoint, prefix) in [("api", ""), ("limited", "/web")] {
        let releases = format!("{base}{prefix}/releases");
        let result = check_release(&client, &format!("{base}/{endpoint}"), &releases, "windows")
            .await
            .unwrap();
        assert!(result.has_update);
        assert_eq!(result.latest_version, "9.8.7");
        assert_eq!(
            result.download_url.unwrap(),
            format!("{releases}/download/v9.8.7/Folio_9.8.7_x64-setup.exe")
        );
        assert_eq!(result.asset_size, Some(123));
        assert_eq!(result.release_notes, "更新说明");
        assert_eq!(result.published_at.as_deref(), Some("2026-12-27"));
    }
}

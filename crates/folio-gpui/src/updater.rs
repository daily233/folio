//! User-confirmed installer or portable updates.
use super::*;
use semver::Version;
use serde_json::Value;
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/daily233/folio/releases/latest";
#[derive(Clone)]
struct Release {
    version: Version,
    notes: String,
    asset: Option<AssetInfo>,
}
#[derive(Clone)]
struct AssetInfo {
    url: String,
    size: u64,
    sha: String,
}
fn installed() -> bool {
    std::env::current_exe().is_ok_and(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("Folio.exe"))
            || p.with_file_name("uninstall.exe").is_file()
    })
}
fn filename(version: &Version, setup: bool) -> String {
    if setup {
        format!("Folio_{version}_x64-setup.exe")
    } else {
        format!("Folio-GPUI_{version}_x64.exe")
    }
}
fn select(v: &Value, setup: bool) -> Result<Release, String> {
    let tag = v["tag_name"].as_str().ok_or("缺少版本")?;
    let version =
        Version::parse(tag.strip_prefix('v').unwrap_or(tag)).map_err(|e| e.to_string())?;
    let name = filename(&version, setup);
    let url = format!("https://github.com/daily233/folio/releases/download/{tag}/{name}");
    let asset = v["assets"].as_array().into_iter().flatten().find_map(|a| {
        if a["name"] != name || a["browser_download_url"] != url {
            return None;
        }
        let size = a["size"].as_u64()?;
        let sha = if a["digest"].is_null() {
            ""
        } else {
            a["digest"].as_str()?.strip_prefix("sha256:")?
        };
        (size > 0
            && size <= 1024 * 1024 * 1024
            && (a["digest"].is_null() || sha.len() == 64)
            && sha.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| AssetInfo {
            url: url.clone(),
            size,
            sha: sha.to_ascii_lowercase(),
        })
    });
    Ok(Release {
        version,
        notes: v["body"].as_str().unwrap_or("").to_string(),
        asset,
    })
}
fn http() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(concat!("Folio-GPUI/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(600))
        .build()?)
}
fn runtime() -> anyhow::Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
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
    let mut html = field("content").unwrap_or_default();
    while let Some((text, rest)) = html.split_once('<') {
        let Some((tag, tail)) = rest.split_once('>') else {
            break;
        };
        plain.push_str(text);
        let tag = tag
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .trim_end_matches('/')
            .to_ascii_lowercase();
        match tag.as_str() {
            "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                if !plain.is_empty() && !plain.ends_with('\n') {
                    plain.push('\n');
                }
                plain.push_str(if tag == "li" { "• " } else { "# " });
            }
            "br" | "/p" | "/div" | "/li" | "/h1" | "/h2" | "/h3" | "/h4" | "/h5" | "/h6"
            | "/tr" => plain.push('\n'),
            "/td" | "/th" => plain.push(' '),
            _ => {}
        }
        html = tail;
    }
    plain.push_str(html);
    let notes = html_escape::decode_html_entities(&plain)
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned();
    Some((notes, field("updated").map(String::from)))
}

fn limited(status: u16) -> bool {
    matches!(status, 403 | 429)
}
fn fallback(tag: &str, xml: &str, setup: bool) -> anyhow::Result<Release> {
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag))?;
    let name = filename(&version, setup);
    Ok(Release {
        version,
        notes: atom_notes(xml, tag).map(|x| x.0).unwrap_or_default(),
        asset: Some(AssetInfo {
            url: format!("https://github.com/daily233/folio/releases/download/{tag}/{name}"),
            sha: String::new(),
            size: 0,
        }),
    })
}
fn check() -> anyhow::Result<Release> {
    runtime()?.block_on(async {
        request_release(
            &http()?,
            LATEST,
            "https://github.com/daily233/folio/releases",
            installed(),
        )
        .await
    })
}
async fn request_release(
    client: &reqwest::Client,
    api: &str,
    web: &str,
    setup: bool,
) -> anyhow::Result<Release> {
    let get = |u: &str| client.get(u).timeout(Duration::from_secs(20));
    let res = get(api).send().await?;
    if !limited(res.status().as_u16()) {
        return select(&res.error_for_status()?.json::<Value>().await?, setup)
            .map_err(anyhow::Error::msg);
    }
    let res = get(&format!("{web}/latest"))
        .header("Accept", "application/json")
        .send()
        .await?
        .error_for_status()?;
    let tag = if let Some((_, tag)) = res.url().path().rsplit_once("/releases/tag/") {
        tag.to_owned()
    } else {
        res.json::<Value>().await?["tag_name"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    let xml = async {
        get(&format!("{web}.atom"))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .text()
            .await
            .ok()
    }
    .await
    .unwrap_or_default();
    fallback(&tag, &xml, setup)
}
#[cfg(any(windows, test))]
const SWAP: &str = r#"
$ErrorActionPreference = 'Stop'
$target = $env:FOLIO_EXE
$part = $env:FOLIO_PART
$backup = $part + '.previous'
$old = Get-Process -Id ([int]$env:FOLIO_PID) -ErrorAction SilentlyContinue
if ($old -and !$old.WaitForExit(90000)) { exit 1 }
try {
  if ((Get-FileHash -LiteralPath $part -Algorithm SHA256).Hash -ne $env:FOLIO_SHA) { throw 'Checksum mismatch' }
  if ($env:FOLIO_SETUP -eq 'true') {
    $dir = Split-Path -Parent $target
    $proc = Start-Process -FilePath $part -ArgumentList "/S /D=$dir" -Wait -PassThru
    if ($proc.ExitCode -ne 0) { throw 'Installation failed' }
    Start-Process -FilePath (Join-Path $dir 'Folio.exe')
    Remove-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
    exit 0
  }
  [System.IO.File]::Replace($part, $target, $backup)
  try {
    Add-Type -Namespace Folio -Name Shell -MemberDefinition '[System.Runtime.InteropServices.DllImport("shell32.dll")] public static extern void SHChangeNotify(int evt, uint flags, System.IntPtr a, System.IntPtr b);'
    [Folio.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
    & "$env:SystemRoot\System32\ie4uinit.exe" -show
  } catch {}
  try { Start-Process -FilePath $target }
  catch { [System.IO.File]::Replace($backup,$target,$null); throw }
  Remove-Item -LiteralPath $backup -Force -ErrorAction SilentlyContinue
} catch {
  Remove-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
  Start-Process -FilePath $target
  exit 1
}
"#;
#[cfg(windows)]
pub fn refresh_icons() {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, first: *const (), second: *const ());
    }
    let Some(dir) = dirs::config_dir() else {
        return;
    };
    let marker = dir.join("com.daily233.folio/gpui-icon-version");
    if std::fs::read_to_string(&marker).as_deref().ok() != Some(CURRENT) {
        // SHCNE_ASSOCCHANGED uses no item pointers.
        unsafe { SHChangeNotify(0x08000000, 0, std::ptr::null(), std::ptr::null()) }
        let _ = std::fs::create_dir_all(marker.parent().unwrap());
        let _ = std::fs::write(marker, CURRENT);
    }
}
#[cfg(windows)]
fn handoff(part: tempfile::NamedTempFile, sha: &str) -> anyhow::Result<()> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe()?;
    let ps = std::path::PathBuf::from(
        std::env::var_os("SystemRoot").ok_or_else(|| anyhow::anyhow!("缺少 Windows 目录"))?,
    )
    .join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let (_, path) = part.keep()?;
    let result = std::process::Command::new(ps)
        .creation_flags(0x08000000)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            SWAP,
        ])
        .env("FOLIO_PID", std::process::id().to_string())
        .env("FOLIO_SETUP", installed().to_string())
        .env("FOLIO_EXE", exe)
        .env("FOLIO_PART", &path)
        .env("FOLIO_SHA", sha)
        .spawn();
    if let Err(e) = result {
        let _ = std::fs::remove_file(path);
        return Err(e.into());
    }
    Ok(())
}
#[cfg(not(windows))]
fn handoff(_: tempfile::NamedTempFile, _: &str) -> anyhow::Result<()> {
    anyhow::bail!("仅支持 Windows")
}
fn download(asset: AssetInfo, progress: impl Fn(u8)) -> anyhow::Result<()> {
    use ring::digest::{Context, SHA256};
    use std::io::Write;
    let exe = std::env::current_exe()?;
    let mut part = tempfile::Builder::new()
        .prefix("Folio-")
        .suffix(if installed() { ".exe" } else { ".part" })
        .tempfile_in(exe.parent().unwrap())?;
    let mut hash = Context::new(&SHA256);
    runtime()?.block_on(async {
        let mut response = http()?.get(&asset.url).send().await?.error_for_status()?;
        let size = if asset.size == 0 {
            response.content_length().unwrap_or_default()
        } else {
            asset.size
        };
        let mut signature = Vec::with_capacity(2);
        let (mut bytes, mut last) = (0u64, 0u8);
        while let Some(chunk) = response.chunk().await? {
            bytes += chunk.len() as u64;
            anyhow::ensure!(
                bytes <= 1024 * 1024 * 1024 && (size == 0 || bytes <= size),
                "下载超出预期大小"
            );
            signature.extend(chunk.iter().take(2 - signature.len()).copied());
            if signature.len() == 2 {
                anyhow::ensure!(signature == b"MZ", "下载内容不是 Windows 可执行文件");
            }
            hash.update(&chunk);
            part.write_all(&chunk)?;
            let pct = (bytes * 90 / size.max(bytes).max(1)) as u8;
            if pct != last {
                progress(pct);
                last = pct;
            }
        }
        anyhow::ensure!(bytes >= 64 && (size == 0 || bytes == size), "下载不完整");
        Ok::<_, anyhow::Error>(())
    })?;
    let digest: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect();
    anyhow::ensure!(
        asset.sha.is_empty() || digest == asset.sha,
        "SHA-256 校验失败"
    );
    part.as_file().sync_all()?;
    progress(95);
    handoff(part, &digest)
}
#[derive(Default)]
pub struct Update {
    release: Option<Release>,
    checking: bool,
    progress: Option<u8>,
    error: Option<String>,
}
impl Studio {
    pub fn update_available(&self) -> bool {
        self.update
            .release
            .as_ref()
            .is_some_and(|r| r.version > Version::parse(CURRENT).unwrap())
    }
    pub fn check_update(&mut self) {
        if self.update.checking || self.update.progress.is_some() {
            return;
        }
        self.update.checking = true;
        self.background(
            || Ok(check()),
            |s, r, _| {
                s.update.checking = false;
                s.update.error = None;
                match r {
                    Ok(info) => s.update.release = Some(info),
                    Err(e) => s.update.error = Some(e.to_string()),
                }
            },
        );
    }
    fn install(&mut self, asset: AssetInfo) {
        if !cfg!(windows) || self.update.progress.is_some() {
            return;
        }
        self.update.progress = Some(0);
        let tx = self.done.clone();
        self.background(
            move || {
                Ok(download(asset, |n| {
                    let _ = tx.send(Box::new(move |s, _| s.update.progress = Some(n)));
                }))
            },
            |s, r, cx| match r {
                Ok(()) => {
                    cx.spawn(async move |_, cx| {
                        Timer::after(Duration::from_millis(350)).await;
                        let _ = cx.update(|cx| cx.quit());
                    })
                    .detach();
                }
                Err(e) => {
                    s.update.progress = None;
                    s.update.error = Some(e.to_string());
                }
            },
        );
    }
    pub fn update_view(&self, cx: &Context<Self>) -> Div {
        let u = &self.update;
        let mut panel = stack().w_full().min_w_0().gap_3().flex_shrink_0().child(
            ui::inset().child(
                bar()
                    .gap_3()
                    .child(icons::logo())
                    .child(
                        stack()
                            .flex_1()
                            .child(ui::heading("Folio · Windows"))
                            .child(div().text_lg().child(format!("v{CURRENT}"))),
                    )
                    .child(ui::primary(button(
                        "check",
                        if u.checking {
                            "检查中…"
                        } else {
                            "检查更新"
                        },
                        cx,
                        |s, _, _| s.check_update(),
                    ))),
            ),
        );
        if let Some(e) = &u.error {
            panel = panel.child(
                ui::inset()
                    .child(ui::heading("更新检查或下载失败"))
                    .child(div().text_color(rgb(0xfda4af)).child(e.clone())),
            );
        }
        if let Some(r) = &u.release {
            let mut latest = ui::inset()
                .child(ui::heading("最新发布"))
                .child(format!("v{}", r.version));
            if let Some(n) = u.progress {
                latest = latest.child(format!("{n}%")).child(
                    div()
                        .rounded_full()
                        .overflow_hidden()
                        .h(px(6.))
                        .bg(rgb(0x393942))
                        .child(
                            div()
                                .h_full()
                                .w(relative(n as f32 / 100.))
                                .bg(rgb(0x38bdf8)),
                        ),
                );
            } else if r.version > Version::parse(CURRENT).unwrap() {
                if let Some(a) = r.asset.clone().filter(|_| cfg!(windows)) {
                    latest = latest.child(ui::primary(button(
                        "install",
                        "立即升级",
                        cx,
                        move |s, _, _| s.install(a.clone()),
                    )));
                } else {
                    latest = latest.child("未找到匹配的 Windows x64 更新文件");
                }
            } else {
                latest = latest.child("当前已是最新版本");
            }
            panel = panel.child(
                latest.child(ui::vertical(
                    stack().w_full().min_w_0().max_h(px(250.)),
                    &self.bars.notes,
                    stack()
                        .gap_1p5()
                        .id("notes-release")
                        .max_h(px(250.))
                        .bg(rgb(0x202028))
                        .rounded_md()
                        .p_3()
                        .children(note_lines(&r.notes).into_iter().map(note_row)),
                )),
            );
        }
        panel
    }
}
#[core::prelude::v1::test]
fn release_selection() {
    let mut data = serde_json::json!({"tag_name":"v0.4.2","assets":[{"name":"Folio_0.4.2_x64-setup.exe"},{"name":"Folio-GPUI_0.4.2_x64.exe","size":100,"digest":format!("sha256:{}","b".repeat(64)),"browser_download_url":"https://github.com/daily233/folio/releases/download/v0.4.2/Folio-GPUI_0.4.2_x64.exe"}]});
    assert!(select(&data, false).unwrap().asset.is_some());
    data["assets"][1]["browser_download_url"] = "https://example.org/bad.exe".into();
    assert!(select(&data, false).unwrap().asset.is_none());
}
#[core::prelude::v1::test]
fn ordered_replacement() {
    let mut script = SWAP;
    for fragment in [
        "WaitForExit",
        "Get-FileHash",
        "[System.IO.File]::Replace",
        "SHChangeNotify(0x08000000",
        "ie4uinit.exe",
        "-show",
        "Start-Process",
    ] {
        script = script.split_once(fragment).unwrap().1;
    }
    assert!(script.contains("Replace($backup"));
}
#[core::prelude::v1::test]
fn web_and_setup() {
    for status in [403, 429] {
        assert!(limited(status));
    }
    assert!(!limited(500));
    let rel = fallback(
        "v1.2.3",
        "<feed><entry><id>a/v1.2.3</id><content>说明</content></entry></feed>",
        true,
    )
    .unwrap();
    assert_eq!(rel.notes, "说明");
    let url = rel.asset.unwrap().url;
    assert!(url.ends_with("/Folio_1.2.3_x64-setup.exe"));
    let data = serde_json::json!({"tag_name":"v1.2.3","assets":[{"name":"Folio_1.2.3_x64-setup.exe","size":50,"browser_download_url":url}]});
    assert!(
        select(&data, true).unwrap().asset.is_some()
            && select(&data, false).unwrap().asset.is_none()
    );
    assert!(fallback("../bad", "", false).is_err());
    let mut script = SWAP;
    for word in [
        "WaitForExit",
        "Get-FileHash",
        "/S /D=$dir",
        "-Wait",
        "ExitCode",
        "Join-Path $dir 'Folio.exe'",
    ] {
        script = script.split_once(word).unwrap().1;
    }
}

#[core::prelude::v1::test]
fn rate_limited_http() {
    use axum::{Router, http::StatusCode, response::Redirect, routing::get};
    runtime().unwrap().block_on(async{
for code in [403,429]{
let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
let host=format!("http://{}",listener.local_addr().unwrap());
let latest=if code==403{get(||async{axum::Json(serde_json::json!({"tag_name":"v1.2.3"}))})}else{get(||async{Redirect::temporary("/releases/tag/v1.2.3")})};
let router=Router::new().route("/api",get(move||async move{StatusCode::from_u16(code).unwrap()}))
.route("/releases/latest",latest).route("/releases/tag/v1.2.3",get(||async{"web"}))
.route("/releases.atom",get(||async{r#"<feed><entry><link href="/releases/tag/v1.2.3"/><content>&lt;p&gt;测试说明&lt;/p&gt;</content></entry></feed>"#}));
let server=tokio::spawn(async move{axum::serve(listener,router).await.unwrap()});
let client=reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(3)).build().unwrap();
let release=request_release(&client,&format!("{host}/api"),&format!("{host}/releases"),code==403).await.unwrap();
assert_eq!(release.notes,"测试说明");
let url=release.asset.unwrap().url;
assert!(url.ends_with(if code==403{"Folio_1.2.3_x64-setup.exe"}else{"Folio-GPUI_1.2.3_x64.exe"}));
server.abort()
}
});
}

#[derive(Debug, PartialEq)]
enum NoteLine {
    Heading(String),
    Bullet(String),
    Paragraph(String),
}
fn note_lines(notes: &str) -> Vec<NoteLine> {
    notes
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty()
                || (line.len() >= 3
                    && (line.chars().all(|c| c == '-') || line.chars().all(|c| c == '*')))
            {
                return None;
            }
            let (kind, text): (fn(String) -> NoteLine, &str) = if line.starts_with('#') {
                (NoteLine::Heading, line.trim_matches('#'))
            } else if line == "下载与安装"
                || (line.starts_with("Folio v") && line.ends_with("更新说明"))
                || line.split_once('、').is_some_and(|(n, _)| {
                    matches!(
                        n,
                        "一" | "二" | "三" | "四" | "五" | "六" | "七" | "八" | "九" | "十"
                    )
                })
            {
                (NoteLine::Heading, line)
            } else if let Some(rest) = ["- ", "* ", "• ", "· "]
                .into_iter()
                .find_map(|prefix| line.strip_prefix(prefix))
            {
                (NoteLine::Bullet, rest)
            } else {
                (NoteLine::Paragraph, line)
            };
            let clean = text
                .trim()
                .replace("**", "")
                .replace("__", "")
                .replace('`', "");
            (!clean.is_empty()).then(|| kind(clean))
        })
        .collect()
}
fn note_row(line: NoteLine) -> Div {
    match line {
        NoteLine::Heading(text) => div()
            .mt_2()
            .mb_1()
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0xe0f2fe))
            .child(text),
        NoteLine::Bullet(text) => bar()
            .items_start()
            .gap_2()
            .child(div().text_color(rgb(0x7dd3fc)).child("•"))
            .child(div().flex_1().min_w_0().whitespace_normal().child(text)),
        NoteLine::Paragraph(text) => div().child(text),
    }
    .w_full()
    .min_w_0()
    .flex_shrink_0()
    .whitespace_normal()
}
#[core::prelude::v1::test]
fn release_markdown() {
    use NoteLine::*;
    assert_eq!(
        note_lines("# **标题**\n---\n- `PNG`\n* __复制__\n• 导出\n***\n正文"),
        vec![
            Heading("标题".into()),
            Bullet("PNG".into()),
            Bullet("复制".into()),
            Bullet("导出".into()),
            Paragraph("正文".into())
        ]
    );
}

#[core::prelude::v1::test]
fn atom_layout() {
    let xml = "<feed><entry><id>a/v1</id><content><![CDATA[<p>甲&nbsp; 乙<br>丙<br/>丁</p><ul><li>一</li><li>二 &amp; 三</li></ul>]]></content></entry></feed>";
    assert_eq!(
        atom_notes(xml, "v1").unwrap().0,
        "甲 乙\n丙\n丁\n• 一\n• 二 & 三"
    );
}
#[core::prelude::v1::test]
fn chinese_notes() {
    use NoteLine::*;
    assert_eq!(
        note_lines("Folio v0.4.9 更新说明\n一、画布\n· 平滑\n十、其他\n下载与安装"),
        vec![
            Heading("Folio v0.4.9 更新说明".into()),
            Heading("一、画布".into()),
            Bullet("平滑".into()),
            Heading("十、其他".into()),
            Heading("下载与安装".into())
        ]
    );
}

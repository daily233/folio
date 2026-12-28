//! Only user-confirmed installs may touch the portable executable.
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
fn select(v: &Value) -> Result<Release, String> {
    let tag = v["tag_name"].as_str().ok_or("缺少版本")?;
    let version =
        Version::parse(tag.strip_prefix('v').unwrap_or(tag)).map_err(|e| e.to_string())?;
    let name = format!("Folio-GPUI_{version}_x64.exe");
    let url = format!("https://github.com/daily233/folio/releases/download/{tag}/{name}");
    let asset = v["assets"].as_array().into_iter().flatten().find_map(|a| {
        if a["name"] != name || a["browser_download_url"] != url {
            return None;
        }
        let size = a["size"].as_u64()?;
        let sha = a["digest"].as_str()?.strip_prefix("sha256:")?;
        (size > 0
            && size <= 1024 * 1024 * 1024
            && sha.len() == 64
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
fn check() -> anyhow::Result<Release> {
    runtime()?.block_on(async {
        let v = http()?
            .get(LATEST)
            .timeout(Duration::from_secs(20))
            .send()
            .await?
            .error_for_status()?
            .json::<Value>()
            .await?;
        select(&v).map_err(anyhow::Error::msg)
    })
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
    anyhow::bail!("仅支持 Windows 便携版")
}
fn download(asset: AssetInfo, progress: impl Fn(u8)) -> anyhow::Result<()> {
    use ring::digest::{Context, SHA256};
    use std::io::Write;
    let exe = std::env::current_exe()?;
    let mut part = tempfile::Builder::new()
        .prefix("Folio-")
        .suffix(".part")
        .tempfile_in(exe.parent().unwrap())?;
    let mut hash = Context::new(&SHA256);
    runtime()?.block_on(async {
        let mut response = http()?.get(&asset.url).send().await?.error_for_status()?;
        let (mut bytes, mut last) = (0u64, 0u8);
        while let Some(chunk) = response.chunk().await? {
            bytes += chunk.len() as u64;
            anyhow::ensure!(bytes <= asset.size, "下载超出预期大小");
            hash.update(&chunk);
            part.write_all(&chunk)?;
            let pct = (bytes * 90 / asset.size) as u8;
            if pct != last {
                progress(pct);
                last = pct;
            }
        }
        anyhow::ensure!(bytes == asset.size, "下载不完整");
        Ok::<_, anyhow::Error>(())
    })?;
    let digest: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect();
    anyhow::ensure!(digest == asset.sha, "SHA-256 校验失败");
    part.as_file().sync_all()?;
    progress(95);
    handoff(part, &asset.sha)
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
        let mut panel = stack().gap_3().flex_shrink_0().child(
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
                    latest = latest.child("需要带 SHA-256 的 Windows x64 便携版");
                }
            } else {
                latest = latest.child("当前已是最新版本");
            }
            panel = panel.child(
                latest.child(
                    div()
                        .id("notes-release")
                        .max_h(px(250.))
                        .overflow_y_scroll()
                        .bg(rgb(0x202028))
                        .rounded_md()
                        .p_3()
                        .child(r.notes.clone()),
                ),
            );
        }
        panel
    }
}
#[core::prelude::v1::test]
fn release_selection() {
    let mut data = serde_json::json!({"tag_name":"v0.4.1","assets":[{"name":"Folio_0.4.1_x64-setup.exe"},{"name":"Folio-GPUI_0.4.1_x64.exe","size":100,"digest":format!("sha256:{}","b".repeat(64)),"browser_download_url":"https://github.com/daily233/folio/releases/download/v0.4.1/Folio-GPUI_0.4.1_x64.exe"}]});
    assert!(select(&data).unwrap().asset.is_some());
    data["assets"][1]["browser_download_url"] = "https://example.org/bad.exe".into();
    assert!(select(&data).unwrap().asset.is_none());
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

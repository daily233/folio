//! Local provider preferences. No vault path, credentials in board data or raw HTTP errors.
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use reqwest::blocking::{multipart, Client, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{
    env, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
mod comfy_runtime;
pub use comfy_runtime::*;
mod upscale;
pub use upscale::*;
type Result<T> = std::result::Result<T, String>;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ProviderKind {
    #[default]
    OpenAiImage,
    GeminiImage,
    OpenAiChat,
    GeminiChat,
    CodexCli,
    CustomCli,
    ComfyUi,
}
use ProviderKind::*;
mod discovery;
mod image_tool;
pub use discovery::*;
pub use image_tool::*;
impl ProviderKind {
    pub fn image(self) -> bool {
        matches!(self, OpenAiImage | GeminiImage | ComfyUi)
    }
    pub fn cli(self) -> bool {
        matches!(self, CodexCli | CustomCli)
    }
    fn gemini(self) -> bool {
        matches!(self, GeminiImage | GeminiChat)
    }
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ApiProviderConfig {
    pub id: String,
    pub kind: ProviderKind,
    pub name: String,
    pub enabled: bool,
    pub base_url: String,
    pub api_key: String,
    #[serde(default)]
    pub env_var: String,
    // Legacy entries have no mode. Keep deliberately custom URLs distinct even
    // when they happen to match the built-in catalog.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub official: Option<bool>,
    pub model: String,
    pub system_prompt: String,
    pub cli_path: String,
    pub extra_args: String,
    pub reasoning_effort: String,
    pub workflow_json: String,
    #[serde(default)]
    pub comfy_dir: String,
    #[serde(default = "auto_start_default")]
    pub comfy_auto_start: bool,
}
fn auto_start_default() -> bool {
    true
}
pub struct ProviderPreset {
    pub name: &'static str,
    pub base_url: &'static str,
    pub env_var: &'static str,
    pub options: &'static [(ProviderKind, &'static str)],
}
impl ProviderPreset {
    pub fn config(&self, option: usize) -> ApiProviderConfig {
        let (kind, model) = self.options[option];
        ApiProviderConfig {
            name: self.name.into(),
            base_url: self.base_url.into(),
            env_var: self.env_var.into(),
            official: Some(true),
            model: model.into(),
            ..ApiProviderConfig::new(kind)
        }
    }
}
pub const CATALOG: &[ProviderPreset] = &[
    ProviderPreset {
        name: "OpenAI",
        base_url: "https://api.openai.com/v1",
        env_var: "OPENAI_API_KEY",
        options: &[(OpenAiImage, "gpt-image-1"), (OpenAiChat, "gpt-4o-mini")],
    },
    ProviderPreset {
        name: "Google (Gemini)",
        base_url: "https://generativelanguage.googleapis.com/v1beta",
        env_var: "GEMINI_API_KEY",
        options: &[
            (GeminiImage, "gemini-2.5-flash-image-preview"),
            (GeminiChat, "gemini-2.5-flash"),
        ],
    },
    ProviderPreset {
        name: "即梦 (火山方舟 Seedream)",
        base_url: "https://ark.cn-beijing.volces.com/api/v3",
        env_var: "ARK_API_KEY",
        options: &[(OpenAiImage, "doubao-seedream-4-5-251128")],
    },
    ProviderPreset {
        name: "DeepSeek",
        base_url: "https://api.deepseek.com/v1",
        env_var: "DEEPSEEK_API_KEY",
        options: &[(OpenAiChat, "deepseek-chat")],
    },
    ProviderPreset {
        name: "OpenRouter",
        base_url: "https://openrouter.ai/api/v1",
        env_var: "OPENROUTER_API_KEY",
        options: &[
            (OpenAiChat, "openai/gpt-4o-mini"),
            (OpenAiImage, "openai/gpt-image-1"),
        ],
    },
    ProviderPreset {
        name: "SiliconFlow (硅基流动)",
        base_url: "https://api.siliconflow.cn/v1",
        env_var: "SILICONFLOW_API_KEY",
        options: &[
            (OpenAiChat, "Qwen/Qwen2.5-7B-Instruct"),
            (OpenAiImage, "black-forest-labs/FLUX.1-schnell"),
        ],
    },
    ProviderPreset {
        name: "Kimi (Moonshot)",
        base_url: "https://api.moonshot.cn/v1",
        env_var: "MOONSHOT_API_KEY",
        options: &[(OpenAiChat, "moonshot-v1-8k")],
    },
    ProviderPreset {
        name: "智谱 GLM",
        base_url: "https://open.bigmodel.cn/api/paas/v4",
        env_var: "ZHIPU_API_KEY",
        options: &[
            (OpenAiChat, "glm-4-flash"),
            (OpenAiImage, "cogview-4-250304"),
        ],
    },
    ProviderPreset {
        name: "阿里云百炼 (DashScope)",
        base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1",
        env_var: "DASHSCOPE_API_KEY",
        options: &[(OpenAiChat, "qwen-plus")],
    },
    ProviderPreset {
        name: "ComfyUI (本机)",
        base_url: "http://127.0.0.1:8188",
        env_var: "",
        options: &[(ComfyUi, "")],
    },
];
impl ApiProviderConfig {
    pub fn new(kind: ProviderKind) -> Self {
        let (base_url, model) = CATALOG
            .iter()
            .find_map(|p| {
                p.options
                    .iter()
                    .find(|(k, _)| *k == kind)
                    .map(|(_, m)| (p.base_url, *m))
            })
            .unwrap_or_default();
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: format!("{kind:?}"),
            kind,
            enabled: true,
            comfy_auto_start: true,
            base_url: base_url.into(),
            model: model.into(),
            ..Self::default()
        }
    }
    fn url(&self, path: &str) -> String {
        format!("{}/{}", self.base_url.trim_end_matches('/'), path)
    }
    fn environment_key(&self) -> Option<String> {
        let name = self.env_var.trim();
        if name.is_empty() || name.contains(['=', '\0']) {
            return None;
        }
        env::var(name).ok().filter(|s| !s.trim().is_empty())
    }
    pub fn has_env_key(&self) -> bool {
        self.environment_key().is_some()
    }
    fn auth(&self, r: RequestBuilder) -> RequestBuilder {
        // Resolve only for this request. Never copy an environment value to the config.
        let from_env = if self.api_key.trim().is_empty() {
            self.environment_key()
        } else {
            None
        };
        let key = from_env.as_deref().unwrap_or(&self.api_key).trim();
        if key.is_empty() {
            return r;
        }
        if self.kind.gemini() {
            if let Ok(mut value) = reqwest::header::HeaderValue::from_str(key) {
                value.set_sensitive(true);
                r.header("x-goog-api-key", value)
            } else {
                r.header("x-goog-api-key", key)
            }
        } else {
            r.bearer_auth(key)
        }
    }
}
fn config_file() -> Result<PathBuf> {
    Ok(dirs::config_dir()
        .ok_or("找不到应用配置目录")?
        .join("com.daily233.folio/ai_providers.json"))
}
pub fn load_providers() -> Result<Vec<ApiProviderConfig>> {
    match fs::read(config_file()?) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| "接口配置格式错误".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(_) => Err("无法读取接口配置".into()),
    }
}
pub fn save_providers(list: &[ApiProviderConfig]) -> Result<()> {
    save_at(&config_file()?, list)
}
fn save_at(file: &Path, list: &[ApiProviderConfig]) -> Result<()> {
    let dir = file.parent().unwrap();
    fs::create_dir_all(dir).map_err(|_| "无法创建配置目录")?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|_| "无法创建配置文件")?;
    serde_json::to_writer_pretty(&mut tmp, list).map_err(|_| "写入接口配置失败")?;
    tmp.persist(file).map_err(|_| "保存接口配置失败")?;
    Ok(())
}
pub fn mask_secret(key: &str) -> String {
    if key.is_empty() {
        return String::new();
    }
    if key.chars().count() < 9 {
        return "****".into();
    }
    format!(
        "{}****{}",
        if key.starts_with("sk-") { "sk-" } else { "" },
        key.chars()
            .skip(key.chars().count() - 4)
            .collect::<String>()
    )
}
fn in_path(paths: &std::ffi::OsStr) -> Option<PathBuf> {
    env::split_paths(paths)
        .filter(|p| p.is_absolute())
        .flat_map(|p| ["codex.exe", "codex.cmd", "codex.bat", "codex"].map(|s| p.join(s)))
        .find(|p| p.is_file())
}
pub fn detect_codex() -> Option<PathBuf> {
    if let Some(p) = env::var_os("PATH").and_then(|s| in_path(&s)) {
        return Some(p);
    }
    #[cfg(windows)]
    {
        if let Some(p) = env::var_os("LOCALAPPDATA")
            .and_then(|d| fs::read_dir(PathBuf::from(d).join("OpenAI/Codex/bin")).ok())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path().join("codex.exe"))
            .filter(|p| p.is_file())
            .max_by_key(|p| p.metadata().ok()?.modified().ok())
        {
            return Some(p);
        }
        return env::var_os("APPDATA")
            .map(|p| PathBuf::from(p).join("npm/codex.cmd"))
            .filter(|p| p.is_file());
    }
    #[cfg(not(windows))]
    None
}
#[cfg(any(windows, test))]
fn proxy_settings(enabled: bool, server: &str) -> Vec<(&'static str, String)> {
    if !enabled {
        return vec![];
    }
    let mut out = vec![];
    for (scheme, var) in [("http", "HTTP_PROXY"), ("https", "HTTPS_PROXY")] {
        let raw = if server.contains('=') {
            server
                .split(';')
                .filter_map(|s| s.split_once('='))
                .find(|(k, _)| k.trim().eq_ignore_ascii_case(scheme))
                .map(|(_, v)| v)
        } else {
            Some(server)
        };
        let Some(addr) = raw.map(str::trim) else {
            continue;
        };
        let addr = addr.strip_prefix("http://").unwrap_or(addr);
        let Some((host, port)) = addr.rsplit_once(':') else {
            continue;
        };
        if host.is_empty()
            || !(host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
                || host
                    .strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'))
                    .is_some_and(|s| s.parse::<std::net::Ipv6Addr>().is_ok()))
        {
            continue;
        }
        if let Ok(port @ 1..) = port.parse::<u16>() {
            out.push((var, format!("http://{host}:{port}")))
        }
    }
    out
}
#[cfg(windows)]
fn inherit_proxy(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    if ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY"]
        .iter()
        .any(|key| env::var_os(key).is_some() || env::var_os(key.to_lowercase()).is_some())
    {
        return;
    }
    let Some(root) = env::var_os("SystemRoot") else {
        return;
    };
    let Ok(result) = Command::new(PathBuf::from(root).join("System32/reg.exe"))
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        ])
        .creation_flags(0x08000000)
        .output()
    else {
        return;
    };
    if !result.status.success() {
        return;
    }
    let data = String::from_utf8_lossy(&result.stdout);
    let value = |key: &str| {
        data.lines().find_map(|line| {
            let mut parts = line.split_whitespace();
            if !parts.next()?.eq_ignore_ascii_case(key) {
                return None;
            }
            parts.next()?;
            Some(parts.collect::<Vec<_>>().join(" "))
        })
    };
    cmd.envs(proxy_settings(
        value("ProxyEnable").as_deref() == Some("0x1"),
        &value("ProxyServer").unwrap_or_default(),
    ));
}
fn stderr_tail(mut stream: impl Read) -> String {
    let mut tail = std::collections::VecDeque::with_capacity(65536);
    let mut buf = [0; 8192];
    while let Ok(n) = stream.read(&mut buf) {
        if n == 0 {
            break;
        }
        tail.drain(..(tail.len() + n).saturating_sub(65536));
        tail.extend(&buf[..n]);
    }
    String::from_utf8_lossy(tail.make_contiguous()).into_owned()
}
fn cli_failure(stderr: &str, stdout: &str, now: chrono::DateTime<chrono::Utc>) -> Option<String> {
    let text = format!("{stderr}\n{stdout}").to_lowercase();
    let has = |patterns: &[&str]| patterns.iter().any(|p| text.contains(p));
    let code = |n: &str| {
        text.split(|ch: char| !ch.is_ascii_alphanumeric())
            .any(|p| p == n)
    };
    if has(&["usage limit", "rate limit", "quota", "too many requests"]) || code("429") {
        if let Some(rest) = text.split_once("try again at ").map(|(_, s)| s) {
            let mut tokens = rest.split_whitespace();
            let stamp = format!(
                "{} {}",
                tokens.next().unwrap_or_default(),
                tokens
                    .next()
                    .unwrap_or_default()
                    .trim_end_matches(|c: char| !c.is_ascii_alphabetic())
            );
            if let Ok(time) = chrono::NaiveTime::parse_from_str(&stamp, "%I:%M %p") {
                let mut target = now.date_naive().and_time(time).and_utc();
                if target < now {
                    target += chrono::Duration::days(1)
                }
                return Some(format!(
                    "Codex 额度已用尽，预计 {} 恢复",
                    target.with_timezone(&chrono::Local).format("%H:%M")
                ));
            }
        }
        let mut msg = "CLI 额度已用尽或触发频率限制，请等待额度恢复后再试".to_string();
        if let Some((_, rest)) = text.split_once("try again in ") {
            let countdown = rest
                .split_whitespace()
                .take(8)
                .map(|v| v.trim_end_matches(['.', ',']))
                .take_while(|v| {
                    let unit = v.trim_start_matches(|c: char| c.is_ascii_digit());
                    matches!(
                        unit,
                        "d" | "h"
                            | "m"
                            | "s"
                            | "day"
                            | "days"
                            | "hour"
                            | "hours"
                            | "minute"
                            | "minutes"
                            | "second"
                            | "seconds"
                            | "min"
                            | "sec"
                            | "and"
                    ) || (!v.is_empty() && unit.is_empty() && v.len() <= 4)
                })
                .collect::<Vec<_>>()
                .join(" ");
            if !countdown.is_empty() {
                msg.push_str(&format!("（约 {countdown} 后）"))
            }
        }
        return Some(msg);
    }
    if has(&["unauthorized", "not logged in", "login", "token expired"]) || code("401") {
        return Some("CLI 未登录或登录态已过期，请先在终端重新登录".into());
    }
    if has(&["unknown model", "unsupported model"])
        || text.lines().any(|l| {
            l.split_once("model")
                .is_some_and(|(_, s)| s.contains("not found"))
        })
    {
        return Some("CLI 模型不可用，请在设置中重新识别选择模型".into());
    }
    if has(&["timed out", "connection refused", "dns", "proxy"]) {
        return Some("CLI 网络连接失败或超时，请检查本机代理与网络".into());
    }
    None
}
#[test]
fn classify_cli_failure() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-03-10T01:00:00Z")
        .unwrap()
        .to_utc();
    let failure = |s| cli_failure("", s, now).unwrap();
    assert!(
        failure("ERROR: You’ve hit your usage limit. try again at 7:04 AM.").contains(
            &((now + chrono::Duration::minutes(364))
                .with_timezone(&chrono::Local)
                .format("%H:%M")
                .to_string())
        )
    );
    assert!(failure("429 try again in 3 hours").contains("3 hours"));
    assert!(failure("unauthorized 401").contains("登录"));
    assert!(failure("model x not found").contains("模型不可用"));
    assert!(failure("proxy timed out").contains("网络"));
}
fn diagnostic(stderr: &str) -> String {
    for line in stderr.lines().rev().map(str::trim) {
        let lower = line.to_ascii_lowercase();
        if line.is_empty()
            || line.starts_with(['^', '|'])
            || lower.starts_with("note:")
            || lower.starts_with("tokens used")
            || line.chars().all(char::is_numeric)
        {
            continue;
        }
        if [
            "authorization",
            "bearer",
            "key",
            "secret",
            "token",
            "password",
            "cookie",
            "sk-",
            "eyj",
            "@",
            "?",
            "credential",
            "-----",
            "api_",
            "auth.json",
            "passwd",
            "ghp-",
            "ghp_",
            "://",
            "users\\",
            "/home/",
            "/users/",
        ]
        .iter()
        .any(|s| lower.contains(s))
            || line.split_whitespace().any(|s| s.len() > 44)
        {
            continue;
        }
        if [
            "error",
            "failed",
            "invalid",
            "unsupported",
            "unknown",
            "not found",
            "not supported",
            "does not exist",
            "not available",
            "not logged in",
            "forbidden",
            "unrecognized",
            "unavailable",
            "timed out",
            "denied",
            "timeout",
            "refused",
            "unauthorized",
            "失败",
            "错误",
            "不可用",
        ]
        .iter()
        .any(|s| lower.contains(s))
        {
            return line.chars().filter(|c| !c.is_control()).take(220).collect();
        }
    }
    "请检查安装、登录与模型配置".into()
}
fn command(c: &ApiProviderConfig) -> Result<Command> {
    let path = if c.cli_path.is_empty() && c.kind == CodexCli {
        detect_codex().ok_or("未检测到本机 Codex")?
    } else {
        PathBuf::from(&c.cli_path)
    };
    if !path.is_file() {
        return Err("请填写有效的 CLI 可执行文件路径".into());
    }
    let mut cmd = Command::new(path);
    cmd.stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
        inherit_proxy(&mut cmd);
    }
    Ok(cmd)
}
fn image_type(b: &[u8]) -> (&'static str, &'static str) {
    if b.starts_with(&[255, 216, 255]) {
        ("image/jpeg", "jpg")
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP") {
        ("image/webp", "webp")
    } else {
        ("image/png", "png")
    }
}
#[test]
fn reference_formats() {
    assert_eq!(image_type(&[255, 216, 255]).0, "image/jpeg");
    assert_eq!(image_type(b"RIFF1234WEBP").0, "image/webp");
    assert_eq!(image_type(b"\x89PNG").0, "image/png");
}
fn codex_args(
    cmd: &mut Command,
    c: &ApiProviderConfig,
    out: &Path,
    images: &[PathBuf],
) -> Result<()> {
    cmd.args([
        "exec",
        "--skip-git-repo-check",
        "--ephemeral",
        "-c",
        "approval_policy=\"never\"",
        "-c",
        "notify=[]",
        "--output-last-message",
    ])
    .arg(out);
    let cache = discover_models(c).unwrap_or_default();
    if !c.model.is_empty() {
        cmd.arg("-m").arg(model_slug(&cache.models, &c.model));
    }
    if !c.reasoning_effort.is_empty() && available_efforts(c, &cache).contains(&c.reasoning_effort)
    {
        cmd.arg("-c")
            .arg(format!("model_reasoning_effort={}", c.reasoning_effort));
    }
    for path in images {
        cmd.arg("-i").arg(path);
    }
    cmd.arg("-");
    Ok(())
}
#[cfg(test)]
fn cli(c: &ApiProviderConfig, prompt: &str, refs: &[Vec<u8>]) -> Result<String> {
    cli_task(c, prompt, refs, &AtomicBool::new(false))
}
fn check_stop(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Acquire) {
        Err("已停止".into())
    } else {
        Ok(())
    }
}
fn cli_task(
    c: &ApiProviderConfig,
    prompt: &str,
    refs: &[Vec<u8>],
    stop: &AtomicBool,
) -> Result<String> {
    let mut cmd = command(c)?;
    let tmp = tempfile::tempdir().map_err(|_| "无法创建临时目录")?;
    let out = tmp.path().join("answer.txt");
    if c.kind == CodexCli {
        cmd.current_dir(tmp.path());
        let mut paths = vec![];
        for (i, b) in refs.iter().enumerate() {
            let p = tmp.path().join(format!("{i}.{}", image_type(b).1));
            fs::write(&p, b).map_err(|_| "写入参考图失败")?;
            paths.push(p)
        }
        codex_args(&mut cmd, c, &out, &paths)?;
    } else {
        if !refs.is_empty() {
            return Err("自定义 CLI 仅支持文本输入".into());
        }
        cmd.args(discovery::custom_args(c));
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "启动 CLI 失败")?;
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(stderr_tail(stderr));
    });
    let mut stdin = child.stdin.take().unwrap();
    let input = format!("{}\n\n{}", c.system_prompt, prompt);
    let (tx_input, rx_input) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = stdin.write_all(input.trim().as_bytes());
        drop(stdin);
        let _ = tx_input.send(result);
    });
    let mut stdout = child.stdout.take().unwrap();
    let (tx_output, rx_output) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = vec![];
        let _ = tx_output.send(stdout.read_to_end(&mut bytes).map(|_| bytes));
    });
    let status = loop {
        if stop.load(Ordering::Acquire) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("已停止".into());
        }
        if let Some(status) = child.try_wait().map_err(|_| "CLI 执行失败")? {
            break status;
        }
        std::thread::sleep(Duration::from_millis(30))
    };
    if !status.success() {
        let tail = rx
            .recv_timeout(Duration::from_millis(500))
            .unwrap_or_default();
        let output = rx_output
            .recv_timeout(Duration::from_millis(500))
            .ok()
            .and_then(|v| v.ok())
            .unwrap_or_default();
        if let Some(msg) = cli_failure(&tail, &String::from_utf8_lossy(&output), chrono::Utc::now())
        {
            return Err(msg);
        }
        return Err(format!("CLI 执行失败（{status}），{}", diagnostic(&tail)));
    }
    // Descendants of a CLI can inherit its pipes after the parent exits.
    let output = rx_output
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "CLI 输出异常")?
        .map_err(|_| "读取 CLI 输出失败")?;
    rx_input
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "CLI 输入异常")?
        .map_err(|_| "CLI 输入失败")?;
    let mut text = fs::read_to_string(out).unwrap_or_default();
    if text.trim().is_empty() {
        text = String::from_utf8_lossy(&output).into_owned()
    }
    if text.trim().is_empty() {
        return Err("CLI 未返回文本".into());
    }
    Ok(text)
}
fn client() -> Result<Client> {
    build_client(false)
}
fn build_client(local: bool) -> Result<Client> {
    let builder = Client::builder();
    let builder = if local { builder.no_proxy() } else { builder };
    builder
        .user_agent(concat!("Folio/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|_| "初始化网络失败".into())
}
fn error(status: u16, v: &Value, edits: bool) -> String {
    let msg = v
        .pointer("/error/message")
        .or_else(|| v.get("error"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_lowercase();
    if edits
        && (matches!(status, 404 | 405 | 501)
            || msg.contains("unsupported")
            || msg.contains("not support")
            || msg.contains("不支持"))
    {
        return "该服务不支持图片编辑 /images/edits，请移除参考图或切换接口".into();
    }
    let reason = match status {
        401 | 403 => "请检查密钥与权限",
        429 => "请求过多或配额不足",
        404 => "请检查接口地址与模型",
        400 | 422 => "请检查模型及输入参数",
        _ => "服务返回错误",
    };
    format!("{reason}（HTTP {status}）")
}
fn send(r: RequestBuilder, edits: bool) -> Result<Vec<u8>> {
    read_response(execute_http(r)?, edits)
}
fn execute_http(r: RequestBuilder) -> Result<reqwest::blocking::Response> {
    r.send().map_err(|e| {
        if e.is_timeout() {
            "接口请求超时"
        } else {
            "无法连接接口，请检查地址和代理"
        }
        .to_string()
    })
}
fn read_response(resp: reqwest::blocking::Response, edits: bool) -> Result<Vec<u8>> {
    let status = resp.status();
    let mut bytes = vec![];
    resp.take(128 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "读取接口响应失败")?;
    if bytes.len() > 128 * 1024 * 1024 {
        return Err("接口响应超过 128 MB".into());
    }
    if !status.is_success() {
        return Err(error(
            status.as_u16(),
            &serde_json::from_slice(&bytes).unwrap_or_default(),
            edits,
        ));
    }
    Ok(bytes)
}
fn request(r: RequestBuilder, edits: bool) -> Result<Value> {
    decode_response(&send(r, edits)?, edits)
}
fn decode_response(bytes: &[u8], edits: bool) -> Result<Value> {
    let v: Value = serde_json::from_slice(bytes).map_err(|_| "接口未返回有效 JSON")?;
    if !v["error"].is_null() {
        return Err(error(200, &v, edits));
    }
    Ok(v)
}
pub fn test_provider(c: &ApiProviderConfig) -> Result<String> {
    test_provider_with_providers(c, &[])
}
pub fn test_provider_with_providers(
    c: &ApiProviderConfig,
    providers: &[ApiProviderConfig],
) -> Result<String> {
    if c.kind.cli() {
        let mut child = command(c)?
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "无法启动 CLI")?;
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|_| "无法读取 CLI 退出状态")? {
                break status;
            }
            if started.elapsed() > Duration::from_secs(15) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("CLI 版本检测超时".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        if !status.success() {
            return Err("CLI 版本检测失败".into());
        }
    } else if c.kind == ComfyUi {
        return comfy_runtime::test_comfy(c, providers);
    }
    discovery::probe(c)
}
pub const STORYBOARD_PROMPT: &str = r#"
用户要求故事板或分镜时，即使没有生图接口也只返回简短说明和一个如下指令，禁止同时输出单独生图指令。
[[FOLIO_STORYBOARD]]{"title":"故事板标题","generate_images":false,"shots":[{"index":1,"title":"镜1 · 远景","note":"景别 / 运镜 / 画面与台词说明","prompt":"该镜独立的中英文生图提示词","use_refs":[],"aspect_ratio":"16:9"}]}[[/FOLIO_STORYBOARD]]
默认 generate_images 必须为 false，只出便签，不消耗生图额度。仅当本轮用户明确要求带图生成、把分镜图也画出来、给刚才的故事板补图等才设为 true。镜号从1开始且不重复，use_refs 为本轮参考图序号，从1开始。补图时复用原标题，shots 为空数组表示补全最近故事板，指定镜号时只列需要的 index（无需重写内容）。新故事板提供完整内容和独立标题。"#;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Storyboard {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub generate_images: bool,
    pub shots: Vec<Shot>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Shot {
    pub index: usize,
    pub title: String,
    pub note: String,
    pub prompt: String,
    pub use_refs: Vec<usize>,
    pub aspect_ratio: String,
}
pub fn parse_storyboard(raw: &str) -> (String, Option<Storyboard>) {
    let (text, boards) =
        image_tool::blocks::<Storyboard>(raw, "[[FOLIO_STORYBOARD]]", "[[/FOLIO_STORYBOARD]]");
    (
        text,
        boards.into_iter().find(|story| {
            let mut seen = std::collections::HashSet::new();
            (story.generate_images || !story.shots.is_empty())
                && story
                    .shots
                    .iter()
                    .all(|s| s.index > 0 && seen.insert(s.index))
        }),
    )
}

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    pub images: u32,
    pub estimated: bool,
}
pub fn estimate_tokens(text: &str) -> u64 {
    let ascii = text.bytes().filter(u8::is_ascii).count();
    (text.chars().count() - ascii + ascii.div_ceil(4)) as u64
}
impl Output {
    fn measured(mut self, v: &Value, c: &ApiProviderConfig, prompt: &str) -> Self {
        let u = &v["usage"];
        let g = &v["usageMetadata"];
        let input = u["prompt_tokens"]
            .as_u64()
            .or(u["input_tokens"].as_u64())
            .or(g["promptTokenCount"].as_u64());
        let output = u["completion_tokens"]
            .as_u64()
            .or(u["output_tokens"].as_u64())
            .or(g["candidatesTokenCount"].as_u64());
        let input_tokens = input.unwrap_or_else(|| {
            estimate_tokens(prompt)
                + if c.kind.image() {
                    0
                } else {
                    estimate_tokens(&c.system_prompt)
                }
        });
        let output_tokens = output.unwrap_or_else(|| estimate_tokens(&self.text));
        self.usage = Usage {
            input_tokens,
            output_tokens,
            total_tokens: u["total_tokens"]
                .as_u64()
                .or(g["totalTokenCount"].as_u64())
                .unwrap_or_else(|| input_tokens.saturating_add(output_tokens)),
            images: self.images.len() as u32,
            estimated: input.is_none() || output.is_none(),
        };
        self
    }
}
#[derive(Default, Serialize, Deserialize)]
pub struct Output {
    #[serde(default)]
    pub usage: Usage,
    pub text: String,
    pub images: Vec<Vec<u8>>,
}
#[cfg(test)]
fn body(
    c: &ApiProviderConfig,
    prompt: &str,
    refs: &[Vec<u8>],
    ratio: &str,
) -> Result<(String, Value)> {
    image_body(c, prompt, refs, ratio, "medium", "2K")
}
fn seedream(c: &ApiProviderConfig) -> bool {
    let url = c.base_url.to_ascii_lowercase();
    let m = c.model.to_ascii_lowercase();
    c.kind == OpenAiImage
        && (url.contains("volces.com")
            || url.contains("bytepluses.com")
            || m.contains("seedream")
            || m.contains("jimeng"))
}
mod gpt_image;
pub use gpt_image::size_notice;
enum ImageQuality {
    Gpt26,
    Omitted,
    Dalle2,
    Dalle3,
    GptImage1,
}

fn image_quality_mode(c: &ApiProviderConfig) -> ImageQuality {
    if c.kind != OpenAiImage || seedream(c) {
        return ImageQuality::Omitted;
    }
    match short_model_name(c).as_str() {
        "dall-e-2" => ImageQuality::Dalle2,
        "dall-e-3" => ImageQuality::Dalle3,
        "gpt-image-2" | "gpt-image-2-free" => ImageQuality::GptImage1,
        id if id.starts_with("gpt-image-1") => ImageQuality::GptImage1,
        _ => ImageQuality::Gpt26,
    }
}

/// Selectable UI levels. DALL·E 2 has a fixed wire value and no selector.
pub fn image_qualities(c: &ApiProviderConfig) -> &'static [&'static str] {
    use ImageQuality::*;
    match image_quality_mode(c) {
        Omitted | Dalle2 => &[],
        Dalle3 => &["medium", "high"],
        GptImage1 => &["low", "medium", "high"],
        Gpt26 => &["low", "medium", "high", "xhigh", "max"],
    }
}

/// Wire value for generation and edits. Empty means the provider omits quality.
pub fn effective_image_quality(c: &ApiProviderConfig, quality: &str) -> &'static str {
    use ImageQuality::*;
    match (image_quality_mode(c), quality) {
        (Omitted, _) => "",
        (Dalle3, "high" | "xhigh" | "max" | "hd") => "hd",
        (Dalle2 | Dalle3, _) => "standard",
        (Gpt26, "max") => "max",
        (Gpt26, "xhigh") => "xhigh",
        (_, "high" | "xhigh" | "max") => "high",
        (_, "low") => "low",
        _ => "medium",
    }
}

#[test]
fn image_quality_matrix() {
    let levels = &["low", "medium", "high", "xhigh", "max"];
    let mut c = ApiProviderConfig::new(OpenAiImage);
    for (models, options, expected) in [
        (
            &[
                "openai/gpt-image-2.6-sunburst",
                "openai/gpt-image-2.5",
                "Openai2.6",
                "sunburst",
                "flare",
                "gpt-image-3",
                "custom",
            ][..],
            &levels[..],
            ["low", "medium", "high", "xhigh", "max", "medium", "medium"],
        ),
        (
            &[
                "gpt-image-1",
                "gpt-image-1.5",
                "OpenAI/GPT-IMAGE-1-MINI",
                "gpt-image-2",
                "gpt-image-2-free",
            ][..],
            &levels[..3],
            ["low", "medium", "high", "high", "high", "medium", "medium"],
        ),
        (
            &["dall-e-3", "openai/DALL-E-3"][..],
            &levels[1..3],
            [
                "standard", "standard", "hd", "hd", "hd", "hd", "standard",
            ],
        ),
        (&["dall-e-2"][..], &levels[..0], ["standard"; 7]),
    ] {
        for &model in models {
            c.model = model.into();
            assert_eq!(image_qualities(&c), options, "{model}");
            for (q, wire) in ["low", "medium", "high", "xhigh", "max", "hd", ""]
                .into_iter()
                .zip(expected)
            {
                assert_eq!(effective_image_quality(&c, q), wire, "{model} {q}");
                for refs in [vec![], vec![vec![1]]] {
                    let (_, body) = image_body(&c, "p", &refs, "auto", q, "2K").unwrap();
                    assert_eq!(body["model"], model);
                    assert_eq!(body["quality"], wire, "{model} {q}");
                }
            }
        }
    }
}

#[test]
fn image_quality_omitted() {
    for (kind, model) in [
        (OpenAiImage, "seedream"),
        (GeminiImage, "gemini-2.5-flash-image"),
        (ComfyUi, "workflow"),
    ] {
        let mut c = ApiProviderConfig::new(kind);
        c.model = model.into();
        assert!(image_qualities(&c).is_empty());
        for q in ["low", "medium", "high", "xhigh", "hd", ""] {
            assert_eq!(effective_image_quality(&c, q), "");
            if kind != ComfyUi {
                let (_, body) = image_body(&c, "p", &[], "auto", q, "2K").unwrap();
                assert!(body.get("quality").is_none());
            }
        }
    }
}

pub fn resolution(raw: &str) -> &'static str {
    match raw {
        "1K" => "1K",
        "4K" => "4K",
        _ => "2K",
    }
}
fn dimensions(ratio: &str, res: &str) -> (u32, u32) {
    let sizes = match ratio {
        "16:9" => [(1280, 720), (2560, 1440), (3840, 2160)],
        "9:16" => [(720, 1280), (1440, 2560), (2160, 3840)],
        "4:3" => [(1152, 864), (2304, 1728), (3456, 2592)],
        "3:2" => [(1152, 768), (2496, 1664), (3648, 2432)],
        "21:9" => [(1344, 576), (2688, 1152), (4032, 1728)],
        _ => [(1024, 1024), (2048, 2048), (4096, 4096)],
    };
    sizes[match resolution(res) {
        "1K" => 0,
        "4K" => 2,
        _ => 1,
    }]
}
/// The value used by both JSON generation and multipart edits.
pub fn image_request_size(
    c: &ApiProviderConfig,
    refs: &[Vec<u8>],
    ratio: &str,
    res: &str,
) -> Option<String> {
    if c.kind != OpenAiImage || seedream(c) {
        return None;
    }
    if gpt_image::supports(c) {
        let (w, h) = gpt_image::requested(refs, ratio, res);
        return Some(format!("{w}x{h}"));
    }
    let model = short_model_name(c);
    let dalle = model.starts_with("dall-e");
    let size = match ratio {
        _ if model == "dall-e-2" => "1024x1024",
        "16:9" | "21:9" | "3:2" | "4:3" if dalle => "1792x1024",
        "9:16" if dalle => "1024x1792",
        "auto" if model.starts_with("gpt-image") => "auto",
        "21:9" | "16:9" | "3:2" | "4:3" => "1536x1024",
        "9:16" => "1024x1536",
        _ => "1024x1024",
    };
    Some(size.to_owned())
}
fn image_body(
    c: &ApiProviderConfig,
    prompt: &str,
    refs: &[Vec<u8>],
    ratio: &str,
    quality: &str,
    res: &str,
) -> Result<(String, Value)> {
    let model = &c.model;
    let system = &c.system_prompt;
    if seedream(c) {
        let (w, h) = dimensions(ratio, res);
        let size = if ratio == "auto" {
            resolution(res).to_owned()
        } else {
            format!("{w}x{h}")
        };
        let mut v = json!({"model":model,"prompt":prompt,"size":size,"response_format":"url","watermark":false});
        let mut data = refs
            .iter()
            .map(|x| format!("data:{};base64,{}", image_type(x).0, B64.encode(x)));
        if refs.len() == 1 {
            v["image"] = json!(data.next())
        } else if !refs.is_empty() {
            v["image"] = json!(data.collect::<Vec<_>>())
        }
        return Ok(("images/generations".into(), v));
    }
    match c.kind {
        OpenAiImage => {
            let size = image_request_size(c, refs, ratio, res);
            Ok((
                "images/generations".into(),
                json!({"model":model,"prompt":prompt,"size":size,"quality":effective_image_quality(c, quality)}),
            ))
        }
        OpenAiChat => {
            if !refs.is_empty() && !supports_vision(c) {
                return Err("当前纯文本接口无法识别图片".into());
            }
            let mut messages = vec![];
            if !system.is_empty() {
                messages.push(json!({"role":"system","content":system}))
            }
            let mut parts = vec![json!({"type":"text","text":prompt})];
            for b in refs {
                parts.push(json!({"type":"image_url","image_url":{"url":format!("data:{};base64,{}",image_type(b).0,B64.encode(b))}}))
            }
            messages.push(json!({"role":"user","content":if refs.is_empty(){json!(prompt)}else{json!(parts)}}));
            let mut v = json!({"model":model,"messages":messages});
            if let Some(level) = http_effort(c) {
                v["reasoning_effort"] = json!(level);
            }
            Ok(("chat/completions".into(), v))
        }
        GeminiImage if model.starts_with("imagen-") => {
            if !refs.is_empty() {
                return Err("Imagen 文生图不支持参考图，请使用 Gemini 图片模型".into());
            }
            Ok((format!("models/{model}:predict"), {
                let mut v = json!({"instances":[{"prompt":prompt}],"parameters":{"sampleCount":1}});
                if model.starts_with("imagen-4") && !model.contains("fast") {
                    v["parameters"]["sampleImageSize"] =
                        json!(if resolution(res) == "1K" { "1K" } else { "2K" })
                }
                if ratio != "auto" {
                    v["parameters"]["aspectRatio"] = json!(ratio)
                }
                v
            }))
        }
        GeminiChat | GeminiImage => {
            let mut parts = vec![json!({"text":prompt})];
            for b in refs {
                parts.push(json!({"inlineData":{"mimeType":image_type(b).0,"data":B64.encode(b)}}))
            }
            let mut v = json!({"contents":[{"role":"user","parts":parts}]});
            if c.kind.image() {
                v["generationConfig"] = json!({"responseModalities":["IMAGE","TEXT"],"imageConfig":{"imageSize":resolution(res)}});
                if ratio != "auto" {
                    v["generationConfig"]["imageConfig"]["aspectRatio"] = json!(ratio)
                }
            } else if !system.is_empty() {
                v["systemInstruction"] = json!({"parts":[{"text":system}]})
            }
            if let Some(level) = http_effort(c) {
                let config = if short_model_name(c).starts_with("gemini-3") {
                    json!({"thinkingLevel":level.to_ascii_uppercase()})
                } else {
                    let budget = match level {
                        "off" => 0,
                        "low" => 1024,
                        "medium" => 8192,
                        "high" => 24576,
                        _ => unreachable!(),
                    };
                    json!({"thinkingBudget":budget})
                };
                v["generationConfig"] = json!({"thinkingConfig":config});
            }
            Ok((format!("models/{model}:generateContent"), v))
        }
        _ => Err("接口类型错误".into()),
    }
}
fn decode(data: &Value) -> Result<Vec<u8>> {
    B64.decode(data.as_str().ok_or("缺少图片数据")?)
        .map_err(|_| "图片 Base64 解码失败".into())
}
fn parse(client: &Client, c: &ApiProviderConfig, v: &Value) -> Result<Output> {
    let mut out = Output::default();
    match c.kind {
        OpenAiChat => {
            out.text = v["choices"][0]["message"]["content"]
                .as_str()
                .unwrap_or_default()
                .into()
        }
        OpenAiImage => {
            for data in v["data"].as_array().into_iter().flatten() {
                if data["b64_json"].is_string() {
                    out.images.push(decode(&data["b64_json"])?)
                } else if let Some(url) = data["url"].as_str() {
                    out.images.push(send(client.get(url), false)?)
                }
            }
        }
        _ => {
            for p in v["predictions"].as_array().into_iter().flatten() {
                out.images.push(decode(&p["bytesBase64Encoded"])?)
            }
            for part in v["candidates"][0]["content"]["parts"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if let Some(s) = part["text"].as_str() {
                    out.text.push_str(s)
                }
                if let Some(data) = part.get("inlineData").or_else(|| part.get("inline_data")) {
                    out.images.push(decode(&data["data"])?)
                }
            }
        }
    }
    if c.kind.image() && out.images.is_empty() {
        return Err("模型未返回图片，请检查模型及内容限制".into());
    }
    if !c.kind.image() && out.text.trim().is_empty() {
        return Err("模型未返回文本".into());
    }
    Ok(out)
}
fn workflow(raw: &str, prompt: &str, model: &str) -> Result<Value> {
    if raw.trim().is_empty() {
        return Err("请在设置中填写 ComfyUI 工作流 JSON".into());
    }
    let escaped = json!(prompt).to_string();
    let filename = json!(model).to_string();
    let separator = if model.is_empty() {
        "{{model}}"
    } else {
        &filename[1..filename.len() - 1]
    };
    let expanded = raw
        .split("{{model}}")
        .map(|part| part.replace("{{prompt}}", &escaped[1..escaped.len() - 1]))
        .collect::<Vec<_>>()
        .join(separator);
    upscale::api_graph(serde_json::from_str(&expanded).map_err(|_| "工作流 JSON 格式错误")?)
}
fn set_latent(graph_nodes: &mut serde_json::Map<String, Value>, ratio: &str, res: &str) {
    let (w, h) = dimensions(ratio, res);
    let align = |n: u32| ((n + 32) / 64) * 64;
    let (w, h) = (align(w), align(h));
    for n in graph_nodes.values_mut() {
        if n["class_type"] == "EmptyLatentImage"
            && n["inputs"]["width"].is_number()
            && n["inputs"]["height"].is_number()
        {
            n["inputs"]["width"] = json!(w);
            n["inputs"]["height"] = json!(h);
        }
    }
}
fn comfy(
    client: &Client,
    c: &ApiProviderConfig,
    prompt: &str,
    ratio: &str,
    res: &str,
    refs: &[Vec<u8>],
    stop: &AtomicBool,
    options: Option<ComfyUpscaleOptions>,
    providers: &[ApiProviderConfig],
    on_stage: impl FnMut(Option<&'static str>),
) -> Result<Output> {
    let mut graph = upscale::prepare(c, prompt, refs, options)?;
    // Only bind explicit LoadImage inputs in the user's API workflow.
    let graph_nodes = graph.as_object_mut().ok_or("需要 API 格式工作流")?;
    let slots = graph_nodes
        .values_mut()
        .filter(|n| n["class_type"] == "LoadImage" && n["inputs"]["image"].is_string())
        .collect::<Vec<_>>();
    if refs.len() > slots.len() {
        return Err("请在 ComfyUI 工作流中为每张参考图配置 LoadImage 节点".into());
    }
    let _lease = comfy_runtime::ensure_comfy_running(client, c, providers, stop, on_stage)?;
    check_stop(stop)?;
    for (slot, png) in slots.into_iter().zip(refs) {
        let part = multipart::Part::bytes(png.clone())
            .file_name(format!(
                "folio-{}.{}",
                uuid::Uuid::new_v4(),
                image_type(png).1
            ))
            .mime_str(image_type(png).0)
            .map_err(|_| "参考图格式错误")?;
        let uploaded = request(
            client
                .post(c.url("upload/image"))
                .multipart(multipart::Form::new().part("image", part)),
            false,
        )?;
        slot["inputs"]["image"] =
            json!(uploaded["name"].as_str().ok_or("ComfyUI 参考图上传失败")?);
    }
    check_stop(stop)?;
    set_latent(graph_nodes, ratio, res);
    let v = request(
        client.post(c.url("prompt")).json(&json!({"prompt":graph})),
        false,
    )?;
    let id = v["prompt_id"]
        .as_str()
        .ok_or("工作流提交失败，请检查节点和模型")?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(300) {
        for _ in 0..5 {
            if let Err(err) = check_stop(stop) {
                cancel_comfy(client, c, id);
                return Err(err);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let v = request(
            client
                .get(c.url(&format!("history/{id}")))
                .timeout(Duration::from_secs(12)),
            false,
        )?;
        let job = &v[id];
        if job["status"]["status_str"] == "error" {
            return Err("ComfyUI 工作流执行失败".into());
        }
        for node in job["outputs"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.values())
        {
            let img = &node["images"][0];
            if let Some(name) = img["filename"].as_str() {
                let bytes = send(
                    client.get(c.url("view")).query(&[
                        ("filename", name),
                        ("subfolder", img["subfolder"].as_str().unwrap_or("")),
                        ("type", img["type"].as_str().unwrap_or("output")),
                    ]),
                    false,
                )?;
                return Ok(Output {
                    text: String::new(),
                    images: vec![bytes],
                    ..Default::default()
                }
                .measured(job, c, prompt));
            }
        }
        if job["status"]["completed"] == true {
            return Err("工作流未输出图片".into());
        }
    }
    cancel_comfy(client, c, id);
    Err("ComfyUI 等待超时".into())
}
fn cancel_comfy(client: &Client, c: &ApiProviderConfig, id: &str) {
    let _ = client
        .post(c.url("queue"))
        .timeout(Duration::from_secs(3))
        .json(&json!({"delete": [id]}))
        .send();
    let _ = client
        .post(c.url("interrupt"))
        .timeout(Duration::from_secs(3))
        .json(&json!({"prompt_id": id}))
        .send();
}
pub fn run(c: &ApiProviderConfig, prompt: &str, refs: &[Vec<u8>], ratio: &str) -> Result<Output> {
    run_with_quality(c, prompt, refs, ratio, "medium")
}
pub fn run_with_quality(
    c: &ApiProviderConfig,
    prompt: &str,
    refs: &[Vec<u8>],
    ratio: &str,
    quality: &str,
) -> Result<Output> {
    run_cancellable(c, prompt, refs, ratio, quality, &AtomicBool::new(false))
}
pub fn run_cancellable(
    c: &ApiProviderConfig,
    prompt: &str,
    refs: &[Vec<u8>],
    ratio: &str,
    quality: &str,
    stop: &AtomicBool,
) -> Result<Output> {
    run_with_options(c, prompt, refs, ratio, quality, "2K", stop)
}
pub fn run_with_options(
    c: &ApiProviderConfig,
    prompt: &str,
    refs: &[Vec<u8>],
    ratio: &str,
    quality: &str,
    res: &str,
    stop: &AtomicBool,
) -> Result<Output> {
    run_with_upscale(c, prompt, refs, ratio, quality, res, stop, None)
}
pub fn run_with_upscale(
    c: &ApiProviderConfig,
    prompt: &str,
    refs: &[Vec<u8>],
    ratio: &str,
    quality: &str,
    res: &str,
    stop: &AtomicBool,
    options: Option<ComfyUpscaleOptions>,
) -> Result<Output> {
    run_with_runtime(
        c,
        prompt,
        refs,
        ratio,
        quality,
        res,
        stop,
        options,
        &[],
        |_| {},
    )
}
pub fn run_with_runtime(
    c: &ApiProviderConfig,
    prompt: &str,
    refs: &[Vec<u8>],
    ratio: &str,
    quality: &str,
    res: &str,
    stop: &AtomicBool,
    options: Option<ComfyUpscaleOptions>,
    providers: &[ApiProviderConfig],
    on_stage: impl FnMut(Option<&'static str>),
) -> Result<Output> {
    run_with_document_pages(
        c,
        prompt,
        refs,
        vec![],
        ratio,
        quality,
        res,
        stop,
        options,
        providers,
        on_stage,
    )
}
/// Document page images are visible to the controller but never receive an @图 number.
pub fn run_with_document_pages(
    c: &ApiProviderConfig,
    prompt: &str,
    refs: &[Vec<u8>],
    mut pages: Vec<Vec<u8>>,
    ratio: &str,
    quality: &str,
    res: &str,
    stop: &AtomicBool,
    options: Option<ComfyUpscaleOptions>,
    providers: &[ApiProviderConfig],
    on_stage: impl FnMut(Option<&'static str>),
) -> Result<Output> {
    check_stop(stop)?;
    if !c.enabled {
        return Err("接口已停用".into());
    }
    let mapped;
    let prompt = if !refs.is_empty() && prompt.contains("@图") {
        mapped = format!(
            "{}\n\n参考图按附件顺序排列。{}",
            prompt,
            (1..=refs.len())
                .map(|i| format!("@图{i} 对应第{i}张。"))
                .collect::<String>()
        );
        &mapped
    } else {
        prompt
    };
    let mut combined;
    let refs = if pages.is_empty() {
        refs
    } else {
        if !supports_vision(c) {
            return Err("当前接口无法读取扫描页".into());
        }
        combined = refs.to_vec();
        combined.append(&mut pages);
        combined.as_slice()
    };
    if c.kind.cli() {
        return Ok(Output {
            text: cli_task(c, prompt, refs, stop)?,
            images: vec![],
            ..Default::default()
        }
        .measured(&Value::Null, c, prompt));
    }
    if c.kind == ComfyUi {
        let c = comfy_runtime::normalized_config(c)?;
        let client = comfy_runtime::http_client(&c)?;
        return comfy(
            &client, &c, prompt, ratio, res, refs, stop, options, providers, on_stage,
        );
    }
    let client = client()?;
    let (path, v) = image_body(c, prompt, refs, ratio, quality, res)?;
    let edits = c.kind == OpenAiImage && !seedream(c) && !refs.is_empty();
    let r = if edits {
        let mut form = multipart::Form::new()
            .text("model", c.model.clone())
            .text("prompt", prompt.to_owned())
            .text("quality", v["quality"].as_str().unwrap().to_owned())
            .text("size", v["size"].as_str().unwrap().to_owned());
        for (i, bytes) in refs.iter().enumerate() {
            let part = multipart::Part::bytes(bytes.clone())
                .file_name(format!("reference-{i}.{}", image_type(bytes).1))
                .mime_str(image_type(bytes).0)
                .map_err(|_| "参考图格式错误")?;
            form = form.part(if refs.len() == 1 { "image" } else { "image[]" }, part);
        }
        client.post(c.url("images/edits")).multipart(form)
    } else {
        client.post(c.url(&path)).json(&v)
    };
    let result = request(c.auth(r), edits)?;
    check_stop(stop)?;
    parse(&client, c, &result).map(|out| out.measured(&result, c, prompt))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cli_feedback() {
        assert_eq!(proxy_settings(true, "127.0.0.1:7890").len(), 2);
        assert_eq!(
            proxy_settings(true, "http=localhost:81;https=[::1]:82")[1].1,
            "http://[::1]:82"
        );
        assert!(proxy_settings(false, "localhost:81").is_empty());
        assert!(proxy_settings(true, "abc@host:80").is_empty());
        let log = stderr_tail(
            format!(
                "{}\nERROR: model invalid\nERROR: Bearer secret\n",
                "a".repeat(100000)
            )
            .as_bytes(),
        );
        assert_eq!(log.len(), 65536);
        assert_eq!(diagnostic(&log), "ERROR: model invalid");
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("models_cache.json"),
            r#"{"models":[{"slug":"gpt-6.3-astra","display_name":"6.3 Astra"}]}"#,
        )
        .unwrap();
        for alias in ["6.3 Astra", "GPT-6.3-Astra", "gpt-6.3-astra"] {
            assert_eq!(resolve_codex_model_in(tmp.path(), alias), "gpt-6.3-astra")
        }
    }
    #[test]
    fn ark_payload() {
        let c = CATALOG[2].config(0);
        for (ratio, sizes) in [
            ("auto", ["1K", "2K", "4K"]),
            ("1:1", ["1024x1024", "2048x2048", "4096x4096"]),
            ("16:9", ["1280x720", "2560x1440", "3840x2160"]),
            ("9:16", ["720x1280", "1440x2560", "2160x3840"]),
            ("4:3", ["1152x864", "2304x1728", "3456x2592"]),
            ("3:2", ["1152x768", "2496x1664", "3648x2432"]),
            ("21:9", ["1344x576", "2688x1152", "4032x1728"]),
        ] {
            for (res, size) in ["1K", "2K", "4K"].into_iter().zip(sizes) {
                let (path, v) =
                    image_body(&c, "test", &[vec![1], vec![2]], ratio, "low", res).unwrap();
                assert_eq!(path, "images/generations");
                assert_eq!(v["size"], size);
                assert!(v.get("quality").is_none());
                assert_eq!(v["image"][1], "data:image/png;base64,Ag==");
            }
        }
        assert!(image_body(&c, "test", &[vec![1]], "auto", "low", "2K")
            .unwrap()
            .1["image"]
            .is_string());
    }
    #[test]
    fn catalog_and_old_json() {
        let old: ApiProviderConfig = serde_json::from_value(
            json!({"name":"legacy","kind":"OpenAiChat","api_key":"explicit"}),
        )
        .unwrap();
        assert!(old.env_var.is_empty() && old.official.is_none());
        assert_eq!(old.api_key, "explicit");
        assert_eq!(CATALOG.len(), 10);
        for (p, key) in CATALOG.iter().zip([
            "OPENAI_API_KEY",
            "GEMINI_API_KEY",
            "ARK_API_KEY",
            "DEEPSEEK_API_KEY",
            "OPENROUTER_API_KEY",
            "SILICONFLOW_API_KEY",
            "MOONSHOT_API_KEY",
            "ZHIPU_API_KEY",
            "DASHSCOPE_API_KEY",
            "",
        ]) {
            for (j, (kind, _)) in p.options.iter().enumerate() {
                let c = p.config(j);
                assert_eq!(c.name, p.name);
                assert_eq!(c.base_url, p.base_url);
                assert_eq!(c.env_var, key);
                assert_eq!(c.kind, *kind);
                assert!(c.api_key.is_empty())
            }
        }
        assert_eq!(CATALOG[3].config(0).base_url, "https://api.deepseek.com/v1");
    }
    #[test]
    fn runtime_key_stays_off_disk() {
        const NAME: &str = "FOLIO_MOCK_PROVIDER_ENV";
        if env::var_os(NAME).is_none() {
            assert!(Command::new(env::current_exe().unwrap())
                .arg("runtime_key_stays_off_disk")
                .env(NAME, "runtime-test-key")
                .status()
                .unwrap()
                .success());
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ai_providers.json");
        let http = client().unwrap();
        for i in [0, 1] {
            let mut c = CATALOG[i].config(0);
            c.env_var = NAME.into();
            assert!(c.has_env_key());
            let headers = |c: &ApiProviderConfig| {
                c.auth(http.get(c.url("models")))
                    .build()
                    .unwrap()
                    .headers()
                    .clone()
            };
            let header = if i == 0 {
                "authorization"
            } else {
                "x-goog-api-key"
            };
            assert!(headers(&c)[header]
                .to_str()
                .unwrap()
                .ends_with("runtime-test-key"));
            save_at(&file, std::slice::from_ref(&c)).unwrap();
            let raw = fs::read_to_string(&file).unwrap();
            assert!(!raw.contains("runtime-test-key"));
            assert!(raw.contains(NAME));
            assert!(c.api_key.is_empty());
            c.api_key = "manual".into();
            assert!(headers(&c)[header].to_str().unwrap().ends_with("manual"));
        }
    }
    #[test]
    fn local_config() {
        for k in [
            OpenAiChat,
            OpenAiImage,
            GeminiImage,
            GeminiChat,
            CustomCli,
            CodexCli,
            ComfyUi,
        ] {
            let c = ApiProviderConfig::new(k);
            let d: ApiProviderConfig = serde_json::from_value(json!(c)).unwrap();
            assert_eq!(d.kind, k);
            assert_eq!(d.id, c.id);
            assert!(d.enabled)
        }
        assert_eq!(mask_secret("sk-123451234"), "sk-****1234");
        assert_eq!(mask_secret("短"), "****")
    }
    #[test]
    fn protocols() {
        let http = client().unwrap();
        let refs = [vec![1]];
        let mut c = ApiProviderConfig::new(OpenAiImage);
        assert_eq!(body(&c, "p", &[], "1:1").unwrap().0, "images/generations");
        assert_eq!(
            parse(&http, &c, &json!({"data":[{"b64_json":"AQ=="}]}))
                .unwrap()
                .images,
            refs
        );
        c.kind = OpenAiChat;
        assert_eq!(
            body(&c, "p", &refs, "").unwrap().1["messages"][0]["content"][1]["image_url"]["url"],
            "data:image/png;base64,AQ=="
        );
        c = ApiProviderConfig::new(GeminiImage);
        let (path, b) = body(&c, "p", &refs, "1:1").unwrap();
        assert!(path.ends_with(":generateContent"));
        let parts = &b["contents"][0]["parts"];
        assert_eq!(parts[1]["inlineData"]["data"], "AQ==");
        let o = parse(
            &http,
            &c,
            &json!({"candidates":[{"content":{"parts":parts}}]}),
        )
        .unwrap();
        assert_eq!(o.images, refs);
        assert_eq!(o.text, "p");
        c.model = "imagen-4".into();
        assert!(body(&c, "p", &[], "1:1").unwrap().0.ends_with(":predict"));
        assert_eq!(
            parse(
                &http,
                &c,
                &json!({"predictions":[{"bytesBase64Encoded":"AQ=="}]})
            )
            .unwrap()
            .images,
            refs
        );
        assert!(
            error(400, &json!({"error":{"message":"unsupported edits"}}), true).contains("不支持")
        );
        assert!(!error(401, &json!({"error":"secret"}), false).contains("secret"))
    }
    #[test]
    fn agent_messages() {
        let mut c = ApiProviderConfig::new(GeminiChat);
        c.system_prompt = "system".into();
        let refs = [vec![0]];
        let http = client().unwrap();
        let (_, body_json) = body(&c, "hello", &refs, "").unwrap();
        assert_eq!(body_json["systemInstruction"]["parts"][0]["text"], "system");
        assert_eq!(
            body_json["contents"][0]["parts"][1]["inlineData"]["data"],
            "AA=="
        );
        assert_eq!(
            parse(
                &http,
                &c,
                &json!({"candidates":[{"content":{"parts":[{"text":"reply"}]}}]})
            )
            .unwrap()
            .text,
            "reply"
        );
        c.kind = OpenAiChat;
        let (path, request) = body(&c, "hello", &refs, "").unwrap();
        assert_eq!(path, "chat/completions");
        assert_eq!(request["messages"][0]["role"], "system");
        assert_eq!(
            parse(
                &http,
                &c,
                &json!({"choices":[{"message":{"content":"reply"}}]})
            )
            .unwrap()
            .text,
            "reply"
        )
    }
    #[test]
    fn workflow_escape() {
        let p = "a\n\"\\中";
        assert_eq!(
            workflow(r#"{"text":"{{prompt}}"}"#, p, "").unwrap()["text"],
            p
        )
    }
    #[test]
    fn codex() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("codex.exe");
        fs::write(&exe, []).unwrap();
        assert_eq!(in_path(dir.path().as_os_str()), Some(exe));
        let mut cmd = Command::new("codex");
        let mut c = ApiProviderConfig::new(CodexCli);
        c.model = "test".into();
        c.reasoning_effort = "high".into();
        codex_args(&mut cmd, &c, Path::new("out"), &["a.png".into()]).unwrap();
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [
                "exec",
                "--skip-git-repo-check",
                "--ephemeral",
                "-c",
                "approval_policy=\"never\"",
                "-c",
                "notify=[]",
                "--output-last-message",
                "out",
                "-m",
                "test",
                "-c",
                "model_reasoning_effort=high",
                "-i",
                "a.png",
                "-"
            ]
        )
    }
}

#[cfg(test)]
mod integration {
    use super::*;
    use std::net::TcpListener;
    pub(super) fn server(
        n: usize,
        reply: impl Fn(usize, &str, &str) -> String + Send + 'static,
    ) -> (String, std::thread::JoinHandle<()>) {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let url = base.clone();
        let task = std::thread::spawn(move || {
            for i in 0..n {
                let (mut stream, _) = socket.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut buffer = vec![];
                let mut b = [0; 4096];
                loop {
                    let read = stream.read(&mut b).unwrap();
                    assert_ne!(read, 0);
                    buffer.extend_from_slice(&b[..read]);
                    let raw = String::from_utf8_lossy(&buffer);
                    if let Some((head, _)) = raw.split_once("\r\n\r\n") {
                        let length = head
                            .lines()
                            .find_map(|s| {
                                s.to_lowercase()
                                    .strip_prefix("content-length: ")
                                    .and_then(|v| v.parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        if buffer.len() >= head.len() + 4 + length {
                            break;
                        }
                    }
                }
                let response = reply(i, &String::from_utf8_lossy(&buffer), &url);
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                    response.len(),
                    response
                )
                .unwrap();
            }
        });
        (base, task)
    }
    #[test]
    fn gpt26_generation_size_and_provider_downgrade() {
        let (base, task) = server(1, |_, raw, _| {
            assert!(raw.starts_with("POST /images/generations "));
            let body: Value = serde_json::from_str(raw.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(body["size"], "2560x1440");
            assert_eq!(body["quality"], "xhigh");
            let mut png = std::io::Cursor::new(Vec::new());
            image::DynamicImage::new_luma8(1280, 720)
                .write_to(&mut png, image::ImageFormat::Png)
                .unwrap();
            json!({"data":[{"b64_json":B64.encode(png.into_inner())}]}).to_string()
        });
        let mut c = ApiProviderConfig::new(OpenAiImage);
        c.model = "gpt-image-2.6-sunburst".into();
        c.base_url = base;
        c.api_key = "mock-key".into();
        let out = run_with_quality(&c, "p", &[], "16:9", "xhigh").unwrap();
        let message = size_notice(&c, &[], "16:9", "2K", &out.images[0]).unwrap();
        assert!(message.contains("2560 × 1440") && message.contains("1280 × 720"));
        task.join().unwrap();
    }
    #[test]
    fn horizontal_edit_preserves_explicit_size_and_reports_smaller_response() {
        let png = |w, h| {
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::DynamicImage::new_luma8(w, h)
                .write_to(&mut bytes, image::ImageFormat::Png)
                .unwrap();
            bytes.into_inner()
        };
        let refs = [png(3072, 2048)];
        let (base, task) = server(1, move |_, raw, _| {
            assert!(raw.starts_with("POST /v1/images/edits "));
            for (field, value) in [
                ("model", "gpt-image-2.6-sunburst"),
                ("size", "2560x1440"),
                ("quality", "xhigh"),
            ] {
                assert!(raw.contains(&format!("name=\"{field}\"\r\n\r\n{value}\r\n")));
            }
            json!({"data":[{"b64_json":B64.encode(png(1536,1024))}]}).to_string()
        });
        let mut c = ApiProviderConfig::new(OpenAiImage);
        c.model = "gpt-image-2.6-sunburst".into();
        c.base_url = format!("{base}/v1");
        c.api_key = "mock-key".into();
        let out = run_with_quality(&c, "test", &refs, "16:9", "xhigh").unwrap();
        task.join().unwrap();
        let notice = size_notice(&c, &refs, "16:9", "2K", &out.images[0]).unwrap();
        assert!(notice.contains("2560 × 1440") && notice.contains("1536 × 1024"));
    }
    #[test]
    fn multipart_and_download() {
        let (base, task) = server(2, |i, raw, url| {
            if i == 0 {
                assert!(raw.starts_with("POST /images/edits "));
                assert!(raw.contains("multipart/form-data"));
                assert!(raw.contains("image/png"));
                assert!(raw.contains("sample prompt"));
                assert!(raw.contains("name=\"quality\"\r\n\r\nxhigh\r\n"));
                assert!(raw.contains("name=\"size\"\r\n\r\n2048x2048\r\n"));
                assert!(raw.contains("reference-image"));
                assert!(raw.contains("Bearer mock-key"));
                json!({"data":[{"url":format!("{url}/image")}]}).to_string()
            } else {
                assert!(raw.starts_with("GET /image "));
                assert!(!raw.contains("mock-key"));
                "image bytes".into()
            }
        });
        let mut c = ApiProviderConfig::new(OpenAiImage);
        c.model = "gpt-image-2.6-sunburst".into();
        c.base_url = base;
        c.api_key = "mock-key".into();
        assert_eq!(
            run_with_quality(
                &c,
                "sample prompt",
                &[b"reference-image".to_vec()],
                "auto",
                "xhigh"
            )
            .unwrap()
            .images[0],
            b"image bytes"
        );
        task.join().unwrap();
    }
    #[test]
    fn empty_prompt_web_upscale_roundtrip() {
        let (base, task) = server(5, |i, raw, _| {
            if i == 0 {
                assert!(raw.starts_with("GET /system_stats "));
                return "{}".into();
            }
            match i - 1 {
                0 => {
                    assert!(raw.starts_with("POST /upload/image "));
                    json!({"name":"ref.png"}).to_string()
                }
                1 => {
                    assert!(raw.starts_with("POST /prompt "));
                    let body: Value =
                        serde_json::from_str(raw.split_once("\r\n\r\n").unwrap().1).unwrap();
                    let graph = &body["prompt"];
                    assert_eq!(graph["1"]["inputs"]["image"], "ref.png");
                    assert_eq!(graph["2"]["inputs"]["upscale"], 3);
                    assert_eq!(graph["3"]["inputs"]["images"], json!(["2", 0]));
                    json!({"prompt_id":"job"}).to_string()
                }
                2 => json!({"job":{"outputs":{"3":{"images":[{"filename":"result.png"}]}}}})
                    .to_string(),
                _ => {
                    assert!(raw.starts_with("GET /view?filename=result.png"));
                    "image".into()
                }
            }
        });
        let mut c = ApiProviderConfig::new(ComfyUi);
        c.base_url = base;
        c.workflow_json=json!({"nodes":[
            {"id":1,"type":"LoadImage","widgets_values_named":{"image":"old.png"}},
            {"id":2,"type":"VOSR2Upscale","inputs":[{"name":"image","link":5}],"widgets_values_named":{"upscale":2}},
            {"id":3,"type":"SaveImage","inputs":[{"name":"images","link":6}]}
        ],"links":[[5,1,0,2,0],[6,2,0,3,0]]}).to_string();
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(1280, 720)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let opts = ComfyUpscaleOptions {
            mode: UpscaleMode::Resolution,
            ..Default::default()
        };
        let out = run_with_upscale(
            &c,
            "",
            &[png.into_inner()],
            "auto",
            "medium",
            "2K",
            &AtomicBool::new(false),
            Some(opts),
        )
        .unwrap();
        assert_eq!(out.images[0], b"image");
        task.join().unwrap()
    }
    #[test]
    fn comfy_roundtrip() {
        let (base, task) = server(6, |i, raw, _| match i {
            0 | 1 => {
                assert!(raw.starts_with("GET /system_stats "));
                "{}".into()
            }
            2 => {
                assert!(raw.starts_with("POST /upload/image "));
                assert!(raw.contains("image/png"));
                json!({"name":"input.png"}).to_string()
            }
            3 => {
                assert!(raw.starts_with("POST /prompt "));
                assert!(raw.contains("input.png"));
                assert!(raw.contains("tree"));
                assert!(raw.contains(r#""width":2048"#) && raw.contains(r#""height":2048"#));
                json!({"prompt_id":"job"}).to_string()
            }
            4 => {
                assert!(raw.starts_with("GET /history/job "));
                json!({"job":{"outputs":{"1":{"images":[{"filename":"out.png"}]}}}}).to_string()
            }
            _ => {
                assert!(raw.starts_with("GET /view?filename=out.png"));
                "bytes".into()
            }
        });
        let mut c = ApiProviderConfig::new(ComfyUi);
        c.base_url = base;
        c.workflow_json = r#"{"1":{"inputs":{"text":"{{prompt}}"}},"2":{"class_type":"LoadImage","inputs":{"image":"old.png"}},"3":{"class_type":"EmptyLatentImage","inputs":{"width":512,"height":512}}}"#.into();
        assert_eq!(test_provider(&c).unwrap(), "已连接（外部运行中）");
        assert!(!stop_managed_comfy(&c.base_url).unwrap());
        assert_eq!(
            run(&c, "tree", &[vec![1]], "auto").unwrap().images[0],
            b"bytes"
        );
        task.join().unwrap()
    }
    #[cfg(unix)]
    #[test]
    fn cli_output_and_cleanup() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("local mock");
        fs::write(
            &script,
            r#"#!/bin/sh
if [ "$1" = "--version" ]; then exit 0; fi
if [ "$1" = "exec" ]; then
  while [ "$1" != "--output-last-message" ]; do shift || exit 1; done
  test -s "$4" || exit 1
  cat > "$2"
  echo "$4" > "$0.path"
  echo ignored
else
  cat
fi
"#,
        )
        .unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
        let mut c = ApiProviderConfig::new(CodexCli);
        c.cli_path = script.to_string_lossy().into_owned();
        c.system_prompt = "system".into();
        test_provider(&c).unwrap();
        assert_eq!(cli(&c, "input", &[vec![1]]).unwrap(), "system\n\ninput");
        let path = fs::read_to_string(script.with_extension("path")).unwrap();
        assert!(!Path::new(path.trim()).exists());
        c.kind = CustomCli;
        assert_eq!(cli(&c, "input", &[]).unwrap(), "system\n\ninput")
    }

    #[test]
    fn ark_status_and_order() {
        for code in [401, 403, 404] {
            let sock = TcpListener::bind("127.0.0.1:0").unwrap();
            let mut c = CATALOG[2].config(0);
            c.base_url = format!("http://{}", sock.local_addr().unwrap());
            let t = std::thread::spawn(move || {
                let (mut stream, _) = sock.accept().unwrap();
                let mut buf = [0; 4096];
                stream.read(&mut buf).unwrap();
                write!(
                    stream,
                    "HTTP/1.1 {code} Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .unwrap()
            });
            let result = discover_models(&c);
            if code == 404 {
                assert_eq!(result.unwrap().models.len(), 3)
            } else {
                assert!(result.unwrap_err().contains(&code.to_string()))
            }
            t.join().unwrap();
        }
        let (base, t) = server(1, |_, raw, _| {
            assert!(raw.starts_with("POST /images/generations "));
            assert!(raw.to_lowercase().contains("authorization: bearer mock"));
            let body: Value = serde_json::from_str(raw.split_once("\r\n\r\n").unwrap().1).unwrap();
            assert_eq!(
                body["image"],
                json!(["data:image/png;base64,AQ==", "data:image/png;base64,Ag=="])
            );
            assert!(body["prompt"].as_str().unwrap().contains("@图2 对应第2张"));
            json!({"data":[{"b64_json":"AQ=="}]}).to_string()
        });
        let mut c = CATALOG[2].config(0);
        c.base_url = base;
        c.api_key = "mock".into();
        assert_eq!(
            run(&c, "@图2", &[vec![1], vec![2]], "auto").unwrap().images[0],
            vec![1]
        );
        t.join().unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn large_cli_failure() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("cli");
        fs::write(&file,"#!/bin/sh\nhead -c 200000 /dev/zero >&2\necho >&2\necho 'ERROR: invalid model' >&2\necho 'ERROR: Bearer sk-test' >&2\nexit 1\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
        let mut c = ApiProviderConfig::new(CustomCli);
        c.cli_path = file.to_string_lossy().into_owned();
        let error = cli(&c, "hello", &[]).unwrap_err();
        assert!(error.contains("invalid model") && !error.contains("sk-test"));
    }
    #[test]
    fn seedream_fallback() {
        let (base, t) = server(1, |_, raw, _| {
            assert!(raw.starts_with("GET /models "));
            "{}".into()
        });
        let mut c = CATALOG[2].config(0);
        c.base_url = base;
        let d = discover_models(&c).unwrap();
        assert_eq!(d.models.len(), 3);
        assert!(d.source.contains("ep-"));
        t.join().unwrap();
    }
    #[test]
    fn openai_catalog_and_probe() {
        let (base, t) = server(4, |i, raw, _| {
            assert!(raw.starts_with("GET /models "));
            assert!(!raw.to_lowercase().contains("authorization:"));
            if i == 3 {
                return "{}".into();
            }
            json!({"data":[{"id":"private"},{"id":"flux-xl"},{"id":"gpt-chat"}],"models":[{"name":"dall-e"},{"id":"private"}]}).to_string()
        });
        let mut c = ApiProviderConfig::new(OpenAiImage);
        c.base_url = base;
        let ids = |c: &ApiProviderConfig| {
            discover_models(c)
                .unwrap()
                .models
                .into_iter()
                .map(|m| m.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&c), ["flux-xl", "dall-e", "private", "gpt-chat"]);
        c.kind = OpenAiChat;
        assert_eq!(ids(&c)[0], "gpt-chat");
        assert!(test_provider(&c).unwrap().contains("4 个模型"));
        assert!(test_provider(&c).unwrap().contains("连接成功"));
        t.join().unwrap()
    }
    #[test]
    fn gemini_pages_and_header() {
        let (base, t) = server(4, |i, raw, _| {
            assert!(raw.starts_with("GET /models?pageSize=100"));
            assert!(raw.to_lowercase().contains("x-goog-api-key: private"));
            assert!(!raw.lines().next().unwrap().contains("private"));
            if i % 2 == 0 {
                json!({"models":[{"name":"models/embedding"},{"name":"models/imagen-4","supportedGenerationMethods":["predict"]}],"nextPageToken":"abc"}).to_string()
            } else {
                assert!(raw.contains("pageToken=abc"));
                json!({"models":[{"name":"models/gemini-chat","supportedGenerationMethods":["generateContent"]}]}).to_string()
            }
        });
        let mut c = ApiProviderConfig::new(GeminiImage);
        c.api_key = "private".into();
        c.base_url = base;
        assert_eq!(discover_models(&c).unwrap().models[0].id, "imagen-4");
        c.kind = GeminiChat;
        let d = discover_models(&c).unwrap();
        assert_eq!(d.models[0].id, "gemini-chat");
        assert_eq!(d.models[2].id, "embedding");
        t.join().unwrap()
    }
    #[test]
    fn comfy_catalog_and_template() {
        let (base, t) = server(4, |_, raw, _| {
            assert!(raw.starts_with("GET /object_info/"));
            json!({"CheckpointLoaderSimple":{"input":{"required":{"ckpt_name":[["a","b"]]}}},"UNETLoader":{"input":{"required":{"unet_name":[["b","c"]]}}}}).to_string()
        });
        let mut c = ApiProviderConfig::new(ComfyUi);
        c.base_url = base;
        assert_eq!(discover_models(&c).unwrap().models.len(), 3);
        t.join().unwrap();
        let raw = r#"["{{prompt}}","{{model}}"]"#;
        let model = "a\\b\"{{prompt}}";
        assert_eq!(
            workflow(raw, "{{model}}", model).unwrap(),
            json!(["{{model}}", model])
        );
        assert_eq!(workflow(raw, "p", "").unwrap(), json!(["p", "{{model}}"]));
    }
    #[test]
    fn codex_home_cache() {
        if env::var_os("FOLIO_MOCK_CODEX").is_none() {
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path();
            fs::write(
                dir.join("config.toml"),
                "model='custom'\nmodel_reasoning_effort='xhigh'\n[profile]\nmodel='other'",
            )
            .unwrap();
            fs::write(dir.join("models_cache.json"),r#"{"models":[{"slug":"hidden"},{"slug":"custom","display_name":"Local","default_reasoning_level":"high","supported_reasoning_levels":[{"effort":"xhigh"}]}]}"#).unwrap();
            fs::write(
                dir.join("models_cache.1.json"),
                r#"{"models":[{"slug":"listed","visibility":"list"}]}"#,
            )
            .unwrap();
            fs::write(dir.join("auth.json"), r#"{"models":[{"slug":"never"}]}"#).unwrap();
            assert!(Command::new(env::current_exe().unwrap())
                .arg("codex_home_cache")
                .env("CODEX_HOME", dir)
                .env("FOLIO_MOCK_CODEX", "1")
                .status()
                .unwrap()
                .success());
            return;
        }
        let mut c = ApiProviderConfig::new(CodexCli);
        let d = discover_models(&c).unwrap();
        assert_eq!(
            d.models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["custom", "listed", "hidden"]
        );
        assert_eq!(d.models[0].reasoning_efforts, ["xhigh"]);
        assert_eq!(d.models[0].label, "Local");
        c.reasoning_effort = d.default_reasoning_effort.unwrap();
        let mut cmd = Command::new("codex");
        codex_args(&mut cmd, &c, Path::new("out"), &[]).unwrap();
        assert!(cmd.get_args().any(|s| s == "model_reasoning_effort=xhigh"));
        c.model = "Local".into();
        c.reasoning_effort = "high".into();
        let mut cmd = Command::new("codex");
        codex_args(&mut cmd, &c, Path::new("out"), &[]).unwrap();
        assert!(!cmd
            .get_args()
            .any(|s| s.to_string_lossy().starts_with("model_reasoning_effort=")));
        c.kind = CustomCli;
        c.cli_path = "CODEX.cmd".into();
        assert_eq!(discover_models(&c).unwrap().models.len(), 3)
    }

    #[test]
    fn gemini_cap_and_redacted_error() {
        let (base, t) = server(6, |i, _, _| {
            if i == 5 {
                return json!({"error":{"message":"reflected-secret"}}).to_string();
            }
            json!({"models":[{"name":format!("models/item{i}")}],"nextPageToken":"repeat"})
                .to_string()
        });
        let mut c = ApiProviderConfig::new(GeminiChat);
        c.base_url = base;
        c.api_key = "reflected-secret".into();
        assert_eq!(discover_models(&c).unwrap().models.len(), 5);
        assert!(!discover_models(&c).unwrap_err().contains(&c.api_key));
        t.join().unwrap()
    }
    #[cfg(unix)]
    #[test]
    fn custom_cli_passes_model_as_one_argument() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("local");
        fs::write(&path, "#!/bin/sh\ncat >/dev/null\nprintf '%s\\n' \"$@\"\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let mut c = ApiProviderConfig::new(CustomCli);
        c.cli_path = path.to_string_lossy().into_owned();
        c.model = "my model".into();
        c.extra_args = "ask".into();
        assert_eq!(
            cli(&c, "test", &[]).unwrap().trim(),
            "ask\n--model\nmy model"
        );
        c.extra_args = "ask -m {{model}}".into();
        assert_eq!(cli(&c, "test", &[]).unwrap().trim(), "ask\n-m\nmy model");
    }
}

#[test]
fn image_options_and_legacy_nodes() {
    use crate::models::BoardNode;
    let old: BoardNode = serde_json::from_value(json!({"aspect_ratio":"1:1"})).unwrap();
    assert_eq!(old.quality, "medium");
    assert_eq!(old.resolution, "2K");
    assert_eq!(resolution(""), "2K");
    assert_eq!(old.aspect_ratio, "1:1");
    assert_eq!(BoardNode::default().aspect_ratio, "auto");
    let mut c = ApiProviderConfig::new(OpenAiImage);
    for (model, size, q, expected) in [
        ("gpt-image-1", "auto", "low", "low"),
        ("gpt-image-1", "auto", "", "medium"),
        ("dall-e-2", "1024x1024", "high", "standard"),
        ("dall-e-3", "1024x1024", "high", "hd"),
        ("dall-e-3", "1024x1024", "low", "standard"),
    ] {
        c.model = model.into();
        let v = image_body(&c, "p", &[], "auto", q, "4K").unwrap().1;
        assert_eq!(v["size"], size);
        assert_eq!(v["quality"], expected);
    }
    for (model, size) in [
        ("dall-e-2", "1024x1024"),
        ("dall-e-3", "1792x1024"),
        ("gpt-image-1", "1536x1024"),
    ] {
        c.model = model.into();
        assert_eq!(
            image_body(&c, "p", &[], "21:9", "high", "4K").unwrap().1["size"],
            size
        )
    }
    c.kind = GeminiImage;
    for m in ["gemini-image", "imagen-4"] {
        c.model = m.into();
        for r in ["auto", "16:9"] {
            assert_eq!(
                body(&c, "p", &[], r)
                    .unwrap()
                    .1
                    .to_string()
                    .contains("aspectRatio"),
                r != "auto"
            )
        }
    }
}

#[cfg(unix)]
#[test]
fn agent_stop_terminates_local_cli() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let script = tmp.path().join("slow");
    fs::write(&script, "#!/bin/sh\nexec sleep 8\n").unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    let mut c = ApiProviderConfig::new(CustomCli);
    c.cli_path = script.to_string_lossy().into_owned();
    let token = std::sync::Arc::new(AtomicBool::new(false));
    let flag = token.clone();
    let t = std::thread::spawn(move || run_cancellable(&c, "hello", &[], "auto", "medium", &flag));
    std::thread::sleep(Duration::from_millis(150));
    let start = Instant::now();
    token.store(true, Ordering::Release);
    assert_eq!(t.join().unwrap().err().as_deref(), Some("已停止"));
    assert!(start.elapsed() < Duration::from_secs(3))
}

#[test]
fn gemini_and_latent_resolution() {
    let c = ApiProviderConfig::new(GeminiImage);
    for (res, side) in [("1K", 1024), ("2K", 2048), ("4K", 4096)] {
        for ratio in ["auto", "21:9", "16:9"] {
            let v = image_body(&c, "test", &[], ratio, "high", res).unwrap().1;
            let cfg = &v["generationConfig"]["imageConfig"];
            assert_eq!(cfg["imageSize"], res);
            assert_eq!(
                cfg["aspectRatio"].as_str(),
                (ratio != "auto").then_some(ratio)
            );
            let mut graph =
                json!({"x":{"class_type":"EmptyLatentImage","inputs":{"width":1,"height":2}}});
            set_latent(graph.as_object_mut().unwrap(), ratio, res);
            let inputs = &graph["x"]["inputs"];
            if ratio == "auto" {
                assert_eq!(inputs["width"], side);
                assert_eq!(inputs["height"], side)
            }
            for dim in ["width", "height"] {
                assert_eq!(inputs[dim].as_u64().unwrap() % 64, 0)
            }
            if res == "4K" && ratio == "21:9" {
                assert_eq!(inputs["width"], 4032);
                assert_eq!(inputs["height"], 1728)
            }
        }
    }
}

#[test]
fn storyboard_protocol() {
    let (text, s) = parse_storyboard(
        r#"开场[[FOLIO_STORYBOARD]]{"title":"雨","shots":[{"index":1,"title":"镜1","note":"雨","prompt":"rain","use_refs":[1],"aspect_ratio":"16:9"},{"index":2,"note":"晴"}]}[[/FOLIO_STORYBOARD]]完成"#,
    );
    assert_eq!(text, "开场完成");
    let story = s.unwrap();
    assert!(!story.generate_images);
    assert_eq!(story.shots.len(), 2);
    assert_eq!(story.shots[0].use_refs, vec![1]);
    let (_, fill) = parse_storyboard(
        r#"[[FOLIO_STORYBOARD]]{"generate_images":true,"shots":[{"index":2}]}[[/FOLIO_STORYBOARD]]"#,
    );
    assert!(fill.unwrap().generate_images);
    for raw in [
        "正文[[FOLIO_STORYBOARD]]bad[[/FOLIO_STORYBOARD]]",
        "正文[[FOLIO_STORYBOARD]]{",
    ] {
        let (text, story) = parse_storyboard(raw);
        assert_eq!(text, "正文");
        assert!(story.is_none())
    }
}

#[test]
fn response_usage() {
    let mut p = ApiProviderConfig::new(OpenAiChat);
    p.system_prompt.clear();
    for v in [
        json!({"usage":{"prompt_tokens":7,"completion_tokens":5,"total_tokens":13}}),
        json!({"usageMetadata":{"promptTokenCount":7,"candidatesTokenCount":5,"totalTokenCount":13}}),
    ] {
        assert_eq!(
            Output::default().measured(&v, &p, "").usage,
            Usage {
                input_tokens: 7,
                output_tokens: 5,
                total_tokens: 13,
                ..Default::default()
            }
        )
    }
    let o = Output {
        text: "图".into(),
        images: vec![vec![1], vec![2]],
        ..Default::default()
    }
    .measured(&Value::Null, &p, "中文abcd");
    assert_eq!(
        o.usage,
        Usage {
            input_tokens: 3,
            output_tokens: 1,
            total_tokens: 4,
            images: 2,
            estimated: true
        }
    );
}

fn deepseek(c: &ApiProviderConfig) -> bool {
    c.base_url.to_ascii_lowercase().contains("deepseek.com")
        || c.model.to_ascii_lowercase().contains("deepseek")
}
fn short_model_name(c: &ApiProviderConfig) -> String {
    c.model
        .trim()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}
pub fn reasoning_levels(c: &ApiProviderConfig) -> &'static [&'static str] {
    let id = short_model_name(c);
    match c.kind {
        CodexCli => &["", "low", "medium", "high", "xhigh"],
        OpenAiChat if deepseek(c) || id.starts_with("gpt-4") || id.starts_with("gpt-3") => &[],
        OpenAiChat
            if ["o1", "o3", "o4"]
                .iter()
                .any(|prefix| id.starts_with(*prefix)) =>
        {
            &["", "low", "medium", "high"]
        }
        OpenAiChat => &["", "minimal", "low", "medium", "high", "xhigh"],
        GeminiChat if id.starts_with("gemini-3") => &["", "minimal", "low", "medium", "high"],
        GeminiChat if id.starts_with("gemini-2.5-pro") => &["", "low", "medium", "high"],
        GeminiChat if id.starts_with("gemini-2.5") => &["", "off", "low", "medium", "high"],
        _ => &[],
    }
}
// The provider menu lists supported efforts in increasing order after the default.
fn batch_vision_config(c: &ApiProviderConfig) -> (ApiProviderConfig, bool) {
    let mut config = c.clone();
    let level = reasoning_levels(c).iter().copied().find(|s| !s.is_empty());
    config.reasoning_effort = level.unwrap_or_default().to_owned();
    (config, level.is_some())
}

fn batch_request<R, T>(
    config: &ApiProviderConfig,
    plain: &ApiProviderConfig,
    disabled: &AtomicBool,
    mut prepare: impl FnMut(&ApiProviderConfig) -> Result<R>,
    mut send: impl FnMut(R) -> Result<(u16, T)>,
) -> Result<T> {
    if !disabled.load(Ordering::Acquire) {
        let request = prepare(config)?;
        // A sibling can receive a rejection while we encode the image.
        if !disabled.load(Ordering::Acquire) {
            let (status, response) = send(request)?;
            if !matches!(status, 400 | 422) {
                return Ok(response);
            }
            disabled.store(true, Ordering::Release);
        }
    }
    send(prepare(plain)?).map(|(_, response)| response)
}

#[test]
fn batch_downgrade_during_prepare() {
    let plain = ApiProviderConfig {
        kind: GeminiChat,
        model: "gemini-3-flash".into(),
        ..Default::default()
    };
    let (config, _) = batch_vision_config(&plain);
    let disabled = AtomicBool::new(false);
    let mut sent = vec![];
    batch_request(
        &config,
        &plain,
        &disabled,
        |c| {
            disabled.store(true, Ordering::Release);
            Ok(c.reasoning_effort.clone())
        },
        |effort| {
            sent.push(effort);
            Ok((400, ()))
        },
    )
    .unwrap();
    assert_eq!(sent, [""]);
}

#[test]
fn batch_levels() {
    for (kind, model, expected) in [
        (GeminiChat, "gemini-2.5-flash", "off"),
        (GeminiChat, "gemini-2.5-pro", "low"),
        (GeminiChat, "models/gemini-3-pro", "minimal"),
        (OpenAiChat, "GPT-5", "minimal"),
        (OpenAiChat, "o3", "low"),
        (OpenAiChat, "o4-mini", "low"),
        (OpenAiChat, "gpt-4o", ""),
        (OpenAiChat, "DeepSeek-chat", ""),
        (OpenAiChat, "Luna/custom", "minimal"),
        (CodexCli, "", "low"),
    ] {
        let c = ApiProviderConfig {
            kind,
            model: model.into(),
            reasoning_effort: "high".into(),
            ..Default::default()
        };
        let (config, enabled) = batch_vision_config(&c);
        assert_eq!(config.reasoning_effort, expected);
        assert_eq!(enabled, !expected.is_empty());
        assert_eq!(c.reasoning_effort, "high");
    }
}
#[test]
fn batch_retry() {
    for status in [400, 422, 401, 429, 500, 200] {
        let plain = ApiProviderConfig {
            kind: OpenAiChat,
            model: "Luna/custom".into(),
            ..Default::default()
        };
        let (config, _) = batch_vision_config(&plain);
        let disabled = AtomicBool::new(false);
        let mut calls = vec![];
        for _ in 0..2 {
            batch_request(
                &config,
                &plain,
                &disabled,
                |c| Ok(c.reasoning_effort.clone()),
                |effort| {
                    calls.push(effort);
                    Ok((status, ()))
                },
            )
            .unwrap();
        }
        if matches!(status, 400 | 422) {
            assert_eq!(calls, ["minimal", "", ""])
        } else {
            assert_eq!(calls, ["minimal", "minimal"])
        }
    }
}

pub struct BatchVision {
    config: ApiProviderConfig,
    plain: ApiProviderConfig,
    disabled: AtomicBool,
    http: Option<Client>,
}
impl BatchVision {
    pub fn new(c: &ApiProviderConfig) -> Result<Self> {
        if !c.enabled || !supports_vision(c) {
            return Err("接口不可用于图片分析".into());
        }
        let (config, explicit) = batch_vision_config(c);
        let mut plain = config.clone();
        plain.reasoning_effort.clear();
        Ok(Self {
            config,
            plain,
            disabled: AtomicBool::new(!explicit),
            http: if c.kind.cli() { None } else { Some(client()?) },
        })
    }
    pub fn analyze(&self, prompt: &str, jpeg: Vec<u8>, stop: &AtomicBool) -> Result<String> {
        check_stop(stop)?;
        let refs = [jpeg];
        let Some(client) = &self.http else {
            return cli_task(&self.config, prompt, &refs, stop);
        };
        let response = batch_request(
            &self.config,
            &self.plain,
            &self.disabled,
            |c| {
                check_stop(stop)?;
                let (path, body) = image_body(c, prompt, &refs, "auto", "medium", "")?;
                Ok(c.auth(client.post(c.url(&path)).json(&body)))
            },
            |request| {
                check_stop(stop)?;
                let response = execute_http(request)?;
                Ok((response.status().as_u16(), response))
            },
        )?;
        check_stop(stop)?;
        let result = decode_response(&read_response(response, false)?, false)?;
        check_stop(stop)?;
        Ok(parse(client, &self.config, &result)?.text)
    }
}

pub fn available_efforts(c: &ApiProviderConfig, cache: &ModelDiscovery) -> Vec<String> {
    if c.kind == CodexCli {
        let id = if c.model.trim().is_empty() {
            cache.default_model.clone().unwrap_or_default()
        } else {
            model_slug(&cache.models, &c.model)
        };
        if let Some(m) = cache.models.iter().find(|m| m.id == id) {
            let mut levels = vec![String::new()];
            for v in &m.reasoning_efforts {
                if valid_effort(v) && !levels.contains(v) {
                    levels.push(v.clone());
                }
            }
            if levels.len() > 1 {
                return levels;
            }
        }
    }
    reasoning_levels(c).iter().map(|v| v.to_string()).collect()
}
fn http_effort(c: &ApiProviderConfig) -> Option<&str> {
    let value = c.reasoning_effort.as_str();
    (!value.is_empty() && reasoning_levels(c).contains(&value)).then_some(value)
}
pub fn supports_vision(c: &ApiProviderConfig) -> bool {
    match c.kind {
        OpenAiChat => !deepseek(c),
        GeminiChat | CodexCli => true,
        _ => false,
    }
}
#[test]
fn chat_vision() {
    for (kind, url, model, expected) in [
        (OpenAiChat, "", "GPT", true),
        (GeminiChat, "", "", true),
        (CodexCli, "", "", true),
        (CustomCli, "", "", false),
        (OpenAiChat, "https://api.DeepSeek.com", "", false),
        (OpenAiChat, "", "vendor/DeepSeek-chat", false),
    ] {
        assert_eq!(
            supports_vision(&ApiProviderConfig {
                kind,
                base_url: url.into(),
                model: model.into(),
                ..Default::default()
            }),
            expected
        );
    }
}

#[test]
fn deepseek_text_content() {
    let c = ApiProviderConfig {
        kind: OpenAiChat,
        model: "DeepSeek".into(),
        ..Default::default()
    };
    let (_, request) = body(&c, "文档正文", &[], "").unwrap();
    assert_eq!(request["messages"][0]["content"], "文档正文");
    assert!(body(&c, "扫描图", &[vec![1]], "").is_err());
}

#[test]
fn reasoning_requests() {
    let mut c = ApiProviderConfig::new(OpenAiChat);
    let request = |c: &ApiProviderConfig| body(c, "p", &[], "").unwrap().1;
    c.model = "openai/gpt-6".into();
    assert!(request(&c).get("reasoning_effort").is_none());
    c.reasoning_effort = "xhigh".into();
    assert_eq!(request(&c)["reasoning_effort"], "xhigh");
    for model in ["o1", "openai/o3-mini", "o4", "DeepSeek-reasoner", "gpt-4o"] {
        c.model = model.into();
        assert!(request(&c).get("reasoning_effort").is_none());
    }
    c.model = "gpt-5".into();
    c.base_url = "https://api.DeepSeek.com".into();
    assert!(reasoning_levels(&c).is_empty() && request(&c).get("reasoning_effort").is_none());
    let mut c = ApiProviderConfig::new(GeminiChat);
    for (model, level, expected) in [
        (
            "gemini-3-pro",
            "minimal",
            json!({"thinkingLevel":"MINIMAL"}),
        ),
        ("gemini-2.5-flash", "off", json!({"thinkingBudget":0})),
        ("gemini-2.5-pro", "low", json!({"thinkingBudget":1024})),
        ("gemini-2.5-pro", "medium", json!({"thinkingBudget":8192})),
        (
            "gemini-2.5-flash-lite",
            "high",
            json!({"thinkingBudget":24576}),
        ),
        ("gemini-2.5-pro", "off", Value::Null),
        ("gemini-2.0", "high", Value::Null),
        ("gemini-3", "", Value::Null),
    ] {
        c.model = model.into();
        c.reasoning_effort = level.into();
        assert_eq!(request(&c)["generationConfig"]["thinkingConfig"], expected);
    }
    for kind in [CustomCli, OpenAiImage, GeminiImage, ComfyUi] {
        assert!(reasoning_levels(&ApiProviderConfig::new(kind)).is_empty());
    }
}
#[test]
fn codex_effort_fallback() {
    let mut c = ApiProviderConfig::new(CodexCli);
    c.model = "folio-test-no-cache".into();
    for level in ["", "off", "ultra", "high"] {
        c.reasoning_effort = level.into();
        let mut cmd = Command::new("codex");
        codex_args(&mut cmd, &c, Path::new("out"), &[]).unwrap();
        let args = cmd
            .get_args()
            .filter(|a| a.to_string_lossy().starts_with("model_reasoning_effort="))
            .collect::<Vec<_>>();
        assert_eq!(args.len(), usize::from(level == "high"));
    }
}

#[test]
fn reasoning_catalog() {
    for (kind, model, level, accepted) in [
        (OpenAiChat, "openai/o3-mini", "high", true),
        (OpenAiChat, "o1", "minimal", false),
        (OpenAiChat, "o4-mini", "xhigh", false),
        (OpenAiChat, "GPT-5", "minimal", true),
        (OpenAiChat, "gpt-6", "xhigh", true),
        (OpenAiChat, "vendor/deepseek-v3", "high", false),
        (GeminiChat, "models/Gemini-3-flash", "minimal", true),
        (GeminiChat, "gemini-2.5-pro", "off", false),
        (GeminiChat, "gemini-2.5-flash-lite", "off", true),
        (GeminiChat, "gemini-1.5", "high", false),
        (GeminiChat, "gemini-3-pro", "", false),
    ] {
        let c = ApiProviderConfig {
            kind,
            model: model.into(),
            reasoning_effort: level.into(),
            ..Default::default()
        };
        assert_eq!(http_effort(&c), accepted.then_some(level), "{model}");
    }
    for value in [
        "", "off", "none", "minimal", "low", "medium", "high", "xhigh",
    ] {
        assert!(valid_effort(value));
    }
    assert!(!valid_effort("max") && !valid_effort("ultra"));
}

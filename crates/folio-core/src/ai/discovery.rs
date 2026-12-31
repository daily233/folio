use super::*;
use std::collections::HashSet;

#[derive(Clone, Default, Debug)]
pub struct DiscoveredModel {
    pub id: String,
    pub label: String,
    pub reasoning_efforts: Vec<String>,
    pub default_reasoning_level: Option<String>,
}
#[derive(Default, Debug)]
pub struct ModelDiscovery {
    pub models: Vec<DiscoveredModel>,
    pub default_model: Option<String>,
    pub default_reasoning_effort: Option<String>,
    pub source: &'static str,
}
impl ModelDiscovery {
    fn from_source(source: &'static str) -> Self {
        Self {
            source,
            ..Default::default()
        }
    }
    fn add(&mut self, id: &str) {
        let id = id.trim();
        if !id.is_empty() {
            self.models.push(DiscoveredModel {
                id: id.into(),
                label: id.into(),
                ..Default::default()
            })
        }
    }
    fn finish(mut self) -> Self {
        if let Some(id) = self.default_model.clone() {
            self.add(&id);
            self.models.sort_by_key(|m| m.id != id);
        }
        let mut seen = HashSet::new();
        self.models.retain(|m| seen.insert(m.id.clone()));
        self
    }
}
fn rows(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}
fn string(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}
fn rank(kind: ProviderKind, id: &str, m: &Value) -> u8 {
    let s = id.to_ascii_lowercase();
    if s.contains("embed") || s.contains("aqa") || s.contains("rerank") {
        return 5;
    }
    let image = [
        "image",
        "dall-e",
        "flux",
        "sd",
        "midjourney",
        "ideogram",
        "recraft",
        "seedream",
        "kolors",
        "stable-diffusion",
    ]
    .iter()
    .any(|k| s.contains(k));
    let supports = |name: &str| rows(&m["supportedGenerationMethods"]).any(|v| v == name);
    if kind.image() {
        if image {
            0
        } else if supports("predict") {
            1
        } else {
            2
        }
    } else if image {
        4
    } else if kind.gemini() {
        match (s.starts_with("gemini-"), supports("generateContent")) {
            (true, true) => 0,
            (true, false) | (false, true) => 1,
            _ => 2,
        }
    } else if [
        "gpt", "chat", "reason", "claude", "gemini", "deepseek", "qwen", "llama", "o1", "o3", "o4",
    ]
    .iter()
    .any(|k| s.contains(k))
    {
        0
    } else {
        1
    }
}
fn catalog(c: &ApiProviderConfig, probe: bool) -> Result<ModelDiscovery> {
    let http = client()?;
    let gem = c.kind.gemini();
    let mut out = ModelDiscovery::from_source(if gem {
        "Gemini /models"
    } else {
        "OpenAI /models"
    });
    let mut token = None;
    let mut items = vec![];
    let start = Instant::now();
    for page in 0..5 {
        let mut req = c
            .auth(http.get(c.url("models")))
            .timeout(Duration::from_secs(15).saturating_sub(start.elapsed()));
        if gem {
            req = req.query(&[("pageSize", "100")]);
            if let Some(t) = &token {
                req = req.query(&[("pageToken", t)])
            }
        }
        let v = match send(req, false) {
            Ok(bytes) => serde_json::from_slice::<Value>(&bytes).unwrap_or_default(),
            Err(e) if seedream(c) && e.contains("404") => break,
            Err(_) if probe && page > 0 => break,
            Err(e) if probe && (e.contains("404") || e.contains("405") || e.contains("501")) => {
                break
            }
            Err(e) => return Err(e),
        };
        if !v["error"].is_null() {
            return Err("模型接口拒绝请求，请检查地址与鉴权头".into());
        }
        for m in rows(&v["data"]).chain(rows(&v["models"])) {
            let Some(mut id) = string(&m["id"]).or_else(|| string(&m["name"])) else {
                continue;
            };
            if gem {
                id = id.strip_prefix("models/").unwrap_or(&id).to_owned()
            }
            items.push((rank(c.kind, &id, m), id));
        }
        token = string(&v["nextPageToken"]);
        if !gem || token.is_none() {
            break;
        }
    }
    if items.is_empty() && seedream(c) {
        out.source = "Seedream 常用候选，可填接入点 ID ep-...";
        for id in [
            "doubao-seedream-4-5-251128",
            "doubao-seedream-4-0-250828",
            "doubao-seedream-3-0-t2i-250415",
        ] {
            out.add(id)
        }
    }
    items.sort_by_key(|p| p.0);
    for (_, id) in items {
        out.add(&id)
    }
    Ok(out.finish())
}
const MODEL_DIRS: &[&str] = &[
    "checkpoints",
    "diffusion_models",
    "unet",
    "upscale_models",
    "SEEDVR2",
    "seedvr2",
    "vae",
];

// ComfyUI groups path mappings by installation. Support scalar and literal
// block paths, resolving each group's base relative to the configuration.
fn extra_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Ok(file) = fs::File::open(root.join("extra_model_paths.yaml")) else {
        return dirs;
    };
    let mut yaml = String::new();
    if file.take(262145).read_to_string(&mut yaml).is_err() || yaml.len() > 262144 {
        return dirs;
    }
    let mut base = root.to_owned();
    let mut paths = Vec::<String>::new();
    let mut block = None;
    for line in yaml.lines().chain(["end:"]) {
        let text = line.split(" #").next().unwrap_or_default().trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if block.is_some_and(|n| indent > n) {
            paths.push(text.to_owned());
            continue;
        }
        block = None;
        let Some((key, value)) = text.split_once(':') else {
            continue;
        };
        let value = value.trim().trim_matches(['\'', '"']);
        if indent == 0 && value.is_empty() {
            dirs.extend(paths.drain(..).map(|path| base.join(path)));
            base = root.to_owned();
        }
        if key == "base_path" {
            base = root.join(value)
        } else if MODEL_DIRS.contains(&key) {
            if value.starts_with('|') {
                block = Some(indent)
            } else if !value.is_empty() {
                paths.push(value.to_owned())
            }
        }
    }
    dirs
}
fn scan_models(root: &Path) -> std::collections::BTreeSet<String> {
    fn walk(
        base: &Path,
        path: &Path,
        depth: u8,
        left: &mut usize,
        out: &mut std::collections::BTreeSet<String>,
    ) {
        if depth == 0 || *left == 0 {
            return;
        }
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for entry in entries {
            if *left == 0 {
                break;
            }
            *left -= 1;
            let Ok(entry) = entry else { continue };
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let file = entry.path();
            if kind.is_dir() {
                walk(base, &file, depth - 1, left, out)
            } else if kind.is_file()
                && file
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|ext| {
                        matches!(
                            ext.to_ascii_lowercase().as_str(),
                            "safetensors" | "ckpt" | "gguf" | "pth" | "pt" | "bin"
                        )
                    })
            {
                if let Ok(name) = file.strip_prefix(base) {
                    out.insert(name.to_string_lossy().replace('\\', "/"));
                }
            }
        }
    }
    let mut out = std::collections::BTreeSet::new();
    let root = if root.ends_with("main.py") && root.is_file() {
        root.parent().unwrap_or(root)
    } else {
        root
    };
    let mut left = 20000;
    for root in [root.to_owned(), root.join("ComfyUI")] {
        let models = root.join("models");
        for dir in MODEL_DIRS
            .iter()
            .map(|name| models.join(name))
            .chain(extra_dirs(&root))
            .take(256)
        {
            walk(&dir, &dir, 10, &mut left, &mut out)
        }
    }
    out
}
fn comfy_models(c: &ApiProviderConfig, all: &[ApiProviderConfig]) -> Result<ModelDiscovery> {
    let c = comfy_runtime::normalized_config(c)?;
    let http = comfy_runtime::http_client(&c)?;
    let mut out = ModelDiscovery::from_source("ComfyUI object_info");
    let deadline = Instant::now() + Duration::from_millis(1500);
    for loader in [
        "CheckpointLoaderSimple",
        "UNETLoader",
        "DiffusionModelLoader",
        "CheckpointLoader",
    ] {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            break;
        };
        let req = c
            .auth(http.get(c.url(&format!("object_info/{loader}"))))
            .timeout(remaining);
        let Ok(v) = request(req, false) else { continue };

        for key in [
            "ckpt_name",
            "unet_name",
            "model_name",
            "diffusion_model_name",
        ] {
            let spec = &v[loader]["input"]["required"][key];
            for name in rows(&spec[0])
                .chain(rows(&spec[1]["options"]))
                .filter_map(Value::as_str)
            {
                out.add(name)
            }
        }
    }
    if out.models.is_empty() {
        if let Some(dir) = comfy_runtime::shared_comfy_dir(&c, all) {
            out = ModelDiscovery::from_source("本地 ComfyUI 模型目录");
            for name in scan_models(Path::new(dir)) {
                out.add(&name)
            }
        }
    }
    if out.models.is_empty() {
        return Err(
            "ComfyUI 服务未返回模型，本地目录也未找到模型，请填写本地 ComfyUI 目录或先启动服务"
                .into(),
        );
    }
    Ok(out.finish())
}
fn read_json(path: &Path) -> Value {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
#[derive(Deserialize, Default)]
struct Defaults {
    model: Option<String>,
    model_reasoning_effort: Option<String>,
}
pub fn model_slug(models: &[DiscoveredModel], raw: &str) -> String {
    fn norm(s: &str) -> String {
        let s = s.to_ascii_lowercase().replace([' ', '-'], "");
        s.strip_prefix("gpt").unwrap_or(&s).into()
    }
    let raw = raw.trim();
    if models.iter().any(|m| m.id == raw) {
        return raw.into();
    }
    let alias = norm(raw);
    models
        .iter()
        .find(|m| m.label.eq_ignore_ascii_case(raw))
        .or_else(|| {
            models
                .iter()
                .find(|m| norm(&m.id) == alias || norm(&m.label) == alias)
        })
        .map(|m| m.id.clone())
        .unwrap_or_else(|| raw.into())
}
fn codex_home() -> Option<PathBuf> {
    env::var_os("CODEX_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|p| p.join(".codex")))
}
pub fn resolve_codex_model_in(home: &Path, raw: &str) -> String {
    model_slug(&codex(home).models, raw)
}
pub fn resolve_codex_model(raw: &str) -> String {
    codex_home()
        .map(|h| resolve_codex_model_in(&h, raw))
        .unwrap_or_else(|| raw.into())
}
fn codex(home: &Path) -> ModelDiscovery {
    let mut out = ModelDiscovery::from_source("Codex 本机配置与缓存");
    let path = home.join("config.toml");
    let config: Defaults = path
        .symlink_metadata()
        .ok()
        .filter(|m| m.is_file())
        .and_then(|_| fs::read_to_string(path).ok())
        .and_then(|s| toml::from_str(&s).ok())
        .unwrap_or_default();
    out.default_model = config.model.filter(|s| !s.trim().is_empty());
    out.default_reasoning_effort = config.model_reasoning_effort.filter(|s| valid_effort(s));
    let mut caches: Vec<_> = fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let s = name.to_string_lossy();
            s.starts_with("models_cache.") && s.ends_with(".json") && s != "models_cache.json"
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    caches.sort_by(|a, b| b.cmp(a));
    let mut models = vec![];
    for path in caches
        .into_iter()
        .map(|(_, p)| p)
        .chain([home.join("models_cache.json")])
    {
        if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            continue;
        }
        for v in rows(&read_json(&path)["models"]) {
            let Some(id) = string(&v["slug"]) else {
                continue;
            };
            models.push((
                v["visibility"] != "list",
                DiscoveredModel {
                    label: string(&v["display_name"]).unwrap_or_else(|| id.clone()),
                    id,
                    default_reasoning_level: string(&v["default_reasoning_level"])
                        .filter(|s| valid_effort(s)),
                    reasoning_efforts: rows(&v["supported_reasoning_levels"])
                        .filter_map(|r| string(&r["effort"]).or_else(|| string(r)))
                        .filter(|s| valid_effort(s))
                        .collect(),
                },
            ));
        }
    }
    models.sort_by_key(|m| m.0);
    out.models = models.into_iter().map(|m| m.1).collect();
    out.default_model = out.default_model.map(|s| model_slug(&out.models, &s));
    out.finish()
}
pub fn valid_effort(s: &str) -> bool {
    matches!(
        s,
        "" | "off" | "minimal" | "none" | "low" | "medium" | "high" | "xhigh"
    )
}

fn tool(c: &ApiProviderConfig) -> String {
    let path = c.cli_path.replace('\\', "/");
    let name = path
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    for suffix in [".cmd", ".bat", ".exe"] {
        if let Some(n) = name.strip_suffix(suffix) {
            return n.into();
        }
    }
    name
}
pub fn detect_cli_tools() -> Vec<PathBuf> {
    let mut dirs: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .collect();
    if let Some(home) = dirs::home_dir() {
        dirs.extend([".local/bin", ".opencode/bin", ".cargo/bin"].map(|s| home.join(s)))
    }
    for (key, sub) in [
        ("APPDATA", "npm"),
        ("LOCALAPPDATA", "Programs/Ollama"),
        ("LOCALAPPDATA", "Microsoft/WinGet/Links"),
        ("ProgramFiles", "nodejs"),
    ] {
        if let Some(base) = env::var_os(key) {
            dirs.push(PathBuf::from(base).join(sub))
        }
    }
    let mut paths: Vec<_> = detect_codex().into_iter().collect();
    for name in ["codex", "claude", "gemini", "ollama", "opencode"] {
        if name == "codex" && !paths.is_empty() {
            continue;
        }
        if let Some(path) = dirs
            .iter()
            .flat_map(|dir| {
                [".exe", ".cmd", ".bat", ""].map(|ext| dir.join(format!("{name}{ext}")))
            })
            .find(|p| p.is_file())
        {
            paths.push(path)
        }
    }
    paths
}
// Skip unrelated values in the deserializer, including credentials in CLI settings.
#[derive(Deserialize, Default)]
struct CliSettings {
    model: Option<Value>,
    #[serde(default, deserialize_with = "model_env")]
    env: Vec<String>,
}
fn model_env<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Vec<String>, D::Error> {
    struct Env;
    impl<'de> serde::de::Visitor<'de> for Env {
        type Value = Vec<String>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("CLI environment")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> std::result::Result<Vec<String>, M::Error> {
            let mut names = vec![];
            while let Some(k) = map.next_key::<String>()? {
                let primary = k == "ANTHROPIC_MODEL";
                if primary || (k.starts_with("ANTHROPIC_DEFAULT_") && k.ends_with("_MODEL")) {
                    if let Some(name) = string(&map.next_value::<Value>()?) {
                        if primary {
                            names.insert(0, name)
                        } else {
                            names.push(name)
                        }
                    }
                } else {
                    map.next_value::<serde::de::IgnoredAny>()?;
                }
            }
            Ok(names)
        }
    }
    d.deserialize_map(Env)
}
fn cli_settings(path: &Path) -> CliSettings {
    fs::File::open(path)
        .ok()
        .and_then(|f| serde_json::from_reader(std::io::BufReader::new(f)).ok())
        .unwrap_or_default()
}
fn settings(home: &Path, claude: bool) -> ModelDiscovery {
    let mut out = ModelDiscovery::from_source(if claude {
        "Claude Code 配置及常用别名"
    } else {
        "Gemini CLI 配置及常用模型"
    });
    if claude {
        for file in [".claude/settings.json", ".claude.json"] {
            let v = cli_settings(&home.join(file));
            if let Some(Value::String(id)) = v.model {
                out.add(&id)
            }
            for id in v.env {
                out.add(&id)
            }
        }
        for name in ["sonnet", "opus", "haiku"] {
            out.add(name)
        }
    } else {
        let v = cli_settings(&home.join(".gemini/settings.json"))
            .model
            .unwrap_or_default();
        if let Some(id) = v["name"].as_str().or_else(|| v.as_str()) {
            out.add(id)
        }
        for name in ["gemini-2.5-pro", "gemini-2.5-flash"] {
            out.add(name)
        }
    }
    out.finish()
}
fn list_cli(c: &ApiProviderConfig, arg: &'static str) -> Result<ModelDiscovery> {
    use std::io::Seek;
    let mut file = tempfile::tempfile().map_err(|_| "无法创建临时文件")?;
    let mut child = command(c)?
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(file.try_clone().map_err(|_| "无法重定向 CLI 输出")?)
        .spawn()
        .map_err(|_| "无法启动 CLI")?;
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|_| "无法读取 CLI 状态")? {
            break status;
        }
        if start.elapsed() >= Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("CLI 识别超时".into());
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let mut text = String::new();
    file.rewind()
        .and_then(|_| file.take(4 * 1024 * 1024).read_to_string(&mut text))
        .map_err(|_| "无法读取 CLI 输出")?;
    if arg == "--help" {
        return Err(if text
            .split(|ch: char| ch.is_whitespace() || ",=[]".contains(ch))
            .any(|s| matches!(s, "--model" | "-m"))
        {
            "CLI 支持模型参数，请手动填写模型，必要时在额外参数中使用 -m {{model}}"
        } else {
            "未发现模型参数，请查看 CLI 帮助或留空"
        }
        .into());
    }
    if !status.success() {
        return Err("CLI 无法列出模型，请检查安装和服务状态".into());
    }
    let mut out = ModelDiscovery::from_source(if arg == "list" {
        "ollama list"
    } else {
        "opencode models"
    });
    for id in text
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|s| *s != "NAME")
    {
        out.add(id)
    }
    Ok(out.finish())
}
pub fn discover_models(c: &ApiProviderConfig) -> Result<ModelDiscovery> {
    discover_models_with_providers(c, &[])
}
pub fn discover_models_with_providers(
    c: &ApiProviderConfig,
    all: &[ApiProviderConfig],
) -> Result<ModelDiscovery> {
    match c.kind {
        ComfyUi => comfy_models(c, all),
        CustomCli | CodexCli => {
            let name = if c.kind == CodexCli {
                "codex".into()
            } else {
                tool(c)
            };
            match name.as_str() {
                "codex" => Ok(codex(&codex_home().ok_or("未找到 Codex 配置目录")?)),
                "claude" | "gemini" => Ok(settings(
                    &dirs::home_dir().ok_or("找不到用户目录")?,
                    name == "claude",
                )),
                "ollama" => list_cli(c, "list"),
                "opencode" => list_cli(c, "models"),
                _ => list_cli(c, "--help"),
            }
        }
        _ => catalog(c, false),
    }
}
pub(super) fn custom_args(c: &ApiProviderConfig) -> Vec<String> {
    let mut args: Vec<_> = c.extra_args.split_whitespace().map(str::to_owned).collect();
    if c.model.is_empty() {
        return args;
    }
    if c.extra_args.contains("{{model}}") {
        for arg in &mut args {
            *arg = arg.replace("{{model}}", &c.model)
        }
    } else if !args
        .iter()
        .any(|s| s == "-m" || s == "--model" || s.starts_with("--model="))
    {
        if tool(c) == "ollama" {
            if args.is_empty() {
                args.push("run".into())
            }
            if args == ["run"] {
                args.push(c.model.clone())
            }
        } else {
            args.extend(["--model".into(), c.model.clone()])
        }
    }
    args
}
pub(super) fn probe(c: &ApiProviderConfig) -> Result<String> {
    let count = match c.kind {
        ComfyUi | CustomCli | CodexCli => discover_models(c).ok().map_or(0, |d| d.models.len()),
        _ => {
            let d = catalog(c, true)?;
            if d.source.starts_with("Seedream") {
                return Ok(format!("模型列表不可用 · {}", d.source));
            }
            d.models.len()
        }
    };
    Ok(if count == 0 {
        "连接成功 · 暂未获取模型列表".into()
    } else {
        format!("连接成功 · 已识别 {count} 个模型")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_settings_only_offer_model_fields() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        for name in [".claude", ".gemini"] {
            fs::create_dir(home.join(name)).unwrap()
        }
        fs::write(home.join(".claude/settings.json"),r#"{"model":"first","env":{"ANTHROPIC_MODEL":"second","ANTHROPIC_DEFAULT_OPUS_MODEL":"third","ANTHROPIC_API_KEY":"private"}}"#).unwrap();
        fs::write(home.join(".claude.json"), r#"{"model":"fourth"}"#).unwrap();
        fs::write(
            home.join(".gemini/settings.json"),
            r#"{"model":{"name":"configured"}}"#,
        )
        .unwrap();
        let ids = |claude| {
            settings(home, claude)
                .models
                .into_iter()
                .map(|m| m.id)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ids(true),
            ["first", "second", "third", "fourth", "sonnet", "opus", "haiku"]
        );
        assert_eq!(
            ids(false),
            ["configured", "gemini-2.5-pro", "gemini-2.5-flash"]
        );
    }
    #[test]
    fn argument_compatibility() {
        let mut c = ApiProviderConfig::new(CustomCli);
        c.extra_args = "--name={{model}}".into();
        assert_eq!(custom_args(&c), ["--name={{model}}"]);
        c.model = "two words".into();
        assert_eq!(custom_args(&c), ["--name=two words"]);
        c.extra_args = "exec".into();
        assert_eq!(custom_args(&c), ["exec", "--model", "two words"]);
        for arg in ["--model=mine", "--model mine", "-m mine"] {
            c.extra_args = arg.into();
            assert_eq!(custom_args(&c).join(" "), arg)
        }
        c.cli_path = r"C:\Tools\OLLAMA.BAT".into();
        for arg in ["", "run"] {
            c.extra_args = arg.into();
            assert_eq!(custom_args(&c), ["run", "two words"])
        }
    }
    #[cfg(unix)]
    #[test]
    fn mock_tools() {
        use std::os::unix::fs::PermissionsExt;
        let temp = tempfile::tempdir().unwrap();
        let mut c = ApiProviderConfig::new(CustomCli);
        for (name, arg, output) in [
            ("ollama", "list", "NAME ID SIZE\nllama:8b hash 4GB"),
            ("opencode", "models", "vendor/model"),
            ("other", "--help", "usage: -m, --model MODEL"),
        ] {
            let path = temp.path().join(name);
            fs::write(
                &path,
                format!("#!/bin/sh\ntest \"$1\" = '{arg}' || exit 1\necho '{output}'\n"),
            )
            .unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            c.cli_path = path.to_string_lossy().into_owned();
            let result = discover_models(&c);
            if name == "other" {
                assert!(result.unwrap_err().contains("支持模型参数"))
            } else {
                let d = result.unwrap();
                assert_eq!(d.models.len(), 1);
                assert_eq!(
                    d.models[0].id,
                    if name == "ollama" {
                        "llama:8b"
                    } else {
                        "vendor/model"
                    }
                )
            }
        }
    }
}

#[test]
fn offline_comfy_models() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("ComfyUI");
    for file in [
        "models/checkpoints/sub/a.ckpt",
        "models/SEEDVR2/b.GGUF",
        "models/upscale_models/c.pth",
        "models/diffusion_models/d.safetensors",
        "disk/other/e.bin",
        "disk/other/c.pth",
        "disk/other/no.txt",
    ] {
        let file = root.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, []).unwrap();
    }
    fs::write(
        root.join("extra_model_paths.yaml"),
        "test:\n  base_path: disk\n  unet: |\n    other",
    )
    .unwrap();
    let mut c = ApiProviderConfig::new(ComfyUi);
    c.base_url = "http://127.0.0.1:1".into();
    let mut shared = c.clone();
    shared.id.clear();
    shared.base_url = "http://localhost:1".into();
    shared.comfy_dir = dir.path().display().to_string();
    assert_eq!(scan_models(&root), scan_models(dir.path()));
    let found = discover_models_with_providers(&c, &[shared]).unwrap();
    assert_eq!(found.source, "本地 ComfyUI 模型目录");
    assert_eq!(
        found
            .models
            .iter()
            .map(|m| m.id.as_str())
            .collect::<Vec<_>>(),
        ["b.GGUF", "c.pth", "d.safetensors", "e.bin", "sub/a.ckpt"]
    );
}

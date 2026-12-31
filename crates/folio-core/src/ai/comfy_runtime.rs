//! Only children spawned here are eligible for shutdown.
use super::*;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::{
    collections::{HashMap, VecDeque},
    process::Child,
    sync::{atomic::AtomicUsize, Arc, LazyLock, Mutex},
    thread,
};

fn endpoint(raw: &str) -> Result<reqwest::Url> {
    let mut url = reqwest::Url::parse(raw.trim()).map_err(|_| "ComfyUI 地址无效")?;
    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("请填写有效的 ComfyUI HTTP 地址".into());
    }
    // URL parsing strips explicit default ports (e.g. :80).
    let authority = raw
        .trim()
        .split_once("://")
        .map(|(_, s)| s.split('/').next().unwrap_or_default())
        .unwrap_or_default();
    let explicit = authority
        .rsplit_once(':')
        .is_some_and(|(_, p)| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if local(&url) && url.port().is_none() && !explicit {
        url.set_port(Some(8188)).map_err(|_| "端口无效")?;
    }
    Ok(url)
}
fn local(url: &reqwest::Url) -> bool {
    matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
}
fn key(raw: &str) -> Result<String> {
    let url = endpoint(raw)?;
    let addr = if local(&url) {
        format!(
            "{}://{}:{}{}",
            url.scheme(),
            url.host_str().unwrap(),
            url.port_or_known_default().unwrap(),
            url.path().trim_end_matches('/')
        )
    } else {
        url.as_str().trim_end_matches('/').to_owned()
    };
    Ok(addr)
}
pub(super) fn normalized_config(c: &ApiProviderConfig) -> Result<ApiProviderConfig> {
    let mut cfg = c.clone();
    cfg.base_url = key(&c.base_url)?;
    Ok(cfg)
}
// Directory sharing may use loopback aliases. Keep HTTP and process keys unchanged.
fn directory_key(raw: &str) -> Option<String> {
    let mut url = endpoint(raw).ok()?;
    if local(&url) {
        url.set_host(Some("localhost")).ok()?;
    }
    Some(url.as_str().trim_end_matches('/').to_owned())
}
pub fn shared_comfy_dir<'a>(
    c: &'a ApiProviderConfig,
    all: &'a [ApiProviderConfig],
) -> Option<&'a str> {
    if c.kind != ComfyUi {
        return None;
    }
    if !c.comfy_dir.trim().is_empty() {
        return Some(c.comfy_dir.trim());
    }
    let base = directory_key(&c.base_url)?;
    all.iter()
        .find(|p| {
            p.kind == ComfyUi
                && (p.id.is_empty() || p.id != c.id)
                && !p.comfy_dir.trim().is_empty()
                && directory_key(&p.base_url).as_ref() == Some(&base)
        })
        .map(|p| p.comfy_dir.trim())
}

#[derive(Debug)]
pub struct ComfyLaunch {
    pub script: PathBuf,
    pub comfy_root: PathBuf,
    pub python: PathBuf,
    pub args: Vec<String>,
}
fn interpreter(root: &Path, windows: bool) -> Result<(PathBuf, bool)> {
    let parent = root.parent().unwrap_or(root);
    if windows {
        let embedded = parent.join("python_embeded/python.exe");
        if embedded.is_file() {
            return Ok((embedded, true));
        }
    }
    let executable = if windows {
        "Scripts/python.exe"
    } else {
        "bin/python"
    };
    for base in [root, parent] {
        for name in [".venv", "venv"] {
            let python = base.join(name).join(executable);
            if python.is_file() {
                return Ok((python, false));
            }
        }
        if !windows {
            break;
        }
    }
    if !windows {
        let paths = env::var_os("PATH").unwrap_or_default();
        if let Some(path) = env::split_paths(&paths)
            .map(|p| p.join("python3"))
            .find(|p| p.is_absolute() && p.is_file())
        {
            return Ok((path, false));
        }
    }
    Err("未找到 ComfyUI 的 Python 环境（python_embeded 或 .venv）".into())
}
pub fn resolve_comfy_launch(comfy_dir: &str, base_url: &str) -> Result<ComfyLaunch> {
    let url = endpoint(base_url)?;
    if !local(&url) {
        return Err("仅允许为本机回环地址启动 ComfyUI".into());
    }
    let missing = "未在所选目录找到 ComfyUI 的 main.py";
    if comfy_dir.trim().is_empty() {
        return Err(missing.into());
    }
    let path = std::path::absolute(comfy_dir.trim()).map_err(|_| missing)?;
    let script = [
        path.clone(),
        path.join("main.py"),
        path.join("ComfyUI/main.py"),
    ]
    .into_iter()
    .find(|p| p.ends_with("main.py") && p.is_file())
    .ok_or(missing)?;
    let comfy_root = script.parent().ok_or(missing)?.to_owned();
    let (python, embedded) = interpreter(&comfy_root, cfg!(windows))?;
    let mut args = Vec::<String>::new();
    if embedded {
        args.push("-s".into())
    }
    let host = url.host_str().unwrap().trim_matches(['[', ']']);
    args.extend([
        "main.py".into(),
        "--listen".into(),
        host.into(),
        "--port".into(),
        url.port_or_known_default().unwrap().to_string(),
    ]);
    Ok(ComfyLaunch {
        script,
        comfy_root,
        python,
        args,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComfyRuntimeState {
    Idle,
    Starting,
    ManagedRunning,
}
use ComfyRuntimeState::*;
type Tail = Arc<Mutex<VecDeque<String>>>;
fn drain(mut pipe: impl Read + Send + 'static, tail: Tail) {
    thread::spawn(move || {
        let mut buf = [0; 4096];
        let mut line = Vec::new();
        loop {
            let n = pipe.read(&mut buf).unwrap_or(0);
            for &b in &buf[..n] {
                if b == b'\n' || b == b'\r' {
                    record(&tail, &line);
                    line.clear();
                } else if line.len() < 1024 {
                    line.push(b)
                }
            }
            if n == 0 {
                record(&tail, &line);
                break;
            }
        }
    });
}
fn record(tail: &Tail, line: &[u8]) {
    if !line.is_empty() {
        let mut lines = tail.lock().unwrap();
        if lines.len() == 6 {
            lines.pop_front();
        }
        let line = String::from_utf8_lossy(line);
        let lower = line.to_ascii_lowercase();
        if ![
            "authorization",
            "bearer ",
            "token=",
            "api_key",
            "password",
            "secret",
            "://",
        ]
        .iter()
        .any(|k| lower.contains(k))
        {
            lines.push_back(
                line.chars()
                    .filter(|ch| !ch.is_control())
                    .take(300)
                    .collect(),
            );
        }
    }
}
struct Process {
    child: Mutex<Child>,
    active_jobs: AtomicUsize,
    last_active: Mutex<Instant>,
    ready: AtomicBool,
    stopping: AtomicBool,
    tail: Tail,
}
impl Process {
    fn spawn(spec: ComfyLaunch) -> Result<Self> {
        let mut cmd = Command::new(spec.python);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        let mut child = cmd
            .args(spec.args)
            .current_dir(spec.comfy_root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("启动 ComfyUI 失败：{e}"))?;
        let tail = Tail::default();
        drain(child.stdout.take().unwrap(), tail.clone());
        drain(child.stderr.take().unwrap(), tail.clone());
        Ok(Self {
            child: Mutex::new(child),
            active_jobs: AtomicUsize::new(0),
            last_active: Mutex::new(Instant::now()),
            ready: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
            tail,
        })
    }
    fn exited(&self) -> Result<bool> {
        self.child
            .lock()
            .unwrap()
            .try_wait()
            .map(|s| s.is_some())
            .map_err(|e| format!("读取 ComfyUI 状态失败：{e}"))
    }
    fn terminate(&self) -> Result<()> {
        let mut child = self.child.lock().unwrap();
        if matches!(child.try_wait(), Ok(Some(_))) {
            return Ok(());
        }
        #[cfg(windows)]
        let _ = Command::new("taskkill")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .creation_flags(0x0800_0000)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if let Err(e) = child.kill() {
            if !matches!(child.try_wait(), Ok(Some(_))) {
                return Err(format!("停止 ComfyUI 失败：{e}"));
            }
        }
        child
            .wait()
            .map_err(|e| format!("回收 ComfyUI 失败：{e}"))?;
        Ok(())
    }
}
#[derive(Default)]
struct ComfyManager {
    processes: HashMap<String, Arc<Process>>,
    closing: bool,
}
static MANAGER: LazyLock<Mutex<ComfyManager>> = LazyLock::new(Default::default);
fn lookup(base: &str) -> Option<Arc<Process>> {
    MANAGER.lock().unwrap().processes.get(base).cloned()
}
// A task can reach a managed listener through a different loopback name.
// Protect it without redirecting stop/free requests to the alias.
fn ready_peer(base: &str) -> Option<Arc<Process>> {
    if !local(&endpoint(base).ok()?) {
        return None;
    }
    let target = directory_key(base)?;
    MANAGER
        .lock()
        .unwrap()
        .processes
        .iter()
        .find(|(addr, p)| {
            p.ready.load(Ordering::Acquire) && directory_key(addr).as_ref() == Some(&target)
        })
        .map(|(_, p)| p.clone())
}
fn remove(base: &str, p: &Arc<Process>) {
    let mut m = MANAGER.lock().unwrap();
    if m.processes.get(base).is_some_and(|q| Arc::ptr_eq(q, p)) {
        m.processes.remove(base);
    }
}
pub fn managed_comfy_state(base_url: &str) -> ComfyRuntimeState {
    let Ok(base) = key(base_url) else { return Idle };
    let Some(p) = lookup(&base) else { return Idle };
    if !p.stopping.load(Ordering::Acquire)
        && p.child
            .try_lock()
            .is_ok_and(|mut c| matches!(c.try_wait(), Ok(Some(_))))
    {
        remove(&base, &p);
        return Idle;
    }
    if p.ready.load(Ordering::Acquire) {
        ManagedRunning
    } else {
        Starting
    }
}
const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(600);

pub(super) struct ComfyLease(Arc<Process>);
impl Drop for ComfyLease {
    fn drop(&mut self) {
        let mut last = self.0.last_active.lock().unwrap();
        *last = Instant::now();
        self.0.active_jobs.fetch_sub(1, Ordering::AcqRel);
    }
}
// Serialize admission and idle shutdown, without holding a lock across HTTP.
fn acquire_lease(p: &Arc<Process>) -> Result<ComfyLease> {
    let _guard = p.last_active.lock().unwrap();
    if p.stopping.load(Ordering::Acquire) {
        return Err("ComfyUI 正在关闭，请稍后重试".into());
    }
    p.active_jobs.fetch_add(1, Ordering::AcqRel);
    Ok(ComfyLease(p.clone()))
}
fn reclaim_idle(base: &str, p: &Arc<Process>, timeout: Duration) -> Result<bool> {
    let last = p.last_active.lock().unwrap();
    if !p.ready.load(Ordering::Acquire)
        || p.active_jobs.load(Ordering::Acquire) != 0
        || last.elapsed() < timeout
        || !lookup(base).is_some_and(|q| Arc::ptr_eq(&q, p))
        || p.stopping.swap(true, Ordering::AcqRel)
    {
        return Ok(false);
    }
    drop(last);
    finish_stop(base, p, true)?;
    Ok(true)
}
fn watch_idle(base: String, p: &Arc<Process>) {
    let weak = Arc::downgrade(p);
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(10));
        let Some(p) = weak.upgrade() else { break };
        if matches!(reclaim_idle(&base, &p, DEFAULT_IDLE_TIMEOUT), Ok(true)) {
            break;
        }
    });
}
fn stop_process(base: &str, p: &Arc<Process>, release: bool) -> Result<()> {
    if p.stopping.swap(true, Ordering::AcqRel) {
        while p.stopping.load(Ordering::Acquire) && lookup(base).is_some_and(|q| Arc::ptr_eq(&q, p))
        {
            thread::sleep(Duration::from_millis(20))
        }
        return Ok(());
    }
    finish_stop(base, p, release)
}
fn finish_stop(base: &str, p: &Arc<Process>, release: bool) -> Result<()> {
    if release && p.ready.load(Ordering::Acquire) && matches!(p.exited(), Ok(false)) {
        if let Ok(http) = Client::builder()
            .user_agent(concat!("Folio/", env!("CARGO_PKG_VERSION")))
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(2))
            .build()
        {
            let _ = http.post(format!("{base}/interrupt")).send();
            if matches!(p.exited(), Ok(false)) {
                let _ = http
                    .post(format!("{base}/free"))
                    .json(&json!({"unload_models":true,"free_memory":true}))
                    .send();
            }
        }
    }
    if let Err(e) = p.terminate() {
        p.stopping.store(false, Ordering::Release);
        return Err(e);
    }
    remove(base, p);
    Ok(())
}
pub fn stop_managed_comfy(base_url: &str) -> Result<bool> {
    let base = key(base_url)?;
    let Some(p) = lookup(&base) else {
        return Ok(false);
    };
    stop_process(&base, &p, true)?;
    Ok(true)
}
pub fn stop_all_managed_comfy() {
    let list = MANAGER.lock().unwrap().processes.clone();
    for (base, p) in list {
        let _ = stop_process(&base, &p, true);
    }
}
pub fn shutdown_comfy_runtime() {
    MANAGER.lock().unwrap().closing = true;
    stop_all_managed_comfy()
}

pub(super) fn http_client(c: &ApiProviderConfig) -> Result<Client> {
    build_client(local(&endpoint(&c.base_url)?))
}
fn probe(http: &Client, c: &ApiProviderConfig, timeout: Duration) -> Result<bool> {
    match c
        .auth(http.get(c.url("system_stats")).timeout(timeout))
        .send()
    {
        Ok(r) if r.status() == reqwest::StatusCode::OK => Ok(true),
        Ok(r) => Err(format!("ComfyUI 服务返回 HTTP {}", r.status())),
        Err(_) => Ok(false),
    }
}
const PROBE: Duration = Duration::from_millis(1500);
pub(super) fn test_comfy(c: &ApiProviderConfig, all: &[ApiProviderConfig]) -> Result<String> {
    let c = normalized_config(c)?;
    if probe(&http_client(&c)?, &c, PROBE)? {
        return Ok(if managed_comfy_state(&c.base_url) == Idle {
            "已连接（外部运行中）"
        } else {
            "已连接（Folio 后台托管）"
        }
        .into());
    }
    if local(&endpoint(&c.base_url)?) && shared_comfy_dir(&c, all).is_some() {
        return Ok(if c.comfy_auto_start {
            "ComfyUI 未运行（已配置托管目录，生图或点启动将自动静默拉起）"
        } else {
            "ComfyUI 未运行（已关闭自启，请点后台启动）"
        }
        .into());
    }
    Err("无法连接 ComfyUI，请检查服务与接口地址".into())
}
pub fn start_managed_comfy(
    c: &ApiProviderConfig,
    all: &[ApiProviderConfig],
) -> Result<ComfyRuntimeState> {
    let mut c = normalized_config(c)?;
    if c.kind != ComfyUi || !local(&endpoint(&c.base_url)?) {
        return Err("仅允许为本机回环地址启动 ComfyUI".into());
    }
    c.comfy_auto_start = true;
    let _lease = ensure_comfy_running(&http_client(&c)?, &c, all, &AtomicBool::new(false), |_| {})?;
    Ok(managed_comfy_state(&c.base_url))
}
pub(super) fn ensure_comfy_running(
    http: &Client,
    c: &ApiProviderConfig,
    all: &[ApiProviderConfig],
    stop: &AtomicBool,
    stage: impl FnMut(Option<&'static str>),
) -> Result<Option<ComfyLease>> {
    check_stop(stop)?;
    let base = &c.base_url;
    let previous = lookup(base);
    let guarded = previous.clone().or_else(|| ready_peer(base));
    let lease = guarded.as_ref().map(acquire_lease).transpose()?;
    // Join a pending launch immediately so the shared job remains cancellable
    // even while Python is accepting TCP connections but not answering HTTP.
    if let Some(p) = &previous {
        if p.stopping.load(Ordering::Acquire) {
            return Err("已停止".into());
        }
        if !p.ready.load(Ordering::Acquire) {
            report_start(http, c, p, stop, stage)?;
            return Ok(lease);
        }
    }
    if probe(http, c, PROBE)? {
        check_stop(stop)?;
        if let Some(p) = lookup(base).or_else(|| ready_peer(base)) {
            if p.stopping.load(Ordering::Acquire) {
                return Err("已停止".into());
            }
            if !p.exited()? {
                if guarded.as_ref().is_some_and(|prev| Arc::ptr_eq(prev, &p)) {
                    return Ok(lease);
                }
                let current = acquire_lease(&p)?;
                p.ready.store(true, Ordering::Release);
                return Ok(Some(current));
            }
        }
        return Ok(None);
    }
    check_stop(stop)?;
    let current = managed_comfy_state(base);
    let spec = if current == Idle {
        if !c.comfy_auto_start || !local(&endpoint(base)?) {
            return Err("ComfyUI 未运行，请先启动服务".into());
        }
        let dir =
            shared_comfy_dir(c, all).ok_or("ComfyUI 未运行，请先启动服务或配置本机托管目录")?;
        Some(resolve_comfy_launch(dir, base)?)
    } else {
        None
    };
    let p = {
        let mut m = MANAGER.lock().unwrap();
        check_stop(stop)?;
        if m.closing {
            return Err("已停止".into());
        }
        match m.processes.get(base) {
            Some(p) => p.clone(),
            None => {
                let p = Arc::new(Process::spawn(spec.ok_or("已停止")?)?);
                m.processes.insert(base.clone(), p.clone());
                watch_idle(base.clone(), &p);
                p
            }
        }
    };
    let current = acquire_lease(&p)?;
    if p.ready.load(Ordering::Acquire) {
        if previous.is_none() && !p.stopping.load(Ordering::Acquire) {
            check_stop(stop)?;
            return Ok(Some(current));
        }
        return Err("ComfyUI 正在运行但未响应，请稍后重试".into());
    }
    report_start(http, c, &p, stop, stage)?;
    Ok(Some(current))
}
fn report_start(
    http: &Client,
    c: &ApiProviderConfig,
    p: &Arc<Process>,
    stop: &AtomicBool,
    mut stage: impl FnMut(Option<&'static str>),
) -> Result<()> {
    stage(Some("正在后台启动 ComfyUI…"));
    let result = wait_ready(http, c, p, stop);
    stage(None);
    result
}
fn wait_ready(
    http: &Client,
    c: &ApiProviderConfig,
    p: &Arc<Process>,
    stop: &AtomicBool,
) -> Result<()> {
    let base = &c.base_url;
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut next = Instant::now();
    loop {
        if p.stopping.load(Ordering::Acquire) {
            return Err("已停止".into());
        }
        if p.ready.load(Ordering::Acquire) {
            return check_stop(stop);
        }
        if stop.load(Ordering::Acquire) {
            stop_process(base, p, false)?;
            return Err("已停止".into());
        }
        if p.exited()? {
            remove(base, p);
            thread::sleep(Duration::from_millis(30));
            let tail = p
                .tail
                .lock()
                .unwrap()
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n");
            return Err(format!(
                "ComfyUI 启动时提前退出，请检查 Python 环境与依赖。\n{tail}"
            ));
        }
        if Instant::now() >= deadline {
            stop_process(base, p, false)?;
            return Err("ComfyUI 启动超时（90 秒）".into());
        }
        if Instant::now() >= next {
            next = Instant::now() + Duration::from_millis(300);
            match probe(http, c, Duration::from_millis(250)) {
                Ok(true)
                    if !stop.load(Ordering::Acquire)
                        && !p.stopping.load(Ordering::Acquire)
                        && !p.exited()? =>
                {
                    p.ready.store(true, Ordering::Release);
                    return Ok(());
                }
                Err(e) => {
                    stop_process(base, p, false)?;
                    return Err(e);
                }
                _ => continue,
            }
        }
        thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"").unwrap();
    }
    #[test]
    fn launch_forms_and_interpreter_order() {
        let tmp = tempfile::tempdir().unwrap();
        let parent = tmp.path().join("Qwen4-35b");
        let root = parent.join("ComfyUI");
        let script = root.join("main.py");
        let addr = "http://127.0.0.1";
        assert_eq!(
            resolve_comfy_launch(parent.to_str().unwrap(), addr).unwrap_err(),
            "未在所选目录找到 ComfyUI 的 main.py"
        );
        touch(&script);
        assert_eq!(
            interpreter(&root, true).unwrap_err(),
            "未找到 ComfyUI 的 Python 环境（python_embeded 或 .venv）"
        );
        let embedded = parent.join("python_embeded/python.exe");
        for path in [
            parent.join("venv/Scripts/python.exe"),
            parent.join(".venv/Scripts/python.exe"),
            root.join("venv/Scripts/python.exe"),
            root.join(".venv/Scripts/python.exe"),
            embedded.clone(),
        ] {
            touch(&path);
            assert_eq!(
                interpreter(&root, true).unwrap(),
                (path.clone(), path == embedded)
            );
        }
        for path in [root.join("venv/bin/python"), root.join(".venv/bin/python")] {
            touch(&path);
            assert_eq!(interpreter(&root, false).unwrap(), (path, false));
        }
        for path in [&parent, &root, &script] {
            let spec = resolve_comfy_launch(path.to_str().unwrap(), addr).unwrap();
            assert_eq!(spec.script, script);
            assert_eq!(spec.comfy_root, root);
            assert_eq!(
                spec.python,
                if cfg!(windows) {
                    embedded.clone()
                } else {
                    root.join(".venv/bin/python")
                }
            );
            let mut expected = vec!["main.py", "--listen", "127.0.0.1", "--port", "8188"];
            if cfg!(windows) {
                expected.insert(0, "-s")
            }
            assert_eq!(spec.args, expected);
            assert!(!spec.args.iter().any(|arg| arg == "--auto-launch"));
        }
        let v6 = resolve_comfy_launch(root.to_str().unwrap(), "http://[::1]:9191").unwrap();
        assert!(v6.args.iter().any(|arg| arg == "::1"));
        assert_eq!(v6.args.last().unwrap(), "9191");
        for addr in [
            "http://localhost.example.com",
            "http://192.168.0.1",
            "http://127.0.0.1@remote.test",
            "http://[::2]",
            "file:///tmp",
        ] {
            assert!(resolve_comfy_launch(root.to_str().unwrap(), addr).is_err());
        }
    }

    #[test]
    fn legacy_and_shared_directory() {
        let mut old: ApiProviderConfig =
            serde_json::from_str(r#"{"kind":"ComfyUi","base_url":"http://LOCALHOST/"}"#).unwrap();
        assert!(old.comfy_auto_start && old.comfy_dir.is_empty());
        let mut peer = ApiProviderConfig::new(ComfyUi);
        peer.base_url = "http://localhost:8188".into();
        peer.comfy_dir = " folder ".into();
        let mut other = peer.clone();
        other.base_url.push_str("/api");
        let mut chat = peer.clone();
        chat.kind = OpenAiChat;
        let all = [other, chat, peer];
        assert_eq!(shared_comfy_dir(&old, &all[..2]), None);
        assert_eq!(shared_comfy_dir(&old, &all), Some("folder"));
        old.comfy_dir = "mine".into();
        old.comfy_auto_start = false;
        let decoded: ApiProviderConfig = serde_json::from_value(json!(old)).unwrap();
        assert!(!decoded.comfy_auto_start);
        assert_eq!(shared_comfy_dir(&decoded, &all), Some("mine"));
    }

    // Run a child of the test binary instead of requiring Python or a GPU in CI.
    #[test]
    #[ignore]
    fn sleeping_child() {
        thread::sleep(Duration::from_secs(15))
    }

    fn sleeper() -> Arc<Process> {
        let exe = env::current_exe().unwrap();
        Arc::new(
            Process::spawn(ComfyLaunch {
                python: exe.clone(),
                script: exe.clone(),
                comfy_root: exe.parent().unwrap().to_owned(),
                args: vec![
                    "--ignored".into(),
                    "--exact".into(),
                    "ai::comfy_runtime::tests::sleeping_child".into(),
                ],
            })
            .unwrap(),
        )
    }

    #[test]
    fn unmanaged_process_survives_idle_check() {
        let p = sleeper();
        p.ready.store(true, Ordering::Release);
        assert!(!reclaim_idle("http://127.0.0.1:1", &p, Duration::ZERO).unwrap());
        assert!(!p.exited().unwrap());
        p.terminate().unwrap();
    }
    #[test]
    fn managed_lifecycle() {
        let (base, server) = crate::ai::integration::server(3, |i, raw, _| {
            match i {
                0 => assert!(raw.starts_with("GET /system_stats ")),
                1 => assert!(raw.starts_with("POST /interrupt ")),
                _ => {
                    assert!(raw.starts_with("POST /free "));
                    let body: Value =
                        serde_json::from_str(raw.split_once("\r\n\r\n").unwrap().1).unwrap();
                    assert_eq!(body, json!({"unload_models":true,"free_memory":true}));
                }
            }
            "{}".into()
        });
        let p = sleeper();
        MANAGER
            .lock()
            .unwrap()
            .processes
            .insert(base.clone(), p.clone());
        let mut c = ApiProviderConfig::new(ComfyUi);
        c.base_url = format!("{base}/");
        assert_eq!(managed_comfy_state(&base), Starting);
        assert_eq!(start_managed_comfy(&c, &[]).unwrap(), ManagedRunning);
        let alias = base.replace("127.0.0.1", "localhost");
        assert!(Arc::ptr_eq(&p, &ready_peer(&alias).unwrap()));
        let lease = acquire_lease(&p).unwrap();
        let second = acquire_lease(&p).unwrap();
        drop(second);
        assert!(!reclaim_idle(&base, &p, Duration::ZERO).unwrap());
        drop(lease);
        assert!(!reclaim_idle(&base, &p, DEFAULT_IDLE_TIMEOUT).unwrap());
        *p.last_active.lock().unwrap() = Instant::now() - DEFAULT_IDLE_TIMEOUT;
        assert!(reclaim_idle(&base, &p, DEFAULT_IDLE_TIMEOUT).unwrap());
        assert!(!stop_managed_comfy(&base).unwrap());
        assert!(p.exited().unwrap());
        assert_eq!(managed_comfy_state(&base), Idle);
        server.join().unwrap();
    }

    #[test]
    fn cancel_start_reaps_child() {
        let mut c = ApiProviderConfig::new(ComfyUi);
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        c.base_url = format!("http://{}", socket.local_addr().unwrap());
        let p = sleeper();
        MANAGER
            .lock()
            .unwrap()
            .processes
            .insert(c.base_url.clone(), p.clone());
        let stop = AtomicBool::new(false);
        let mut stages = vec![];
        let result = ensure_comfy_running(&http_client(&c).unwrap(), &c, &[], &stop, |stage| {
            stages.push(stage);
            if stage.is_some() {
                stop.store(true, Ordering::Release)
            }
        });
        assert_eq!(result.err().unwrap(), "已停止");
        assert_eq!(stages, vec![Some("正在后台启动 ComfyUI…"), None]);
        assert!(p.exited().unwrap());
        assert_eq!(managed_comfy_state(&c.base_url), Idle);
    }
}

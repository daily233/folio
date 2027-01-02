use super::*;
use folio_core::ai::{self, ApiProviderConfig as Config, ProviderKind::*};

#[derive(Default)]
struct Search {
    open: bool,
    filtering: bool,
    backfill: Option<String>,
    busy: bool,
    message: String,
    tools: Vec<String>,
    result: Option<ai::ModelDiscovery>,
    scroll: ScrollHandle,
}
impl Search {
    fn show_all(&mut self, open: bool) {
        self.open = open;
        self.filtering = false;
        self.scroll.set_offset(Point::default());
    }

    fn fill(&mut self, value: &str) {
        // InputState queues Change, so a flag scoped to set_value would clear too early.
        self.backfill = Some(value.to_owned());
        self.show_all(false);
    }

    fn changed(&mut self, value: &str) {
        if self.backfill.take().as_deref() == Some(value) {
            return;
        }
        if self.result.as_ref().is_some_and(|d| !d.models.is_empty()) {
            self.show_all(true);
            self.filtering = true;
        }
    }

    fn confirm(&mut self, value: &str) -> Option<String> {
        let filtering = self.filtering;
        self.show_all(false);
        let models = &self.result.as_ref()?.models;
        if !filtering || models.iter().any(|m| m.id == value.trim()) {
            return None;
        }
        filter_models(models, value).first().map(|m| m.id.clone())
    }
}

fn filter_models<'a>(
    models: &'a [ai::DiscoveredModel],
    query: &str,
) -> Vec<&'a ai::DiscoveredModel> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return models.iter().collect();
    }
    let words: Vec<_> = query.split_whitespace().collect();
    let mut ranks = [Vec::new(), Vec::new(), Vec::new()];
    for model in models {
        let id = model.id.to_lowercase();
        let label = model.label.to_lowercase();
        if !words.iter().all(|&w| id.contains(w) || label.contains(w)) {
            continue;
        }
        let rank = if id == query || label == query {
            0
        } else if [id.as_str(), label.as_str()].iter().any(|name| {
            name.starts_with(&query)
                || name
                    .rsplit('/')
                    .next()
                    .is_some_and(|short| short.starts_with(&query))
        }) {
            1
        } else {
            2
        };
        ranks[rank].push(model);
    }
    ranks.into_iter().flatten().collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Official(usize),
    Custom,
    Cli,
}

#[derive(Default)]
struct Editor {
    mode: Option<Mode>,
    advanced: bool,
    dropdown: bool,
}
impl Editor {
    fn open(&mut self, c: &Config) {
        let preset = ai::CATALOG.iter().position(|p| {
            p.options.iter().any(|(k, _)| *k == c.kind)
                && if !c.env_var.is_empty() {
                    c.env_var == p.env_var
                } else {
                    c.base_url.trim_end_matches('/') == p.base_url
                        || (c.official == Some(true) && c.kind == ComfyUi)
                }
        });
        self.mode = Some(if c.kind.cli() {
            Mode::Cli
        } else if c.official == Some(false) {
            Mode::Custom
        } else {
            preset.map(Mode::Official).unwrap_or(Mode::Custom)
        });
        self.advanced = c.kind == ComfyUi;
        self.dropdown = false;
    }
    fn close(&mut self) {
        *self = Self::default()
    }
}
const CUSTOM: &[(ai::ProviderKind, &str)] = &[
    (OpenAiImage, "OpenAI 生图"),
    (OpenAiChat, "OpenAI 对话"),
    (GeminiImage, "Gemini 生图"),
    (GeminiChat, "Gemini 对话"),
    (ComfyUi, "ComfyUI"),
];
const CLI: &[(ai::ProviderKind, &str)] = &[(CodexCli, "Codex CLI"), (CustomCli, "自定义 CLI")];
fn manual((kind, name): (ai::ProviderKind, &str)) -> Config {
    Config {
        official: Some(false),
        name: name.into(),

        model: String::new(),
        ..Config::new(kind)
    }
}

pub struct Panel {
    pub(crate) sliders: ui::Sliders,
    editor: Editor,
    catalog_scroll: ScrollHandle,
    saving: bool,
    search: Search,
    codex_cache: ai::ModelDiscovery,
    generation: u64,
    pub providers: Vec<Config>,
    upscalers: HashMap<String, ai::ComfyUpscaleKind>,
    pub running: HashMap<String, generation::Job>,
    draft: Config,
    fields: Vec<Entity<InputState>>,
    status: HashMap<String, (u32, String)>,
    runtime_pending: HashMap<String, bool>,
    writer: Sender<Vec<Config>>,
    ready: bool,
}
const LABELS: [&str; 10] = [
    "显示名称",
    "接口地址",
    "API 密钥",
    "模型",
    "系统提示词",
    "可执行文件",
    "额外参数",
    "推理强度",
    "工作流 JSON",
    "ComfyUI 目录",
];
fn values(c: &Config) -> [&str; 10] {
    [
        &c.name,
        &c.base_url,
        "",
        &c.model,
        &c.system_prompt,
        &c.cli_path,
        &c.extra_args,
        &c.reasoning_effort,
        &c.workflow_json,
        &c.comfy_dir,
    ]
}
fn upscalers(list: &[Config]) -> HashMap<String, ai::ComfyUpscaleKind> {
    list.iter()
        .filter_map(|c| Some((c.id.clone(), c.upscale_only()?)))
        .collect()
}
impl Panel {
    pub(crate) fn efforts(&self, c: &Config) -> Vec<String> {
        ai::available_efforts(c, &self.codex_cache)
    }
    pub(crate) fn upscale_kind(&self, c: &Config) -> Option<ai::ComfyUpscaleKind> {
        self.upscalers.get(&c.id).copied()
    }
    pub fn new(done: Sender<Completion>, w: &mut Window, cx: &mut Context<Studio>) -> Self {
        let (writer, rx) = std::sync::mpsc::channel::<Vec<Config>>();
        std::thread::spawn(move || {
            let cache = ai::discover_models(&Config::new(CodexCli)).unwrap_or_default();
            let _ = done.send(Box::new(move |s, cx| {
                s.ai.codex_cache = cache;
                cx.notify();
            }));
            let result = ai::load_providers().map(|list| (upscalers(&list), list));
            let _ = done.send(Box::new(move |s, _| match result {
                Ok((kinds, list)) => {
                    s.ai.upscalers = kinds;
                    s.ai.providers = list;
                    s.agent.reconcile_reasoning(&s.ai);
                    s.ai.ready = true
                }
                Err(e) => s.error(e),
            }));
            for list in rx {
                let result = ai::save_providers(&list).map(|_| upscalers(&list));
                let _ = done.send(Box::new(move |s, _| {
                    s.ai.saving = false;
                    match result {
                        Ok(kinds) => {
                            s.ai.upscalers = kinds;
                            s.ai.status.remove(&s.ai.draft.id);
                            s.ai.providers = list;
                            s.agent.reconcile_reasoning(&s.ai);
                            s.ai.close()
                        }
                        Err(e) => s.error(e),
                    }
                }));
            }
        });
        let fields: Vec<_> = (0..10)
            .map(|i| {
                cx.new(|cx| {
                    let field = InputState::new(w, cx).placeholder(match i {
                        2 => "编辑时留空保留原 Key",
                        5 => "Codex 留空自动探测",
                        9 => "可选父目录或 main.py，留空共享同地址目录",
                        8 => "API 或含 widgets_values_named 的网页 JSON，支持 {{prompt}}、{{model}}、{{scale}}、{{longer_size}}",
                        _ => "",
                    });
                    match i {
                        2 => field.masked(true),
                        4 | 8 => field.multi_line(true).rows(3),
                        _ => field,
                    }
                })
            })
            .collect();
        for i in [1, 2, 3, 5, 7] {
            cx.subscribe_in(&fields[i], w, move |s, input, e: &InputEvent, w, cx| {
                if i == 3 && s.ai.search.open && matches!(e, InputEvent::PressEnter { .. }) {
                    if let Some(id) = s.ai.search.confirm(&input.read(cx).value()) {
                        s.ai.set(3, id, w, cx);
                    }
                    cx.notify();
                }
                if matches!(e, InputEvent::Change) {
                    if i == 3 {
                        s.ai.search.changed(&input.read(cx).value());
                        if s.ai.search.open {
                            s.ai.editor.dropdown = false;
                        }
                    }
                    if matches!(i, 1 | 2 | 5) && !s.ai.search.busy && s.ai.search.result.is_some() {
                        s.ai.search = Default::default();
                    }
                    cx.notify()
                }
            })
            .detach();
        }
        Self {
            sliders: HashMap::new(),
            editor: Default::default(),
            catalog_scroll: Default::default(),
            saving: false,
            providers: vec![],
            upscalers: Default::default(),
            search: Default::default(),
            codex_cache: Default::default(),
            generation: 0,
            running: Default::default(),
            draft: Config::default(),
            fields,
            status: HashMap::new(),
            runtime_pending: HashMap::new(),
            writer,
            ready: false,
        }
    }
    pub fn dismiss_dropdown(&mut self) -> bool {
        let open = self.editor.dropdown || self.search.open;
        self.editor.dropdown = false;
        self.search.show_all(false);
        open
    }
    pub fn close(&mut self) {
        if self.saving {
            return;
        }
        self.editor.close();
        self.generation += 1;
        self.search = Default::default();
        self.draft = Default::default();
    }
    fn switch(&mut self, mut c: Config, w: &mut Window, cx: &mut Context<Studio>) {
        c.id = self.draft.id.clone();
        c.enabled = self.draft.enabled;
        self.edit(c, w, cx)
    }
    fn edit(&mut self, mut c: Config, w: &mut Window, cx: &mut Context<Studio>) {
        self.catalog_scroll = Default::default();
        self.editor.open(&c);
        if let Some(Mode::Official(i)) = self.editor.mode {
            c.env_var = ai::CATALOG[i].env_var.into();
            c.official = Some(true);
        }
        let hint = if !c.api_key.is_empty() {
            "留空保留原 Key".to_string()
        } else if !c.env_var.is_empty() {
            format!("留空使用环境变量 ({})", c.env_var)
        } else {
            "无需鉴权时可留空".into()
        };
        self.fields[2].update(cx, |f, cx| f.set_placeholder(hint, w, cx));
        for (f, v) in self.fields.iter().zip(values(&c)) {
            f.update(cx, |i, cx| i.set_value(v.to_owned(), w, cx))
        }
        self.generation += 1;
        self.search = Default::default();
        self.draft = c
    }
    fn persist(&mut self, list: Vec<Config>) {
        self.saving = self.writer.send(list).is_ok();
    }
}
fn draft(mut c: Config, get: impl Fn(usize) -> String) -> Config {
    c.name = get(0);
    c.base_url = get(1);
    c.model = get(3);
    c.system_prompt = get(4);
    c.cli_path = get(5);
    c.extra_args = get(6);
    c.reasoning_effort = get(7);
    c.workflow_json = get(8);
    c.comfy_dir = get(9);
    let key = get(2);
    if !key.is_empty() {
        c.api_key = key
    }
    c
}
fn validate(c: &Config) -> Result<(), &'static str> {
    if c.name.is_empty()
        || (!c.kind.cli() && c.base_url.is_empty())
        || (c.kind == CustomCli && c.cli_path.is_empty())
        || (!c.kind.cli() && c.kind != ComfyUi && c.model.is_empty())
    {
        return Err("请补全名称、地址、模型或 CLI 路径");
    }
    if !ai::valid_effort(&c.reasoning_effort) {
        return Err("请选择有效的思考等级");
    }
    Ok(())
}
impl Panel {
    fn read(&self, cx: &App) -> Config {
        draft(self.draft.clone(), |i| {
            self.fields[i].read(cx).value().trim().to_string()
        })
    }
    fn set(&mut self, i: usize, v: String, w: &mut Window, cx: &mut Context<Studio>) {
        if i == 3 {
            self.search.fill(&v);
        }
        self.fields[i].update(cx, |f, cx| f.set_value(v, w, cx));
        cx.notify()
    }
    fn begin(&mut self) -> u64 {
        self.generation += 1;
        self.search = Search {
            busy: true,
            ..Default::default()
        };
        self.generation
    }
}
impl Studio {
    fn choose_tool(&mut self, path: String, w: &mut Window, cx: &mut Context<Self>) {
        self.ai.set(5, path, w, cx);
        self.identify(w, cx)
    }
    fn find_tools(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let codex = self.ai.draft.kind == CodexCli;
        let generation = self.ai.begin();
        cx.spawn_in(w, async move |view, cx| {
            let tools = cx
                .background_executor()
                .spawn(async move {
                    let paths = if codex {
                        ai::detect_codex().into_iter().collect()
                    } else {
                        ai::detect_cli_tools()
                    };
                    paths
                        .into_iter()
                        .map(|p| p.to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                if generation != s.ai.generation {
                    return;
                }
                s.ai.search.busy = false;
                match tools.as_slice() {
                    [] => s.ai.search.message = "未检测到可用 CLI，请手动填写路径".into(),
                    [path] => s.choose_tool(path.clone(), w, cx),
                    _ => s.ai.search.tools = tools,
                }
                cx.notify()
            });
        })
        .detach()
    }
    fn identify(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.ai.search.busy {
            return;
        }
        let config = self.ai.read(cx);
        let providers = self.ai.providers.clone();
        let generation = self.ai.begin();
        cx.spawn_in(w, async move |view, cx| {
            let (c, result) = cx
                .background_executor()
                .spawn(async move {
                    let result = ai::discover_models_with_providers(&config, &providers);
                    (config, result)
                })
                .await;
            let _ = view.update_in(cx, |s, w, cx| {
                let p = &mut s.ai;
                if generation != p.generation {
                    return;
                }
                p.search.busy = false;
                cx.notify();
                let current = p.read(cx);
                if c.comfy_dir != current.comfy_dir
                    || c.cli_path != current.cli_path
                    || c.base_url != current.base_url
                    || c.api_key != current.api_key
                {
                    p.search.message = "接口信息已更改，请重新识别".into();
                    return;
                }
                match result {
                    Err(e) => p.search.message = e,
                    Ok(d) => {
                        let mut model = current.model;
                        if c.kind == CodexCli && !model.is_empty() {
                            let slug = ai::model_slug(&d.models, &model);
                            if slug != model {
                                model = slug;
                                p.set(3, model.clone(), w, cx)
                            }
                        }
                        if model.is_empty()
                            && let Some(first) = d.models.first()
                        {
                            model = first.id.clone();
                            p.set(3, model.clone(), w, cx)
                        }
                        if c.kind == CodexCli {
                            p.codex_cache.models = d.models.clone();
                            p.codex_cache.default_model = d.default_model.clone();
                        }
                        p.search.message = format!(
                            "{} · {} 个模型{}",
                            d.source,
                            d.models.len(),
                            if d.models.is_empty() {
                                "，请手动填写"
                            } else {
                                ""
                            }
                        );
                        p.search.show_all(!d.models.is_empty());
                        p.editor.dropdown = false;
                        p.search.result = Some(d)
                    }
                }
            });
        })
        .detach()
    }
    fn save_provider(&mut self, cx: &mut Context<Self>) {
        let p = &mut self.ai;
        let mut c = p.read(cx);
        normalize_effort(&mut c, &p.codex_cache);
        if let Err(e) = validate(&c) {
            self.error(e);
            return;
        }
        let mut list = p.providers.clone();
        if let Some(old) = list.iter_mut().find(|a| a.id == c.id) {
            *old = c
        } else {
            list.push(c)
        }
        p.persist(list)
    }
    fn pick_comfy(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let generation = self.ai.generation;
        cx.spawn_in(w, async move |view, cx| {
            let path = cx
                .background_executor()
                .spawn(async move { rfd::FileDialog::new().pick_folder() })
                .await;
            if let Some(path) = path {
                let _ = view.update_in(cx, |s, w, cx| {
                    if generation == s.ai.generation {
                        s.ai.set(9, path.to_string_lossy().into_owned(), w, cx);
                    }
                });
            }
        })
        .detach()
    }
    fn manage_comfy(&mut self, stop: bool, cx: &mut Context<Self>) {
        let cfg = self.ai.read(cx);
        let providers = self.ai.providers.clone();
        let base = cfg.base_url.clone();
        self.ai.status.remove(&cfg.id);
        self.ai.runtime_pending.insert(base.clone(), stop);
        cx.notify();
        let id = cfg.id.clone();
        self.background(
            move || {
                Ok(if stop {
                    ai::stop_managed_comfy(&cfg.base_url).map(|_| None)
                } else {
                    ai::start_managed_comfy(&cfg, &providers).map(Some)
                })
            },
            move |s, result, cx| {
                s.ai.runtime_pending.remove(&base);
                match result {
                    Ok(Some(ai::ComfyRuntimeState::Idle)) => {
                        s.ai.status
                            .insert(id, (0x86efac, "已连接（外部运行中）".into()));
                        s.error("已连接（外部运行中）");
                    }
                    Err(e) if e != "已停止" => s.error(e),
                    _ => {}
                }
                cx.notify()
            },
        )
    }
    fn probe_provider(&mut self, index: usize) {
        let c = self.ai.providers[index].clone();
        let providers = self.ai.providers.clone();
        if matches!(self.ai.status.get(&c.id), Some((0x7dd3fc, _))) {
            return;
        }
        let done = self.done.clone();
        self.ai
            .status
            .insert(c.id.clone(), (0x7dd3fc, "正在测试已保存的配置…".into()));
        std::thread::spawn(move || {
            let result = match ai::test_provider_with_providers(&c, &providers) {
                Ok(s) => (0x86efac, s),
                Err(e) => (0xfda4af, e),
            };
            let _ = done.send(Box::new(move |s, _| {
                if let Some(status) = s.ai.status.get_mut(&c.id) {
                    *status = result
                }
            }));
        });
    }
    pub fn ai_panel(&self, cx: &Context<Self>) -> Div {
        let p = &self.ai;
        let mut page = stack()
            .gap_2()
            .text_xs()
            .flex_shrink_0()
            .child(div().text_base().child("模型"))
            .child(ui::heading(
                "填入各提供商的 API 密钥或接入本机 CLI 即可使用其模型。",
            ));
        if !p.ready {
            return page.child("接口配置尚未加载，请检查本机配置文件");
        }
        if p.saving {
            return page.child("正在保存…");
        }
        for (i, c) in p.providers.iter().enumerate() {
            let active = p.editor.mode.is_some() && p.draft.id == c.id;
            let usage = if c.kind.cli() {
                "CLI"
            } else if c.kind.image() {
                "生图"
            } else {
                "对话"
            };
            let model = icons::friendly_model_name(c);
            let tip = icons::full_model(c);
            let status = p.status.get(&c.id);
            let dot = if !c.enabled {
                0x71717a
            } else if matches!(status, Some((0xfda4af, _))) {
                0xf87171
            } else {
                0x4ade80
            };
            let mut card = ui::inset()
                .p_3()
                .gap_1()
                .bg(rgb(0x1d1d22))
                .rounded_xl()
                .child(
                    bar()
                        .gap_3()
                        .id(SharedString::from(format!("config-{}", c.id)))
                        .tooltip(move |w, cx| {
                            gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx)
                        })
                        .child(div().size(px(7.)).rounded_full().bg(rgb(dot)))
                        .child(icons::brand(c))
                        .child(
                            stack()
                                .flex_1()
                                .min_w_0()
                                .gap_1()
                                .child(div().truncate().text_sm().child(c.name.clone()))
                                .child(
                                    div()
                                        .truncate()
                                        .text_color(rgb(0xa1a1aa))
                                        .child(format!("{usage} · {model}")),
                                ),
                        )
                        .child(button(
                            ("edit-api", i),
                            if active { "收起" } else { "编辑" },
                            cx,
                            move |s, w, cx| {
                                if active {
                                    s.ai.close()
                                } else {
                                    s.ai.edit(s.ai.providers[i].clone(), w, cx)
                                }
                            },
                        )),
                );
            if let Some((color, msg)) = status {
                card = card.child(div().truncate().text_color(rgb(*color)).child(msg.clone()))
            }
            if active {
                card = card.child(self.provider_form(Some(i), cx))
            }
            page = page.child(card)
        }
        if p.editor.mode.is_some() && !p.providers.iter().any(|c| c.id == p.draft.id) {
            page.child(ui::inset().child(self.provider_form(None, cx)))
        } else {
            page.child(
                button("add-provider", "+ 添加模型提供商", cx, |s, w, cx| {
                    s.ai.edit(ai::CATALOG[0].config(0), w, cx)
                })
                .border_1()
                .border_dashed()
                .border_color(rgb(0x50515b))
                .rounded_xl()
                .w_full()
                .h(px(42.))
                .justify_center(),
            )
        }
    }
    fn provider_form(&self, index: Option<usize>, cx: &Context<Self>) -> Div {
        let p = &self.ai;
        let mode = p.editor.mode.unwrap();
        let kind = p.draft.kind;
        let (segment, description) = match mode {
            Mode::Official(_) => (
                0,
                "从内置目录选择 OpenAI、Google、DeepSeek、Kimi 等提供商，填入 API 密钥即可使用。",
            ),
            Mode::Custom => (
                1,
                "接入兼容 OpenAI / Gemini 协议的第三方中转站，或自建 ComfyUI 服务。",
            ),
            Mode::Cli => (
                2,
                "接入本机已安装的 Codex、Claude、Gemini、Ollama 等 CLI，直接复用本机登录态，不触碰账号凭证。",
            ),
        };
        let mut tabs = bar().rounded_lg().bg(rgb(0x101014)).p_1();
        for (i, title) in ["官方提供商", "自定义 API", "本机 CLI"]
            .into_iter()
            .enumerate()
        {
            tabs = tabs.child(
                button(("segment", i), title, cx, move |s, w, cx| {
                    if segment != i {
                        s.ai.switch(
                            match i {
                                0 => ai::CATALOG[0].config(0),
                                1 => manual(CUSTOM[0]),
                                _ => manual(CLI[0]),
                            },
                            w,
                            cx,
                        )
                    }
                })
                .flex_1()
                .justify_center()
                .when(segment == i, |b| b.bg(rgb(0x343540))),
            )
        }
        let mut form = stack()
            .flex_shrink_0()
            .gap_3()
            .pt_2()
            .child(tabs)
            .child(ui::heading(description));
        let mut choices = bar().flex_wrap();
        if let Mode::Official(n) = mode {
            let preset = &ai::CATALOG[n];
            let opened = p.editor.dropdown;
            let mut picker = bar()
                .relative()
                .child(div().w(px(88.)).child("提供商"))
                .child(
                    button("provider-picker", preset.name, cx, move |s, _, _| {
                        s.ai.search.show_all(false);
                        s.ai.editor.dropdown = !opened
                    })
                    .flex_1()
                    .justify_between()
                    .bg(rgb(0x292a32))
                    .child("▾"),
                );
            if p.editor.dropdown {
                let mut menu = stack()
                    .id("directory")
                    .size_full()
                    .bg(rgb(0x111116))
                    .rounded_lg();
                for (j, item) in ai::CATALOG.iter().enumerate() {
                    menu = menu.child(
                        button(("preset", j), item.name, cx, move |s, w, cx| {
                            if j == n {
                                s.ai.editor.dropdown = false
                            } else {
                                s.ai.switch(item.config(0), w, cx)
                            }
                        })
                        .when(j == n, |b| b.bg(rgb(0x264b6b))),
                    )
                }
                picker = picker.child(ui::floating_list(
                    470.,
                    180.,
                    &p.catalog_scroll,
                    menu,
                    cx,
                    |s| s.ai.editor.dropdown = false,
                ))
            }
            form = form.child(picker);
            if preset.options.len() > 1 {
                choices = choices.child(div().w(px(88.)).child("用途"));
                for (j, &(k, _)) in preset.options.iter().enumerate() {
                    choices = choices.child(
                        button(
                            ("usage", j),
                            if k.image() { "生图" } else { "对话" },
                            cx,
                            move |s, w, cx| {
                                if k != kind {
                                    let mut next = s.ai.read(cx);
                                    next.kind = k;
                                    next.model = preset.options[j].1.into();
                                    let typed = s.ai.fields[2].read(cx).value().to_string();
                                    next.api_key = s.ai.draft.api_key.clone();
                                    s.ai.edit(next, w, cx);
                                    s.ai.set(2, typed, w, cx)
                                }
                            },
                        )
                        .rounded_full()
                        .when(k == kind, |b| b.bg(rgb(0x264b6b))),
                    )
                }
                form = form.child(choices)
            }
        } else {
            let options = if kind.cli() { CLI } else { CUSTOM };
            for (j, &(k, title)) in options.iter().enumerate() {
                choices = choices.child(
                    button(("protocol", j), title, cx, move |s, w, cx| {
                        if k != kind {
                            s.ai.switch(manual((k, title)), w, cx)
                        }
                    })
                    .rounded_full()
                    .when(k == kind, |b| b.bg(rgb(0x264b6b))),
                )
            }
            form = form.child(choices)
        }
        let fields: &[usize] = match mode {
            Mode::Official(_) if kind == ComfyUi => &[1, 3],
            Mode::Official(_) => &[1, 2, 3],
            Mode::Custom if kind == ComfyUi => &[0, 1, 3],
            Mode::Custom => &[0, 1, 2, 3],
            Mode::Cli if kind == CodexCli => &[5, 3],
            Mode::Cli => &[5, 3, 6],
        };
        if kind.cli() {
            form = form.child(button(
                "detect",
                if kind == CodexCli {
                    "自动检测本机 Codex"
                } else {
                    "自动检测本机 CLI"
                },
                cx,
                |s, w, cx| s.find_tools(w, cx),
            ));
            for (j, path) in p.search.tools.iter().cloned().enumerate() {
                form = form.child(
                    button(("tool", j), path.clone(), cx, move |s, w, cx| {
                        s.choose_tool(path.clone(), w, cx)
                    })
                    .truncate(),
                )
            }
        }

        let model_input = board::Region::default();
        let field = |i: usize| {
            bar().child(div().w(px(88.)).child(LABELS[i])).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(i == 3, |b| {
                        b.relative().child(board::measure(model_input.clone()))
                    })
                    .child(Input::new(&p.fields[i])),
            )
        };
        for &i in fields {
            let mut row = field(i);
            if i == 3 {
                row = row.child(button(
                    "discover-models",
                    if p.search.busy {
                        "识别中…"
                    } else {
                        "识别模型"
                    },
                    cx,
                    |s, w, cx| s.identify(w, cx),
                ))
            }
            if i == 3
                && let Some(d) = &p.search.result
                && !d.models.is_empty()
            {
                let toggle = board::Region::default();
                let opened = p.search.open;
                let selected = p.fields[3].read(cx).value();
                let matches = opened.then(|| {
                    filter_models(
                        &d.models,
                        if p.search.filtering {
                            selected.as_ref()
                        } else {
                            ""
                        },
                    )
                });
                let count = if let Some(items) = &matches
                    && p.search.filtering
                {
                    format!("匹配 {} / {} ▾", items.len(), d.models.len())
                } else {
                    format!("已识别 {} 个 ▾", d.models.len())
                };
                row = row.relative().child(
                    button("model-count", count, cx, move |s, _, _| {
                        s.ai.editor.dropdown = false;
                        s.ai.search.show_all(!opened)
                    })
                    .relative()
                    .child(board::measure(toggle.clone()))
                    .bg(rgb(0x292a32)),
                );
                if let Some(items) = matches {
                    let mut list = stack().id("model-list").size_full().bg(rgb(0x18181d));
                    if items.is_empty() {
                        list = list.child(
                            bar()
                                .h(px(38.))
                                .px_2()
                                .text_sm()
                                .text_color(rgb(0x999aa6))
                                .child("无匹配项，可直接保存使用当前自定义模型名"),
                        );
                    }
                    for (j, m) in items.iter().enumerate() {
                        let id = m.id.clone();
                        let title = if m.label == id {
                            id.clone()
                        } else {
                            format!("{} · {}", id, m.label)
                        };
                        list = list.child(
                            button(("model", j), "", cx, move |s, w, cx| {
                                s.ai.set(3, id.clone(), w, cx)
                            })
                            .child(div().truncate().child(title))
                            .when(selected.trim() == m.id, |b| b.bg(rgb(0x264b6b))),
                        )
                    }

                    row = row.child(ui::floating_list_except(
                        470.,
                        if items.is_empty() {
                            38.
                        } else {
                            30. * items.len().min(6) as f32
                        },
                        &p.search.scroll,
                        list,
                        cx,
                        [model_input.clone(), toggle],
                        |s| s.ai.search.show_all(false),
                    ))
                }
            }
            form = form.child(row);

            if i == 2
                && p.draft.api_key.is_empty()
                && p.fields[2].read(cx).value().trim().is_empty()
                && !p.draft.env_var.is_empty()
            {
                let var = &p.draft.env_var;
                let (color, msg) = if p.draft.has_env_key() {
                    (
                        0x86efac,
                        format!("已检测到环境变量 {var}，留空即可直接使用"),
                    )
                } else {
                    (
                        0xfbbf24,
                        format!("未检测到环境变量。请填写 API 密钥，或设置环境变量 {var}。"),
                    )
                };
                form = form.child(div().text_color(rgb(color)).child(msg))
            }
            if i == 2
                && let Mode::Official(n) = mode
                && p.fields[1].read(cx).value().trim().trim_end_matches('/')
                    != ai::CATALOG[n].base_url
            {
                form = form.child(
                    div()
                        .text_color(rgb(0xfbbf24))
                        .child("已修改官方地址，密钥将发送到自定义服务。请确认地址可信。"),
                );
            }
            if i != 3 {
                continue;
            }
            if !p.search.message.is_empty() {
                form = form.child(
                    div()
                        .text_color(rgb(0xaac7df))
                        .child(p.search.message.clone()),
                )
            }
            let model = Config {
                kind,
                model: p.fields[3].read(cx).value().trim().into(),
                base_url: p.fields[1].read(cx).value().trim().into(),
                ..Default::default()
            };
            let levels = p.efforts(&model);
            if !levels.is_empty() {
                form = form.child(ui::reasoning_slider(
                    "provider",
                    &self.ai.sliders,
                    levels,
                    p.fields[7].read(cx).value().trim(),
                    cx,
                    |s, v, w, cx| s.ai.set(7, v, w, cx),
                ));
            } else if kind == OpenAiChat
                && model
                    .model
                    .to_ascii_lowercase()
                    .contains("deepseek-reasoner")
            {
                form = form.child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x9ca3af))
                        .child("内置深度思考"),
                );
            }
        }
        if kind == ComfyUi {
            use ai::ComfyRuntimeState::*;
            let url = p.fields[1].read(cx).value();
            let pending = p.runtime_pending.get(url.trim());
            let state = ai::managed_comfy_state(url.trim());
            let (label, color) = match (pending, state) {
                (Some(true), _) => ("正在释放显存…", 0x7dd3fc),
                (Some(false), _) | (_, Starting) => ("正在后台启动 ComfyUI…", 0x7dd3fc),
                (_, ManagedRunning) => ("后台托管运行中", 0x86efac),
                (_, Idle) => ("未托管", 0x9ca3af),
            };
            let mut status = bar().child(div().flex_1().text_color(rgb(color)).child(label));
            if pending.is_none() || (pending == Some(&false) && state == Starting) {
                let stop = state != Idle;
                status = status.child(button(
                    "manage-comfy",
                    match state {
                        Idle => "后台启动",
                        Starting => "取消启动",
                        ManagedRunning => "停止释放显存",
                    },
                    cx,
                    move |s, _, cx| s.manage_comfy(stop, cx),
                ));
            }
            form = form.child(
                ui::inset()
                    .gap_2()
                    .child("本机托管启动（可选）")
                    .child(
                        field(9).child(button("pick-comfy", "选择目录", cx, |s, w, cx| {
                            s.pick_comfy(w, cx)
                        })),
                    )
                    .child(ui::toggle(
                        "auto-comfy",
                        "按需静默自启",
                        "出图时后台启动，无黑框、不弹网页。退出 Folio 自动关闭并释放显存。",
                        p.draft.comfy_auto_start,
                        cx,
                        |s, _, _| s.ai.draft.comfy_auto_start ^= true,
                    ))
                    .child(status)
                    .when(state == ManagedRunning, |d| {
                        d.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(rgb(0x9ca6ba))
                                .child("空闲 10 分钟自动释放显存并关闭"),
                        )
                    }),
            );
        }
        let mut advanced = match mode {
            Mode::Official(_) => vec![0],
            Mode::Custom => vec![],
            Mode::Cli => vec![0],
        };
        if !kind.image() {
            advanced.push(4)
        } else if kind == ComfyUi {
            advanced.push(8)
        }
        if !advanced.is_empty() {
            form = form.child(button(
                "advanced",
                if p.editor.advanced {
                    "⌄ 自定义设置"
                } else {
                    "› 自定义设置"
                },
                cx,
                |s, _, _| s.ai.editor.advanced ^= true,
            ));
            if p.editor.advanced {
                for i in advanced {
                    form = form.child(field(i))
                }
            }
        }
        let mut actions = bar();
        if let Some(i) = index {
            actions = actions
                .child(button("probe", "测试", cx, move |s, _, _| {
                    s.probe_provider(i)
                }))
                .child(button(
                    "enable",
                    if p.draft.enabled {
                        "已启用"
                    } else {
                        "已停用"
                    },
                    cx,
                    |s, _, _| s.ai.draft.enabled ^= true,
                ))
                .child(
                    button("delete-api", "删除", cx, move |s, _, _| {
                        let mut list = s.ai.providers.clone();
                        list.remove(i);
                        s.ai.persist(list)
                    })
                    .text_color(rgb(0xfda4af)),
                );
        }
        form.child(
            actions
                .child(div().flex_1())
                .child(
                    button("cancel-api", "取消", cx, |s, _, _| s.ai.close())
                        .border_1()
                        .border_color(rgb(0x484852)),
                )
                .child(
                    button("save-api", "保存", cx, |s, _, cx| s.save_provider(cx))
                        .bg(rgb(0xf4f4f5))
                        .text_color(rgb(0x18181d))
                        .px_4()
                        .hover(|b| b.bg(rgb(0xd4e5ff)).text_color(rgb(0x18181d))),
                ),
        )
    }
}
#[core::prelude::v1::test]
fn collapsed_editor_and_mode_recovery() {
    let mut editor = Editor::default();
    assert_eq!(editor.mode, None);
    for (i, p) in ai::CATALOG.iter().enumerate() {
        for j in 0..p.options.len() {
            let mut c = p.config(j);
            c.base_url = "https://relay.example".into();
            editor.open(&c);
            assert_eq!(editor.mode, Some(Mode::Official(i)));
            assert_eq!(editor.advanced, c.kind == ComfyUi);
            c.official = Some(false);
            c.base_url = p.base_url.into();
            editor.open(&c);
            assert_eq!(editor.mode, Some(Mode::Custom));
            c.official = None;
            c.env_var.clear();
            editor.open(&c);
            assert_eq!(editor.mode, Some(Mode::Official(i)));
        }
    }
    for &opt in CUSTOM {
        assert_eq!(manual(opt).base_url, Config::new(opt.0).base_url);
    }
    for &option in CLI {
        editor.open(&manual(option));
        assert_eq!(editor.mode, Some(Mode::Cli))
    }
    editor.dropdown = true;
    editor.close();
    assert!(editor.mode.is_none() && !editor.dropdown && !editor.advanced)
}
#[core::prelude::v1::test]
fn inherited_secret_and_model_requirements() {
    for kind in [
        OpenAiImage,
        OpenAiChat,
        GeminiImage,
        GeminiChat,
        ComfyUi,
        CodexCli,
        CustomCli,
    ] {
        let mut c = Config::new(kind);
        c.api_key = "original".into();
        c.cli_path = "tool".into();
        let mut edited = draft(c.clone(), |i| values(&c)[i].into());
        assert_eq!(edited.api_key, "original");
        assert_eq!(
            draft(c.clone(), |i| if i == 2 {
                "new".into()
            } else {
                values(&c)[i].into()
            })
            .api_key,
            "new"
        );
        edited.model.clear();
        assert_eq!(
            validate(&edited).is_ok(),
            matches!(kind, ComfyUi | CodexCli | CustomCli)
        );
        if kind == CodexCli {
            edited.reasoning_effort = "xhigh".into();
            assert!(validate(&edited).is_ok());
            edited.reasoning_effort = "high;".into();
            assert!(validate(&edited).is_err())
        }
    }
}

fn normalize_effort(c: &mut Config, cache: &ai::ModelDiscovery) {
    if !ai::available_efforts(c, cache).contains(&c.reasoning_effort) {
        c.reasoning_effort.clear();
    }
}
#[core::prelude::v1::test]
fn detected_reasoning_controls() {
    let cache = ai::ModelDiscovery {
        models: vec![ai::DiscoveredModel {
            id: "local".into(),
            reasoning_efforts: vec!["none".into(), "high".into(), "high".into()],
            ..Default::default()
        }],
        default_model: Some("local".into()),
        ..Default::default()
    };
    let mut c = Config {
        kind: CodexCli,
        ..Default::default()
    };
    assert_eq!(ai::available_efforts(&c, &cache), ["", "none", "high"]);
    c.reasoning_effort = "medium".into();
    normalize_effort(&mut c, &cache);
    assert!(c.reasoning_effort.is_empty());
    c.reasoning_effort = "high".into();
    normalize_effort(&mut c, &cache);
    assert_eq!(c.reasoning_effort, "high");
    c.kind = OpenAiChat;
    c.model = "deepseek-reasoner".into();
    normalize_effort(&mut c, &cache);
    assert!(c.reasoning_effort.is_empty());
}

#[cfg(test)]
mod model_search_tests {
    use super::{Search, ai, filter_models};

    fn models() -> Vec<ai::DiscoveredModel> {
        [
            ("google/gemini-2.5-flash", "Fast"),
            ("gemini-3-flash", "Flash"),
            ("vendor/qwen", "Version 2.5"),
            ("a-gpt", "Other"),
            ("openai/gpt-5", "New"),
            ("gpt-lite", "Small"),
            ("gpt", "Base"),
            ("alias", "GPT"),
        ]
        .into_iter()
        .map(|(id, label)| ai::DiscoveredModel {
            id: id.into(),
            label: label.into(),
            ..Default::default()
        })
        .collect()
    }

    fn ids(query: &str) -> Vec<String> {
        filter_models(&models(), query)
            .into_iter()
            .map(|m| m.id.clone())
            .collect()
    }

    #[test]
    fn empty_and_missing() {
        assert_eq!(
            ids("  "),
            models().into_iter().map(|m| m.id).collect::<Vec<_>>()
        );
        assert!(ids("gemini missing").is_empty());
    }

    #[test]
    fn keywords_across_id_and_label() {
        assert_eq!(
            ids(" Gemini   FLASH "),
            ["google/gemini-2.5-flash", "gemini-3-flash"]
        );
        assert_eq!(ids("qwen 2.5"), ["vendor/qwen"]);
        assert_eq!(ids("gpt 5"), ["openai/gpt-5"]);
        assert_eq!(ids("fast"), ["google/gemini-2.5-flash"]);
    }

    #[test]
    fn stable_relevance() {
        assert_eq!(
            ids("GpT"),
            ["gpt", "alias", "openai/gpt-5", "gpt-lite", "a-gpt"]
        );
    }

    fn search() -> Search {
        Search {
            result: Some(ai::ModelDiscovery {
                models: models(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn backfill_and_browse() {
        let mut s = search();
        s.fill("gpt");
        s.show_all(true);
        s.changed("gpt");
        assert!(s.open && !s.filtering);
        s.changed("gp");
        assert!(s.open && s.filtering);
        s.fill("gpt-lite");
        s.changed("gpt-lite");
        assert!(!s.open && !s.filtering);
        s.show_all(true);
        assert!(s.open && !s.filtering);
        s.changed("");
        assert!(s.open && s.filtering);
        assert_eq!(ids("").len(), models().len());
    }

    #[test]
    fn enter_respects_exact_and_custom_ids() {
        let mut s = search();
        for (text, expected) in [
            ("gpt 5", Some("openai/gpt-5")),
            ("gpt", None),
            ("custom", None),
        ] {
            s.changed(text);
            assert_eq!(s.confirm(text).as_deref(), expected);
            assert!(!s.open && !s.filtering);
        }
    }
}

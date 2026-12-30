use super::*;
use folio_core::ai::{self, ApiProviderConfig as Config, ProviderKind::*};

#[derive(Default)]
struct Search {
    busy: bool,
    message: String,
    tools: Vec<String>,
    result: Option<ai::ModelDiscovery>,
    scroll: ScrollHandle,
}
pub struct Panel {
    search: Search,
    generation: u64,
    pub providers: Vec<Config>,
    pub running: HashMap<String, String>,
    draft: Config,
    fields: Vec<Entity<InputState>>,
    status: HashMap<String, (u32, String)>,
    writer: Sender<Vec<Config>>,
    ready: bool,
}
const LABELS: [&str; 9] = [
    "显示名称",
    "接口地址",
    "API Key",
    "模型",
    "系统提示词",
    "可执行文件",
    "额外参数",
    "推理强度",
    "工作流 JSON",
];
fn values(c: &Config) -> [&str; 9] {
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
    ]
}
impl Panel {
    pub fn new(done: Sender<Completion>, w: &mut Window, cx: &mut Context<Studio>) -> Self {
        let (writer, rx) = std::sync::mpsc::channel::<Vec<Config>>();
        std::thread::spawn(move || {
            let result = ai::load_providers();
            let _ = done.send(Box::new(move |s, _| match result {
                Ok(list) => {
                    s.ai.providers = list;
                    s.ai.ready = true
                }
                Err(e) => s.error(e),
            }));
            for list in rx {
                if let Err(e) = ai::save_providers(&list) {
                    let _ = done.send(Box::new(move |s, _| s.error(e)));
                }
            }
        });
        let fields: Vec<_> = (0..9)
            .map(|i| {
                cx.new(|cx| {
                    let field = InputState::new(w, cx).placeholder(match i {
                        2 => "编辑时留空保留原 Key",
                        5 => "Codex 留空自动探测",
                        7 => "minimal / none / low / medium / high / xhigh / max / ultra",
                        8 => "API 格式，支持 {{prompt}} 与 {{model}}",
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
            cx.subscribe(&fields[i], move |s, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    if matches!(i, 1 | 2 | 5) && !s.ai.search.busy && s.ai.search.result.is_some() {
                        s.ai.search = Default::default();
                    }
                    cx.notify()
                }
            })
            .detach();
        }
        let mut this = Self {
            providers: vec![],
            search: Default::default(),
            generation: 0,
            running: Default::default(),
            draft: Config::default(),
            fields,
            status: HashMap::new(),
            writer,
            ready: false,
        };
        this.edit(Config::new(OpenAiImage), w, cx);
        this
    }
    fn edit(&mut self, c: Config, w: &mut Window, cx: &mut Context<Studio>) {
        for (f, v) in self.fields.iter().zip(values(&c)) {
            f.update(cx, |i, cx| i.set_value(v.to_owned(), w, cx))
        }
        self.generation += 1;
        self.search = Default::default();
        self.draft = c
    }
    fn persist(&mut self) {
        let _ = self.writer.send(self.providers.clone());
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
        return Err("请填写有效的 Codex 推理强度");
    }
    Ok(())
}
impl Panel {
    fn read(&self, cx: &App) -> Config {
        draft(self.draft.clone(), |i| {
            self.fields[i].read(cx).value().trim().to_string()
        })
    }
    fn set(&self, i: usize, v: String, w: &mut Window, cx: &mut Context<Studio>) {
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
        let generation = self.ai.begin();
        cx.spawn_in(w, async move |view, cx| {
            let (c, result) = cx
                .background_executor()
                .spawn(async move {
                    let result = ai::discover_models(&config);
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
                if c.cli_path != current.cli_path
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
                        if model.is_empty()
                            && let Some(first) = d.models.first()
                        {
                            model = first.id.clone();
                            p.set(3, model.clone(), w, cx)
                        }
                        if c.kind == CodexCli
                            && current.reasoning_effort.is_empty()
                            && let Some(level) = d.default_reasoning_effort.clone().or_else(|| {
                                d.models
                                    .iter()
                                    .find(|m| m.id == model)?
                                    .default_reasoning_level
                                    .clone()
                            })
                        {
                            p.set(7, level, w, cx)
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
                        p.search.result = Some(d)
                    }
                }
            });
        })
        .detach()
    }
    fn save_provider(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.ai;
        let mut c = p.read(cx);
        if let Err(e) = validate(&c) {
            self.error(e);
            return;
        }
        let kind = c.kind;
        p.status.remove(&c.id);
        if let Some(old) = p.providers.iter_mut().find(|a| a.id == c.id) {
            c.enabled = old.enabled;
            *old = c
        } else {
            p.providers.push(c)
        }
        p.persist();
        p.edit(Config::new(kind), w, cx)
    }
    fn probe_provider(&mut self, index: usize) {
        let c = self.ai.providers[index].clone();
        let done = self.done.clone();
        self.ai
            .status
            .insert(c.id.clone(), (0x7dd3fc, "正在测试…".into()));
        std::thread::spawn(move || {
            let result = match ai::test_provider(&c) {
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
        if !p.ready {
            return stack().child("接口配置尚未加载，请检查本机配置文件");
        }
        let mut page = stack().gap_2().text_xs().flex_shrink_0();
        for (i, c) in p.providers.iter().enumerate() {
            let badge = match c.kind {
                ComfyUi => "ComfyUI",
                CodexCli | CustomCli => "CLI",
                OpenAiImage | GeminiImage => "生图",
                _ => "Agent",
            };
            let detail = if c.kind.cli() {
                &c.cli_path
            } else if c.kind == ComfyUi {
                &c.base_url
            } else {
                &c.model
            };
            let mut card = ui::inset()
                .child(
                    bar()
                        .child(div().text_color(rgb(0x7dd3fc)).child(badge))
                        .child(div().flex_1().truncate().child(c.name.clone()))
                        .child(button(
                            ("enabled", i),
                            if c.enabled { "已启用" } else { "已停用" },
                            cx,
                            move |s, _, _| {
                                s.ai.providers[i].enabled ^= true;
                                s.ai.persist()
                            },
                        ))
                        .child(button(("probe", i), "测试", cx, move |s, _, _| {
                            s.probe_provider(i)
                        }))
                        .child(button(("edit-api", i), "编辑", cx, move |s, w, cx| {
                            s.ai.edit(s.ai.providers[i].clone(), w, cx)
                        }))
                        .child(button(("delete-api", i), "删除", cx, move |s, w, cx| {
                            let old = s.ai.providers.remove(i);
                            s.ai.status.remove(&old.id);
                            if old.id == s.ai.draft.id {
                                s.ai.edit(Config::new(old.kind), w, cx)
                            }
                            s.ai.persist()
                        })),
                )
                .child(div().truncate().text_color(rgb(0xa1a1aa)).child(format!(
                    "{:?} · {}  {}",
                    c.kind,
                    detail,
                    ai::mask_secret(&c.api_key)
                )));
            if let Some((color, msg)) = p.status.get(&c.id) {
                card = card.child(div().text_color(rgb(*color)).child(msg.clone()))
            }
            page = page.child(card)
        }
        let kind = p.draft.kind;
        let mut types = bar().flex_wrap();
        for (i, (k, title)) in [
            (OpenAiImage, "OpenAI 生图"),
            (GeminiImage, "Gemini 生图"),
            (ComfyUi, "ComfyUI"),
            (OpenAiChat, "OpenAI 对话"),
            (GeminiChat, "Gemini 对话"),
            (CodexCli, "Codex CLI"),
            (CustomCli, "自定义 CLI"),
        ]
        .into_iter()
        .enumerate()
        {
            types = types.child(
                button(("api-type", i), title, cx, move |s, w, cx| {
                    s.ai.edit(Config::new(k), w, cx)
                })
                .when(k == kind, |d| d.bg(rgb(0x264b6b))),
            )
        }
        let editing = p.providers.iter().any(|c| c.id == p.draft.id);
        let mut form = ui::inset()
            .child(ui::heading(if editing {
                "编辑接口"
            } else {
                "新增接口"
            }))
            .child(types);
        let fields: &[usize] = match kind {
            OpenAiImage | GeminiImage => &[0, 1, 2, 3],
            OpenAiChat | GeminiChat => &[0, 1, 2, 3, 4],
            CodexCli => &[0, 5, 3, 7, 4],
            CustomCli => &[0, 5, 3, 6, 4],
            ComfyUi => &[0, 1, 3, 8],
        };
        for &i in fields {
            let mut row = bar()
                .child(div().w(px(88.)).child(LABELS[i]))
                .child(div().flex_1().min_w_0().child(Input::new(&p.fields[i])));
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
            form = form.child(row);
            if i == 5 {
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
            if let Some(d) = &p.search.result
                && !d.models.is_empty()
            {
                let selected = p.fields[3].read(cx).value();
                let mut list = stack()
                    .id("model-list")
                    .size_full()
                    .bg(rgb(0x18181d))
                    .pr_3();
                for (j, m) in d.models.iter().enumerate() {
                    let id = m.id.clone();
                    let title = if m.label == id {
                        id.clone()
                    } else {
                        format!("{} · {}", m.label, id)
                    };
                    list = list.child(
                        button(("model", j), "", cx, move |s, w, cx| {
                            s.ai.set(3, id.clone(), w, cx)
                        })
                        .child(div().truncate().child(title))
                        .when(selected.trim() == m.id, |b| b.bg(rgb(0x264b6b))),
                    )
                }
                form = form.child(ui::vertical(
                    stack()
                        .h(px(30. * d.models.len().min(5) as f32))
                        .flex_shrink_0(),
                    &p.search.scroll,
                    list,
                ));
                if kind == CodexCli
                    && let Some(m) = d.models.iter().find(|m| m.id == selected.trim())
                    && !m.reasoning_efforts.is_empty()
                {
                    let mut levels = bar().flex_wrap();
                    for (j, level) in m.reasoning_efforts.iter().cloned().enumerate() {
                        let active = p.fields[7].read(cx).value().trim() == level;
                        levels = levels.child(
                            button(("effort", j), level.clone(), cx, move |s, w, cx| {
                                s.ai.set(7, level.clone(), w, cx)
                            })
                            .when(active, |b| b.bg(rgb(0x264b6b))),
                        )
                    }
                    form = form.child(levels)
                }
            }
        }
        if kind == CodexCli {
            form = form.child("通过本机官方 Codex CLI 运行，识别仅使用配置与模型缓存。")
        }
        page.child(form.child(ui::primary(button(
            "save-api",
            if editing {
                "保存修改"
            } else {
                "添加接口"
            },
            cx,
            |s, w, cx| s.save_provider(w, cx),
        ))))
        .child("密钥仅保存在本机应用配置中。请仅使用可信的服务和可执行文件。")
    }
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

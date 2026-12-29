use super::*;
use folio_core::ai::{self, ApiProviderConfig as Config, ProviderKind::*};

pub struct Panel {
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
        let fields = (0..9)
            .map(|i| {
                cx.new(|cx| {
                    let field = InputState::new(w, cx).placeholder(match i {
                        2 => "编辑时留空保留原 Key",
                        5 => "Codex 留空自动探测",
                        7 => "low / medium / high",
                        8 => "API 格式，支持 {{prompt}}",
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
        let mut this = Self {
            providers: vec![],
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
        self.draft = c
    }
    fn persist(&mut self) {
        let _ = self.writer.send(self.providers.clone());
    }
}
impl Studio {
    fn save_provider(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.ai;
        let get = |i: usize| p.fields[i].read(cx).value().trim().to_string();
        let mut c = p.draft.clone();
        c.name = get(0);
        c.base_url = get(1);
        c.model = get(3);
        c.system_prompt = get(4);
        c.cli_path = get(5);
        c.extra_args = get(6);
        c.reasoning_effort = get(7);
        c.workflow_json = get(8);
        if !get(2).is_empty() {
            c.api_key = get(2)
        }
        if c.name.is_empty()
            || (!c.kind.cli() && c.base_url.is_empty())
            || (c.kind == CustomCli && c.cli_path.is_empty())
            || (!c.kind.cli() && c.kind != ComfyUi && c.model.is_empty())
        {
            self.error("请补全名称、地址、模型或 CLI 路径");
            return;
        }
        if !matches!(c.reasoning_effort.as_str(), "" | "low" | "medium" | "high") {
            self.error("推理强度仅支持 low / medium / high");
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
            CustomCli => &[0, 5, 6, 4],
            ComfyUi => &[0, 1, 8],
        };
        for &i in fields {
            form = form.child(
                bar()
                    .child(div().w(px(88.)).child(LABELS[i]))
                    .child(div().flex_1().min_w_0().child(Input::new(&p.fields[i]))),
            )
        }
        if kind == CodexCli {
            form = form
                .child("通过本机官方 Codex CLI 运行，自动复用你已登录的 Codex 态，不触碰账号凭证")
                .child(button(
                    "detect",
                    "自动检测本机 Codex",
                    cx,
                    |s, w, cx| {
                        let field = s.ai.fields[5].clone();
                        cx.spawn_in(w, async move |view, cx| {
                            let path = cx
                                .background_executor()
                                .spawn(async { ai::detect_codex() })
                                .await;
                            let _ = view.update_in(cx, |s, w, cx| {
                                if let Some(path) = path {
                                    field.update(cx, |f, cx| {
                                        f.set_value(path.to_string_lossy().into_owned(), w, cx)
                                    })
                                } else {
                                    s.error("未检测到 Codex，请填写路径")
                                }
                            });
                        })
                        .detach()
                    },
                ))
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

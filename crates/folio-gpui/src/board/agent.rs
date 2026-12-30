//! In-memory conversations, scoped to the current vault.
use super::*;
use folio_core::ai::{self, ApiProviderConfig as Provider};
use std::sync::atomic::{AtomicBool, Ordering};
#[derive(Clone)]
struct Options {
    quality: String,
    resolution: String,
    ratio: String,
    count: u8,
    place: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            quality: "medium".into(),
            resolution: "2K".into(),
            ratio: "auto".into(),
            count: 1,
            place: true,
        }
    }
}
#[derive(Clone)]
struct Reference {
    asset: Arc<Asset>,
    item: BoardItem,
    gray: bool,
}
struct Turn {
    prompt: String,
    refs: Vec<Reference>,
    provider: String,
    meta: String,
    options: Options,
    text: String,
    images: Vec<Arc<Asset>>,
    stop: Arc<AtomicBool>,
    busy: bool,
}
#[derive(Default)]
struct Chat {
    turns: Vec<Turn>,
    refs: Vec<Reference>,
    draft: String,
    settings: Options,
}
impl Chat {
    fn title(&self) -> String {
        self.turns.first().map_or_else(
            || "新对话".into(),
            |t| {
                let mut title = t
                    .prompt
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(16)
                    .collect::<String>();
                if t.prompt.chars().count() > 16 {
                    title.push('…')
                }
                title
            },
        )
    }
    fn busy(&self) -> bool {
        self.turns.last().is_some_and(|t| t.busy)
    }
    fn stop(&mut self) {
        if let Some(t) = self.turns.last_mut().filter(|t| t.busy) {
            t.stop.store(true, Ordering::Release);
            t.busy = false;
            t.text = "已停止".into()
        }
    }
    fn context(&self, provider: &str) -> String {
        let mut history = String::new();
        for t in self
            .turns
            .iter()
            .skip(self.turns.len().saturating_sub(6))
            .filter(|t| {
                t.provider == provider && !t.stop.load(Ordering::Acquire) && !t.text.is_empty()
            })
        {
            history.push_str(&format!("用户：{}\n助手：{}\n", t.prompt, t.text))
        }
        history
    }
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Menu {
    #[default]
    Closed,
    History,
    Options,
    Providers,
}
pub(crate) struct Panel {
    chats: Vec<Chat>,
    current: usize,
    field: Entity<InputState>,
    provider: String,
    options: Options,
    menu: Menu,
    scroll: ScrollHandle,
    choices: ScrollHandle,
    refs: ScrollHandle,
    pub(super) mentions: mentions::Menu,
}
impl Panel {
    pub(crate) fn new(w: &mut Window, cx: &mut Context<Studio>) -> Self {
        let field = cx.new(|cx| {
            InputState::new(w, cx)
                .multi_line(true)
                .rows(4)
                .placeholder("请输入你的设计需求")
        });
        cx.subscribe(&field, |s, f, event: &InputEvent, cx| {
            match event {
                InputEvent::Change => s.agent.mentions.update(f.read(cx)),
                InputEvent::Blur => s.agent.mentions.close(),
                _ => return,
            }
            cx.notify()
        })
        .detach();
        Self {
            chats: vec![Chat::default()],
            current: 0,
            field,
            mentions: Default::default(),
            provider: String::new(),
            options: Default::default(),
            menu: Menu::Closed,
            scroll: Default::default(),
            choices: Default::default(),
            refs: Default::default(),
        }
    }
    pub(crate) fn reset(&mut self, w: &mut Window, cx: &mut Context<Studio>) {
        self.field.update(cx, |f, cx| f.set_value("", w, cx));
        for c in &mut self.chats {
            c.stop()
        }
        self.chats = vec![Chat::default()];
        self.options = Options::default();
        self.current = 0;
        self.menu = Menu::Closed;
        self.scroll = Default::default();
    }
    fn chat(&self) -> &Chat {
        &self.chats[self.current]
    }
    fn write(&self, text: String, w: &mut Window, cx: &mut Context<Studio>) {
        self.field.update(cx, |f, cx| {
            f.set_value(text, w, cx);
            f.focus(w, cx)
        })
    }
    fn switch(&mut self, index: usize, w: &mut Window, cx: &mut Context<Studio>) {
        self.chats[self.current].draft = self.field.read(cx).value().to_string();
        if index == self.chats.len() {
            self.chats.push(Chat::default())
        }
        self.chats[self.current].settings = self.options.clone();
        self.options = self.chats[index].settings.clone();
        self.current = index;
        self.menu = Menu::Closed;
        self.scroll = Default::default();
        self.scroll.scroll_to_bottom();
        self.write(self.chat().draft.clone(), w, cx)
    }
    fn toggle(&mut self, m: Menu) {
        self.choices = Default::default();
        self.menu = if self.menu == m { Menu::Closed } else { m }
    }
    fn selected<'a>(&self, list: &'a [Provider]) -> Option<&'a Provider> {
        list.iter()
            .filter(|c| c.enabled)
            .find(|c| c.id == self.provider)
            .or_else(|| list.iter().find(|p| p.enabled && !p.kind.image()))
            .or_else(|| list.iter().find(|p| p.enabled))
    }
}
pub(super) fn picture(decoder: &mut Decoder, a: &Arc<Asset>) -> Div {
    thumbnail(decoder.get(a, false))
}
pub(super) fn thumbnail(pic: Option<media::Media>) -> Div {
    let d = div()
        .size_full()
        .overflow_hidden()
        .rounded_lg()
        .bg(rgb(0x30323a));
    match pic {
        Some(media::Media::Picture(pic)) => {
            d.child(img(pic).size_full().object_fit(ObjectFit::Contain))
        }
        _ => d.child(icon("image")),
    }
}
pub(super) fn provider_label(c: &Provider) -> String {
    if c.model.is_empty() {
        c.name.clone()
    } else {
        format!("{} · {}", c.name, c.model)
    }
}
pub(super) fn quality(q: &str) -> &'static str {
    match q {
        "low" => "低",
        "high" => "高",
        _ => "中",
    }
}
pub(super) fn params(
    q: &str,
    res: &str,
    r: &str,
    count: u8,
    node_menu: bool,
    cx: &Context<Studio>,
    select: impl Fn(&mut Studio, usize, &'static str) + Clone + 'static,
) -> Div {
    let mut panel = stack().gap_1();
    for (g, (name, values)) in [
        ("质量", &["low", "medium", "high"][..]),
        (
            "画幅",
            &["auto", "1:1", "16:9", "9:16", "4:3", "3:2", "21:9"][..],
        ),
        ("张数", &["1", "2", "3", "4"][..]),
        ("分辨率", &["1K", "2K", "4K"][..]),
    ]
    .into_iter()
    .enumerate()
    {
        let mut row = bar()
            .flex_wrap()
            .child(div().text_color(rgb(0xa1a1aa)).child(name));
        for (i, &value) in values.iter().enumerate() {
            let action = select.clone();
            let active = match g {
                0 => quality(q) == quality(value),
                1 => r == value,
                3 => ai::resolution(res) == value,
                _ => i + 1 == count as usize,
            };
            row = row.child(
                button(
                    (
                        if node_menu {
                            "node-option"
                        } else {
                            "agent-option"
                        },
                        g * 10 + i,
                    ),
                    if g == 0 { quality(value) } else { value },
                    cx,
                    move |s, _, _| action(s, g, value),
                )
                .px_1p5()
                .h(px(25.))
                .when(active, |d| d.bg(rgb(0x284b65)).text_color(rgb(0x9dddff))),
            )
        }
        panel = panel.child(row)
    }
    panel
}
impl Studio {
    pub(super) fn attach_images(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = &self.board.active else { return };
        let refs = &mut self.agent.chats[self.agent.current].refs;
        let mut found = false;
        for i in b
            .items
            .iter()
            .filter(|i| i.kind == "image" && self.board.selected.ids.contains(&i.id))
        {
            if let Some(asset) = external::resolve(i, &self.library) {
                found = true;
                if !refs.iter().any(|r| r.item.id == i.id) {
                    refs.push(Reference {
                        asset,
                        item: i.clone(),
                        gray: b.global_grayscale,
                    })
                }
            }
        }
        if !found {
            self.error("请先在画布选中一张或多张图片");
            return;
        }
        self.right = true;
        self.board.grading = None;
        self.agent.menu = Menu::Closed;
        self.agent.field.update(cx, |f, cx| f.focus(w, cx));
        cx.notify()
    }
    fn place_results(&mut self, images: &[Arc<Asset>]) {
        if images.is_empty() {
            return;
        }
        let size = self.board.region.get().size;
        self.board.graph.dismiss();
        self.board.point = (
            (f32::from(size.width) * 0.5) as f64
                - (120. * images.len() as f64 - 10.) * self.board.view.k,
            (f32::from(size.height) * 0.4) as f64,
        );
        for a in images {
            self.add_item(Some(a));
            self.board.point.0 += 240. * self.board.view.k;
        }
        self.save_board()
    }
    pub(super) fn insert_agent_ref(&mut self, j: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.agent.mentions.close();
        mentions::insert(&self.agent.field, j, false, w, cx)
    }
    fn agent_send(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.agent;
        let index = p.current;
        if p.chat().busy() {
            return;
        }
        let Some(c) = p.selected(&self.ai.providers).cloned() else {
            self.settings_tab(5, w, cx);
            return;
        };
        let prompt = p.field.read(cx).value().trim().to_string();
        if prompt.is_empty() {
            self.error("请输入你的设计需求");
            return;
        }
        let mut opts = p.options.clone();
        let mut meta = provider_label(&c);
        let input = if c.kind.image() {
            meta.push_str(&format!(
                " · {} · {} · {} 张",
                ai::resolution(&opts.resolution),
                opts.ratio,
                opts.count
            ));
            prompt.clone()
        } else {
            opts.count = 1;
            let history = p.chat().context(&c.id);
            if history.is_empty() {
                prompt.clone()
            } else {
                format!("{history}用户：{prompt}")
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        let refs = std::mem::take(&mut p.chats[index].refs);
        p.chats[index].turns.push(Turn {
            prompt: prompt.clone(),
            refs: refs.clone(),
            provider: c.id.clone(),
            meta,
            options: opts.clone(),
            text: String::new(),
            images: vec![],
            stop: stop.clone(),
            busy: true,
        });
        p.menu = Menu::Closed;
        p.write(String::new(), w, cx);
        p.scroll.scroll_to_bottom();
        cx.notify();
        let queue = self.services.queue.clone();
        let root = self.library.root.clone();
        let board = self.board.active.as_ref().map(|b| b.id.clone());
        let done = self.done.clone();
        std::thread::spawn(move || {
            let mut text = String::new();
            let mut images = vec![];
            let result = (|| -> Result<(), String> {
                let refs = refs
                    .into_iter()
                    .map(|r| nodes::reference(r.asset, r.item, r.gray))
                    .collect::<Result<Vec<_>, _>>()?;
                for _ in 0..opts.count {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    let out = ai::run_with_options(
                        &c,
                        &input,
                        &refs,
                        &opts.ratio,
                        &opts.quality,
                        &opts.resolution,
                        &stop,
                    )?;
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    text.push_str(&out.text);
                    if c.kind.image() {
                        let bytes = out.images.into_iter().next().ok_or("未返回图片")?;
                        images.push(Arc::new(queue.generated(root.clone(), &prompt, bytes)?));
                    }
                }
                Ok(())
            })();
            let task: Completion = Box::new(move |s, cx| {
                if stop.load(Ordering::Acquire) || s.library.root != root {
                    return;
                }
                let p = &mut s.agent;
                let Some(t) = p
                    .chats
                    .get_mut(index)
                    .and_then(|chat| chat.turns.last_mut())
                    .filter(|t| Arc::ptr_eq(&t.stop, &stop))
                else {
                    return;
                };
                t.busy = false;
                t.images = images.clone();
                t.text = result.err().unwrap_or(text);
                if p.current == index {
                    p.scroll.scroll_to_bottom()
                }
                if opts.place
                    && !images.is_empty()
                    && s.board.active.as_ref().map(|b| &b.id) == board.as_ref()
                {
                    s.place_results(&images)
                }
                cx.notify()
            });
            let _ = done.send(Box::new(move |s, cx| s.apply_when_idle(task, cx)));
        });
    }
    fn reuse_turn(&mut self, i: usize, send: bool, w: &mut Window, cx: &mut Context<Self>) {
        let p = &mut self.agent;
        if send && p.chat().busy() {
            self.error("请先停止当前任务");
            return;
        }
        let t = &p.chat().turns[i];
        let (refs, prompt, options, id) = (
            t.refs.clone(),
            t.prompt.clone(),
            t.options.clone(),
            t.provider.clone(),
        );
        if !self.ai.providers.iter().any(|c| c.enabled && c.id == id) {
            self.error("原接口已停用或删除");
            return;
        }
        p.provider = id;
        p.options = options;
        p.chats[p.current].refs = refs;
        p.write(prompt, w, cx);
        if send {
            self.agent_send(w, cx)
        }
    }
}

fn tool(
    id: impl Into<ElementId>,
    name: &'static str,
    cx: &Context<Studio>,
    action: impl Fn(&mut Studio, &mut Window, &mut Context<Studio>) + 'static,
) -> Stateful<Div> {
    button(id, "", cx, action)
        .rounded_full()
        .size(px(26.))
        .px_0()
        .justify_center()
        .child(icon(name).size(px(15.)))
}
impl Studio {
    pub(crate) fn agent_panel(&mut self, cx: &Context<Self>) -> Div {
        let p = &self.agent;
        let chat = p.chat();
        let provider = p.selected(&self.ai.providers);
        let image = provider.is_some_and(|c| c.kind.image());
        let busy = chat.busy();
        let header = bar()
            .h(px(42.))
            .flex_shrink_0()
            .px_2()
            .bg(rgb(0x1d1d22))
            .border_b_1()
            .border_color(rgba(0xffffff0e))
            .child(icon("nodes").text_color(rgb(0x93d7ff)))
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(chat.title()),
            )
            .child(tool("new-chat", "add", cx, |s, w, cx| {
                s.agent.switch(s.agent.chats.len(), w, cx)
            }))
            .child(tool("history", "list", cx, |s, _, _| {
                s.agent.toggle(Menu::History)
            }))
            .child(tool("collapse-agent", "right", cx, |s, _, _| {
                s.right = false
            }));
        let mut messages = stack().id("messages").flex_1().px_3().py_4().gap_4();
        if chat.turns.is_empty() {
            messages = messages.child(
                stack()
                    .flex_1()
                    .justify_center()
                    .items_center()
                    .gap_2()
                    .text_color(rgb(0x9498a7))
                    .child(icon("nodes").size(px(30.)).text_color(rgb(0x87c9ef)))
                    .child(div().text_sm().child("从一个想法开始"))
                    .child("选中画布图片，点击 + 添加参考图"),
            )
        }
        for (i, t) in chat.turns.iter().enumerate() {
            let mut turn = stack().id(("turn", i)).flex_shrink_0().gap_2();
            let mut user = stack()
                .ml_5()
                .rounded_xl()
                .bg(rgb(0x262831))
                .p_3()
                .gap_2()
                .flex_shrink_0();
            if !t.refs.is_empty() {
                user = user.child(bar().flex_wrap().children(t.refs.iter().enumerate().map(
                    |(j, r)| {
                        div()
                            .relative()
                            .size(px(42.))
                            .child(picture(&mut self.decoder, &r.asset))
                            .child(mentions::badge(j))
                    },
                )))
            }
            turn = turn
                .child(user.child(div().whitespace_normal().text_sm().child(t.prompt.clone())))
                .child(
                    bar()
                        .text_color(rgb(0x9aa1b2))
                        .child(icon("nodes").size(px(14.)))
                        .child(div().flex_1().whitespace_normal().child(t.meta.clone())),
                );
            if t.busy {
                turn = turn.child(div().text_color(rgb(0x8ad5ff)).child("正在处理…"))
            }
            if !t.text.is_empty() {
                turn = turn.child(div().text_sm().whitespace_normal().child(t.text.clone()))
            }
            for (j, a) in t.images.iter().enumerate() {
                let asset = a.clone();
                turn = turn.child(
                    button(("render", j), "", cx, move |s, _, _| {
                        let existing = s
                            .board
                            .active
                            .as_ref()
                            .and_then(|b| {
                                b.items
                                    .iter()
                                    .rev()
                                    .find(|i| i.asset_id.as_ref() == Some(&asset.id))
                            })
                            .map(|i| i.id.clone());
                        if let Some(id) = existing {
                            s.board.graph.dismiss();
                            s.board.selected.select(id, false);
                            s.board.fit_view(true, None)
                        } else {
                            s.place_results(std::slice::from_ref(&asset))
                        }
                    })
                    .w_full()
                    .px_0()
                    .h(px(168.))
                    .child(picture(&mut self.decoder, a)),
                )
            }
            if !t.busy {
                let mut actions = bar()
                    .text_color(rgb(0xabb0c1))
                    .child(tool("reuse", "nib", cx, move |s, w, cx| {
                        s.reuse_turn(i, false, w, cx)
                    }))
                    .child(tool("again", "repeat", cx, move |s, w, cx| {
                        s.reuse_turn(i, true, w, cx)
                    }));
                if !t.text.is_empty() {
                    let text = t.text.clone();
                    actions = actions.child(tool("copy", "copy", cx, move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                    }))
                }
                if !t.images.is_empty() {
                    let images = t.images.clone();
                    actions = actions.child(
                        button("place", "放到画布", cx, move |s, _, _| {
                            s.place_results(&images)
                        })
                        .child(icon("board")),
                    )
                }
                turn = turn.child(actions)
            }
            messages = messages.child(turn)
        }
        let mut composer = stack()
            .rounded_2xl()
            .bg(rgb(0x22242c))
            .border_1()
            .border_color(rgba(0xffffff18))
            .p_2()
            .gap_2()
            .flex_shrink_0();
        if !chat.refs.is_empty() {
            let mut refs = bar().id("pending-refs").h(px(44.)).w_full();
            for (j, r) in chat.refs.iter().enumerate() {
                refs = refs.child(
                    div()
                        .relative()
                        .flex_shrink_0()
                        .size(px(42.))
                        .child(mentions::tile(
                            None,
                            j,
                            picture(&mut self.decoder, &r.asset),
                            cx,
                        ))
                        .child(
                            button(("remove-ref", j), "×", cx, move |s, _, _| {
                                s.agent.chats[s.agent.current].refs.remove(j);
                            })
                            .occlude()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .absolute()
                            .right_0()
                            .top_0()
                            .size(px(17.))
                            .px_0()
                            .justify_center()
                            .rounded_full()
                            .bg(rgb(0x15151a)),
                        ),
                )
            }
            composer = composer.child(ui::horizontal(stack().flex_shrink_0(), &p.refs, refs))
        }
        let assets = chat
            .refs
            .iter()
            .map(|r| r.asset.clone())
            .collect::<Vec<_>>();
        composer = composer.child(mentions::wrap(
            div()
                .h(px(86.))
                .capture_action(cx.listener(|s, _: &gpui_component::input::Enter, w, cx| {
                    cx.stop_propagation();
                    s.agent_send(w, cx)
                }))
                .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                    if e.keystroke.key == "enter" {
                        cx.stop_propagation();
                        w.prevent_default();
                        if e.keystroke.modifiers.shift {
                            s.agent.field.update(cx, |f, cx| f.insert("\n", w, cx))
                        } else if !e.is_held {
                            s.agent_send(w, cx)
                        }
                    }
                }))
                .child(Input::new(&p.field).appearance(false).h_full()),
            &p.mentions,
            false,
            &assets,
            &mut self.decoder,
            cx,
        ));
        let toolbar = bar()
            .gap_0p5()
            .child(tool("attach", "add", cx, Self::attach_images))
            .child(tool(
                "presets",
                if image { "filter" } else { "book" },
                cx,
                |s, _, _| s.agent.toggle(Menu::Options),
            ))
            .child(
                button("switch-agent", "", cx, |s, w, cx| {
                    if s.ai.providers.iter().any(|c| c.enabled) {
                        s.agent.toggle(Menu::Providers)
                    } else {
                        s.settings_tab(5, w, cx)
                    }
                })
                .flex_1()
                .min_w_0()
                .px_1()
                .gap_1()
                .rounded_full()
                .bg(rgb(0x30333e))
                .child(icon("nodes").size(px(14.)))
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .child(provider.map_or_else(|| "去配置接口".into(), |c| c.name.clone())),
                )
                .child("▾"),
            )
            .child(
                tool("auto-place", "lamp", cx, move |s, _, _| {
                    let msg = if image {
                        s.agent.options.place ^= true;
                        if s.agent.options.place {
                            "生成后自动放到画布"
                        } else {
                            "仅入库，手动放到画布"
                        }
                    } else {
                        "快捷模式 · 点击书本选择提示词模板"
                    };
                    s.toast = Some((msg.into(), std::time::Instant::now()))
                })
                .when(image && p.options.place, |d| {
                    d.text_color(rgb(0x80ceff)).bg(rgb(0x28445d))
                }),
            )
            .child(
                tool("agent-settings", "cube3d", cx, |s, w, cx| {
                    s.settings_tab(5, w, cx)
                })
                .bg(rgb(0x333743)),
            )
            .child(
                button(
                    "send-agent",
                    if busy { "■" } else { "↑" },
                    cx,
                    |s, w, cx| {
                        if s.agent.chat().busy() {
                            s.agent.chats[s.agent.current].stop()
                        } else {
                            s.agent_send(w, cx)
                        }
                    },
                )
                .size(px(32.))
                .rounded_full()
                .px_0()
                .justify_center()
                .text_lg()
                .bg(rgb(0xe2f2ff))
                .text_color(rgb(0x15161a)),
            );
        let mut panel = stack()
            .relative()
            .w(px(336.))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(0x18181d))
            .border_l_1()
            .border_color(rgba(0xffffff10))
            .text_xs()
            .child(header)
            .child(ui::vertical(ui::fill(), &p.scroll, messages))
            .child(stack().flex_shrink_0().p_2().child(composer.child(toolbar)));
        if p.menu != Menu::Closed && self.board.drag.is_none() {
            let mut list = stack().id("agent-choices").max_h(px(224.)).gap_1();
            match p.menu {
                Menu::History => {
                    for (j, chat) in p.chats.iter().enumerate() {
                        list = list.child(
                            button(("chat", j), chat.title(), cx, move |s, w, cx| {
                                s.agent.switch(j, w, cx)
                            })
                            .when(j == p.current, |d| d.bg(rgb(0x264b6b))),
                        )
                    }
                    list = list.child(button(
                        "clear-dialog",
                        "清空当前会话",
                        cx,
                        |s, w, cx| {
                            let p = &mut s.agent;
                            p.chats[p.current].stop();
                            p.chats[p.current] = Chat::default();
                            p.options = Options::default();
                            p.menu = Menu::Closed;
                            p.write(String::new(), w, cx)
                        },
                    ))
                }
                Menu::Providers => {
                    for (j, c) in self.ai.providers.iter().filter(|p| p.enabled).enumerate() {
                        let id = c.id.clone();
                        list = list.child(
                            button(
                                ("agent-provider", j),
                                format!(
                                    "{} · {}",
                                    if c.kind.image() { "生图" } else { "对话" },
                                    provider_label(c)
                                ),
                                cx,
                                move |s, _, _| {
                                    s.agent.provider = id.clone();
                                    s.agent.menu = Menu::Closed
                                },
                            )
                            .truncate()
                            .when(provider.is_some_and(|p| p.id == c.id), |d| {
                                d.bg(rgb(0x264b6b))
                            }),
                        )
                    }
                }
                Menu::Options if image => {
                    list = list.child(params(
                        &p.options.quality,
                        &p.options.resolution,
                        &p.options.ratio,
                        p.options.count,
                        false,
                        cx,
                        |s, g, v| {
                            let o = &mut s.agent.options;
                            match g {
                                0 => o.quality = v.into(),
                                1 => o.ratio = v.into(),
                                3 => o.resolution = v.into(),
                                _ => o.count = v.parse().unwrap_or(1),
                            }
                        },
                    ))
                }
                Menu::Options => {
                    for (j, text) in [
                        "反推参考图的构图、光线、材质与生成提示词",
                        "分析视觉层次，给出三个设计改进方案",
                        "提取配色并说明各色的使用比例",
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        list = list.child(
                            button(("template", j), text, cx, move |s, w, cx| {
                                s.agent.menu = Menu::Closed;
                                s.agent.write(text.into(), w, cx)
                            })
                            .truncate(),
                        )
                    }
                }
                _ => (),
            }
            panel = panel.child(
                stack()
                    .absolute()
                    .left_2()
                    .right_2()
                    .when(p.menu == Menu::History, |d| d.top(px(42.)))
                    .when(p.menu != Menu::History, |d| d.bottom(px(58.)))
                    .rounded_xl()
                    .p_2()
                    .bg(rgb(0x292c36))
                    .occlude()
                    .on_mouse_down_out(cx.listener(|s, _, _, cx| {
                        s.agent.menu = Menu::Closed;
                        cx.notify()
                    }))
                    .child(ui::vertical(stack().max_h(px(224.)), &p.choices, list)),
            )
        }
        panel
    }
}

#[core::prelude::v1::test]
fn chat_title_context_and_stop() {
    let mut chat = Chat::default();
    assert_eq!(chat.title(), "新对话");
    let stop = Arc::new(AtomicBool::new(false));
    let turn = |flag| Turn {
        prompt: "请根据这张插画设计一套完整的包装方案".into(),
        refs: vec![],
        provider: "one".into(),
        meta: String::new(),
        options: Default::default(),
        text: String::new(),
        images: vec![],
        stop: flag,
        busy: true,
    };
    chat.turns.push(turn(stop.clone()));
    assert!(chat.busy());
    assert!(chat.title().ends_with('…'));
    chat.stop();
    assert!(stop.load(Ordering::Acquire));
    assert!(!chat.busy());
    assert!(chat.context("one").is_empty());
    let mut fresh = turn(Arc::new(AtomicBool::new(false)));
    fresh.busy = false;
    fresh.text = "方案一".into();
    chat.turns.push(fresh);
    assert!(chat.context("one").contains("方案一"));
    assert!(chat.context("other").is_empty());
    let another = Chat::default();
    assert_eq!(another.title(), "新对话");
    assert_eq!(chat.turns.len(), 2)
}

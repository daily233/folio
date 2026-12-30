use super::*;

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Totals(Vec<Model>);
#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Model {
    id: String,
    model: String,
    label: String,
    brand: String,
    calls: u64,
    usage: ai::Usage,
}
impl Model {
    fn new(p: &Provider) -> Self {
        Self {
            id: p.id.clone(),
            model: p.model.clone(),
            label: icons::friendly_model_name(p),
            brand: icons::brand_key(p).into(),
            calls: 0,
            usage: Default::default(),
        }
    }
    fn matches(&self, p: &Provider) -> bool {
        self.id == p.id && self.model == p.model
    }
    fn row(&self) -> Div {
        let u = self.usage;
        stack()
            .min_w_0()
            .gap_1()
            .child(
                bar()
                    .child(icons::saved_brand(&self.brand))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(self.label.clone()),
                    )
                    .child(format!(
                        "{} 次 · {} 张{}",
                        self.calls,
                        u.images,
                        if u.estimated { " · 含估算" } else { "" }
                    )),
            )
            .child(div().text_color(rgb(0xaeb5c3)).child(format!(
                "输入 {}  /  输出 {}  /  合计 {} tokens",
                u.input_tokens, u.output_tokens, u.total_tokens
            )))
    }
}
impl Totals {
    pub fn add(&mut self, p: &Provider, u: ai::Usage) {
        let i = self.0.iter().position(|m| m.matches(p)).unwrap_or_else(|| {
            self.0.push(Model::new(p));
            self.0.len() - 1
        });
        let m = &mut self.0[i];
        m.calls += 1;
        m.usage.input_tokens = m.usage.input_tokens.saturating_add(u.input_tokens);
        m.usage.output_tokens = m.usage.output_tokens.saturating_add(u.output_tokens);
        m.usage.total_tokens = m.usage.total_tokens.saturating_add(u.total_tokens);
        m.usage.images = m.usage.images.saturating_add(u.images);
        m.usage.estimated |= u.estimated;
    }
}
#[derive(Clone)]
pub(super) struct UsageTip {
    context: String,
    current: Option<Model>,
    others: Vec<Model>,
}
impl UsageTip {
    pub fn new(chat: &Chat, p: Option<&Provider>) -> Self {
        let (history, rounds) = p
            .filter(|p| !p.kind.image())
            .map(|p| chat.history(&p.id))
            .unwrap_or_default();
        let mut others = chat.totals.0.clone();
        let current = p.map(|p| {
            others
                .iter()
                .position(|m| m.matches(p))
                .map(|i| others.remove(i))
                .unwrap_or_else(|| Model::new(p))
        });
        Self {
            context: format!(
                "当前上下文   {} 轮 · 约 {} tokens",
                rounds,
                ai::estimate_tokens(&history)
            ),
            current,
            others,
        }
    }
}
impl Render for UsageTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let heading = |s: &'static str| div().pt_1().text_color(rgb(0x90cef9)).child(s);
        let mut card = stack()
            .w(px(316.))
            .overflow_hidden()
            .min_h_0()
            .min_w_0()
            .rounded_xl()
            .bg(rgb(0x1c1e26))
            .shadow_lg()
            .p_3()
            .gap_2()
            .text_xs()
            .text_color(rgb(0xe1e5ef))
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.context.clone())
            .child(heading("当前选中模型"));
        card = if let Some(m) = &self.current {
            card.child(m.row())
        } else {
            card.child("未配置")
        };
        if !self.others.is_empty() {
            card = card
                .child(heading("本对话其他已用模型"))
                .children(self.others.iter().map(Model::row))
        }
        card
    }
}

#[core::prelude::v1::test]
fn per_model() {
    let mut totals = Totals::default();
    let mut p = Provider::new(ai::ProviderKind::OpenAiChat);
    let u = ai::Usage {
        input_tokens: 2,
        output_tokens: 3,
        total_tokens: 5,
        ..Default::default()
    };
    totals.add(&p, u);
    totals.add(
        &p,
        ai::Usage {
            estimated: true,
            ..u
        },
    );
    p.model.push_str("-other");
    totals.add(&p, ai::Usage { images: 1, ..u });
    let totals: Totals = serde_json::from_str(&serde_json::to_string(&totals).unwrap()).unwrap();
    assert_eq!(totals.0.len(), 2);
    assert_eq!(totals.0[0].calls, 2);
    assert_eq!(totals.0[0].usage.total_tokens, 10);
    assert!(totals.0[0].usage.estimated);
    assert_eq!(totals.0[1].usage.images, 1);
}

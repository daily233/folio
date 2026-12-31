use super::*;
use serde_json::{Value, json};

const DEFAULTS: [(&str, &str, &str); 19] = [
    ("focus", "聚焦检索", "ctrl-f"),
    ("preview", "预览 / 播放暂停", "space"),
    ("back", "后退", "alt-left"),
    ("forward", "前进", "alt-right"),
    ("rename", "重命名", "ctrl-r"),
    ("copy", "复制原图", "ctrl-c"),
    ("path", "复制文件路径", "ctrl-alt-c"),
    ("refresh", "刷新素材库", "f5"),
    ("delete", "删除", "delete"),
    ("update", "检查更新", "ctrl-shift-u"),
    ("flip", "水平翻转", "h"),
    ("gray", "黑白灰度", "g"),
    ("crop", "裁切", "c"),
    ("pack", "自动排布", "ctrl-p"),
    ("note", "新建便签", "t"),
    ("pen", "绘制标注", "b"),
    ("erase", "橡皮擦", "e"),
    ("undo", "撤销", "ctrl-z"),
    ("redo", "重做", "ctrl-y"),
];
pub struct Keys {
    bindings: HashMap<&'static str, String>,
    pub recording: Option<&'static str>,
    message: String,
}
fn normalized(key: &Keystroke) -> String {
    let mut k = key.clone();
    k.key = k.key.to_lowercase();
    k.unparse()
}
fn label(key: &str) -> String {
    key.split('-')
        .map(|p| {
            let mut letters = p.chars();
            match letters.next() {
                Some(c) => format!("{}{}", c.to_uppercase(), letters.as_str()),
                None => "-".into(),
            }
        })
        .collect::<Vec<String>>()
        .join("+")
}
fn parse(key: &str) -> Option<String> {
    let k = Keystroke::parse(key).ok()?;
    if k.key.is_empty()
        || matches!(
            k.key.as_str(),
            "escape" | "shift" | "control" | "alt" | "meta" | "cmd" | "super" | "tab"
        )
    {
        return None;
    }
    Some(normalized(&k))
}
impl Keys {
    fn from_config(data: Value) -> Self {
        let mut bindings: HashMap<_, _> = DEFAULTS
            .iter()
            .map(|&(id, _, key)| {
                (
                    id,
                    data[id]
                        .as_str()
                        .and_then(parse)
                        .filter(|code| {
                            id != "copy" || code != "ctrl-shift-c" || data["copy_custom"] == true
                        })
                        .unwrap_or_else(|| key.into()),
                )
            })
            .collect();
        // Old configs may already use T. Keep every existing binding.
        if data["note"].is_null() && bindings.iter().any(|(&id, k)| id != "note" && k == "t") {
            let spare = std::iter::once("shift-t".to_owned())
                .chain(('a'..='z').map(|c| format!("ctrl-alt-{c}")))
                .find(|k| !bindings.values().any(|v| v == k))
                .unwrap();
            bindings.insert("note", spare);
        }
        if bindings.values().collect::<HashSet<_>>().len() != DEFAULTS.len() {
            bindings = DEFAULTS
                .iter()
                .map(|&(id, _, key)| (id, key.to_owned()))
                .collect()
        }
        Self {
            bindings,
            recording: None,
            message: String::new(),
        }
    }
    pub fn load() -> Self {
        Self::from_config(
            backend::shortcut_path()
                .and_then(|p| backend::load_keys(&p))
                .unwrap_or_default(),
        )
    }
    pub fn action(&self, key: &Keystroke) -> Option<&'static str> {
        let code = normalized(key);
        self.bindings
            .iter()
            .find_map(|(&id, k)| (k == &code).then_some(id))
    }
    pub fn is_preview_key(&self, key: &Keystroke) -> bool {
        Keystroke::parse(&self.bindings["preview"])
            .is_ok_and(|k| k.key.eq_ignore_ascii_case(&key.key))
    }
    pub fn hint(&self, id: &str) -> String {
        self.bindings.get(id).map(|k| label(k)).unwrap_or_default()
    }
    fn change(&self, id: &'static str, key: &Keystroke) -> Result<Self, String> {
        let code = parse(&normalized(key)).ok_or("请选择其他按键")?;
        if let Some((_, name, _)) = DEFAULTS
            .iter()
            .find(|(other, _, _)| *other != id && self.bindings[*other] == code)
        {
            return Err(format!("{} 已用于「{}」", label(&code), name));
        }
        let mut next = Self::from_config(self.config());
        next.bindings.insert(id, code);
        Ok(next)
    }
    fn config(&self) -> Value {
        let mut data = json!(self.bindings);
        // A newly recorded binding may intentionally reuse the pre-0.5.6 default.
        if self.bindings["copy"] == "ctrl-shift-c" {
            data["copy_custom"] = json!(true);
        }
        data
    }
    fn apply(&mut self, change: Result<Self, String>) {
        match change.and_then(|next| {
            backend::shortcut_path()
                .and_then(|path| backend::save_keys(&path, next.config()))
                .map_err(|e| e.to_string())?;
            Ok(next)
        }) {
            Ok(next) => *self = next,
            Err(e) => self.message = e,
        }
    }
    pub fn record(&mut self, e: &KeyDownEvent) -> bool {
        let Some(id) = self.recording else {
            return false;
        };
        if e.keystroke.key == "escape" {
            self.recording = None;
            self.message.clear()
        } else if !e.is_held {
            self.apply(self.change(id, &e.keystroke))
        }
        true
    }
}
impl Studio {
    pub fn shortcuts_panel(&self, cx: &Context<Self>) -> Div {
        let mut page =
            ui::inset()
                .gap_1()
                .child(
                    bar()
                        .justify_between()
                        .child(ui::heading("通用"))
                        .child(button("reset-keys", "恢复默认", cx, |s, _, _| {
                            s.keys.apply(Ok(Keys::from_config(Value::Null)))
                        })),
                );
        for (id, name, _) in DEFAULTS {
            if id == "flip" {
                page = page.child(ui::heading("画布").mt_3())
            }
            let active = self.keys.recording == Some(id);
            page = page.child(
                bar().justify_between().child(name).child(
                    button(
                        id,
                        if active {
                            "请按下快捷键…".into()
                        } else {
                            self.keys.hint(id)
                        },
                        cx,
                        move |s, _, _| {
                            s.keys.recording = Some(id);
                            s.keys.message.clear()
                        },
                    )
                    .rounded_full()
                    .bg(rgb(if active { 0x285070 } else { 0x30303b })),
                ),
            );
            if active && !self.keys.message.is_empty() {
                page = page.child(
                    div()
                        .text_color(rgb(0xffb486))
                        .child(self.keys.message.clone()),
                )
            }
        }
        if self.keys.recording.is_none() && !self.keys.message.is_empty() {
            page = page.child(self.keys.message.clone())
        }
        page
    }
}
#[core::prelude::v1::test]
fn shortcuts_roundtrip() {
    let keys = Keys::from_config(Value::Null);
    assert_eq!(keys.hint("copy"), "Ctrl+C");
    let legacy = Keys::from_config(json!({"copy":"ctrl-shift-c","focus":"ctrl-k"}));
    assert_eq!(
        legacy.action(&Keystroke::parse("ctrl-c").unwrap()),
        Some("copy")
    );
    assert_eq!(
        legacy.action(&Keystroke::parse("ctrl-shift-c").unwrap()),
        None
    );
    assert_eq!(keys.hint("note"), "T");
    assert_eq!(legacy.action(&Keystroke::parse("t").unwrap()), Some("note"));
    let occupied = Keys::from_config(json!({"pen":"t","focus":"ctrl-k"}));
    assert_eq!(occupied.hint("pen"), "T");
    assert_eq!(occupied.hint("note"), "Shift+T");
    assert_eq!(occupied.hint("focus"), "Ctrl+K");
    assert_eq!(legacy.hint("focus"), "Ctrl+K");
    let old = Keystroke::parse("ctrl-shift-c").unwrap();
    let explicit = keys.change("copy", &old).unwrap();
    assert_eq!(
        Keys::from_config(explicit.config()).action(&old),
        Some("copy")
    );
    let custom = Keys::from_config(json!({"copy":"ctrl-k"}));
    assert_eq!(custom.hint("copy"), "Ctrl+K");
    assert_eq!(custom.action(&Keystroke::parse("ctrl-c").unwrap()), None);
    assert!(
        keys.change("focus", &Keystroke::parse("ctrl-r").unwrap())
            .is_err()
    );
    let k = Keystroke::parse("ctrl-k").unwrap();
    let changed = keys.change("focus", &k).unwrap();
    let restored = Keys::from_config(json!(changed.bindings));
    assert_eq!(restored.action(&k), Some("focus"));
    assert_eq!(restored.hint("focus"), "Ctrl+K");
    assert!(parse("escape").is_none());
}

use super::*;
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::mpsc};

#[derive(Clone, Serialize, Deserialize)]
struct SavedRef {
    #[serde(default)]
    frozen: bool,
    #[serde(default)]
    excerpt: String,
    item: BoardItem,
    gray: bool,
}
fn save_refs(refs: &[Reference]) -> Vec<SavedRef> {
    refs.iter()
        .map(|r| SavedRef {
            frozen: r.frozen,
            excerpt: r.excerpt.clone(),
            item: r.item.clone(),
            gray: r.gray,
        })
        .collect()
}
fn restore_refs(refs: Vec<SavedRef>, lib: &Library) -> Vec<Reference> {
    refs.into_iter()
        .filter_map(|r| {
            Some(Reference {
                asset: attachment_asset(&r.item, lib)?,
                frozen: r.frozen,
                excerpt: r.excerpt,
                item: r.item,
                gray: r.gray,
            })
        })
        .collect()
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedStory {
    plan: ai::Storyboard,
    group_id: String,
    rows: Vec<story::Row>,
    refs: Vec<SavedRef>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct SavedTurn {
    expanded: bool,
    brand: String,
    story: Option<String>,
    prompt: String,
    refs: Vec<SavedRef>,
    provider: String,
    meta: String,
    options: Options,
    text: String,
    images: Vec<String>,
    stopped: bool,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct SavedChat {
    stories: HashMap<String, SavedStory>,
    totals: Totals,
    turns: Vec<SavedTurn>,
    refs: Vec<SavedRef>,
    draft: String,
    settings: Options,
}
impl From<&Chat> for SavedChat {
    fn from(c: &Chat) -> Self {
        Self {
            stories: c
                .stories
                .iter()
                .map(|(id, s)| {
                    (
                        id.clone(),
                        SavedStory {
                            plan: s.plan.clone(),
                            group_id: s.group_id.clone(),
                            rows: s.rows.clone(),
                            refs: save_refs(&s.refs),
                        },
                    )
                })
                .collect(),
            turns: c
                .turns
                .iter()
                .map(|t| SavedTurn {
                    expanded: t.expanded,
                    brand: t.brand.clone(),
                    story: t.story.clone(),
                    prompt: t.prompt.clone(),
                    refs: save_refs(&t.refs),
                    provider: t.provider.clone(),
                    meta: t.meta.clone(),
                    options: t.options.clone(),
                    text: t.text.clone(),
                    images: t.images.iter().map(|a| a.id.clone()).collect(),
                    stopped: t.stop.load(Ordering::Acquire),
                })
                .collect(),
            totals: c.totals.clone(),
            refs: save_refs(&c.refs),
            draft: c.draft.clone(),
            settings: c.settings.clone(),
        }
    }
}
impl SavedChat {
    fn restore(self, lib: &Library, outputs: &HashMap<String, Output>) -> Chat {
        Chat {
            stories: self
                .stories
                .into_iter()
                .filter(|(_, s)| s.rows.len() == s.plan.shots.len())
                .map(|(id, s)| {
                    (
                        id,
                        Story {
                            plan: s.plan,
                            group_id: s.group_id,
                            rows: s.rows,
                            refs: restore_refs(s.refs, lib)
                                .into_iter()
                                .filter(Reference::image)
                                .collect(),
                        },
                    )
                })
                .collect(),
            turns: self
                .turns
                .into_iter()
                .map(|t| Turn {
                    expanded: t.expanded,
                    brand: t.brand,
                    story: t.story,
                    prompt: t.prompt,
                    refs: restore_refs(t.refs, lib),
                    provider: t.provider,
                    meta: t.meta,
                    options: t.options,
                    text: t.text,
                    images: t
                        .images
                        .into_iter()
                        .filter_map(|id| {
                            outputs
                                .get(&id)
                                .and_then(|o| external::resolve(&o.item, lib))
                                .or_else(|| lib.assets.iter().find(|a| a.id == id).cloned())
                        })
                        .collect(),
                    stop: Arc::new(AtomicBool::new(t.stopped)),
                    busy: false,
                    job: None,
                    status: String::new(),
                })
                .collect(),
            totals: self.totals,
            refs: restore_refs(self.refs, lib),
            draft: self.draft,
            settings: self.settings,
        }
    }
}

// Only data objects enter the snapshot. Also redact configured keys echoed in free text or diagnostics.
fn encode(snapshot: &Snapshot, keys: &[String]) -> Result<String, String> {
    fn redact(v: &mut Value, keys: &[String]) {
        match v {
            Value::String(s) => {
                for k in keys.iter().filter(|k| !k.is_empty()) {
                    if s.contains(k.as_str()) {
                        *s = s.replace(k.as_str(), "****");
                    }
                }
            }
            Value::Array(a) => {
                for x in a {
                    redact(x, keys)
                }
            }
            Value::Object(o) => {
                for x in o.values_mut() {
                    redact(x, keys)
                }
            }
            _ => {}
        }
    }
    let mut value = serde_json::to_value(snapshot).map_err(|e| e.to_string())?;
    redact(&mut value, keys);
    serde_json::to_string(&value).map_err(|e| e.to_string())
}

type Key = (PathBuf, String);
struct Write {
    key: Key,
    data: Arc<Snapshot>,
    secrets: Vec<String>,
    done: Sender<Completion>,
}
pub(super) struct Writer {
    pending: HashMap<Key, Arc<Snapshot>>,
    tx: Option<Sender<Write>>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Writer {
    pub(super) fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Write>();
        let thread = std::thread::spawn(move || {
            for Write {
                key,
                data,
                secrets,
                done,
            } in rx
            {
                let result = encode(&data, &secrets).and_then(|json| {
                    VaultDb::open(&key.0.join(".folio/folio.db"))?
                        .save_board_agent_state(&key.1, &json)
                        .map_err(|e| e.to_string())
                });
                let _ = done.send(Box::new(move |s, _| {
                    let pending = &mut s.agent.writer.pending;
                    if pending.get(&key).is_some_and(|p| Arc::ptr_eq(p, &data)) {
                        match result {
                            Ok(()) => {
                                pending.remove(&key);
                            }
                            Err(e) => s.error(format!("会话保存失败：{e}")),
                        }
                    }
                }));
            }
        });
        Self {
            pending: Default::default(),
            tx: Some(tx),
            thread: Some(thread),
        }
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
impl Studio {
    pub(crate) fn save_agent(&mut self) {
        let Some(board) = &self.board.active else {
            return;
        };
        let p = &mut self.agent;
        let key = (self.library.root.clone(), board.id.clone());
        let mut chats: Vec<_> = p.chats.iter().map(SavedChat::from).collect();
        chats[p.current].settings = p.options.clone();
        let outputs = chats
            .iter()
            .flat_map(|c| &c.turns)
            .flat_map(|t| &t.images)
            .filter_map(|id| Some((id.clone(), p.outputs.get(id)?.clone())))
            .collect();
        let data = Arc::new(Snapshot {
            chats,
            current: p.current,
            outputs,
        });
        p.writer.pending.insert(key.clone(), data.clone());
        let secrets = self
            .ai
            .providers
            .iter()
            .map(|p| p.api_key.clone())
            .filter(|k| !k.is_empty())
            .collect();
        if p.writer
            .tx
            .as_ref()
            .unwrap()
            .send(Write {
                key,
                data,
                secrets,
                done: self.done.clone(),
            })
            .is_err()
        {
            self.error("会话保存线程已停止")
        }
    }
    pub(crate) fn close_agent(&mut self) {
        let busy = self.agent.chats.iter().any(Chat::busy);
        for chat in &mut self.agent.chats {
            chat.stop()
        }
        if busy {
            self.save_agent()
        }
    }
    pub(crate) fn restore_agent(&mut self, id: &str) {
        let key = (self.library.root.clone(), id.to_owned());
        let data = if let Some(data) = self.agent.writer.pending.get(&key) {
            (**data).clone()
        } else {
            let state = self
                .db
                .as_ref()
                .unwrap()
                .get_board_agent_state(id)
                .map_err(|e| e.to_string())
                .and_then(|raw| {
                    raw.map(|s| serde_json::from_str::<Snapshot>(&s).map_err(|e| e.to_string()))
                        .transpose()
                });
            match state {
                Ok(s) => s.unwrap_or_default(),
                Err(e) => {
                    self.error(format!("会话读取失败：{e}"));
                    Snapshot::default()
                }
            }
        };
        let p = &mut self.agent;
        p.chats = data
            .chats
            .into_iter()
            .map(|c| c.restore(&self.library, &data.outputs))
            .collect();
        if p.chats.is_empty() {
            p.chats.push(Chat::default())
        }
        p.outputs = data.outputs;
        p.current = data.current.min(p.chats.len() - 1);
        p.resume_mode();
        p.options = p.chat().settings.clone();
        p.reconcile_reasoning(&self.ai);
        p.menu = Menu::Closed;
        p.mentions = Default::default();
        p.scroll = Default::default();
        p.scroll.scroll_to_bottom();
        p.restore_input = true;
    }
}
impl Panel {
    pub(crate) fn restore_field(&mut self, w: &mut Window, cx: &mut Context<Studio>) {
        if std::mem::take(&mut self.restore_input) {
            let draft = self.chat().draft.clone();
            self.field.update(cx, |f, cx| f.set_value(draft, w, cx));
        }
    }
}

#[core::prelude::v1::test]
fn clean_roundtrip() {
    let mut c = Chat::default();
    c.settings.reasoning = "medium".into();
    let mut task = StoryTask::default();
    task.resolve(ai::Storyboard {
        title: "旅程".into(),
        shots: vec![ai::Shot {
            index: 1,
            prompt: "山".into(),
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap();
    let story = task.result.unwrap();
    let id = story.group_id.clone();
    c.stories.insert(id.clone(), story);
    c.push(Turn {
        expanded: true,
        brand: String::new(),
        story: Some(id.clone()),
        job: None,
        status: "处理中".into(),
        prompt: "画山".into(),
        refs: vec![],
        provider: "model".into(),
        meta: "ok".into(),
        options: Default::default(),
        text: "secret-key".into(),
        images: vec![],
        stop: Arc::new(AtomicBool::new(false)),
        busy: true,
    });
    c.turns[0].options.reasoning = "high".into();
    c.toggle_turn(0);
    let asset = Arc::new(media::local_record(
        std::path::Path::new("sample.png"),
        "sample.png".into(),
        "image",
        "PNG".into(),
        100,
    ));
    let mut item = external::item("image", String::new(), 360., 360.);
    item.asset_id = Some(asset.id.clone());
    c.turns[0].refs.push(Reference {
        frozen: false,
        excerpt: String::new(),
        asset: asset.clone(),
        item,
        gray: true,
    });
    let doc = Arc::new(media::local_record(
        std::path::Path::new("script.pdf"),
        "script.pdf".into(),
        "doc",
        "PDF".into(),
        100,
    ));
    let mut item = external::item("doc", String::new(), 100., 100.);
    item.asset_id = Some(doc.id.clone());
    c.turns[0].refs.push(Reference {
        asset: doc.clone(),
        item,
        gray: false,
        frozen: false,
        excerpt: "片段".into(),
    });
    let item = external::item("note", "原文".into(), 100., 100.);
    c.turns[0].refs.push(Reference {
        asset: note_asset(&item),
        item,
        gray: false,
        frozen: false,
        excerpt: String::new(),
    });
    c.refs = c.turns[0].refs.clone();
    c.turns[0].images.push(asset.clone());
    let snap = Snapshot {
        chats: vec![SavedChat::default(), SavedChat::from(&c)],
        current: 1,
        ..Default::default()
    };
    let raw = encode(&snap, &["secret-key".into()]).unwrap();
    for word in [
        "secret-key",
        "api_key",
        "apiKey",
        "busy",
        "处理中",
        "\"job\"",
        "\"stop\"",
    ] {
        assert!(!raw.contains(word))
    }
    let mut data: Snapshot = serde_json::from_str(&raw).unwrap();
    let lib = Library {
        root: Default::default(),
        assets: vec![asset.clone(), doc],
        folders: vec![],
        index: vec![],
    };
    let chat = data.chats.remove(data.current).restore(&lib, &data.outputs);
    assert!(!chat.busy() && !chat.turns[0].expanded);
    assert_eq!(chat.settings.reasoning, "medium");
    assert_eq!(chat.turns[0].options.reasoning, "high");
    assert_eq!(chat.turns[0].prompt, "画山");
    assert!(chat.turns[0].refs[0].gray);
    assert_eq!(chat.turns[0].refs[0].asset.id, asset.id);
    for refs in [&chat.refs, &chat.turns[0].refs] {
        assert_eq!(refs.len(), 3);
        assert_eq!(refs[1].excerpt, "片段");
        assert_eq!(refs[2].item.note_text, "原文");
        assert_eq!(refs[2].asset.name, "原文");
    }
    let legacy = json!({"chats":[{"refs":[{"item":chat.refs[0].item,"gray":true}]}],"current":0,"outputs":{}});
    let mut old: Snapshot = serde_json::from_value(legacy).unwrap();
    assert!(old.chats[0].settings.reasoning.is_empty());
    let legacy_settings: Options = serde_json::from_value(json!({"quality":"high"})).unwrap();
    assert!(legacy_settings.reasoning.is_empty());
    assert_eq!(
        old.chats.remove(0).restore(&lib, &old.outputs).refs[0]
            .asset
            .id,
        asset.id
    );
    assert_eq!(chat.turns[0].images[0].id, asset.id);
    assert_eq!(chat.stories[&id].plan.title, "旅程");
    assert!(chat.stories[&id].missing());
}

#[core::prelude::v1::test]
fn video_references_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("library");
    std::fs::create_dir(&root).unwrap();
    folio_core::thumbnails::initialize(&root, tmp.path(), &tmp.path().join("app.json"));
    let asset = Arc::new(media::local_record(
        &root.join("movie.mp4"),
        "movie.mp4".into(),
        "video",
        "MP4".into(),
        123,
    ));
    let mut local = external::item("video", String::new(), 320., 180.);
    local.asset_id = Some(asset.id.clone());
    let lib = Library {
        root: Default::default(),
        assets: vec![asset.clone()],
        folders: vec![],
        index: vec![],
    };
    let file = format!("{}.mp4", uuid::Uuid::new_v4());
    let source = json!({"file":file,"name":"external.mp4","bytes":123,"duration":18.0,"width":1920,"height":1080,"fps":"30","codec":"h264"});
    let outside = external::item("video", source.to_string(), 320., 180.);
    let refs = [local, outside].map(|item| Reference {
        asset: attachment_asset(&item, &lib).unwrap(),
        item,
        gray: false,
        frozen: true,
        excerpt: "视频时间轴".into(),
    });
    let json = serde_json::to_string(&save_refs(&refs)).unwrap();
    let restored = restore_refs(serde_json::from_str(&json).unwrap(), &lib);
    assert_eq!(restored.len(), 2);
    assert_eq!(restored[0].asset.id, asset.id);
    assert!(
        std::path::Path::new(&restored[1].asset.abs_path)
            .ends_with(PathBuf::from("board-external").join(file))
    );
    assert_eq!(restored[1].asset.duration_sec, Some(18.));
    assert!(
        restored
            .iter()
            .all(|r| r.frozen && r.excerpt == "视频时间轴" && !r.image())
    );
}

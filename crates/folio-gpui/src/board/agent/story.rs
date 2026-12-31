use super::*;
use folio_core::models::BoardGroup;

fn uid() -> String {
    uuid::Uuid::new_v4().to_string()
}

#[derive(Clone)]
pub(super) struct Story {
    pub plan: ai::Storyboard,
    pub group_id: String,
    pub refs: Vec<Reference>,
    pub(super) rows: Vec<Row>,
}
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Row {
    key: String,
    asset: Option<String>,
}
impl Row {
    // board_items.id is a vault-wide primary key, including manual placement on another board.
    fn ids(&self, b: &Board) -> (String, String) {
        (
            format!("{}-{}-note", b.id, self.key),
            format!("{}-{}-image", b.id, self.key),
        )
    }
}
#[derive(Default)]
pub(super) struct StoryTask {
    pub previous: Option<Story>,
    pub manual: bool,
    pub result: Option<Story>,
    pub reuse: bool,
    pending: Vec<usize>,
}

impl StoryTask {
    pub fn new(previous: Option<Story>, manual: bool) -> Self {
        Self {
            previous,
            manual,
            ..Default::default()
        }
    }
    pub fn resolve(&mut self, mut plan: ai::Storyboard) -> Result<Vec<ai::ImageToolCall>, String> {
        let images = plan.generate_images;
        let mut indices = plan.shots.iter().map(|s| s.index).collect::<Vec<_>>();
        let partial = plan
            .shots
            .iter()
            .all(|s| s.note.trim().is_empty() && s.prompt.trim().is_empty());
        self.reuse = images
            && (partial
                || self
                    .previous
                    .as_ref()
                    .is_some_and(|s| plan.title.is_empty() || plan.title == s.plan.title));
        let story = if self.reuse {
            let s = self.previous.take().ok_or("找不到要补图的故事板")?;
            if indices
                .iter()
                .any(|i| !s.plan.shots.iter().any(|shot| shot.index == *i))
            {
                return Err("故事板中找不到指定镜号".into());
            }
            s
        } else {
            if plan.title.trim().is_empty() {
                plan.title = "故事板".into()
            }
            if plan.shots.is_empty()
                || plan
                    .shots
                    .iter()
                    .any(|s| s.note.trim().is_empty() && s.prompt.trim().is_empty())
            {
                return Err("分镜内容不完整，请重试".into());
            }
            plan.shots.sort_by_key(|s| s.index);
            let rows = plan
                .shots
                .iter()
                .map(|_| Row {
                    key: uid(),
                    asset: None,
                })
                .collect();
            Story {
                plan,
                group_id: uid(),
                refs: vec![],
                rows,
            }
        };
        if indices.is_empty() {
            indices.extend(story.plan.shots.iter().map(|s| s.index))
        }
        let mut calls = vec![];
        if images {
            for (j, shot) in story.plan.shots.iter().enumerate() {
                if !indices.contains(&shot.index) || story.rows[j].asset.is_some() {
                    continue;
                }
                self.pending.push(j);
                calls.push(ai::ImageToolCall {
                    prompt: if shot.prompt.trim().is_empty() {
                        shot.note.clone()
                    } else {
                        shot.prompt.clone()
                    },
                    use_refs: Some(shot.use_refs.clone()),
                    aspect_ratio: Some(shot.aspect_ratio.clone()),
                    count: Some(1),
                    ..Default::default()
                })
            }
        }
        self.result = Some(story);
        Ok(calls)
    }
    pub fn complete(self, refs: Vec<Reference>, images: &[Arc<Asset>]) -> Option<Story> {
        let mut story = self.result?;
        if !self.reuse {
            story.refs = refs
        }
        for (j, a) in self.pending.into_iter().zip(images) {
            story.rows[j].asset = Some(a.id.clone())
        }
        Some(story)
    }
}

impl Story {
    pub fn snapshot(&self, b: &Board, outputs: &HashMap<String, Output>) -> Board {
        let mut copy = b.clone();
        if !self.placed(b) {
            self.place(&mut copy, outputs, (0., 0.));
        }
        let mut ids: Vec<_> = self
            .rows
            .iter()
            .flat_map(|row| {
                let (a, b) = row.ids(&copy);
                [a, b]
            })
            .collect();
        if let Some(group) = copy.groups.iter().find(|g| g.id == self.group_id) {
            ids.extend(group.members.iter().cloned());
        }
        super::super::collage::retain_story(&mut copy, &ids);
        copy.name = self.plan.title.clone();
        copy
    }
    pub(super) fn prompt_for(&self, id: &str) -> Option<String> {
        let (_, shot) = self
            .rows
            .iter()
            .zip(&self.plan.shots)
            .find(|(r, _)| r.asset.as_deref() == Some(id))?;
        Some(
            if shot.prompt.trim().is_empty() {
                &shot.note
            } else {
                &shot.prompt
            }
            .to_owned(),
        )
    }
    pub fn missing(&self) -> bool {
        self.rows.iter().any(|r| r.asset.is_none())
    }
    pub fn imported(&mut self, id: &str, new: &str) {
        for row in &mut self.rows {
            if row.asset.as_deref() == Some(id) {
                row.asset = Some(new.into())
            }
        }
    }
    pub fn placed(&self, b: &Board) -> bool {
        b.groups.iter().any(|g| g.id == self.group_id)
            && self.rows.iter().all(|r| {
                let (note_item_id, image_id) = r.ids(b);
                b.items.iter().any(|i| i.id == note_item_id)
                    && (r.asset.is_none() || b.items.iter().any(|i| i.id == image_id))
            })
    }
    pub fn place(&self, b: &mut Board, outputs: &HashMap<String, Output>, origin: (f64, f64)) {
        self.place_with_notes(b, outputs, origin, |_| {})
    }
    pub(super) fn place_with_notes(
        &self,
        b: &mut Board,
        outputs: &HashMap<String, Output>,
        origin: (f64, f64),
        init: impl Fn(&mut BoardItem),
    ) {
        let mut group = BoardGroup {
            id: self.group_id.clone(),
            name: self.plan.title.clone(),
            members: vec![],
        };
        let mut x = b
            .items
            .iter()
            .map(|i| i.x + i.width + 64.)
            .chain(b.nodes.iter().map(|n| n.x + n.w + 64.))
            .fold(origin.0, f64::max);
        let mut y = origin.1;

        for (j, (row, shot)) in self.rows.iter().zip(&self.plan.shots).enumerate() {
            let (note_item_id, image_id) = row.ids(b);
            let pos = b.items.iter().position(|i| i.id == note_item_id);
            let note = if let Some(k) = pos {
                let n = &mut b.items[k];
                x = n.x;
                if j > 0 {
                    n.y = n.y.max(y)
                }
                n
            } else {
                let title = if shot.title.starts_with('镜') {
                    shot.title.clone()
                } else {
                    format!("镜{} · {}", shot.index, shot.title)
                };
                let body = if shot.note.is_empty() {
                    &shot.prompt
                } else {
                    &shot.note
                };
                let mut n = external::note(format!("{title}\n{body}"));
                init(&mut n);
                n.id = note_item_id.clone();
                n.x = x;
                n.y = y;
                n.z_index = b.items.last().map_or(0, |i| i.z_index + 1);
                b.items.push(n);
                b.items.last_mut().unwrap()
            };
            group.members.push(note.id.clone());
            let (left, top, h) = (note.x + note.width + 20., note.y, note.height);
            y = top + h + 28.;
            if let Some(out) = row.asset.as_ref().and_then(|id| outputs.get(id)) {
                let item = if let Some(k) = b.items.iter().position(|i| i.id == image_id) {
                    &mut b.items[k]
                } else {
                    let mut image = out.item.clone();
                    image.id = image_id.clone();
                    image.z_index = b.items.last().map_or(0, |i| i.z_index + 1);
                    b.items.push(image);
                    b.items.last_mut().unwrap()
                };
                item.x = left;
                item.y = top;
                y = top + h.max(item.height) + 28.;
                group.members.push(item.id.clone());
                if let Some(recipe) = b.recipes.iter_mut().find(|n| n.id == item.id) {
                    recipe.x = left;
                    recipe.y = top
                }
            }
        }
        for row in &self.rows {
            let (_, image_id) = row.ids(b);
            if let Some(out) = row.asset.as_ref().and_then(|id| outputs.get(id))
                && let Some(item) = b.items.iter().find(|i| i.id == image_id).cloned()
                && !b.recipes.iter().any(|n| n.id == item.id)
            {
                out.place(b, &item)
            }
        }
        if let Some(old) = b.groups.iter_mut().find(|g| g.id == group.id) {
            for id in group.members {
                if !old.members.contains(&id) {
                    old.members.push(id)
                }
            }
        } else {
            b.groups.push(group)
        }
    }
}

#[core::prelude::v1::test]
fn paired_rows() {
    for direct in [false, true] {
        let mut b:Board=serde_json::from_value(json!({"id":"a","name":"test","viewport_json":"{}","global_grayscale":false,"items":[]})).unwrap();
        let mut second = b.clone();
        second.id = "b".into();
        let mut task = StoryTask::default();
        let plan = ai::Storyboard {
            title: "旅途".into(),
            generate_images: direct,
            shots: (1..=2)
                .map(|index| ai::Shot {
                    index,
                    prompt: format!("shot {index}"),
                    aspect_ratio: "16:9".into(),
                    ..Default::default()
                })
                .collect(),
        };
        let calls = task.resolve(plan).unwrap();
        assert_eq!(calls.len(), if direct { 2 } else { 0 });
        let mut s = task.result.unwrap();
        let mut outputs = HashMap::new();
        if !direct {
            s.place(&mut b, &outputs, (0., 0.));
            assert_eq!(b.items.len(), 2);
            assert!(b.items.iter().all(|i| i.kind == "note" && i.width == 320.));
            b.items[0].x += 31.;
            let mut fill = StoryTask {
                previous: Some(s.clone()),
                ..Default::default()
            };
            let calls = fill
                .resolve(ai::Storyboard {
                    generate_images: true,
                    shots: vec![ai::Shot {
                        index: 2,
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .unwrap();
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].prompt, "shot 2");
            assert_eq!(fill.pending, vec![1]);
        }
        for (j, r) in s.rows.iter_mut().enumerate() {
            let key = j.to_string();
            r.asset = Some(key.clone());
            outputs.insert(
                key,
                Output {
                    item: external::item("image", String::new(), 480., 270.),
                    recipe: BoardNode::default(),
                    refs: vec![],
                },
            );
        }
        s.place(&mut b, &outputs, (0., 0.));
        s.place(&mut b, &outputs, (0., 0.));
        assert_eq!(s.prompt_for("1").as_deref(), Some("shot 2"));
        s.place(&mut second, &outputs, (0., 0.));
        assert!(
            second
                .items
                .iter()
                .all(|i| b.items.iter().all(|j| j.id != i.id))
        );
        assert_eq!(b.items.len(), 4);
        assert_eq!(b.recipes.len(), 2);
        assert_eq!(b.groups.len(), 1);
        assert_eq!(b.groups[0].members.len(), 4);
        let mut overlay = b.items.iter().find(|i| i.kind == "image").unwrap().clone();
        overlay.id = "overlay".into();
        b.items.push(overlay);
        assert!(
            s.snapshot(&b, &outputs)
                .items
                .iter()
                .any(|i| i.id == "overlay")
        );
        let mut bottom = 0.;
        for r in &s.rows {
            let (note_item_id, image_id) = r.ids(&b);
            let n = b.items.iter().find(|i| i.id == note_item_id).unwrap();
            let image = b.items.iter().find(|i| i.id == image_id).unwrap();
            assert_eq!((image.x, image.y), (n.x + n.width + 20., n.y));
            assert!(b.groups[0].members.contains(&image.id) && b.groups[0].members.contains(&n.id));
            assert!(image.y >= bottom);
            bottom = image.y + image.height + 28.;
        }
    }
}

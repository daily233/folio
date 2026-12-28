use super::*;
impl Studio {
    pub fn selected_asset(&self) -> Option<Arc<Asset>> {
        let id = if self.board.active.is_some() {
            self.board.asset()?
        } else {
            self.selection.current.as_deref()?
        };
        self.library.assets.iter().find(|a| a.id == id).cloned()
    }
    pub fn inspector(
        &mut self,
        current: Option<&Arc<Asset>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut panel = stack()
            .id("details")
            .h_full()
            .w(px(268.))
            .flex_shrink_0()
            .p_3()
            .gap_2()
            .overflow_y_scroll()
            .bg(rgb(0x1d1d22));
        let Some(a) = current else {
            self.editing.clear();
            return panel.child("素材信息");
        };
        if self.editing != a.id {
            self.editing = a.id.clone();
            for (input, value) in [
                (&self.name, a.name.clone()),
                (&self.notes, a.note.clone()),
                (&self.tag, String::new()),
            ] {
                input.update(cx, |i, cx| i.set_value(value, w, cx));
            }
        }
        panel = panel.child(
            div()
                .h(px(145.))
                .flex_shrink_0()
                .child(self.artwork(a, false)),
        );
        let mut palette = bar()
            .gap_0()
            .h(px(14.))
            .flex_shrink_0()
            .rounded_md()
            .overflow_hidden();
        for (i, hex) in a.palette.iter().enumerate() {
            if let Ok(code) = u32::from_str_radix(hex.trim_start_matches('#'), 16) {
                let value = hex.clone();
                palette = palette.child(
                    button(("hex", i), "", cx, move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(value.clone()))
                    })
                    .flex_1()
                    .bg(rgb(code)),
                );
            }
        }
        let mut stars = bar();
        for n in 1usize..=5 {
            let id = a.id.clone();
            let active = n <= a.rating as usize;
            stars = stars.child(
                button(("rate-star", n), "", cx, move |s, _, _| {
                    s.send(Command::Meta(id.clone(), None, None, Some(n as u8)))
                })
                .px_1()
                .child(icon("star").text_color(rgb(if active { 0xfbbf24 } else { 0x868691 }))),
            );
        }
        let pin = a.clone();
        let folder = a.clone();
        panel = panel
            .child(palette)
            .child(Input::new(&self.name))
            .child(
                stars.child(div().flex_1()).child(
                    button("pin", "", cx, move |s, _, _| {
                        s.send(Command::Pin(pin.id.clone(), !pin.pinned))
                    })
                    .child(icon("pin").when(a.pinned, |v| v.text_color(rgb(0x38bdf8))))
                    .when(a.pinned, |b| b.text_color(rgb(0x38bdf8))),
                ),
            )
            .child(
                button(
                    "move",
                    std::path::Path::new(&a.relative_path)
                        .parent()
                        .and_then(|p| p.to_str())
                        .filter(|v| !v.is_empty())
                        .unwrap_or("根目录")
                        .to_owned(),
                    cx,
                    move |s, w, cx| {
                        s.menu(
                            "添加至文件夹",
                            Some(folder.clone()),
                            String::new(),
                            w.mouse_position(),
                            w,
                            cx,
                        )
                    },
                )
                .child(icon("folder"))
                .truncate(),
            );
        let mut tags = bar().flex_wrap();
        for (n, t) in a.tags.iter().enumerate() {
            let q = format!("#{t}");
            let id = a.id.clone();
            let mut next = a.tags.clone();
            next.remove(n);
            tags = tags.child(
                bar()
                    .gap_0()
                    .rounded_md()
                    .bg(rgb(0x303039))
                    .child(button(("tag", n), q.clone(), cx, move |s, w, cx| {
                        s.leave();
                        s.input.update(cx, |i, cx| i.set_value(q.clone(), w, cx))
                    }))
                    .child(
                        button(("untag", n), "", cx, move |s, _, _| {
                            s.send(Command::Meta(id.clone(), Some(next.clone()), None, None))
                        })
                        .px_1()
                        .child(icon("close").size(px(12.))),
                    ),
            );
        }
        panel = panel
            .child(tags)
            .child(Input::new(&self.tag))
            .child(Input::new(&self.notes).h(px(125.)));
        let drive = self
            .db
            .as_ref()
            .and_then(|db| db.get_drive_config().ok())
            .map(|c| c.root_folder_name)
            .unwrap_or_default();
        for (k, v) in [
            ("规格", ui::spec(a)),
            ("创建", a.created_at.clone()),
            ("修改", a.modified_at.clone()),
            ("本地", a.abs_path.clone()),
            (
                "Drive",
                format!("{drive}/{}  ·  {}", a.relative_path, a.sync_status),
            ),
        ] {
            panel = panel.child(
                stack()
                    .flex_shrink_0()
                    .gap_1()
                    .child(div().text_color(rgb(0x9595a0)).child(k))
                    .child(v),
            );
        }
        if let Some(url) = a
            .note
            .lines()
            .filter_map(|l| l.strip_prefix("来源 ").or_else(|| l.strip_prefix("原图 ")))
            .find(|l| l.starts_with("https://") || l.starts_with("http://"))
        {
            let url = url.to_owned();
            panel = panel.child(
                button("source", url.clone(), cx, move |_, _, cx| cx.open_url(&url))
                    .truncate()
                    .text_color(rgb(0x38bdf8)),
            );
        }
        let id = a.id.clone();
        panel.child(self.actions(a, "info", cx).flex_wrap()).child(
            button("trash-asset", "移至回收站", cx, move |s, _, _| {
                s.send(Command::Delete(
                    HashSet::from([id.clone()]),
                    LocalDeleteMode::Trash,
                ))
            })
            .child(icon("delete"))
            .text_color(rgb(0xf78787)),
        )
    }
}

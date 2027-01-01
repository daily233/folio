use super::*;
use folio_core::models::FolderNode;
use interaction::{click_rating, rating_at_x, tick_star};

fn star_icon(rating: u8, n: u8) -> &'static str {
    if rating >= n * 2 {
        "star-fill"
    } else if rating == n * 2 - 1 {
        "star-half"
    } else {
        "star"
    }
}
#[core::prelude::v1::test]
fn half_stars() {
    let row = |rating| [1, 2, 3, 4, 5].map(|n| star_icon(rating, n));
    assert_eq!(row(0), ["star"; 5]);
    assert_eq!(
        row(7),
        ["star-fill", "star-fill", "star-fill", "star-half", "star"]
    );
    assert_eq!(row(10), ["star-fill"; 5]);
    for value in 1..=10 {
        assert_eq!(click_rating(0, value), value);
        assert_eq!(click_rating(value, value), 0);
    }
    assert_eq!(click_rating(7, 8), 8);
}

fn drive_web_url(asset: &Asset, folders: &[FolderNode], root_folder_id: Option<&str>) -> String {
    fn folder<'a>(nodes: &'a [FolderNode], id: &str) -> Option<&'a str> {
        nodes.iter().find_map(|n| {
            if n.id == id {
                n.drive_folder_id.as_deref()
            } else {
                folder(&n.children, id)
            }
        })
    }
    let base = "https://drive.google.com";
    if let Some(id) = asset
        .drive_file_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        return format!("{base}/file/d/{id}/view");
    }
    if let Some(id) = [folder(folders, &asset.folder_id), root_folder_id]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|id| !id.is_empty())
    {
        return format!("{base}/drive/folders/{id}");
    }
    format!("{base}/drive/my-drive")
}

#[core::prelude::v1::test]
fn drive_links() {
    let mut asset = media::local_record(
        std::path::Path::new("a"),
        String::new(),
        "image",
        String::new(),
        0,
    );
    asset.folder_id = "local".into();
    let mut folders = [FolderNode {
        id: "local".into(),
        parent_id: None,
        name: String::new(),
        relative_path: String::new(),
        icon: String::new(),
        color: String::new(),
        drive_folder_id: Some("folder".into()),
        cover_asset_id: None,
        children: vec![],
    }];
    asset.drive_file_id = Some("file".into());
    assert_eq!(
        drive_web_url(&asset, &folders, Some("root")),
        "https://drive.google.com/file/d/file/view"
    );
    asset.drive_file_id = Some(" ".into());
    assert_eq!(
        drive_web_url(&asset, &folders, Some("root")),
        "https://drive.google.com/drive/folders/folder"
    );
    folders[0].drive_folder_id = Some(String::new());
    assert_eq!(
        drive_web_url(&asset, &folders, Some("root")),
        "https://drive.google.com/drive/folders/root"
    );
    assert_eq!(
        drive_web_url(&asset, &folders, None),
        "https://drive.google.com/drive/my-drive"
    );
}

const COLORS: [u32; 9] = [
    0x7dd3fc, 0xc4b5fd, 0x6ee7b7, 0xfcd34d, 0xfda4af, 0x67e8f9, 0xfdba74, 0xa5b4fc, 0xf0abfc,
];
impl Studio {
    pub fn tag_color(&self, tag: &str) -> (usize, u32) {
        let index = self.tag_colors.get(tag).copied().unwrap_or_else(|| {
            tag.bytes()
                .fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619))
                as usize
        }) % COLORS.len();
        (index, COLORS[index])
    }

    pub fn selected_asset(&self) -> Option<Arc<Asset>> {
        let id = if self.board.active.is_some() {
            return board::external::resolve(self.board.current()?, &self.library);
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
        let mut shell = stack()
            .id("details")
            .h_full()
            .w(px(268.))
            .flex_shrink_0()
            .bg(rgb(0x1d1d22))
            .border_l_1()
            .border_color(rgba(0xffffff14));
        let mut panel = stack()
            .id("inspector-scroll")
            .flex_1()
            .p_3()
            .gap_3()
            .min_h_0();
        let board = self.board.active.is_some();
        if let Some(a) = current
            && self.board.current().is_some_and(board::external::external)
        {
            return shell
                .child(ui::vertical(
                    ui::fill(),
                    &self.bars.inspector,
                    panel
                        .child(ui::heading("外部 · 尚未入库"))
                        .child(a.name.clone())
                        .child(ui::spec(a))
                        .child("原件保存在画布缓存中。右键可导入素材库。"),
                ))
                .child(footer("从画布移除", cx, |s, w, cx| {
                    s.action("移除", w, cx)
                }));
        }
        let ids = if let Some(b) = &self.board.active {
            b.items
                .iter()
                .filter(|i| self.board.selected.ids.contains(&i.id))
                .filter_map(|i| i.asset_id.clone())
                .collect()
        } else {
            self.selection.ids.clone()
        };
        let count = ids.len();
        let assets: Vec<_> = if count > 1 {
            self.library
                .assets
                .iter()
                .filter(|a| ids.contains(&a.id))
                .cloned()
                .collect()
        } else {
            vec![]
        };
        let current = current.or_else(|| assets.first());
        let Some(a) = current else {
            self.leave_details(cx);
            return shell.child(
                stack()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(
                        icon(if board { "board" } else { "image" })
                            .size(px(26.))
                            .opacity(0.45),
                    )
                    .child(ui::heading("选择素材查看详情")),
            );
        };
        if count > 1 {
            let single = self.single;
            shell = shell.child(
                bar()
                    .p_3()
                    .justify_between()
                    .border_b_1()
                    .border_color(rgba(0xffffff14))
                    .child(format!("已选 {count} 项"))
                    .child(
                        button(
                            "inspect-mode",
                            if single {
                                "批量操作"
                            } else {
                                "查看单条"
                            },
                            cx,
                            |s, _, _| s.single ^= true,
                        )
                        .bg(rgb(0x283843))
                        .text_color(rgb(0x7dd3fc)),
                    ),
            );
            if !single {
                self.leave_details(cx);
                let total: u64 = assets.iter().map(|v| v.size_bytes).sum();
                let mut groups = std::collections::BTreeMap::new();
                for item in &assets {
                    *groups.entry(item.format.clone()).or_insert(0usize) += 1
                }
                let mut summary = ui::inset().p_3().child(ui::heading("所选素材")).child(
                    div()
                        .text_lg()
                        .child(format!("{:.2} MB", total as f64 / 1048576.)),
                );
                for (fmt, n) in groups {
                    summary = summary.child(bar().justify_between().child(fmt).child(n.to_string()))
                }
                let ids = Arc::new(ids);
                let mut actions = ui::inset().p_2();
                for label in ["添加至文件夹", "加入画布"] {
                    let target = ids.clone();
                    actions = actions.child(ui::action_button(label, label, cx, move |s, w, cx| {
                        s.destination(label, target.clone(), w, cx)
                    }))
                }
                return shell
                    .child(ui::vertical(
                        ui::fill(),
                        &self.bars.inspector,
                        panel.child(summary).child(actions),
                    ))
                    .child(if board {
                        footer("从画布移除", cx, |s, w, cx| s.action("移除", w, cx))
                    } else {
                        footer(
                            if self.modes.1 == LocalDeleteMode::Permanent {
                                "永久删除所选…"
                            } else {
                                "将所选移至回收站"
                            },
                            cx,
                            move |s, _, _| s.request_delete((*ids).clone(), None),
                        )
                    });
            }
            let pos = assets.iter().position(|v| v.id == a.id).unwrap_or_default();
            let mut nav = bar().justify_between();
            for (key, ix) in [
                ("left", (pos + count - 1) % count),
                ("right", (pos + 1) % count),
            ] {
                let id = assets[ix].id.clone();
                if key == "right" {
                    nav = nav.child(format!("{} / {count}", pos + 1));
                }
                nav = nav.child(
                    button(key, "", cx, move |s, _, _| {
                        if let Some(b) = &s.board.active {
                            s.board.selected.current = b
                                .items
                                .iter()
                                .find(|i| {
                                    s.board.selected.ids.contains(&i.id)
                                        && i.asset_id.as_ref() == Some(&id)
                                })
                                .map(|i| i.id.clone());
                        } else {
                            s.selection.current = Some(id.clone());
                            s.reveal = true;
                        }
                    })
                    .child(icon(key)),
                );
            }
            panel = panel.child(nav);
        }
        let meta = folio_core::models::parse_asset_note_meta(&a.note, a.source_url.as_deref());
        if self.editing != a.id {
            self.leave_details(cx);
            self.details.saved = meta.body.clone();
            self.editing = a.id.clone();
            for (input, value) in [
                (&self.name, a.name.clone()),
                (&self.notes, meta.body.clone()),
                (&self.tag, String::new()),
            ] {
                input.update(cx, |i, cx| i.set_value(value, w, cx));
            }
        }
        let thumb = stack()
            .rounded_lg()
            .overflow_hidden()
            .flex_shrink_0()
            .bg(rgb(0x141418))
            .child(
                div()
                    .h(px(136.))
                    .flex_shrink_0()
                    .child(self.artwork(a, false)),
            );
        let mut palette = bar()
            .gap_0()
            .w_full()
            .min_w_0()
            .h(px(18.))
            .flex_shrink_0()
            .overflow_hidden();
        for (i, hex) in a.palette.iter().enumerate() {
            if let Ok(code) = u32::from_str_radix(hex.trim_start_matches('#'), 16) {
                let bright = code.to_be_bytes().map(|v| v.saturating_add(20));
                let value = hex.clone();
                palette = palette.child(
                    ui::button_base(("hex", i), "", cx, move |s, w, cx| {
                        s.leave();
                        s.filter = Filter::All;
                        s.title = "全部".into();
                        s.query.clear();
                        s.input.update(cx, |i, cx| i.set_value("", w, cx));
                        s.filters = controls::Filters {
                            open: true,
                            color: Some(search::ColorFilter {
                                rgb: code,
                                tolerance: 36,
                            }),
                            ..Default::default()
                        };
                        s.scroll = Default::default();
                        s.refresh()
                    })
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                            s.toast = Some(("已复制色值", std::time::Instant::now()));
                            cx.notify();
                        }),
                    )
                    .tooltip(|w, cx| {
                        gpui_component::tooltip::Tooltip::new("点击搜索同色系素材 · 右键复制色值")
                            .build(w, cx)
                    })
                    .flex_1()
                    .min_w_0()
                    .px_0()
                    .h_full()
                    .rounded_none()
                    .bg(rgb(code))
                    .hover(|b| {
                        b.flex_basis(px(9.))
                            .bg(rgb(u32::from_be_bytes(bright) & 0xffffff))
                            .border_1()
                            .border_color(rgb(0xffffff))
                    }),
                );
            }
        }
        let id = a.id.clone();
        let saved = self.pending_ratings.get(&id).map_or(a.rating, |p| p.value);
        let preview = self.details.star_hover.unwrap_or(saved);
        let mut strip = div()
            .id("rating-stars")
            .flex()
            .relative()
            .cursor_pointer()
            .w(px(120.))
            .h(px(28.))
            .flex_shrink_0()
            .child(board::measure(self.details.star_region.clone()))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                let hover = s.details.rating_at(e.position);
                if s.details.star_hover != hover {
                    s.details.star_hover = hover;
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|s, inside: &bool, _, cx| {
                if !inside {
                    s.details.star_hover = None;
                    s.details.star_phase = 0.;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let Some(target) = s.details.rating_at(e.position) else {
                        return;
                    };
                    let current = s.pending_ratings.get(&id).map_or(saved, |p| p.value);
                    let rating = click_rating(current, target);
                    s.details.star_hover = None;
                    s.details.star_phase = 0.;
                    if s.tx
                        .send(Command::Meta(id.clone(), None, None, Some(rating)))
                        .is_ok()
                    {
                        s.pending_ratings
                            .entry(id.clone())
                            .or_default()
                            .push(rating);
                    } else {
                        s.error("资产库不可用");
                    }
                    cx.notify();
                }),
            );
        for n in 1u8..=5 {
            let glyph = star_icon(preview, n);
            let pulse = if self.details.star_hover.is_some_and(|v| v.div_ceil(2) == n) {
                (1. - self.details.star_phase.cos()) * 0.5
            } else {
                0.
            };
            let gold = 0xfbbf24
                + (((3. * pulse).round() as u32) << 16)
                + (((49. * pulse).round() as u32) << 8)
                + (102. * pulse).round() as u32;
            strip = strip.child(
                bar().w(px(24.)).h_full().justify_center().child(
                    icon(glyph)
                        .size(px(18. + 1.5 * pulse))
                        .text_color(rgb(if glyph == "star" { 0x868691 } else { gold })),
                ),
            );
        }
        let pin = a.clone();
        let folder = a.clone();
        panel = panel
            .child(thumb.when(!a.palette.is_empty(), |b| b.child(palette)))
            .child(
                bar().child(self.filename(&a.name, w, cx)).child(
                    button("pin", "", cx, move |s, _, _| {
                        s.send(Command::Pin(pin.id.clone(), !pin.pinned))
                    })
                    .child(
                        icon(controls::action_icon("置顶"))
                            .when(a.pinned, |i| i.text_color(rgb(0x38bdf8))),
                    ),
                ),
            )
            .child(
                bar().child(ui::heading("文件夹").w(px(46.))).child(
                    button("move", "", cx, move |s, w, cx| {
                        s.menu(
                            "添加至文件夹",
                            Some(folder.clone()),
                            String::new(),
                            w.mouse_position(),
                            w,
                            cx,
                        )
                    })
                    .flex_1()
                    .min_w_0()
                    .bg(rgb(0x15151a))
                    .child(icon(controls::action_icon("添加至文件夹")))
                    .child(
                        div().flex_1().min_w_0().truncate().child(
                            a.relative_path
                                .rsplit_once('/')
                                .map_or("根目录", |p| p.0)
                                .to_owned(),
                        ),
                    )
                    .child(icon("down").size(px(12.))),
                ),
            );
        let mut tags = bar().flex_wrap();
        for (n, t) in a.tags.iter().enumerate() {
            let q = if t.contains(char::is_whitespace) {
                format!("#\"{t}\"")
            } else {
                format!("#{t}")
            };
            let id = a.id.clone();
            let mut next = a.tags.clone();
            next.remove(n);
            let (index, color) = self.tag_color(t);
            let tag = t.clone();
            tags = tags.child(
                bar()
                    .gap_0()
                    .rounded_full()
                    .max_w_full()
                    .overflow_hidden()
                    .bg(rgba(color << 8 | 0x18))
                    .border_1()
                    .border_color(rgba(color << 8 | 0x55))
                    .text_color(rgb(color))
                    .child(
                        button(("color", n), "", cx, move |s, _, _| {
                            let next = (index + 1) % COLORS.len();
                            if let Some(db) = &s.db {
                                match db.set_tag_color(&tag, next) {
                                    Ok(()) => {
                                        s.tag_colors.insert(tag.clone(), next);
                                    }
                                    Err(e) => s.error(e),
                                }
                            }
                        })
                        .px_1()
                        .child(div().size(px(9.)).rounded_full().bg(rgb(color))),
                    )
                    .child(
                        button(("tag", n), "", cx, move |s, w, cx| {
                            s.leave();
                            s.input.update(cx, |i, cx| i.set_value(q.clone(), w, cx))
                        })
                        .flex_shrink()
                        .min_w_0()
                        .child(div().min_w_0().truncate().child(format!("#{t}"))),
                    )
                    .child(
                        button(("untag", n), "", cx, move |s, _, _| {
                            s.send(Command::Meta(id.clone(), Some(next.clone()), None, None))
                        })
                        .px_1()
                        .child(icon("close").size(px(12.))),
                    ),
            );
        }
        let mut info = stack().gap_1().flex_shrink_0();
        let show = !meta.title.is_empty() || !meta.author.is_empty() || !meta.source.is_empty();
        for (key, value) in [
            ("标题", meta.title),
            ("作者", meta.author),
            ("来源", meta.source),
        ] {
            if value.is_empty() {
                continue;
            }
            let row = bar().child(ui::heading(key));
            info = info.child(
                if key == "来源" && (value.starts_with("https://") || value.starts_with("http://"))
                {
                    let label = value.clone();
                    row.child(
                        button("source", "", cx, move |_, _, cx| cx.open_url(&value))
                            .min_w_0()
                            .flex_shrink()
                            .text_color(rgb(0x7dd3fc))
                            .child(div().truncate().child(label)),
                    )
                } else {
                    row.child(div().min_w_0().flex_1().child(value))
                },
            );
        }
        panel = panel
            .child(
                tags.child(
                    div()
                        .w(px(98.))
                        .child(Input::new(&self.tag).appearance(false)),
                ),
            )
            .when(show, |d| d.child(info))
            .child(
                stack()
                    .gap_1()
                    .flex_shrink_0()
                    .child(ui::heading("备注"))
                    .child(board::mentions::note_frame(&self.notes, false, cx)),
            )
            .child(div().flex_shrink_0().h(px(1.)).bg(rgba(0xffffff14)));
        if !board
            && self.preview
            && !self.player.compare
            && let Some(list) = self.mark_list(a, w, cx)
        {
            panel = panel
                .child(list)
                .child(div().flex_shrink_0().h(px(1.)).bg(rgba(0xffffff14)));
        }
        let mut table = stack()
            .gap_2()
            .flex_shrink_0()
            .child(
                bar()
                    .justify_between()
                    .child(ui::heading("评分"))
                    .child(strip),
            )
            .child(
                bar()
                    .justify_between()
                    .child(ui::heading("类型"))
                    .child(ui::format_badge(a)),
            );
        let date = |v: &str| v.split('.').next().unwrap_or_default().to_string();
        for (k, v) in [
            ("编码", a.codec.clone().unwrap_or_default()),
            ("规格", ui::dimensions(a)),
            ("大小", ui::size_label(a)),
            ("创建时间", date(&a.created_at)),
            ("修改时间", date(&a.modified_at)),
        ] {
            table = table.child(
                bar().child(ui::heading(k).w(px(60.))).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_right()
                        .text_xs()
                        .truncate()
                        .child(if v.is_empty() { "—".into() } else { v }),
                ),
            );
        }
        let drive = self
            .db
            .as_ref()
            .and_then(|db| db.get_drive_config().ok())
            .unwrap_or_default();
        let (label, tint) = match a.sync_status.as_str() {
            "synced" => ("已同步", 0x34d399),
            "error" | "failed" => ("同步失败", 0xfb7185),
            "local" => ("仅本地", 0x989cab),
            _ => ("待同步", 0x38bdf8),
        };
        let mut mirror = ui::inset().p_3().gap_2().child(
            bar()
                .child(div().size(px(7.)).rounded_full().bg(rgb(tint)))
                .child(label)
                .child(div().flex_1())
                .child(ui::heading("镜像路径")),
        );
        let local = a.abs_path.clone();
        let path = format!("{}/{}", drive.root_folder_name, a.relative_path);
        let url = drive_web_url(a, &self.library.folders, drive.root_folder_id.as_deref());
        mirror = mirror
            .child(
                bar().child(ui::heading("本地").w(px(36.))).child(
                    button("local-path", "", cx, move |s, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(local.clone()));
                        s.toast = Some(("已复制路径", std::time::Instant::now()))
                    })
                    .flex_1()
                    .min_w_0()
                    .h(px(20.))
                    .px_0()
                    .child(icon(controls::action_icon("复制文件路径")))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .child(a.abs_path.clone()),
                    ),
                ),
            )
            .child(
                bar()
                    .child(
                        button("drive-link", "", cx, move |_, _, cx| cx.open_url(&url))
                            .tooltip(|w, cx| {
                                gpui_component::tooltip::Tooltip::new("在 Google Drive 中打开")
                                    .build(w, cx)
                            })
                            .flex_1()
                            .min_w_0()
                            .px_0()
                            .text_color(rgb(0x7dd3fc))
                            .child("Drive")
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .child(path.clone()),
                            )
                            .child(icon("open")),
                    )
                    .child(
                        button("copy-drive", "", cx, move |s, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
                            s.toast = Some(("已复制路径", std::time::Instant::now()))
                        })
                        .px_1()
                        .child(icon(controls::action_icon("复制文件路径"))),
                    ),
            );
        if !meta.original.is_empty() {
            let url = meta.original;
            let copy = url.clone();
            let label = url.clone();
            table = table.child(
                bar()
                    .child(ui::heading("原图链接"))
                    .child(
                        button("original-link", "", cx, move |_, _, cx| {
                            if url.starts_with("https://") || url.starts_with("http://") {
                                cx.open_url(&url)
                            }
                        })
                        .flex_1()
                        .min_w_0()
                        .text_color(rgb(0x7dd3fc))
                        .child(div().truncate().child(label)),
                    )
                    .child(
                        button("copy-url", "", cx, move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                        })
                        .child(icon(controls::action_icon("复制链接"))),
                    ),
            );
        }
        panel = panel
            .child(table)
            .child(mirror.child(self.actions(a, "info", cx)));
        let id = a.id.clone();
        shell
            .child(ui::vertical(ui::fill(), &self.bars.inspector, panel))
            .child(footer(
                if self.modes.1 == LocalDeleteMode::Permanent {
                    "永久删除…"
                } else {
                    "移至回收站"
                },
                cx,
                move |s, _, _| s.request_delete(HashSet::from([id.clone()]), None),
            ))
    }
}
fn footer(
    label: &'static str,
    cx: &Context<Studio>,
    action: impl Fn(&mut Studio, &mut Window, &mut Context<Studio>) + 'static,
) -> Div {
    stack()
        .flex_shrink_0()
        .border_t_1()
        .border_color(rgba(0xffffff14))
        .p_2()
        .child(
            ui::button_base("trash-asset", "", cx, action)
                .justify_center()
                .text_color(rgb(0xfb7185))
                .hover(|b| b.bg(rgba(0xfb718518)).text_color(rgb(0xfda4af)))
                .child(icon("delete").text_color(rgb(0xfb7185)))
                .child(label),
        )
}

#[derive(Default)]
pub(crate) struct Details {
    star_region: board::Region,
    star_hover: Option<u8>,
    star_phase: f32,
    region: board::Region,
    width: f32,
    elapsed: f32,
    offset: f32,
    last: Option<std::time::Instant>,
    hover: bool,
    pub renaming: bool,
    pub expanded: bool,
    pub saved: String,
}
fn offset(distance: f32, time: f32) -> f32 {
    if distance <= 0. {
        return 0.;
    }
    let half = 1.5 + distance / 26.;
    let phase = time % (2. * half);
    let shift = ((phase % half - 1.5) * 26.).clamp(0., distance);
    if phase < half {
        shift
    } else {
        distance - shift
    }
}
fn advance(elapsed: f32, delta: f32, hover: bool) -> f32 {
    if hover { elapsed } else { elapsed + delta }
}
fn toggle_expansion(open: &mut bool) -> bool {
    *open = !*open;
    *open
}
fn rename_click(clicks: usize) -> bool {
    clicks == 2
}
fn finish_rename(active: &mut bool, commit: bool) -> bool {
    std::mem::take(active) && commit
}
impl Details {
    fn rating_at(&self, p: Point<Pixels>) -> Option<u8> {
        let bounds = self.star_region.get();
        rating_at_x((p.x - bounds.origin.x).into(), bounds.size.width.into())
    }
    pub fn tick(&mut self) -> bool {
        let animate = tick_star(self.star_hover, &mut self.star_phase);
        self.tick_filename() || animate
    }
    fn tick_filename(&mut self) -> bool {
        let visible = f32::from(self.region.get().size.width);
        let distance = self.width - visible;
        if self.renaming || self.expanded || visible <= 0. || distance <= 0. {
            self.last = None;
            if distance <= 0. {
                self.elapsed = 0.;
                return std::mem::take(&mut self.offset) != 0.;
            }
            return false;
        }
        let now = std::time::Instant::now();
        let delta = self
            .last
            .replace(now)
            .map_or(0., |last| now.duration_since(last).as_secs_f32());
        self.elapsed = advance(self.elapsed, delta, self.hover);
        let next = offset(distance, self.elapsed);
        std::mem::replace(&mut self.offset, next) != next
    }
}
impl Studio {
    pub(crate) fn start_rename(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.library.assets.iter().find(|a| a.id == self.editing) else {
            return;
        };
        let name = a.name.clone();
        self.details.renaming = true;
        self.details.hover = false;
        self.name.update(cx, |i, cx| {
            i.set_value(name, w, cx);
            i.focus(w, cx)
        });
        cx.notify()
    }
    pub(crate) fn end_rename(&mut self, commit: bool, cx: &mut Context<Self>) {
        if finish_rename(&mut self.details.renaming, commit)
            && let Some(a) = self.library.assets.iter().find(|a| a.id == self.editing)
        {
            let value = self.name.read(cx).value().to_string();
            let name = value.trim();
            if !name.is_empty() && name != a.name {
                self.send(Command::Relocate(a.id.clone(), Some(name.into()), None))
            }
        }
        cx.notify()
    }
    pub(crate) fn save_notes(&mut self, cx: &Context<Self>) {
        let value = self
            .notes_expanded
            .as_ref()
            .unwrap_or(&self.notes)
            .read(cx)
            .value()
            .to_string();
        if value == self.details.saved {
            return;
        }
        if let Some(a) = self.library.assets.iter().find(|a| a.id == self.editing) {
            let meta = folio_core::models::parse_asset_note_meta(&a.note, a.source_url.as_deref());
            self.send(Command::Meta(
                a.id.clone(),
                None,
                Some(meta.merge(&value)),
                None,
            ));
            self.details.saved = value;
        }
    }
    pub(crate) fn leave_details(&mut self, cx: &mut Context<Self>) {
        if self.editing.is_empty() {
            return;
        }
        self.save_notes(cx);
        self.notes_expanded = None;
        if self.details.renaming {
            self.end_rename(true, cx)
        }
        self.editing.clear();
        self.details = Default::default();
    }
    pub(crate) fn toggle_notes(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if ime::marked(w, cx) {
            return;
        }
        self.details.hover = false;
        if toggle_expansion(&mut self.details.expanded) {
            let field = board::mentions::expanded_field(&self.notes, w, cx);
            cx.subscribe_in(&field, w, |s, input, event: &InputEvent, w, cx| {
                if matches!(event, InputEvent::Change) && s.notes_expanded.as_ref() == Some(input) {
                    board::mentions::mirror(input, &s.notes, w, cx);
                }
            })
            .detach();
            self.notes_expanded = Some(field.clone());
            let cursor = self.notes.read(cx).cursor_position();
            field.update(cx, |i, cx| i.set_cursor_position(cursor, w, cx));
        } else {
            if let Some(field) = self.notes_expanded.take() {
                board::mentions::mirror(&field, &self.notes, w, cx);
            }
            self.save_notes(cx);
            w.focus(&self.focus)
        }
        cx.notify()
    }
    fn filename(&mut self, name: &str, w: &Window, cx: &Context<Self>) -> Div {
        let shell = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .h(px(30.));
        if self.details.renaming {
            return shell.child(Input::new(&self.name));
        }
        let style = w.text_style();
        self.details.width = f32::from(
            w.text_system()
                .layout_line(name, px(14.), &[style.to_run(name.len())], None)
                .width,
        );
        shell
            .child(board::measure(self.details.region.clone()))
            .child(
                div()
                    .id("details-name")
                    .size_full()
                    .overflow_hidden()
                    .min_w_0()
                    .on_hover(cx.listener(|s, hover: &bool, _, _| s.details.hover = *hover))
                    .tooltip(|w, cx| {
                        gpui_component::tooltip::Tooltip::new("双击重命名").build(w, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, e: &MouseDownEvent, w, cx| {
                            if rename_click(e.click_count) {
                                cx.stop_propagation();
                                w.prevent_default();
                                s.start_rename(w, cx)
                            }
                        }),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(-self.details.offset))
                            .w(px(self.details.width + 1.))
                            .h_full()
                            .flex()
                            .items_center()
                            .whitespace_nowrap()
                            .text_size(px(14.))
                            .child(name.to_owned()),
                    ),
            )
    }
}
#[core::prelude::v1::test]
fn drawer_transitions() {
    for t in [0., 2., 4., 6.] {
        assert_eq!(offset(-1., t), 0.);
        assert_eq!(offset(0., t), 0.)
    }
    assert_eq!(
        [1., 2.5, 4., 6., 7.].map(|t| offset(52., t)),
        [0., 26., 52., 26., 0.]
    );
    assert_eq!(advance(2., 1., true), 2.);
    assert!(!rename_click(1));
    let mut editing = rename_click(2);
    assert!(finish_rename(&mut editing, true));
    assert!(!finish_rename(&mut editing, true));
    editing = rename_click(2);
    assert!(!finish_rename(&mut editing, false) && !editing);
    let mut open = false;
    assert!(toggle_expansion(&mut open));
    assert!(!toggle_expansion(&mut open));
    let m = folio_core::models::parse_asset_note_meta("标题 A\n作者 B\n旧", None);
    assert_eq!(m.merge("新"), "标题 A\n作者 B\n新");
}

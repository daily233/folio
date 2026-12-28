use super::*;
use folio_core::documents::{DocumentPreview, preview};

#[derive(Default)]
pub struct Reader {
    key: String,
    data: Option<Arc<DocumentPreview>>,
    sheet: usize,
    page: usize,
    count: usize,
    zoom: i32,
    text: bool,
    pending: Option<usize>,
    pages: std::collections::VecDeque<(usize, Arc<RenderImage>)>,
}
fn step(page: usize, delta: isize, total: usize) -> usize {
    page.saturating_add_signed(delta)
        .min(total.saturating_sub(1))
}
#[cfg(windows)]
fn raster(path: String, index: usize) -> anyhow::Result<(usize, Arc<RenderImage>)> {
    use windows::{
        Data::Pdf::PdfDocument,
        Storage::{
            StorageFile,
            Streams::{DataReader, InMemoryRandomAccessStream},
        },
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        core::HSTRING,
    };
    // Each job owns its MTA thread. Drop all WinRT objects before uninitializing it.
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { RoUninitialize() }
        }
    }
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let _apt = Apartment;
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_str()))?.join()?;
    let doc = PdfDocument::LoadFromFileAsync(&file)?.join()?;
    let count = doc.PageCount()? as usize;
    anyhow::ensure!(index < count, "页码超出范围");
    let page = doc.GetPage(index as u32)?;
    let stream = InMemoryRandomAccessStream::new()?;
    page.RenderToStreamAsync(&stream)?.join()?;
    page.Close()?;
    let n = u32::try_from(stream.Size()?)?;
    anyhow::ensure!(n <= 64 << 20, "页面过大");
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    anyhow::ensure!(reader.LoadAsync(n)?.join()? == n, "页面读取不完整");
    let mut bytes = vec![0; n as usize];
    reader.ReadBytes(&mut bytes)?;
    let mut pixels = image::load_from_memory(&bytes)?.into_rgba8();
    for p in pixels.pixels_mut() {
        p.0.swap(0, 2);
    }
    Ok((
        count,
        Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])),
    ))
}
#[cfg(not(windows))]
fn raster(_: String, _: usize) -> anyhow::Result<(usize, Arc<RenderImage>)> {
    anyhow::bail!("当前平台仅支持正文")
}
fn cells<'a>(values: impl Iterator<Item = &'a str>) -> Div {
    values.fold(bar().flex_shrink_0(), |d, v| {
        d.child(
            div()
                .w(px(155.))
                .flex_shrink_0()
                .bg(rgb(0x292932))
                .p_2()
                .child(v.to_owned()),
        )
    })
}
impl Studio {
    pub fn document(&mut self, a: &Arc<Asset>, w: &Window, cx: &mut Context<Self>) -> Div {
        let path = a.abs_path.clone();
        let key = format!("{path}:{}", a.modified_at);
        if self.reader.key != key {
            for (_, pic) in self.reader.pages.drain(..) {
                cx.drop_image(pic, None);
            }
            self.reader = Reader {
                key: key.clone(),
                zoom: 100,
                text: !cfg!(windows),
                ..Default::default()
            };
            let file = path.clone();
            self.background(
                move || Ok((key, preview(file.as_ref()))),
                |s, (key, d), _| {
                    if s.reader.key != key {
                        return;
                    }
                    match d {
                        Ok(data) => {
                            s.reader.count = data.page_count.unwrap_or(0);
                            s.reader.data = Some(Arc::new(data))
                        }
                        Err(e) => {
                            s.error(e);
                            s.reader.data = Some(Default::default())
                        }
                    }
                },
            );
        }
        let context = a.clone();
        let mut panel = stack().flex_1().min_w_0().gap_2().on_mouse_down(
            MouseButton::Right,
            cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                cx.stop_propagation();
                s.menu(
                    "预览素材",
                    Some(context.clone()),
                    String::new(),
                    e.position,
                    w,
                    cx,
                )
            }),
        );
        let Some(d) = self.reader.data.clone() else {
            return panel.child("读取中…");
        };
        let pdf = a.format == "PDF";
        let mut tools = bar().flex_wrap().child(format!(
            "{}  {}  {} 字 · {} 行 {}",
            d.title.as_deref().unwrap_or(""),
            d.author.as_deref().unwrap_or(""),
            d.char_count.unwrap_or(0),
            d.line_count.unwrap_or(0),
            if d.truncated { "预览已截断" } else { "" }
        ));
        if pdf {
            tools = tools.child(format!("共 {} 页", self.reader.count));
            if cfg!(windows) {
                tools = tools.child(button(
                    "switch",
                    if self.reader.text {
                        "页面视图"
                    } else {
                        "正文文本"
                    },
                    cx,
                    |s, _, _| s.reader.text ^= true,
                ));
            }
        }
        let mut body = stack().id("paper").flex_1().gap_1().overflow_scroll().p_2();
        if pdf && !self.reader.text {
            let i = self.reader.page;
            for (name, delta) in [("上一页", -1), ("下一页", 1)] {
                tools = tools.child(button(name, name, cx, move |s, _, _| {
                    s.reader.page = step(s.reader.page, delta, s.reader.count)
                }));
                if delta < 0 {
                    tools = tools.child(format!("{} / {}", i + 1, self.reader.count));
                }
            }
            tools = tools
                .child(
                    button("minus", "", cx, |s, _, _| {
                        s.reader.zoom = (s.reader.zoom - 10).max(20)
                    })
                    .child(icon("minus")),
                )
                .child(button(
                    "zoom",
                    format!("{}%", self.reader.zoom),
                    cx,
                    |s, _, _| s.reader.zoom = 100,
                ))
                .child(
                    button("plus", "", cx, |s, _, _| {
                        s.reader.zoom = (s.reader.zoom + 10).min(400)
                    })
                    .child(icon("add")),
                )
                .child(button("fit", "适应宽度", cx, |s, _, _| {
                    s.reader.zoom = 100
                }));
            if let Some((_, pic)) = self.reader.pages.iter().find(|(j, _)| *j == i) {
                let size = pic.size(0);
                let width = (f32::from(w.viewport_size().width)
                    - 40.
                    - if self.left { 228. } else { 0. }
                    - if self.right { 268. } else { 0. })
                .max(100.)
                    * self.reader.zoom as f32
                    / 100.;
                body = body.child(img(pic.clone()).flex_shrink_0().w(px(width)).h(px(width
                    * i32::from(size.height) as f32
                    / i32::from(size.width) as f32)));
            } else if self.reader.pending.is_none() {
                self.reader.pending = Some(i);
                let key = self.reader.key.clone();
                self.background(
                    move || Ok(raster(path, i)),
                    move |s, result, cx| {
                        if key != s.reader.key {
                            return;
                        }
                        s.reader.pending = None;
                        match result {
                            Ok((count, pic)) => {
                                s.reader.count = count;
                                s.reader.pages.push_back((i, pic));
                                if s.reader.pages.len() > 4 {
                                    if let Some((_, old)) = s.reader.pages.pop_front() {
                                        cx.drop_image(old, None);
                                    }
                                }
                            }
                            Err(e) => {
                                s.reader.text = true;
                                s.error(e)
                            }
                        }
                    },
                );
            }
        } else if let Some(sheet) = d.sheets.get(self.reader.sheet) {
            for (i, tab) in d.sheets.iter().enumerate() {
                tools = tools.child(
                    button(("sheet", i), tab.name.clone(), cx, move |s, _, _| {
                        s.reader.sheet = i
                    })
                    .when(i == self.reader.sheet, |v| v.bg(rgb(0x365065))),
                );
            }
            tools = tools.child(format!(
                "{} 行 × {} 列 {}",
                sheet.total_rows,
                sheet.total_cols,
                if sheet.truncated { "已截断" } else { "" }
            ));
            body = body.children(
                sheet
                    .rows
                    .iter()
                    .map(|r| cells(r.iter().map(String::as_str))),
            );
        } else {
            let copy = d.clone();
            tools = tools.child(button("copy", "复制正文", cx, move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy.text_content.clone()))
            }));
            if d.kind == "docx" {
                tools = tools.child(div().w(px(150.)).child(Input::new(&self.doc_filter)));
                let filter = self.doc_filter.read(cx).value().to_lowercase();
                let mut paragraphs = d.paragraphs.iter().peekable();
                while let Some(p) = paragraphs.next() {
                    if let Some(row) = p.row {
                        let mut values = vec![p.text.clone()];
                        let mut cell = p.cell;
                        while let Some(next) = paragraphs.next_if(|v| v.row == Some(row)) {
                            if cell == next.cell {
                                values
                                    .last_mut()
                                    .unwrap()
                                    .push_str(&format!("\n{}", next.text));
                            } else {
                                values.push(next.text.clone());
                                cell = next.cell;
                            }
                        }
                        if values.iter().any(|v| v.to_lowercase().contains(&filter)) {
                            body = body.child(cells(values.iter().map(String::as_str)));
                        }
                    } else if p.text.to_lowercase().contains(&filter) {
                        body = body.child(
                            div()
                                .flex_shrink_0()
                                .p_1()
                                .when(p.level > 0, |v| {
                                    v.text_size(px(27. - p.level as f32 * 2.))
                                        .font_weight(FontWeight::BOLD)
                                })
                                .child(p.text.clone()),
                        );
                    }
                }
            } else if !d.slides.is_empty() {
                for slide in &d.slides {
                    body = body.child(
                        stack()
                            .flex_shrink_0()
                            .p_4()
                            .gap_2()
                            .rounded_lg()
                            .bg(rgb(0x282831))
                            .child(
                                div()
                                    .text_lg()
                                    .child(format!("{}   {}", slide.index, slide.title)),
                            )
                            .children(slide.texts.iter().map(|v| format!("• {v}"))),
                    );
                }
            } else {
                body = if d.text_content.is_empty() {
                    body.child(ui::fallback(a, 0, cx))
                } else {
                    body.child(d.text_content.clone())
                };
            }
        }
        panel = panel.child(tools).child(body);
        panel
    }
}
#[core::prelude::v1::test]
fn pagination() {
    assert_eq!(step(0, -1, 4), 0);
    assert_eq!(step(3, 1, 4), 3);
    assert_eq!(step(0, 1, 0), 0);
}

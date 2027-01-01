use super::*;
use folio_core::documents::{DocumentPreview, preview};

#[derive(Default)]
pub struct Reader {
    scroll: ScrollHandle,
    tools: ScrollHandle,
    tables: HashMap<usize, ScrollHandle>,
    slides: HashMap<usize, ScrollHandle>,
    viewport: String,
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
fn render_pdf<T>(
    path: &str,
    render: impl FnOnce(&windows::Data::Pdf::PdfDocument, usize) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    use windows::{
        Data::Pdf::PdfDocument,
        Storage::StorageFile,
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
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
    let doc = PdfDocument::LoadFromFileAsync(&file)?.join()?;
    let count = doc.PageCount()? as usize;
    render(&doc, count)
}
#[cfg(windows)]
fn page_bytes(
    doc: &windows::Data::Pdf::PdfDocument,
    index: usize,
    count: usize,
    side: Option<u32>,
) -> anyhow::Result<Vec<u8>> {
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
    anyhow::ensure!(index < count, "页码超出范围");
    let page = doc.GetPage(index as u32)?;
    let stream = InMemoryRandomAccessStream::new()?;
    if let Some(side) = side {
        let options = windows::Data::Pdf::PdfPageRenderOptions::new()?;
        let size = page.Size()?;
        let scale = side as f32 / size.Width.max(size.Height);
        options.SetDestinationWidth(((size.Width * scale).round() as u32).clamp(1, side))?;
        options.SetDestinationHeight(((size.Height * scale).round() as u32).clamp(1, side))?;
        page.RenderWithOptionsToStreamAsync(&stream, &options)?
            .join()?;
    } else {
        page.RenderToStreamAsync(&stream)?.join()?;
    }
    page.Close()?;
    let n = u32::try_from(stream.Size()?)?;
    anyhow::ensure!(n <= 64 << 20, "页面过大");
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    anyhow::ensure!(reader.LoadAsync(n)?.join()? == n, "页面读取不完整");
    let mut bytes = vec![0; n as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}
#[cfg(windows)]
pub(crate) fn raster_pages_png(
    path: &std::path::Path,
    max_pages: usize,
    max_side: u32,
) -> Result<Vec<Vec<u8>>, String> {
    render_pdf(&path.to_string_lossy(), |doc, count| {
        // Windows.Data.Pdf defaults to PNG.
        (0..count.min(max_pages))
            .map(|i| page_bytes(doc, i, count, Some(max_side.max(1))))
            .collect::<anyhow::Result<Vec<_>>>()
    })
    .map_err(|e| format!("扫描版 PDF 渲染失败：{e}"))
}
#[cfg(not(windows))]
pub(crate) fn raster_pages_png(
    _: &std::path::Path,
    _: usize,
    _: u32,
) -> Result<Vec<Vec<u8>>, String> {
    Err("扫描版 PDF 画面识别仅支持 Windows".into())
}
#[cfg(windows)]
fn raster(path: String, index: usize) -> anyhow::Result<(usize, Arc<RenderImage>)> {
    let (count, bytes) = render_pdf(&path, |doc, count| {
        Ok((count, page_bytes(doc, index, count, None)?))
    })?;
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
fn column(mut n: usize) -> String {
    let mut label = String::new();
    n += 1;
    while n > 0 {
        n -= 1;
        label.insert(0, (b'A' + (n % 26) as u8) as char);
        n /= 26
    }
    label
}
enum Block {
    Paragraph(u8, String),
    Table(usize, Vec<Vec<String>>),
}
fn word_blocks(d: &DocumentPreview, filter: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut paragraphs = d.paragraphs.iter().peekable();

    while let Some(p) = paragraphs.next() {
        if p.row.is_some() {
            let mut rows = vec![];
            let mut current = Some(p);
            while let Some(first) = current {
                let mut values = vec![first.text.clone()];
                let mut cell = first.cell;
                while let Some(next) = paragraphs.next_if(|v| v.row == first.row) {
                    if cell == next.cell {
                        let last = values.last_mut().unwrap();
                        last.push('\n');
                        last.push_str(&next.text)
                    } else {
                        values.push(next.text.clone());
                        cell = next.cell
                    }
                }
                if values.iter().any(|v| v.to_lowercase().contains(filter)) {
                    rows.push(values)
                }
                current = paragraphs.next_if(|v| v.row.is_some());
            }
            if let Some(cols) = rows.iter().map(Vec::len).max() {
                blocks.push(Block::Table(cols, rows));
            }
        } else if p.text.to_lowercase().contains(filter) {
            blocks.push(Block::Paragraph(p.level, p.text.clone()));
        }
    }
    blocks
}
fn typography(level: u8, compact: bool) -> (f32, f32) {
    if level == 0 {
        return (14., 21.);
    }
    let size = 28. - 2. * level.min(6) as f32;
    let size = if compact { size.min(18.) } else { size };
    (size, size * 1.38)
}
fn slide_layout(width: f32) -> (f32, f32, bool) {
    let width = width.clamp(1., 960.);
    (width, (width * 9. / 16.).max(180.), width < 480.)
}
#[core::prelude::v1::test]
fn narrow_document() {
    for level in 0..=7 {
        for compact in [true, false] {
            let (size, height) = typography(level, compact);
            assert!(height > size);
        }
    }
    assert!(typography(2, true).0 < typography(2, false).0);
    assert_eq!(slide_layout(160.), (160., 180., true));
    assert_eq!(slide_layout(1200.), (960., 540., false));
}
fn table(
    id: &str,
    cols: usize,
    rows: Vec<Vec<String>>,
    w: &mut Window,
    cx: &mut Context<Studio>,
) -> Div {
    let mut grid = stack()
        .w_full()
        .min_w(px(cols as f32 * 120.))
        .flex_shrink_0()
        .text_size(px(14.))
        .line_height(px(21.));
    for (n, cells) in rows.into_iter().enumerate() {
        let mut row = div().flex().w_full().flex_shrink_0();
        for col in 0..cols {
            let mut cell = div()
                .flex_1()
                .min_w_0()
                .min_h(px(39.))
                .p_2()
                .border_1()
                .border_color(rgb(0x41414a));
            if let Some(value) = cells.get(col).filter(|s| !s.is_empty()) {
                cell = cell.child(crate::selectable::selectable(
                    format!("{id}-{n}-{col}"),
                    value,
                    w,
                    cx,
                ));
            }
            row = row.child(cell);
        }
        grid = grid.child(row);
    }
    grid
}
fn content(
    id: &str,
    blocks: Vec<Block>,
    compact: bool,
    tables: &mut HashMap<usize, ScrollHandle>,
    w: &mut Window,
    cx: &mut Context<Studio>,
) -> Div {
    let mut body = stack().w_full().min_w_0().flex_shrink_0().gap_1p5();
    for (n, block) in blocks.into_iter().enumerate() {
        let element = match block {
            Block::Paragraph(level, value) => {
                let (size, height) = typography(level, compact);
                crate::selectable::selectable(format!("{id}-{n}"), &value, w, cx)
                    .text_size(px(size))
                    .line_height(px(height))
                    .when(level > 0, |d| d.font_weight(FontWeight::BOLD))
            }
            Block::Table(cols, rows) => ui::horizontal(
                stack()
                    .w_full()
                    .min_w_0()
                    .overflow_hidden()
                    .on_scroll_wheel(|_, _, cx| cx.stop_propagation()),
                tables.entry(n).or_default(),
                div()
                    .id(SharedString::from(format!("{id}-table-{n}")))
                    .w_full()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child(table(&format!("{id}-{n}"), cols, rows, w, cx)),
            ),
        };
        body = body.child(element.flex_shrink_0());
    }
    body
}
impl Studio {
    pub fn document(&mut self, a: &Arc<Asset>, w: &mut Window, cx: &mut Context<Self>) -> Div {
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
        let mut panel = stack()
            .flex_1()
            .w_full()
            .min_w_0()
            .overflow_hidden()
            .gap_2()
            .on_mouse_down(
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
        let mut tools = bar()
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .gap_2()
            .whitespace_nowrap()
            .line_height(px(20.))
            .child(div().min_w(px(72.)).flex_1().truncate().child(format!(
                "{}  {}  {} 字 · {} 行 {}",
                d.title.as_deref().unwrap_or(""),
                d.author.as_deref().unwrap_or(""),
                d.char_count.unwrap_or(0),
                d.line_count.unwrap_or(0),
                if d.truncated { "预览已截断" } else { "" }
            )));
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
        let page_key = SharedString::from(format!(
            "paper-{}-{}-{}",
            self.reader.key, self.reader.sheet, self.reader.text
        ));
        if self.reader.viewport != page_key.as_ref() {
            self.reader.viewport = page_key.to_string();
            self.reader.scroll = Default::default();
            self.reader.slides.clear();
            self.reader.tables.clear();
        }
        let mut body = stack()
            .id(page_key)
            .w_full()
            .min_w_0()
            .flex_1()
            .gap_3()
            .overflow_hidden()
            .map(|view| {
                if (pdf && !self.reader.text) || d.sheets.get(self.reader.sheet).is_some() {
                    view.overflow_scroll()
                } else {
                    view.overflow_y_scroll()
                }
            })
            .track_scroll(&self.reader.scroll)
            .p_2()
            .pr(px(16.));
        let doc_id = format!("doc-{}-{}", self.reader.key, self.reader.sheet);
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
                body = body.child(
                    img(pic.clone())
                        .mx_auto()
                        .flex_shrink_0()
                        .w(px(width))
                        .h(px(
                            width * i32::from(size.height) as f32 / i32::from(size.width) as f32
                        )),
                );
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
            let cols = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
            let rows = std::iter::once((0..cols).map(column).collect())
                .chain(sheet.rows.iter().cloned())
                .collect();
            let data = d.clone();
            let n = self.reader.sheet;
            tools = tools.child(button("copy-sheet", "复制正文", cx, move |_, _, cx| {
                let text = data.sheets[n]
                    .rows
                    .iter()
                    .map(|r| r.join("\t"))
                    .collect::<Vec<_>>()
                    .join("\n");
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }));
            body = body.child(table(&doc_id, cols, rows, w, cx));
        } else {
            let copy = d.clone();
            tools = tools.child(button("copy", "复制正文", cx, move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy.text_content.clone()))
            }));
            if d.kind == "docx" {
                tools = tools.child(
                    div()
                        .flex_shrink_0()
                        .w(px(150.))
                        .child(Input::new(&self.doc_filter)),
                );
                let filter = self.doc_filter.read(cx).value().to_lowercase();
                let blocks = word_blocks(&d, &filter);
                body = body.child(
                    div()
                        .w_full()
                        .mx_auto()
                        .flex_shrink_0()
                        .max_w(px(960.))
                        .min_w_0()
                        .child(content(
                            &doc_id,
                            blocks,
                            false,
                            &mut self.reader.tables,
                            w,
                            cx,
                        )),
                );
            } else if !d.slides.is_empty() {
                let (width, slide_h, compact) = slide_layout(
                    f32::from(w.viewport_size().width)
                        - 64.
                        - if self.left { 228. } else { 0. }
                        - if self.right { 268. } else { 0. },
                );
                for slide in &d.slides {
                    let mut blocks = vec![Block::Paragraph(
                        2,
                        format!("{}　{}", slide.index, slide.title),
                    )];
                    blocks.extend(
                        slide
                            .texts
                            .iter()
                            .map(|t| Block::Paragraph(0, format!("• {t}"))),
                    );
                    body = body.child(
                        stack()
                            .relative()
                            .id(("slide-frame", slide.index))
                            .mx_auto()
                            .w_full()
                            .min_w_0()
                            .max_w(px(width))
                            .overflow_hidden()
                            .h(px(slide_h))
                            .flex_shrink_0()
                            .rounded_lg()
                            .bg(rgb(0x282831))
                            .child(ui::vertical(
                                ui::fill().w_full(),
                                self.reader.slides.entry(slide.index).or_default(),
                                stack()
                                    .id(("slide", slide.index))
                                    .flex_1()
                                    .overflow_hidden()
                                    .child(
                                        stack()
                                            .w_full()
                                            .min_w_0()
                                            .min_h(px(slide_h))
                                            .flex_shrink_0()
                                            .p(px(if compact { 8. } else { 16. }))
                                            .pr(px(16.))
                                            .child(content(
                                                &format!("{doc_id}-{}", slide.index),
                                                blocks,
                                                compact,
                                                &mut self.reader.tables,
                                                w,
                                                cx,
                                            )),
                                    ),
                            )),
                    );
                }
            } else if d.text_content.is_empty() {
                body = body.child(ui::fallback(a, 0, cx))
            } else {
                body = body.child(
                    div()
                        .w_full()
                        .max_w(px(960.))
                        .min_w_0()
                        .text_size(px(14.))
                        .line_height(px(22.))
                        .mx_auto()
                        .flex_shrink_0()
                        .child(crate::selectable::selectable(
                            doc_id,
                            &d.text_content,
                            w,
                            cx,
                        )),
                );
            }
        }
        panel = panel
            .child(ui::horizontal(
                stack()
                    .w_full()
                    .min_w_0()
                    .flex_shrink_0()
                    .overflow_hidden()
                    .on_scroll_wheel(|_, _, cx| cx.stop_propagation()),
                &self.reader.tools,
                tools.id("document-tools").min_h_0().overflow_hidden(),
            ))
            .child(
                ui::fill()
                    .w_full()
                    .relative()
                    .overflow_hidden()
                    .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                    .child(body)
                    .child(
                        gpui_component::scroll::Scrollbar::new(&self.reader.scroll)
                            .scrollbar_show(gpui_component::scroll::ScrollbarShow::Always),
                    ),
            );
        panel
    }
}
#[core::prelude::v1::test]
fn pagination() {
    assert_eq!(step(0, -1, 4), 0);
    assert_eq!(step(3, 1, 4), 3);
    assert_eq!(step(0, 1, 0), 0);
}

#[core::prelude::v1::test]
fn document_blocks() {
    assert_eq!(column(0), "A");
    assert_eq!(column(26), "AA");
    use folio_core::documents::Paragraph;
    let mut d = DocumentPreview::default();
    for (row, cell, level, text) in [
        (None, None, 2, "Title"),
        (Some(1), Some(1), 0, "<img> &"),
        (Some(1), Some(1), 0, "A"),
        (Some(1), Some(2), 0, "B"),
    ] {
        d.paragraphs.push(Paragraph {
            row,
            cell,
            level,
            text: text.into(),
        });
    }
    for (row, text) in [(Some(2), "C"), (None, "middle"), (Some(3), "D")] {
        d.paragraphs.push(Paragraph {
            row,
            cell: row,
            level: 0,
            text: text.into(),
        });
    }
    let blocks = word_blocks(&d, "");
    assert!(
        matches!(&blocks[..],[Block::Paragraph(..),Block::Table(2,a),Block::Paragraph(0,_),Block::Table(1,b)] if a.len()==2 && b.len()==1)
    );
    assert!(matches!(&blocks[0], Block::Paragraph(2, t) if t=="Title"));
    assert!(matches!(&blocks[1],Block::Table(2,c) if c[0]==["<img> &\nA","B"]));
    assert_eq!(word_blocks(&d, "title").len(), 1);
}

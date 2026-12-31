use calamine::Reader;
use roxmltree::{Document, Node};
use serde::Serialize;
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
};
use zip::ZipArchive;

type Result<T> = std::result::Result<T, String>;
const MAX_TEXT: usize = 512 * 1024;
const MB: usize = 1024 * 1024;
const ROWS: usize = 200;
const COLS: usize = 50;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentPreview {
    pub kind: &'static str,
    pub title: Option<String>,
    pub author: Option<String>,
    pub page_count: Option<usize>,
    pub word_count: Option<usize>,
    pub char_count: Option<usize>,
    pub line_count: Option<usize>,
    pub text_content: String,
    pub truncated: bool,
    pub paragraphs: Vec<Paragraph>,
    pub sheets: Vec<Sheet>,
    pub slides: Vec<Slide>,
    pub file_size: u64,
}
#[derive(Serialize)]
pub struct Paragraph {
    #[serde(skip)]
    pub row: Option<usize>,
    #[serde(skip)]
    pub cell: Option<usize>,
    pub level: u8,
    pub text: String,
}
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    pub name: String,
    pub total_rows: usize,
    pub total_cols: usize,
    pub rows: Vec<Vec<String>>,
    pub truncated: bool,
}
#[derive(Serialize)]
pub struct Slide {
    pub index: usize,
    pub title: String,
    pub texts: Vec<String>,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn clip(text: &str, max: usize) -> &str {
    &text[..text.floor_char_boundary(max.min(text.len()))]
}
fn decode(bytes: &[u8]) -> String {
    let data = bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes);
    match std::str::from_utf8(data) {
        Ok(s) => s.to_owned(),
        Err(e) if e.error_len().is_none() => {
            String::from_utf8_lossy(&data[..e.valid_up_to()]).into_owned()
        }
        Err(_) => {
            // A prefix may end inside a two- or four-byte GB18030 sequence.
            let mut decoder = encoding_rs::GB18030.new_decoder();
            let mut text =
                String::with_capacity(decoder.max_utf8_buffer_length(data.len()).unwrap());
            let (_, consumed, _) = decoder.decode_to_string(data, &mut text, false);
            debug_assert_eq!(consumed, data.len());
            text
        }
    }
}
// Decode common RTF control words without rendering embedded objects.
fn rtf_text(raw: &str) -> String {
    if !raw.starts_with("{\\rtf") {
        return raw.into();
    }
    let mut chars = raw.chars().peekable();
    let mut output = String::new();
    let mut hidden = false;
    let mut stack = vec![];
    let mut escaped = Vec::new();
    let encoding = if raw.contains("\\ansicpg1252") {
        encoding_rs::WINDOWS_1252
    } else {
        encoding_rs::GB18030
    };
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'\'') {
            chars.next();
            let pair = chars.by_ref().take(2).collect::<String>();
            if !hidden {
                if let Ok(byte) = u8::from_str_radix(&pair, 16) {
                    escaped.push(byte)
                }
            }
            continue;
        }
        if !escaped.is_empty() {
            output.push_str(&encoding.decode(&escaped).0);
            escaped.clear()
        }
        match c {
            '{' => stack.push(hidden),
            '}' => hidden = stack.pop().unwrap_or(false),
            '\\' => {
                let mut key = String::new();
                while chars.peek().is_some_and(char::is_ascii_alphabetic) {
                    key.push(chars.next().unwrap())
                }
                if key.is_empty() {
                    if let Some(symbol) = chars.next() {
                        if symbol == '*' {
                            hidden = true
                        } else if !hidden && matches!(symbol, '{' | '}' | '\\') {
                            output.push(symbol)
                        }
                    }
                    continue;
                }
                let mut arg = String::new();
                if chars.peek() == Some(&'-') {
                    arg.push(chars.next().unwrap())
                }
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    arg.push(chars.next().unwrap())
                }
                if chars.peek() == Some(&' ') {
                    chars.next();
                }
                match key.as_str() {
                    "fonttbl" | "colortbl" | "stylesheet" | "info" | "pict" | "object"
                    | "header" | "footer" => hidden = true,
                    "par" | "line" if !hidden => output.push('\n'),
                    "tab" if !hidden => output.push('\t'),
                    "u" if !hidden => {
                        if let Ok(v) = arg.parse::<i32>() {
                            output.push(char::from_u32(v as u16 as u32).unwrap_or('�'))
                        }
                        if chars.peek() == Some(&'?') {
                            chars.next();
                        }
                    }
                    _ => {}
                }
            }
            '\n' | '\r' => {}
            _ if !hidden => output.push(c),
            _ => {}
        }
    }
    output
}

impl DocumentPreview {
    fn append(&mut self, s: &str) -> String {
        let part = clip(s, MAX_TEXT.saturating_sub(self.text_content.len() + 1));
        self.truncated |= part.len() < s.len();
        if !part.is_empty() {
            self.text_content.push_str(part);
            self.text_content.push('\n')
        }
        part.into()
    }
    fn stats(&mut self) {
        let t = &self.text_content;
        self.char_count = Some(t.chars().count());
        self.line_count = Some(t.lines().count());
        let mut words = 0;
        let mut inside = false;
        for c in t.chars() {
            let han = ('一'..='鿿').contains(&c);
            if han || (!inside && c.is_alphanumeric()) {
                words += 1
            }
            inside = !han && c.is_alphanumeric();
        }
        self.word_count = Some(words);
    }
    fn add_sheet(&mut self, mut sheet: Sheet) {
        sheet.truncated |= sheet.total_rows > ROWS || sheet.total_cols > COLS;
        self.truncated |= sheet.truncated;
        self.sheets.push(sheet);
    }
}
impl Sheet {
    fn row(&mut self, cells: impl Iterator<Item = String>, budget: &mut usize) {
        if self.rows.len() >= ROWS || *budget == 0 {
            self.truncated = true;
            return;
        }
        let mut row = vec![];
        for cell in cells.take(COLS) {
            let value = clip(&cell, 4096.min(*budget));
            self.truncated |= cell.len() != value.len();
            *budget = budget.saturating_sub(value.len() + 1);
            row.push(value.to_owned());
        }
        self.rows.push(row);
    }
}

type Archive = ZipArchive<BufReader<File>>;
fn xml(zip: &mut Archive, name: &str) -> Result<String> {
    let mut data = String::new();
    zip.by_name(name)
        .map_err(err)?
        .take((8 * MB + 1) as u64)
        .read_to_string(&mut data)
        .map_err(err)?;
    if data.len() > 8 * MB {
        return Err("文档内容过大".into());
    }
    Ok(data)
}
fn metadata(zip: &mut Archive, preview: &mut DocumentPreview) {
    if let Ok(raw) = xml(zip, "docProps/core.xml") {
        if let Ok(doc) = Document::parse(&raw) {
            let value = |name: &str| {
                doc.descendants()
                    .find(|n| n.tag_name().name() == name)
                    .and_then(|n| n.text())
                    .map(|v| clip(v, 512).into())
            };
            preview.title = value("title");
            preview.author = value("creator");
        }
    }
}
fn paragraph(node: Node<'_, '_>) -> String {
    let mut s = String::new();
    for n in node.descendants().filter(Node::is_element) {
        match n.tag_name().name() {
            "t" => s.push_str(n.text().unwrap_or_default()),
            "tab" => s.push('\t'),
            "br" | "cr" => s.push('\n'),
            _ => {}
        }
    }
    s
}
fn word(zip: &mut Archive, p: &mut DocumentPreview, mut ai: Option<&mut Body>) -> Result<()> {
    p.kind = "docx";
    let raw = xml(zip, "word/document.xml")?;
    let doc = Document::parse(&raw).map_err(err)?;
    for node in doc.descendants().filter(|n| n.tag_name().name() == "p") {
        let s = paragraph(node);
        if s.trim().is_empty() && !node.ancestors().any(|n| n.tag_name().name() == "tc") {
            continue;
        }
        let style = node
            .descendants()
            .find(|n| n.tag_name().name() == "pStyle")
            .and_then(|n| n.attributes().find(|a| a.name() == "val"))
            .map(|a| a.value().to_lowercase())
            .unwrap_or_default();
        let level = if style == "title" {
            1
        } else if style.starts_with("heading") || style.starts_with("标题") {
            style
                .chars()
                .last()
                .and_then(|c| c.to_digit(10))
                .unwrap_or(1)
                .min(6) as u8
        } else {
            0
        };
        if let Some(body) = ai.as_deref_mut() {
            if level > 0 {
                body.push(&"#".repeat(level as usize));
                body.push(" ");
            }
            body.push(&s);
            body.push("\n\n");
            continue;
        }
        let text = p.append(&s);
        p.paragraphs.push(Paragraph {
            level,
            text,
            row: node
                .ancestors()
                .find(|n| n.tag_name().name() == "tr")
                .map(|n| n.range().start),
            cell: node
                .ancestors()
                .find(|n| n.tag_name().name() == "tc")
                .map(|n| n.range().start),
        });
        if p.truncated || p.paragraphs.len() >= 5000 {
            p.truncated = true;
            break;
        }
    }
    Ok(())
}
fn presentation(
    zip: &mut Archive,
    p: &mut DocumentPreview,
    mut ai: Option<&mut Body>,
) -> Result<()> {
    p.kind = "pptx";
    let mut ids: Vec<usize> = zip
        .file_names()
        .filter_map(|s| {
            s.strip_prefix("ppt/slides/slide")?
                .strip_suffix(".xml")?
                .parse()
                .ok()
        })
        .collect();
    ids.sort_unstable();
    // PowerPoint can reorder slides without renaming the slide parts.
    if let (Ok(raw), Ok(rel)) = (
        xml(zip, "ppt/presentation.xml"),
        xml(zip, "ppt/_rels/presentation.xml.rels"),
    ) {
        if let (Ok(doc), Ok(rels)) = (Document::parse(&raw), Document::parse(&rel)) {
            let targets: std::collections::HashMap<_, _> = rels
                .descendants()
                .filter_map(|n| {
                    Some((
                        n.attribute("Id")?,
                        n.attribute("Target")?
                            .rsplit("/slide")
                            .next()?
                            .strip_suffix(".xml")?
                            .parse::<usize>()
                            .ok()?,
                    ))
                })
                .collect();
            let order: Vec<_> = doc
                .descendants()
                .filter(|n| n.tag_name().name() == "sldId")
                .filter_map(|n| {
                    targets
                        .get(
                            n.attributes()
                                .find(|a| a.name() == "id" && a.namespace().is_some())?
                                .value(),
                        )
                        .copied()
                })
                .collect();
            if !order.is_empty() {
                ids = order
            }
        }
    }
    p.page_count = Some(ids.len());
    p.truncated = ids.len() > 300;
    for (i, id) in ids
        .into_iter()
        .take(if ai.is_some() { usize::MAX } else { 300 })
        .enumerate()
    {
        let raw = xml(zip, &format!("ppt/slides/slide{id}.xml"))?;
        let doc = Document::parse(&raw).map_err(err)?;
        if let Some(body) = ai.as_deref_mut() {
            body.push(&format!("--- 第 {} 页 ---\n", i + 1));
            let mut first = true;
            for n in doc.descendants().filter(|n| n.tag_name().name() == "p") {
                let text = paragraph(n);
                if !text.trim().is_empty() {
                    body.push(if first { "## " } else { "- " });
                    body.push(&text);
                    body.push("\n");
                    first = false;
                }
            }
            continue;
        }
        let mut texts = Vec::new();
        for node in doc.descendants().filter(|n| n.tag_name().name() == "p") {
            let s = paragraph(node);
            if !s.trim().is_empty() {
                texts.push(p.append(&s))
            }
            if p.text_content.len() + 4 >= MAX_TEXT {
                p.truncated = true;
                break;
            }
        }
        let title = if texts.is_empty() {
            String::new()
        } else {
            texts.remove(0)
        };
        p.slides.push(Slide {
            index: i + 1,
            title,
            texts,
        });
        if p.text_content.len() + 4 >= MAX_TEXT {
            break;
        }
    }
    Ok(())
}

fn table(path: &Path, p: &mut DocumentPreview) -> Result<()> {
    p.kind = "spreadsheet";
    let mut book = calamine::open_workbook_auto(path).map_err(err)?;
    let names = book.sheet_names();
    p.page_count = Some(names.len());
    p.truncated = names.len() > 32;
    let mut budget = 2 * MB;
    for name in names.into_iter().take(32) {
        // A sparse XLSX may have a final cell far beyond the visible range.
        // Stream cells instead of allocating the whole bounding rectangle.
        if let calamine::Sheets::Xlsx(xlsx) = &mut book {
            let mut cells = xlsx.worksheet_cells_reader(&name).map_err(err)?;
            let mut sheet = Sheet {
                name,
                ..Default::default()
            };
            while let Some(cell) = cells.next_cell().map_err(err)? {
                let (r, c) = cell.get_position();
                let (r, c) = (r as usize, c as usize);
                sheet.total_rows = sheet.total_rows.max(r + 1);
                sheet.total_cols = sheet.total_cols.max(c + 1);
                if r >= ROWS || budget == 0 {
                    sheet.truncated = true;
                    break;
                }
                if c >= COLS {
                    continue;
                }
                let raw = calamine::Data::from(cell.get_value().clone()).to_string();
                let value = clip(&raw, 4096.min(budget));
                sheet.truncated |= raw.len() != value.len();
                budget = budget.saturating_sub(value.len() + 1);
                if sheet.rows.len() <= r {
                    sheet.rows.resize_with(r + 1, Vec::new)
                }
                let row = &mut sheet.rows[r];
                if row.len() <= c {
                    row.resize_with(c + 1, String::new)
                }
                row[c] = value.to_owned();
            }
            p.add_sheet(sheet);
            continue;
        }
        let range = book.worksheet_range(&name).map_err(err)?;
        let mut sheet = Sheet {
            name,
            total_rows: range.height(),
            total_cols: range.width(),
            ..Default::default()
        };
        for row in range.rows().take(ROWS) {
            sheet.row(row.iter().map(ToString::to_string), &mut budget)
        }
        p.add_sheet(sheet);
    }
    Ok(())
}
fn csv_table(file: File, p: &mut DocumentPreview) -> Result<()> {
    p.kind = "spreadsheet";
    p.page_count = Some(1);
    const LIMIT: u64 = 2 * MB as u64;
    p.truncated = p.file_size > LIMIT;
    let mut sheet = Sheet {
        name: "CSV".into(),
        ..Default::default()
    };
    let mut budget = 2 * MB;
    for row in csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .from_reader(BufReader::new(file).take(LIMIT))
        .byte_records()
    {
        if sheet.total_rows >= ROWS || budget == 0 {
            sheet.truncated = true;
            break;
        }
        let row = row.map_err(err)?;
        sheet.total_rows += 1;
        sheet.total_cols = sheet.total_cols.max(row.len());
        sheet.row(row.iter().map(decode), &mut budget);
    }
    p.add_sheet(sheet);
    Ok(())
}
fn pdf(data: &[u8], p: &mut DocumentPreview) -> Result<()> {
    p.kind = "pdf";
    // PDF.js can recover damaged xrefs even when the metadata reader cannot.
    if let Ok(doc) = lopdf::Document::load_mem(data) {
        if doc.is_encrypted() {
            return Err("加密 PDF 请在默认应用打开".into());
        }
        let count = doc.get_pages().len();
        p.page_count = Some(count);
        if let Ok(info) = doc
            .trailer
            .get(b"Info")
            .and_then(|o| doc.dereference(o))
            .and_then(|(_, o)| o.as_dict())
        {
            let value = |key: &[u8]| {
                info.get(key)
                    .ok()
                    .and_then(|obj| lopdf::decode_text_string(obj).ok())
                    .map(|s| clip(&s, 512).into())
            };
            p.title = value(b"Title");
            p.author = value(b"Author");
        }
    }

    Ok(())
}

pub fn preview(path: &Path) -> Result<DocumentPreview> {
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    let mut p = DocumentPreview {
        kind: "unsupported",
        ..Default::default()
    };
    let file = File::open(path).map_err(err)?;
    p.file_size = file.metadata().map_err(err)?.len();
    let mut data = Vec::new();
    match ext.as_str() {
        "docx" | "pptx" => {
            let mut zip = ZipArchive::new(BufReader::new(file)).map_err(err)?;
            metadata(&mut zip, &mut p);
            if ext == "docx" {
                word(&mut zip, &mut p, None)?
            } else {
                presentation(&mut zip, &mut p, None)?
            }
        }
        "xlsx" | "xls" | "ods" => table(path, &mut p)?,
        "pdf" => {
            p.kind = "pdf";
            if p.file_size <= 16 * MB as u64 {
                file.take(16 * MB as u64)
                    .read_to_end(&mut data)
                    .map_err(err)?;
                pdf(&data, &mut p)?;
            }
        }
        "csv" => csv_table(file, &mut p)?,
        "txt" | "md" | "json" | "yaml" | "yml" | "xml" | "log" | "ini" | "toml" | "rtf" | "rs"
        | "py" | "js" | "jsx" | "tsx" | "mjs" | "html" | "css" | "c" | "cpp" | "h" | "cs"
        | "go" | "java" | "sh" | "sql" | "lua" | "glsl" | "hlsl" => {
            file.take(MAX_TEXT as u64)
                .read_to_end(&mut data)
                .map_err(err)?;
            p.truncated = p.file_size > data.len() as u64;
            p.kind = "text";
            let text = decode(&data);
            p.text_content = if ext == "rtf" {
                rtf_text(&text)
            } else if ext == "json" {
                serde_json::from_str::<serde_json::Value>(&text)
                    .ok()
                    .and_then(|v| serde_json::to_string_pretty(&v).ok())
                    .filter(|v| v.len() <= MAX_TEXT)
                    .unwrap_or(text)
            } else {
                text
            };
        }
        _ => return Ok(p),
    }
    if p.kind != "spreadsheet" {
        p.stats()
    }
    Ok(p)
}

pub fn pdf_chunk(root: &Path, path: &Path, offset: u64, length: u32) -> Result<Vec<u8>> {
    if length == 0 || length > 4 * MB as u32 {
        return Err("无效分片大小".into());
    }
    let root = dunce::canonicalize(root).map_err(err)?;
    let path = dunce::canonicalize(path).map_err(err)?;
    if !path.starts_with(root)
        || !path.is_file()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
    {
        return Err("仅允许读取库内 PDF".into());
    }
    let mut file = File::open(path).map_err(err)?;
    file.seek(SeekFrom::Start(offset)).map_err(err)?;
    let mut bytes = Vec::with_capacity(length as usize);
    file.take(length.into())
        .read_to_end(&mut bytes)
        .map_err(err)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn read(ext: &str, data: &[u8]) -> DocumentPreview {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("样本.{ext}"));
        std::fs::write(&path, data).unwrap();
        preview(&path).unwrap()
    }
    fn office(ext: &str, parts: &[(&str, &str)]) -> DocumentPreview {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("large.{ext}"));
        let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
        zip.start_file(
            "media/video.bin",
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored),
        )
        .unwrap();
        for _ in 0..400 {
            zip.write_all(&[0; 65536]).unwrap();
        }
        for &(name, value) in parts {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(value.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let doc = extract_for_ai(&path, AI_LIMIT).unwrap();
        match ext {
            "docx" => assert!(doc.text.contains("## 测试\n\nA & B")),
            "pptx" => assert!(doc
                .text
                .contains("--- 第 1 页 ---\n## 首页\n- 要点\n--- 第 2 页 ---\n## 第二页")),
            "xlsx" => assert!(doc.text.contains("## 统计\n| 价格 | 42 |\n| --- | --- |")),
            _ => unreachable!(),
        }
        preview(&path).unwrap()
    }

    #[test]
    fn docx() {
        let d = office(
            "docx",
            &[
                (
                    "docProps/core.xml",
                    r#"<core xmlns:dc="dc"><dc:title>笔记</dc:title><dc:creator>作者</dc:creator></core>"#,
                ),
                (
                    "word/document.xml",
                    r#"<w:document xmlns:w="w"><w:body><w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>测试</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>A &amp; B</w:t></w:r></w:p></w:tc></w:tr></w:tbl></w:body></w:document>"#,
                ),
            ],
        );
        assert_eq!(d.title.as_deref(), Some("笔记"));
        assert_eq!(d.author.as_deref(), Some("作者"));
        assert_eq!(d.paragraphs[0].level, 2);
        assert_eq!(d.paragraphs[1].text, "A & B");
        assert!(d.paragraphs[1].row.is_some() && d.paragraphs[1].cell.is_some());
    }
    #[test]
    fn pptx() {
        let d = office(
            "pptx",
            &[
                (
                    "ppt/slides/slide10.xml",
                    "<slide><p><t>第二页</t></p></slide>",
                ),
                (
                    "ppt/slides/slide2.xml",
                    r#"<p:sld xmlns:p="p" xmlns:a="a"><a:p><a:r><a:t>首页</a:t></a:r></a:p><a:p><a:r><a:t>要点</a:t></a:r></a:p></p:sld>"#,
                ),
            ],
        );
        assert_eq!(d.page_count, Some(2));
        assert_eq!(d.slides[0].title, "首页");
        assert_eq!(d.slides[0].texts, ["要点"]);
    }
    #[test]
    fn xlsx() {
        let d = office(
            "xlsx",
            &[
                (
                    "[Content_Types].xml",
                    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/></Types>"#,
                ),
                (
                    "xl/_rels/workbook.xml.rels",
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
                ),
                (
                    "xl/workbook.xml",
                    r#"<workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="统计" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
                ),
                (
                    "xl/worksheets/sheet1.xml",
                    r#"<worksheet><dimension ref="A1:B1"/><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>价格</t></is></c><c r="B1"><v>42</v></c></row></sheetData></worksheet>"#,
                ),
            ],
        );
        assert_eq!(d.sheets[0].name, "统计");
        assert_eq!(d.sheets[0].rows[0], ["价格", "42"]);
    }
    #[test]
    fn csv() {
        let raw = format!("\u{feff}名称,数量\r\n{}", "\"a,b\",2\r\n".repeat(201));
        let d = read("csv", raw.as_bytes());
        let sheet = &d.sheets[0];
        assert_eq!(sheet.total_rows, ROWS);
        assert_eq!(sheet.rows.len(), 200);
        assert_eq!(sheet.rows[0][0], "名称");
        assert_eq!(sheet.rows[1][0], "a,b");
        assert!(d.truncated);
    }
    #[test]
    fn text() {
        assert_eq!(
            read("rtf", br"{\rtf1{\fonttbl hidden}\u20013?\u25991?\par ok}").text_content,
            "中文\nok"
        );
        let text = "中文测试\n第二行";
        let data = encoding_rs::GB18030.encode(text).0;
        assert_eq!(read("txt", &data).text_content, text);
        assert_eq!(
            read("rs", b"fn main() {\n    run();\n}").text_content,
            "fn main() {\n    run();\n}"
        );
        assert_eq!(read("txt", text.as_bytes()).line_count, Some(2));
        assert!(read("txt", &vec![b'a'; MAX_TEXT + 1]).truncated);
        assert!(read("json", br#"{"a":1}"#).text_content.contains('\n'));
    }
    #[test]
    fn pdf_info() {
        use lopdf::{dictionary, Object};
        let mut doc = lopdf::Document::with_version("1.5");
        let pages = doc.new_object_id();
        let page=doc.add_object(dictionary!{"Type"=>"Page","Parent"=>pages,"MediaBox"=>vec![0.into(),0.into(),300.into(),400.into()]});
        doc.objects.insert(
            pages,
            dictionary! {"Type"=>"Pages","Kids"=>vec![page.into()],"Count"=>1}.into(),
        );
        let catalog = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
        let info=doc.add_object(dictionary!{"Title"=>Object::string_literal("Preview"),"Author"=>Object::string_literal("Folio")});
        doc.trailer.set("Root", catalog);
        doc.trailer.set("Info", info);
        let mut buf = Vec::new();
        doc.save_to(&mut buf).unwrap();
        let d = read("pdf", &buf);
        assert_eq!(d.page_count, Some(1));
        assert_eq!(d.title.as_deref(), Some("Preview"));
        assert_eq!(d.author.as_deref(), Some("Folio"));
        assert_eq!(d.file_size, buf.len() as u64);
    }
    #[test]
    fn clipped_multibyte_text() {
        let mut bytes = vec![b'a'; MAX_TEXT - 1];
        bytes.extend_from_slice("中".as_bytes());
        assert_eq!(read("txt", &bytes).text_content.len(), MAX_TEXT - 1);
        let mut bytes = vec![b'a'; MAX_TEXT - 3];
        bytes.extend_from_slice(&encoding_rs::GB18030.encode("中文").0);
        assert!(read("txt", &bytes).text_content.ends_with('中'));
    }
    #[test]
    fn large_prefixes() {
        for ext in ["csv", "txt"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(format!("large.{ext}"));
            let mut f = File::create(&path).unwrap();
            f.write_all("中文,1\n".repeat(300).as_bytes()).unwrap();
            f.set_len(100 * MB as u64).unwrap();
            let d = preview(&path).unwrap();
            assert!(d.truncated);
            if ext == "csv" {
                assert_eq!(d.sheets[0].rows.len(), ROWS)
            } else {
                assert_eq!(d.text_content.len(), MAX_TEXT)
            }
        }
    }
    #[test]
    fn pdf_ranges() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("vault");
        std::fs::create_dir(&root).unwrap();
        let path = root.join("a.pdf");
        std::fs::write(&path, b"abcdef").unwrap();
        std::fs::write(dir.path().join("outside.pdf"), b"secret").unwrap();
        assert_eq!(pdf_chunk(&root, &path, 2, 3).unwrap(), b"cde");
        assert!(pdf_chunk(&root, &root.join("../outside.pdf"), 0, 3).is_err());
        assert!(pdf_chunk(&root, &path, 0, u32::MAX).is_err());
        assert_eq!(pdf_chunk(&root, &path, 4, 9).unwrap(), b"ef");
        let folder = root.join("directory.pdf");
        std::fs::create_dir(&folder).unwrap();
        assert!(pdf_chunk(&root, &folder, 0, 1).is_err());
        #[cfg(unix)]
        {
            let link = root.join("link.pdf");
            std::os::unix::fs::symlink(dir.path().join("outside.pdf"), &link).unwrap();
            assert!(pdf_chunk(&root, &link, 0, 1).is_err());
        }
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(300 * MB as u64)
            .unwrap();
        assert_eq!(preview(&path).unwrap().file_size, 300 * MB as u64);
    }
}

pub const AI_LIMIT: usize = 40_000;
pub const REQUEST_LIMIT: usize = 80_000;
#[derive(Debug, Default)]
pub struct AiDocument {
    pub text: String,
    pub total_chars: usize,
    pub truncated: bool,
    pub page_count: usize,
    pub scanned_pdf: bool,
}

// Keep only the requested prefix while counting the full structured output.
struct Body {
    doc: AiDocument,
    limit: usize,
}
impl Body {
    fn push(&mut self, value: &str) {
        let left = self.limit.saturating_sub(self.doc.total_chars);
        self.doc.text.extend(value.chars().take(left));
        self.doc.total_chars += value.chars().count();
    }
    fn finish(mut self) -> AiDocument {
        let total = self.doc.total_chars;
        if total > self.limit {
            self.doc.truncated = true;
            self.doc.text.push_str(&format!(
                "\n（原文共 {total} 字，已截取前 {} 字）",
                self.limit
            ));
        }
        self.doc
    }
    fn sheet(&mut self, name: &str, cols: usize, rows: impl Iterator<Item = Vec<String>>) {
        self.doc.page_count += 1;
        self.push(&format!("\n## {name}\n"));
        for (i, row) in rows.enumerate() {
            self.table_row(i, cols, &row);
        }
    }
    fn table_row(&mut self, i: usize, cols: usize, row: &[String]) {
        self.push("|");
        for cell in row {
            self.push(" ");
            self.push(&cell.replace('|', "\\|").replace(['\r', '\n'], "<br>"));
            self.push(" |");
        }
        self.repeat("  |", cols.saturating_sub(row.len()));
        self.push("\n");
        if i == 0 {
            self.push("|");
            self.repeat(" --- |", cols);
            self.push("\n");
        }
    }
    fn repeat(&mut self, s: &str, count: usize) {
        let visible = count.min(self.limit.saturating_sub(self.doc.total_chars));
        self.push(&s.repeat(visible));
        self.doc.total_chars += (count - visible) * s.len();
    }
}
pub fn note_for_ai(text: &str, max_chars: usize) -> AiDocument {
    let mut body = Body {
        doc: Default::default(),
        limit: max_chars,
    };
    body.push(text);
    body.finish()
}

pub fn extract_for_ai(path: &Path, max_chars: usize) -> Result<AiDocument> {
    let mut body = Body {
        doc: Default::default(),
        limit: max_chars,
    };
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => {
            let doc = lopdf::Document::load(path).map_err(err)?;
            if doc.trailer.has(b"Encrypt") || doc.is_encrypted() {
                return Err("加密 PDF 请先解密后再读取".into());
            }
            let pages = doc.get_pages();
            body.doc.page_count = pages.len();
            let mut effective = 0;
            for n in pages.keys() {
                let raw = doc.extract_text(&[*n]).unwrap_or_default();
                effective += raw.chars().filter(|c| !c.is_whitespace()).count();
                body.push(&format!("--- 第 {n} 页 ---\n"));
                for line in raw.lines().filter(|s| !s.trim().is_empty()) {
                    body.push(&line.split_whitespace().collect::<Vec<_>>().join(" "));
                    body.push("\n");
                }
            }
            body.doc.scanned_pdf = !pages.is_empty() && effective < 40;
        }
        "docx" | "pptx" => {
            let mut zip =
                ZipArchive::new(BufReader::new(File::open(path).map_err(err)?)).map_err(err)?;
            let mut p = DocumentPreview::default();
            if ext == "docx" {
                word(&mut zip, &mut p, Some(&mut body))?
            } else {
                presentation(&mut zip, &mut p, Some(&mut body))?
            }
            body.doc.page_count = p.page_count.unwrap_or_default();
        }
        "csv" => {
            let mut csv = csv::ReaderBuilder::new()
                .has_headers(false)
                .flexible(true)
                .from_path(path)
                .map_err(err)?;
            // Determine width first so even ragged rows retain their column positions.
            let mut width = 0;
            for row in csv.byte_records() {
                width = width.max(row.map_err(err)?.len());
            }
            csv.seek(csv::Position::new()).map_err(err)?;
            body.doc.page_count = 1;
            body.push("## CSV\n");
            for (i, row) in csv.byte_records().enumerate() {
                let cells = row.map_err(err)?.iter().map(decode).collect::<Vec<_>>();
                body.table_row(i, width, &cells);
            }
        }
        "xlsx" | "xls" | "ods" => {
            let mut book = calamine::open_workbook_auto(path).map_err(err)?;
            for name in book.sheet_names() {
                if let calamine::Sheets::Xlsx(xlsx) = &mut book {
                    let mut reader = xlsx.worksheet_cells_reader(&name).map_err(err)?;
                    let mut rows = std::collections::BTreeMap::<u32, Vec<String>>::new();
                    let mut cols = 0;
                    let mut allocated = 0;
                    while let Some(cell) = reader.next_cell().map_err(err)? {
                        let (r, c) = cell.get_position();
                        let row = rows.entry(r).or_default();
                        let end = c as usize + 1;
                        if end > row.len() {
                            allocated += end - row.len();
                            if allocated > 2_000_000 {
                                return Err("工作表过大".into());
                            }
                            row.resize_with(end, String::new);
                        }
                        cols = cols.max(end);
                        row[end - 1] = calamine::Data::from(cell.get_value().clone()).to_string();
                    }
                    body.sheet(&name, cols, rows.into_values());
                } else {
                    let range = book.worksheet_range(&name).map_err(err)?;
                    body.sheet(
                        &name,
                        range.width(),
                        range
                            .rows()
                            .map(|row| row.iter().map(ToString::to_string).collect()),
                    );
                }
            }
        }
        _ => {
            let bytes = std::fs::read(path).map_err(err)?;
            let raw =
                String::from_utf8_lossy(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(&bytes));
            if ext == "rtf" {
                body.push(&rtf_text(&raw))
            } else {
                body.push(&raw)
            }
        }
    }
    Ok(body.finish())
}

#[test]
fn ai_text_and_columns() {
    let dir = tempfile::tempdir().unwrap();
    for ext in ["txt", "md"] {
        let path = dir.path().join(format!("test.{ext}"));
        std::fs::write(&path, "甲😀乙").unwrap();
        let d = extract_for_ai(&path, 2).unwrap();
        assert!(
            d.truncated
                && d.text.starts_with("甲😀\n")
                && d.text.contains("共 3 字，已截取前 2 字")
        );
    }
    let path = dir.path().join("test.csv");
    std::fs::write(&path, "A,B,C\n1,,3\nx|y,2\n").unwrap();
    assert!(extract_for_ai(&path, AI_LIMIT)
        .unwrap()
        .text
        .contains("| A | B | C |\n| --- | --- | --- |\n| 1 |  | 3 |\n| x\\|y | 2 |  |"));
}
#[test]
fn ai_pdf() {
    use lopdf::{dictionary, Stream};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.pdf");
    let mut pdf = lopdf::Document::with_version("1.5");
    let pages = pdf.new_object_id();
    let font=pdf.add_object(dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica","Encoding"=>"WinAnsiEncoding"});
    let page=pdf.add_object(dictionary!{"Type"=>"Page","Parent"=>pages,"Resources"=>dictionary!{"Font"=>dictionary!{"F1"=>font}},"MediaBox"=>vec![0.into(),0.into(),300.into(),400.into()]});
    pdf.objects.insert(
        pages,
        dictionary! {"Type"=>"Pages","Kids"=>vec![page.into()],"Count"=>1}.into(),
    );
    let catalog = pdf.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
    pdf.trailer.set("Root", catalog);
    pdf.save(&path).unwrap();
    assert!(extract_for_ai(&path, AI_LIMIT).unwrap().scanned_pdf);
    let contents=pdf.add_object(Stream::new(dictionary!{},b"BT /F1 12 Tf (Folio    reads this document with more than forty letters on one page) Tj ET".to_vec()));
    pdf.get_object_mut(page)
        .unwrap()
        .as_dict_mut()
        .unwrap()
        .set("Contents", contents);
    pdf.save(&path).unwrap();
    let d = extract_for_ai(&path, AI_LIMIT).unwrap();
    assert!(!d.scanned_pdf && d.text.contains("--- 第 1 页 ---\nFolio reads"));
    let encrypted = pdf.add_object(dictionary! {"Filter"=>"Standard"});
    pdf.trailer.set("Encrypt", encrypted);
    pdf.save(&path).unwrap();
    assert_eq!(
        extract_for_ai(&path, AI_LIMIT).unwrap_err(),
        "加密 PDF 请先解密后再读取"
    );
}

fn valid_name(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    !base.is_empty()
        && !name.ends_with([' ', '.'])
        && !name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        && !matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !((base.starts_with("COM") || base.starts_with("LPT"))
            && base.chars().count() == 4
            && base.ends_with([
                '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³',
            ]))
}
pub fn clean_name(name: &str, fallback: &str) -> String {
    let clean: String = name
        .chars()
        .take(100)
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let stem = clean.trim_matches([' ', '.']);
    if valid_name(stem) {
        stem.to_owned()
    } else {
        fallback.to_owned()
    }
}

// Unknown suffixes also classify as documents. Only accept explicitly known ones.
pub fn safe_extension(ext: &str, kind: &str) -> bool {
    let ext = ext.to_ascii_lowercase();
    folio_core::scanner::classify_extension(&ext).0 == kind
        && (kind != "doc"
            || matches!(
                ext.as_str(),
                "pdf"
                    | "xlsx"
                    | "xls"
                    | "csv"
                    | "pptx"
                    | "ppt"
                    | "txt"
                    | "md"
                    | "docx"
                    | "doc"
                    | "ods"
                    | "xml"
                    | "log"
                    | "ini"
                    | "toml"
                    | "rtf"
                    | "json"
                    | "yaml"
                    | "yml"
            ))
}

pub(super) fn library_filename(display: &str, src: &std::path::Path) -> String {
    let name = clean_name(display, "未命名素材");
    let ext = src
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let (kind, format) = folio_core::scanner::classify_extension(&ext);
    let ext = if safe_extension(&ext, kind)
        || matches!(ext.as_str(), "exr" | "tga" | "qoi" | "dds" | "pnm" | "ff")
    {
        ext.as_str()
    } else {
        "bin"
    };
    if let Some((_, suffix)) = name.rsplit_once('.')
        && (suffix.eq_ignore_ascii_case(ext)
            || (safe_extension(suffix, kind)
                && folio_core::scanner::classify_extension(suffix).1 == format))
    {
        return name;
    }
    format!("{name}.{ext}")
}

#[test]
fn library_names() {
    for name in [
        "CON",
        "NUL.png",
        "COM0.foo",
        "LPT9",
        "a:b?c*",
        "../x\\y. ",
        "evil.exe",
        "...",
        "a\u{0}",
    ] {
        let file = library_filename(name, std::path::Path::new("cache.png"));
        assert!(valid_name(&file) && file.ends_with(".png"), "{file}");
    }
    assert_eq!(
        library_filename("evil.exe", std::path::Path::new("a.blob")),
        "evil.exe.bin"
    );
}

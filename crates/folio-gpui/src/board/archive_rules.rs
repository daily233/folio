pub(super) fn valid_name(name: &str) -> bool {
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
pub(super) fn filename(name: &str) -> String {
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
    format!("{}.folio", if valid_name(stem) { stem } else { "画布" })
}
pub(super) fn unique(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut next = name.to_owned();
    for n in 2.. {
        if !taken(&next) {
            break;
        }
        next = format!("{name} ({n})")
    }
    next
}
pub(super) fn media_path(path: &str) -> bool {
    let Some((hash, ext)) = path.strip_prefix("media/").and_then(|s| s.split_once('.')) else {
        return false;
    };
    hash.len() == 64
        && hash.bytes().all(|c| c.is_ascii_hexdigit())
        && (1..=16).contains(&ext.len())
        && ext.bytes().all(|c| c.is_ascii_alphanumeric())
}
#[test]
fn paths() {
    let hash = "a".repeat(64);
    assert!(media_path(&format!("media/{hash}.png")));
    for p in [
        "",
        "../evil.png",
        "C:/evil",
        "/root",
        "media/../x",
        &format!("media/{hash}.x/y"),
    ] {
        assert!(!media_path(p))
    }
    for p in ["NUL.jpg", "com1.png", "a:b", "foo.", "../x", ".."] {
        assert!(!valid_name(p))
    }
    assert_eq!(filename("a:b"), "a_b.folio");
    assert_eq!(filename("CON"), "画布.folio");
}
#[test]
fn names() {
    assert_eq!(unique("猫", |n| matches!(n, "猫" | "猫 (2)")), "猫 (3)")
}

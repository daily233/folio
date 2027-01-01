pub(super) fn filename(name: &str) -> String {
    format!(
        "{}.fol",
        super::backend::board_names::clean_name(name, "画布")
    )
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
pub(super) fn blob_path(path: &str) -> bool {
    path.strip_prefix("blobs/").is_some_and(|hash| {
        hash.len() == 64
            && hash
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    })
}
#[test]
fn paths() {
    let hash = "a".repeat(64);
    assert!(blob_path(&format!("blobs/{hash}")));
    for p in [
        "",
        "../evil.png",
        "C:/evil",
        "/root",
        "blobs/../x",
        &format!("blobs/{hash}.png"),
        &format!("blobs/{}", hash.to_uppercase()),
        &format!("media/{hash}"),
    ] {
        assert!(!blob_path(p))
    }
    assert_eq!(filename("场景.v1"), "场景.v1.fol");
    assert_eq!(filename("a:b"), "a_b.fol");
    assert_eq!(filename("CON"), "画布.fol");
}
#[test]
fn names() {
    assert_eq!(unique("猫", |n| matches!(n, "猫" | "猫 (2)")), "猫 (3)")
}

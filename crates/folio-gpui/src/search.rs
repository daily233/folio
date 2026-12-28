use pinyin::ToPinyin;

pub struct Index {
    text: String,
    tags: Vec<String>,
}
impl Index {
    pub fn new(name: &str, note: &str, tags: &[String]) -> Self {
        let raw = format!("{} {} {}", name, note, tags.join(" ")).to_lowercase();
        let mut full = String::new();
        let mut initials = String::new();
        for c in raw.chars() {
            if let Some(p) = c.to_pinyin() {
                full.push_str(p.plain());
                initials.push(p.first_letter().chars().next().unwrap());
            } else {
                full.push(c);
                initials.push(c);
            }
        }
        Self {
            text: format!("{raw}\n{full}\n{initials}"),
            tags: tags.iter().map(|s| s.to_lowercase()).collect(),
        }
    }
    pub fn matches(&self, lowercase_query: &str) -> bool {
        lowercase_query
            .split_whitespace()
            .all(|q| match q.strip_prefix('#') {
                Some(tag) => !tag.is_empty() && self.tags.iter().any(|t| t == tag),
                None => self.text.contains(q),
            })
    }
}
#[test]
fn search() {
    let index = Index::new("上海A.PNG", "蓝色天空", &["旅行".into(), "Art".into()]);
    for q in [
        "",
        "上海",
        "sha",
        "shanghai",
        "shaNghaiA",
        "sha 蓝色",
        "shA lstk #旅行 #ART",
        "旅行",
        "lansetianKong",
        "png  art",
    ] {
        assert!(index.matches(&q.to_lowercase()), "{q}");
    }
    for q in ["#", "sh #旅", "#上海", "#art #失配", "蓝色 北京", "#lvxing"] {
        assert!(!index.matches(q));
    }
}

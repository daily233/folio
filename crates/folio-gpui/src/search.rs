use pinyin::ToPinyinMulti;
pub struct Index {
    text: String,
    tags: Vec<String>,
}
// Keep reachable query offsets rather than expanding a cartesian product of readings.
fn phonetic(text: &str, q: &str, exact: bool, short: bool) -> bool {
    if !q.is_ascii() {
        return false;
    }
    let mut offsets = vec![0];
    let mut next = Vec::new();
    for c in text.chars().filter(|c| c.is_alphanumeric()) {
        next.clear();
        if !exact {
            next.push(0)
        }
        let mut step = |syllable: &str| {
            for &at in &offsets {
                let tail = &q[at..];
                if tail.starts_with(syllable) {
                    next.push(at + syllable.len())
                } else if !exact && syllable.starts_with(tail) {
                    next.push(q.len())
                }
            }
        };
        if let Some(m) = c.to_pinyin_multi() {
            for p in m {
                let syllable = if short { p.first_letter() } else { p.plain() };
                if syllable.contains('ü') {
                    step(&syllable.replace('ü', "v"))
                } else {
                    step(syllable)
                }
            }
        } else {
            step(c.encode_utf8(&mut [0; 4]))
        }
        next.sort_unstable();
        next.dedup();
        if next.is_empty() {
            return false;
        }
        if !exact && next.last() == Some(&q.len()) {
            return true;
        }
        std::mem::swap(&mut offsets, &mut next);
    }
    offsets.contains(&q.len())
}
impl Index {
    pub fn new(name: &str, note: &str, tags: &[String]) -> Self {
        Self {
            text: format!("{} {} {}", name, note, tags.join(" ")).to_lowercase(),
            tags: tags.iter().map(|t| t.to_lowercase()).collect(),
        }
    }
    pub fn matches(&self, query: &str) -> bool {
        if query.chars().any(char::is_uppercase) {
            return self.matches(&query.to_lowercase());
        }
        let mut quoted = false;
        query
            .split(|c: char| {
                if c == '"' {
                    quoted = !quoted;
                }
                !quoted && c.is_whitespace()
            })
            .filter(|s| !s.is_empty())
            .all(|part| {
                let word = part.replace('"', "").replace('ü', "v");
                if let Some(q) = word.strip_prefix('#') {
                    !q.is_empty()
                        && self.tags.iter().any(|t| {
                            t == q || phonetic(t, q, true, false) || phonetic(t, q, true, true)
                        })
                } else {
                    self.text.contains(&word)
                        || phonetic(&self.text, &word, false, false)
                        || phonetic(&self.text, &word, false, true)
                }
            })
    }
}
#[test]
fn polyphonic() {
    let index = Index::new("重庆", "", &["旅行".into(), "UI 参考".into()]);
    for q in [
        "#lx",
        "#lvxing",
        "#lh",
        "chongqing",
        "zhongqing",
        "#\"UI 参考\"",
    ] {
        assert!(index.matches(q), "{q}")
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
    for q in ["#", "sh #旅", "#上海", "#art #失配", "蓝色 北京"] {
        assert!(!index.matches(q));
    }
}

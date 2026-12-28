use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};
use tokio::sync::OnceCell;

fn han(c: char) -> bool {
    matches!(c,'\u{3400}'..='\u{4dbf}'|'\u{4e00}'..='\u{9fff}'|'\u{f900}'..='\u{faff}'|'\u{20000}'..='\u{323af}')
}

fn dictionary() -> &'static [(&'static str, &'static str)] {
    static TERMS: OnceLock<Vec<(&str, &str)>> = OnceLock::new();
    TERMS.get_or_init(|| {
        let mut terms: Vec<_> = include_str!("cg.tsv")
            .lines()
            .map(|line| line.split_once('\t').expect("CG dictionary row"))
            .collect();
        terms.sort_by_key(|(key, _)| std::cmp::Reverse(key.chars().count()));
        terms
    })
}

// Preserve consecutive unknown characters as one phrase for the fallback service.
pub fn offline_query(mut text: &str) -> String {
    if !text.contains(han) {
        return text.trim().to_owned();
    }
    let mut tokens = vec![];
    let mut raw = String::new();
    while let Some(c) = text.chars().next() {
        let found = if han(c) {
            dictionary().iter().find(|(word, _)| text.starts_with(word))
        } else {
            None
        };
        if !raw.is_empty()
            && (found.is_some() || c.is_whitespace() || raw.starts_with(han) != han(c))
        {
            tokens.push(std::mem::take(&mut raw))
        }
        if let Some((key, value)) = found {
            tokens.push(value.to_string());
            text = &text[key.len()..];
        } else {
            if !c.is_whitespace() {
                raw.push(c)
            }
            text = &text[c.len_utf8()..];
        }
    }
    if !raw.is_empty() {
        tokens.push(raw)
    }
    tokens.join(" ")
}

type Entry = Arc<OnceCell<(Instant, Option<String>)>>;
#[derive(Default)]
struct Cache(Mutex<VecDeque<(String, Entry)>>);
impl Cache {
    fn entry(&self, key: &str) -> Entry {
        let mut lru = self.0.lock().unwrap_or_else(|err| err.into_inner());
        let existing = lru
            .iter()
            .position(|(k, _)| k == key)
            .and_then(|i| lru.remove(i));
        let cell = existing
            .map(|(_, cell)| cell)
            .filter(
                |c| !matches!(c.get(),Some((time,None)) if time.elapsed()>Duration::from_secs(30)),
            )
            .unwrap_or_default();
        lru.push_front((key.into(), cell.clone()));
        lru.truncate(128);
        cell
    }
}

async fn lookup(text: &str) -> Option<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(2500))
        .build()
        .ok()?;
    let data = client
        .get("https://api.mymemory.translated.net/get")
        .query(&[("langpair", "zh-CN|en"), ("q", text)])
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json::<serde_json::Value>()
        .await
        .ok()?;
    if data["responseStatus"] != 200 {
        return None;
    }
    let value = data["responseData"]["translatedText"].as_str()?.trim();
    (!value.is_empty() && !value.contains(han) && value.len() <= 1024).then(|| value.into())
}

async fn resolve(
    input: &str,
    cache: &Cache,
    fetch: impl AsyncFn(&str) -> Option<String>,
) -> String {
    let offline = offline_query(input);
    if !offline.contains(han) {
        return offline;
    }
    let deadline = tokio::time::Instant::now() + Duration::from_millis(2500);
    let mut terms = Vec::new();
    for part in offline.split_whitespace() {
        if !part.contains(han) || part.len() > 500 || tokio::time::Instant::now() >= deadline {
            terms.push(part.to_owned());
            continue;
        }
        let cell = cache.entry(part);
        let result = tokio::time::timeout_at(
            deadline,
            cell.get_or_init(|| async {
                let value = fetch(part).await;
                (Instant::now(), value)
            }),
        )
        .await;
        terms.push(
            result
                .ok()
                .and_then(|(_, v)| v.clone())
                .unwrap_or_else(|| part.to_owned()),
        )
    }
    terms.join(" ")
}
pub async fn translated(input: &str, enabled: bool) -> (String, String) {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    let input = input.trim();
    if input.is_empty() {
        return (String::new(), "推荐精选".into());
    }
    if !enabled {
        return (input.into(), format!("自动英译已关闭，按原词检索：{input}"));
    }
    if !input.contains(han) {
        return (
            input.into(),
            format!("当前关键词已是英文，直接检索：{input}"),
        );
    }
    let cache = CACHE.get_or_init(Cache::default);
    let cell = cache.entry(input);
    let online = cell
        .get_or_init(|| async {
            let result = if input.len() <= 500 {
                lookup(input).await
            } else {
                None
            };
            (Instant::now(), result)
        })
        .await
        .1
        .clone();
    let (terms, source) = match online {
        Some(v) => (v, "在线翻译"),
        None => {
            let terms = resolve(input, cache, lookup).await;
            let method = if terms == offline_query(input) {
                "离线词库"
            } else {
                "在线补译"
            };
            (terms, method)
        }
    };
    let status = if terms == input {
        format!("未找到译文，按原词检索：{input}")
    } else {
        format!("已自动英译：{input} → {terms}（{source}）")
    };
    (terms, status)
}
pub async fn translate_query(input: &str, online: bool) -> String {
    translated(input, online).await.0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn longest_and_mixed() {
        let unique: std::collections::HashSet<_> = dictionary().iter().map(|t| t.0).collect();
        assert_eq!(unique.len(), dictionary().len());
        assert!(unique.len() >= 120);
        assert_eq!(
            offline_query("UE5 赛博朋克雨夜"),
            "UE5 cyberpunk rain night"
        );
        assert_eq!(
            offline_query("风格化木头材质"),
            "stylized wood material pbr"
        );
        assert_eq!(
            offline_query("虚幻引擎超写实环境光遮蔽"),
            "unreal engine photorealistic ambient occlusion"
        );
        assert_eq!(offline_query("森林4K HDRI+CG"), "forest 4K HDRI+CG");
        assert_eq!(offline_query("VR  / ART"), "VR  / ART");
    }
    #[tokio::test]
    async fn residual_and_shared_cache() {
        let cache = Cache::default();
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let fetch = async |q: &str| {
            assert_eq!(q, "薄纱");
            calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            tokio::task::yield_now().await;
            Some("gauze".to_owned())
        };
        let (a, b) = tokio::join!(
            resolve("薄纱森林", &cache, &fetch),
            resolve("UE5薄纱", &cache, &fetch)
        );
        assert_eq!(a, "gauze forest");
        assert_eq!(b, "UE5 gauze");
        assert_eq!(calls.into_inner(), 1);
        assert_eq!(
            resolve("机甲孤帆", &cache, async |_| None).await,
            "mecha robot 孤帆"
        );
        assert_eq!(translate_query("机甲孤帆", false).await, "机甲孤帆");
    }
    #[tokio::test]
    async fn stalled_translation_preserves_original_fragment() {
        let result = resolve("UE5薄纱森林", &Cache::default(), async |_| {
            std::future::pending().await
        })
        .await;
        assert_eq!(result, "UE5 薄纱 forest");
    }
    #[test]
    fn lru_eviction() {
        let cache = Cache::default();
        let first = cache.entry("0");
        let second = cache.entry("1");
        for i in 2..128 {
            cache.entry(&i.to_string());
        }
        cache.entry("0");
        cache.entry("128");
        assert!(Arc::ptr_eq(&first, &cache.entry("0")));
        assert!(!Arc::ptr_eq(&second, &cache.entry("1")));
    }
}

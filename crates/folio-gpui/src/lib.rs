pub mod backend;
pub mod search;
use folio_core::models::Asset;
use std::{
    collections::{HashSet, VecDeque},
    ops::Range,
};

pub fn row(i: usize, n: usize, len: usize) -> Range<usize> {
    (i * n).min(len)..((i + 1) * n).min(len)
}
pub fn columns(width: f32, list: bool) -> usize {
    if list {
        1
    } else {
        (width / 172.).floor().max(1.) as usize
    }
}
#[derive(Default)]
pub struct Selection {
    pub ids: HashSet<String>,
    pub current: Option<String>,
}
impl Selection {
    pub fn select(&mut self, id: String, multi: bool) {
        if !multi {
            self.ids.clear();
        }
        if !self.ids.insert(id.clone()) {
            self.ids.remove(&id);
            self.current = self.ids.iter().next().cloned();
        } else {
            self.current = Some(id);
        }
    }
}
#[derive(Default, Clone, PartialEq)]
pub enum Filter {
    #[default]
    All,
    Loose,
    Kind(String),
    Folder(String),
}
impl Filter {
    pub fn accepts(&self, a: &Asset) -> bool {
        match self {
            Self::All => true,
            Self::Loose => a.folder_id.is_empty(),
            Self::Kind(k) => a.file_type == *k,
            Self::Folder(p) => std::path::Path::new(&a.relative_path).starts_with(p),
        }
    }
    pub fn target(&self) -> String {
        if let Self::Folder(p) = self {
            p.clone()
        } else {
            String::new()
        }
    }
}

// Move hits to the back so visible tiles survive rapid scrolling.
pub struct Cache<T>(VecDeque<(String, T)>, usize);
impl<T> Cache<T> {
    pub fn new(limit: usize) -> Self {
        Self(VecDeque::new(), limit)
    }
    pub fn get(&mut self, key: &str) -> Option<&T> {
        let i = self.0.iter().position(|(k, _)| k == key)?;
        let pair = self.0.remove(i)?;
        self.0.push_back(pair);
        Some(&self.0.back()?.1)
    }
    pub fn put(&mut self, key: String, item: T) -> Option<T> {
        self.0.push_back((key, item));
        if self.0.len() > self.1 {
            self.0.pop_front().map(|(_, v)| v)
        } else {
            None
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grid() {
        assert_eq!(columns(800., false), 4);
        assert_eq!(columns(800., true), 1);
        assert_eq!(columns(0., false), 1);
        assert_eq!(row(2500, 4, 10002), 10000..10002);
        assert!(row(2, 4, 0).is_empty());
    }
    #[test]
    fn selection() {
        let mut s = Selection::default();
        s.select("a".into(), false);
        s.select("b".into(), true);
        assert_eq!(s.ids.len(), 2);
        s.select("b".into(), true);
        assert_eq!(s.current.as_deref(), Some("a"));
        s.select("c".into(), false);
        assert_eq!(s.ids.len(), 1);
    }
    #[test]
    fn cache() {
        let mut c = Cache::new(2);
        c.put("a".into(), 1);
        c.put("b".into(), 2);
        assert_eq!(c.get("a"), Some(&1));
        assert_eq!(c.put("c".into(), 3), Some(2));
    }
}

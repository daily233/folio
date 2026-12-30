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
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    LargeGrid,
    CompactGrid,
    List,
}
#[test]
fn view_cycle() {
    let mut v = ViewMode::LargeGrid;
    for expected in [ViewMode::CompactGrid, ViewMode::List, ViewMode::LargeGrid] {
        v = v.next_mode();
        assert!(v == expected);
    }
}
impl ViewMode {
    pub fn next_mode(self) -> Self {
        match self {
            Self::LargeGrid => Self::CompactGrid,
            Self::CompactGrid => Self::List,
            Self::List => Self::LargeGrid,
        }
    }
    pub fn columns(self, width: f32, step: i32) -> usize {
        let width_per_tile = match self {
            Self::LargeGrid => 220.,
            Self::CompactGrid => 136.,
            Self::List => return 1,
        };
        (width / (width_per_tile + step as f32 * 12.))
            .floor()
            .max(1.) as usize
    }
    pub fn height(self, step: i32) -> f32 {
        match self {
            Self::LargeGrid => 232. + step as f32 * 12.,
            Self::CompactGrid => 144. + step as f32 * 12.,
            Self::List => 50.,
        }
    }
}
#[derive(Default, Clone)]
pub struct Selection {
    pub anchor: Option<String>,
    pub ids: HashSet<String>,
    pub current: Option<String>,
}
impl Selection {
    pub fn range(&mut self, ids: impl Iterator<Item = String>, end: usize, add: bool) {
        let ids: Vec<_> = ids.collect();
        let Some(id) = ids.get(end) else { return };
        let start = ids
            .iter()
            .position(|v| Some(v) == self.anchor.as_ref())
            .unwrap_or(end);
        if !add {
            self.ids.clear()
        }
        self.ids
            .extend(ids[start.min(end)..=start.max(end)].iter().cloned());
        self.current = Some(id.clone());
        self.anchor = Some(ids[start].clone());
    }
    pub fn context(&mut self, id: String) {
        if self.ids.contains(&id) {
            self.current = Some(id)
        } else {
            self.select(id, false)
        }
    }
    pub fn select(&mut self, id: String, multi: bool) {
        self.anchor = Some(id.clone());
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
        self.matches_path(&a.folder_id, &a.relative_path, &a.file_type, false)
    }
    pub fn accepts_recursive(&self, a: &Asset) -> bool {
        self.matches_path(&a.folder_id, &a.relative_path, &a.file_type, true)
    }
    fn matches_path(&self, folder: &str, path: &str, kind: &str, recursive: bool) -> bool {
        match self {
            Self::All => recursive || folder.is_empty(),
            Self::Loose => folder.is_empty(),
            Self::Kind(k) => kind == k,
            Self::Folder(p) => {
                let path = std::path::Path::new(path);
                if recursive {
                    path.starts_with(p)
                } else {
                    path.parent() == Some(std::path::Path::new(p))
                }
            }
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
    pub fn peek(&self, key: &str) -> Option<&T> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    pub fn get(&mut self, key: &str) -> Option<&T> {
        let i = self.0.iter().position(|(k, _)| k == key)?;
        let pair = self.0.remove(i)?;
        self.0.push_back(pair);
        Some(&self.0.back()?.1)
    }
    pub fn remove_prefix(&mut self, prefix: &str) -> Vec<T> {
        let mut removed = Vec::new();
        for index in (0..self.0.len()).rev() {
            if self.0[index].0.starts_with(prefix) {
                removed.push(self.0.remove(index).unwrap().1)
            }
        }
        removed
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
        assert_eq!(ViewMode::LargeGrid.columns(800., 0), 3);
        assert_eq!(ViewMode::CompactGrid.columns(800., 0), 5);
        assert_eq!(ViewMode::List.columns(800., 0), 1);
        assert_eq!(ViewMode::CompactGrid.columns(0., 0), 1);
        assert_eq!(row(2500, 4, 10002), 10000..10002);
        assert!(row(2, 4, 0).is_empty());
    }
    #[test]
    fn cover_eviction_preserves_other_assets() {
        let mut cache = Cache::new(3);
        cache.put("abc:old".into(), 1);
        cache.put("abcd:old".into(), 2);
        cache.put("abc:other".into(), 3);
        assert_eq!(cache.remove_prefix("abc:").len(), 2);
        assert_eq!(cache.get("abcd:old"), Some(&2));
    }
    #[test]
    fn selection() {
        let mut s = Selection::default();
        s.select("a".into(), false);
        s.select("b".into(), true);
        s.context("a".into());
        assert_eq!(s.current.as_deref(), Some("a"));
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

#[test]
fn consecutive() {
    let mut s = Selection::default();
    s.select("3".into(), false);
    s.range((0..6).map(|n| n.to_string()), 1, false);
    assert_eq!(s.ids.len(), 3);
    s.range((0..6).map(|n| n.to_string()), 4, false);
    assert_eq!(s.ids.len(), 2);
}

#[test]
fn direct_and_recursive() {
    let matches =
        |filter: Filter, recursive| filter.matches_path("id", "A/B/file.jpg", "image", recursive);
    assert!(!matches(Filter::All, false));
    assert!(matches(Filter::All, true));
    assert!(!matches(Filter::Folder("A".into()), false));
    assert!(matches(Filter::Folder("A".into()), true));
    assert!(matches(Filter::Folder("A/B".into()), false));
}

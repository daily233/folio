use super::*;

#[derive(Clone, Default)]
pub(super) struct NavSnapshot {
    filter: Filter,
    filters: controls::Filters,
    query: String,
    title: String,
    preview: bool,
    compare: bool,
    selection: Selection,
    board_id: Option<String>,
    explore: Option<discover_ui::ResultsView>,
    detail: Option<usize>,
}
impl NavSnapshot {
    fn same_view(&self, other: &Self) -> bool {
        self.filter == other.filter
            && self.filters.color == other.filters.color
            && self.title == other.title
            && self.preview == other.preview
            && self.compare == other.compare
            && self.board_id == other.board_id
            && self.detail == other.detail
            && self.explore.as_ref().map(|v| &v.query) == other.explore.as_ref().map(|v| &v.query)
    }
}
fn record(
    previous: &mut Option<NavSnapshot>,
    back: &mut Vec<NavSnapshot>,
    forward: &mut Vec<NavSnapshot>,
    next: NavSnapshot,
) -> bool {
    let Some(old) = previous.replace(next) else {
        return false;
    };
    if old.same_view(previous.as_ref().unwrap()) {
        return false;
    }
    if back.len() >= 100 {
        back.remove(0);
    }
    back.push(old);
    forward.clear();
    true
}
fn step(
    from: &mut Vec<NavSnapshot>,
    to: &mut Vec<NavSnapshot>,
    current: NavSnapshot,
) -> Option<NavSnapshot> {
    let target = from.pop()?;
    to.push(current);
    Some(target)
}

impl Studio {
    fn snapshot(&self) -> NavSnapshot {
        NavSnapshot {
            filter: self.filter.clone(),
            filters: self.filters.clone(),
            query: self.query.clone(),
            title: self.title.clone(),
            preview: self.preview,
            compare: self.player.compare,
            selection: self.selection.clone(),
            board_id: self.board.active.as_ref().map(|b| b.id.clone()),
            explore: self.cg.open.then(|| self.cg.results_view()),
            detail: self.cg.detail,
        }
    }
    // Observe the committed view once per frame, including keyboard and async transitions.
    pub(super) fn track_navigation(&mut self) {
        let next = self.snapshot();
        if record(
            &mut self.nav_current,
            &mut self.nav_back,
            &mut self.nav_forward,
            next,
        ) {
            self.cg.reset_zoom()
        }
    }
    pub(super) fn navigate(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        let current = self.snapshot();
        let (from, to) = if forward {
            (&mut self.nav_forward, &mut self.nav_back)
        } else {
            (&mut self.nav_back, &mut self.nav_forward)
        };
        let Some(target) = step(from, to, current) else {
            return;
        };
        self.leave();
        self.title = target.title;
        self.filter = target.filter;
        self.filters = target.filters;
        if self.query != target.query {
            self.query = target.query;
            self.input
                .update(cx, |i, cx| i.set_value(self.query.clone(), w, cx));
        }
        self.selection = target.selection;
        self.preview = target.preview;
        self.player.compare = target.compare;
        self.scroll = Default::default();
        self.refresh();
        if self.selection.ids.len() != 2 {
            self.player.compare = false
        }
        if let Some(id) = target.board_id {
            self.open_board(id)
        }
        if let Some(results) = target.explore {
            self.cg.restore(results, target.detail);
            self.edit(self.cg.query.clone(), w, cx);
            if self.cg.empty() {
                self.explore(cx)
            }
        }
        w.focus(&self.focus);
        self.cg.reset_zoom();
        self.nav_current = Some(self.snapshot());
        cx.notify()
    }
}
#[core::prelude::v1::test]
fn history_roundtrip() {
    let mut back = vec![];
    let mut forward = vec![];
    let mut current = Some(NavSnapshot::default());
    let folder = NavSnapshot {
        filter: Filter::Folder("concept".into()),
        ..Default::default()
    };
    let detail = NavSnapshot {
        detail: Some(3),
        explore: Some(Default::default()),
        ..Default::default()
    };
    record(&mut current, &mut back, &mut forward, folder.clone());
    record(&mut current, &mut back, &mut forward, detail.clone());
    let previous = step(&mut back, &mut forward, detail).unwrap();
    assert!(previous.same_view(&folder));
    let next = step(&mut forward, &mut back, previous).unwrap();
    assert_eq!(next.detail, Some(3));
    current = step(&mut back, &mut forward, next);
    record(
        &mut current,
        &mut back,
        &mut forward,
        NavSnapshot {
            board_id: Some("b".into()),
            ..Default::default()
        },
    );
    assert!(forward.is_empty());
}

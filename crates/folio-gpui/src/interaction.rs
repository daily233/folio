use std::collections::HashSet;

pub type Pos = (f32, f32);
pub fn content(p: Pos, offset: f32) -> Pos {
    (p.0, p.1 - offset)
}

pub fn hits(
    a: Pos,
    b: Pos,
    width: f32,
    height: f32,
    cols: usize,
    count: usize,
) -> impl Iterator<Item = usize> {
    let cell = width / cols as f32;
    let top = a.1.min(b.1);
    let bottom = a.1.max(b.1);
    let start = (top / height) as usize;
    let end = ((bottom / height).ceil() as usize).min(count.div_ceil(cols));
    (start..end).flat_map(move |row| {
        let y = row as f32 * height;
        (0..cols).filter_map(move |col| {
            let i = row * cols + col;
            let x = col as f32 * cell;
            (i < count
                && y + 4. < bottom
                && y + height - 4. > top
                && x + 4. < a.0.max(b.0)
                && x + cell - 4. > a.0.min(b.0))
            .then_some(i)
        })
    })
}

pub fn merge<'a>(
    base: &HashSet<String>,
    ids: impl Iterator<Item = &'a String>,
) -> (HashSet<String>, Option<String>) {
    let mut result = base.clone();
    let mut last = None;
    for id in ids {
        result.insert(id.clone());
        last = Some(id);
    }
    (result, last.cloned())
}

pub fn rating_at_x(x: f32, width: f32) -> Option<u8> {
    if !(x >= 0. && x < width) {
        return None;
    }
    let slot = (x * 5. / width).floor().min(4.);
    let split = width * (slot * 100. + 42.) / 500.;
    Some(2 * (slot as u8) + if x < split { 1 } else { 2 })
}
pub fn click_rating(current: u8, target: u8) -> u8 {
    if current == target { 0 } else { target }
}
#[derive(Default)]
pub struct PendingRating {
    pub value: u8,
    writes: usize,
}
impl PendingRating {
    pub fn push(&mut self, value: u8) {
        self.value = value;
        self.writes += 1;
    }
    pub fn finish(&mut self) -> bool {
        self.writes -= 1;
        self.writes == 0
    }
}

pub fn tick_star(hover: Option<u8>, phase: &mut f32) -> bool {
    if hover.is_some() {
        *phase = (*phase + 0.055) % std::f32::consts::TAU;
        true
    } else {
        *phase = 0.;
        false
    }
}
#[test]
fn grid_list_and_padding() {
    let grid = |a, b| hits(a, b, 300., 80., 3, 5).collect::<Vec<_>>();
    assert_eq!(grid((299., 159.), (50., 40.)), [0, 1, 2, 3, 4]);
    assert!(grid((96., 10.), (104., 50.)).is_empty());
    assert!(grid((210., 90.), (290., 150.)).is_empty());
    assert_eq!(
        hits(
            content((5., 0.), -80.),
            content((60., 79.), -80.),
            300.,
            80.,
            1,
            4
        )
        .collect::<Vec<_>>(),
        [1]
    );
}
#[test]
fn additive_and_replace() {
    let base = HashSet::from(["a".to_owned()]);
    let ids = ["b".to_owned(), "c".to_owned()];
    let (set, last) = merge(&base, ids.iter());
    assert_eq!(set.len(), 3);
    assert_eq!(last.as_deref(), Some("c"));
    assert_eq!(merge(&HashSet::new(), ids.iter()).0.len(), 2);
    assert_eq!(merge(&base, std::iter::empty()), (base, None));
}
#[test]
fn rating_slots() {
    for (x, r) in [
        (-1., None),
        (0., Some(1)),
        (10., Some(1)),
        (10.08, Some(2)),
        (72., Some(7)),
        (80., Some(7)),
        (82.08, Some(8)),
        (84., Some(8)),
        (119., Some(10)),
        (120., None),
    ] {
        assert_eq!(rating_at_x(x, 120.), r, "{x}");
    }
    assert_eq!(rating_at_x(0., 0.), None);
    assert_eq!(click_rating(8, 8), 0);
    assert_eq!(click_rating(7, 8), 8);
}
#[test]
fn hover_animation() {
    let mut phase = 0.;
    assert!(tick_star(rating_at_x(84., 120.), &mut phase));
    assert!(phase > 0.);
    assert!(!tick_star(None, &mut phase));
    assert_eq!(phase, 0.);
}

#[test]
fn rapid_rating_changes() {
    let mut pending = PendingRating::default();
    pending.push(7);
    pending.push(click_rating(pending.value, 8));
    assert!(!pending.finish());
    assert_eq!(pending.value, 8);
    pending.push(click_rating(pending.value, 8));
    assert!(!pending.finish());
    assert_eq!(pending.value, 0);
    assert!(pending.finish());
}

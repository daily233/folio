use super::*;

pub(crate) const ACTIONS: [&str; 9] = [
    "选区紧密排布",
    "横向排成一行",
    "竖向排成一列",
    "左对齐",
    "水平居中",
    "右对齐",
    "顶对齐",
    "垂直居中",
    "底对齐",
];

#[derive(Clone, Copy)]
pub(super) struct Placement {
    pub x: f64,
    pub y: f64,
    pub k: f64,
}

// Keep the common band of each row so a tall image cannot bridge two rows.
fn reading_order<T>(items: &mut [T], rect: impl Fn(&T) -> (f64, f64, f64)) {
    items.sort_by(|a, b| rect(a).1.total_cmp(&rect(b).1));
    let mut rest = items;
    while let Some(first) = rest.first() {
        let (_, mut top, h) = rect(first);
        let mut bottom = top + h;
        let mut n = 1;
        for item in &rest[1..] {
            let (_, y, height) = rect(item);
            let end = bottom.min(y + height);
            if end - y < 0.5 * height.min(bottom - top) {
                break;
            }
            top = y;
            bottom = end;
            n += 1;
        }
        let (row, tail) = rest.split_at_mut(n);
        // Stable sort preserves y and then original order for ties.
        row.sort_by(|a, b| rect(a).0.total_cmp(&rect(b).0));
        rest = tail;
    }
}

#[core::prelude::v1::test]
fn visual_reading_order() {
    for mut items in [
        vec![(3, 200., 0., 100.), (1, 0., 20., 100.), (2, 100., 5., 100.)],
        vec![
            (4, 0., 130., 100.),
            (3, 200., 0., 100.),
            (1, 2., 20., 100.),
            (6, 198., 139., 100.),
            (2, 100., 5., 100.),
            (5, 99., 125., 100.),
        ],
        vec![
            (4, 110., 160., 80.),
            (2, 100., 0., 210.),
            (3, 0., 150., 90.),
            (1, 0., 50., 60.),
        ],
    ] {
        reading_order(&mut items, |&(_, x, y, h)| (x, y, h));
        assert!(items.iter().enumerate().all(|(j, i)| i.0 == j + 1));
    }
}

// Justified shelves. Each row's height is linear in the available width,
// so we can solve for an exact output long edge with fixed pixel gutters.
pub(super) fn shelves(
    items: &[&BoardItem],
    gap: f64,
    edge: f64,
) -> Option<(f64, f64, Vec<Placement>)> {
    let n = items.len();
    if n == 0 || items.iter().any(|i| !(i.width > 0. && i.height > 0.)) {
        return None;
    }
    let mut order: Vec<_> = (0..n).collect();
    reading_order(&mut order, |&j| (items[j].x, items[j].y, items[j].height));
    let rows = ((n as f64).sqrt().round() as usize).max(1);
    let mut slope = 0.;
    let mut offset = (rows - 1) as f64 * gap;
    let mut bands = vec![];
    for r in 0..rows {
        let ids = &order[r * n / rows..(r + 1) * n / rows];
        let ratio = ids
            .iter()
            .map(|&j| items[j].width / items[j].height)
            .sum::<f64>();
        let gutters = gap * (ids.len() - 1) as f64;
        slope += 1. / ratio;
        offset -= gutters / ratio;
        bands.push((ids, ratio, gutters));
    }
    let width = edge.min((edge - offset) / slope);
    let mut places = vec![
        Placement {
            x: 0.,
            y: 0.,
            k: 1.
        };
        n
    ];
    let mut y = 0.;
    for (ids, ratio, gutters) in bands {
        let height = (width - gutters) / ratio;
        if !height.is_finite() || height <= 0. {
            return None;
        }
        let mut x = 0.;
        for &j in ids {
            let k = height / items[j].height;
            places[j] = Placement { x, y, k };
            x += items[j].width * k + gap;
        }
        y += height + gap;
    }
    Some((width, y - gap, places))
}

pub(super) fn arrange(items: &mut [BoardItem], ids: &HashSet<String>, op: &str) {
    let mut selected: Vec<_> = items.iter_mut().filter(|i| ids.contains(&i.id)).collect();
    if selected.len() < 2 {
        return;
    }
    let mut left = f64::INFINITY;
    let mut top = left;
    let mut right = -left;
    let mut bottom = right;
    let mut area = 0.;
    let mut width = 0.;
    let mut height = 0.;
    for i in &selected {
        left = left.min(i.x);
        top = top.min(i.y);
        right = right.max(i.x + i.width);
        bottom = bottom.max(i.y + i.height);
        area += i.width * i.height;
        width += i.width;
        height += i.height;
    }
    let count = selected.len() as f64;
    let mut x = left;
    let mut y = top;
    let mut packed = vec![];
    match op {
        "横向排成一行" => reading_order(&mut selected, |i| (i.x, i.y, i.height)),
        "竖向排成一列" => selected.sort_by(|a, b| a.y.total_cmp(&b.y)),
        "选区紧密排布" => {
            let refs: Vec<_> = selected.iter().map(|i| &**i).collect();
            let Some((_, _, p)) = shelves(&refs, 8., area.sqrt() * 1.25 + 8. * count.sqrt()) else {
                return;
            };
            packed = p;
        }
        _ => (),
    }
    for (j, i) in selected.into_iter().enumerate() {
        let mut p = Placement {
            x: i.x,
            y: i.y,
            k: 1.,
        };
        match op {
            "左对齐" => p.x = left,
            "水平居中" => p.x = (left + right - i.width) / 2.,
            "右对齐" => p.x = right - i.width,
            "顶对齐" => p.y = top,
            "垂直居中" => p.y = (top + bottom - i.height) / 2.,
            "底对齐" => p.y = bottom - i.height,
            "横向排成一行" => {
                p = Placement {
                    x,
                    y,
                    k: height / count / i.height,
                };
                x += i.width * p.k + 8.;
            }
            "竖向排成一列" => {
                p = Placement {
                    x,
                    y,
                    k: width / count / i.width,
                };
                y += i.height * p.k + 8.;
            }
            "选区紧密排布" => {
                p = packed[j];
                p.x += left;
                p.y += top;
            }
            _ => return,
        }
        if i.kind == "stroke" {
            paint::transform(i, p.x - i.x, p.y - i.y, p.k);
        } else {
            i.x = p.x;
            i.y = p.y;
        }
        i.width *= p.k;
        i.height *= p.k;
    }
}
#[core::prelude::v1::test]
fn scoped_layouts() {
    let item = |id: &str, x: f64, kind: &str| BoardItem {
        id: id.into(),
        kind: kind.into(),
        asset_id: None,
        x,
        y: 10.,
        width: 20.,
        height: 20.,
        z_index: 0,
        flip_x: false,
        flip_y: false,
        grayscale: false,
        crop_json: None,
        depth_json: None,
        grade_json: None,
        note_text: String::new(),
    };

    for op in ["横向排成一行", "选区紧密排布"] {
        let mut grid: Vec<_> = [
            (2., 15.),
            (50., 0.),
            (101., 10.),
            (0., 115.),
            (52., 100.),
            (99., 110.),
        ]
        .into_iter()
        .enumerate()
        .map(|(j, (x, y))| {
            let mut i = item(&j.to_string(), x, "image");
            i.y = y;
            i.height = 60.;
            i
        })
        .collect();
        let ids = grid.iter().map(|i| i.id.clone()).collect();
        arrange(&mut grid, &ids, op);
        assert!(
            grid.windows(2)
                .all(|p| p[0].y < p[1].y || (p[0].y == p[1].y && p[0].x < p[1].x))
        );
    }
    let mut ink = item("ink", 0., "stroke");
    ink.note_text =
        json!({"tool":"Pen","color":0xff0000,"width":2.,"points":[[0.,10.],[20.,30.]]}).to_string();
    let mut wide = item("photo", 100., "image");
    wide.width = 80.;
    wide.height = 40.;
    let mut pair = [ink, wide];
    arrange(
        &mut pair,
        &HashSet::from(["ink".into(), "photo".into()]),
        "横向排成一行",
    );
    let stroke: paint::Stroke = serde_json::from_str(&pair[0].note_text).unwrap();
    assert_eq!(stroke.width, 3.);
    assert_eq!(stroke.path(), vec![(0., 10.), (30., 40.)]);
    assert_eq!(pair[1].width, 60.);
    for (n, op) in ACTIONS.iter().enumerate() {
        let mut a = [
            item("a", 100., "image"),
            item("b", 0., "image"),
            item("c", -500., "note"),
        ];
        a[0].y = 90.;
        a[0].width = 40.;
        a[0].height = 40.;
        arrange(&mut a, &HashSet::from(["a".into(), "b".into()]), op);
        let [a, b, c] = a;
        assert_eq!((c.x, c.y, c.width, c.height), (-500., 10., 20., 20.));
        match n {
            0 | 1 => {
                assert_eq!((b.x, b.y, a.y), (0., 10., 10.));
                assert_eq!(a.x, b.width + 8.);
                assert_eq!(a.height, b.height);
            }
            2 => {
                assert_eq!((b.x, b.y, a.x), (0., 10., 0.));
                assert_eq!(a.y, 18. + b.height);
                assert_eq!(a.width, b.width);
            }
            _ => {
                for i in [a, b] {
                    let t = ((n - 3) % 3) as f64 / 2.;
                    if n < 6 {
                        assert_eq!(i.x + t * i.width, 140. * t)
                    } else {
                        assert_eq!(i.y + t * i.height, 10. + 120. * t)
                    }
                }
            }
        }
    }
}

// Work in board units until the final uniform scaling. Each global cut is
// outside every rectangle, so it cannot split a pinned annotation.
pub(super) fn compress_gaps(
    items: &[&BoardItem],
    gap: f64,
    edge: f64,
) -> Option<(f64, f64, Vec<Placement>)> {
    let n = items.len();
    if n == 0
        || items.iter().any(|i| {
            !(i.width > 0.
                && i.height > 0.
                && (i.x + i.width).is_finite()
                && (i.y + i.height).is_finite())
        })
    {
        return None;
    }
    let start: Vec<_> = items.iter().map(|i| [i.x, i.y]).collect();
    let size: Vec<_> = items.iter().map(|i| [i.width, i.height]).collect();
    let mut order = [(0..n).collect::<Vec<_>>(), (0..n).collect()];
    for axis in 0..2 {
        order[axis].sort_by(|&i, &j| start[i][axis].total_cmp(&start[j][axis]));
    }
    // Connected components of the original overlap graph move as rigid units.
    let mut group: Vec<_> = (0..n).collect();
    for i in 0..n {
        for j in 0..i {
            if group[i] != group[j]
                && (0..2).all(|a| {
                    start[i][a] < start[j][a] + size[j][a] && start[j][a] < start[i][a] + size[i][a]
                })
            {
                let (from, to) = (group[i], group[j]);
                for id in &mut group {
                    if *id == from {
                        *id = to;
                    }
                }
            }
        }
    }
    let mut members = vec![vec![]; n];
    for i in 0..n {
        members[group[i]].push(i);
    }
    let mut g = 0.;
    for step in 0..16 {
        let mut pos = start.clone();
        for a in 0..2 {
            let mut end = start[order[a][0]][a];
            let mut cut = end;
            for &i in &order[a] {
                let x = start[i][a];
                cut += (x - end - g).max(0.);
                pos[i][a] = x - cut;
                end = end.max(x + size[i][a]);
            }
        }
        // Tighten rows/columns hidden behind a spanning rectangle. Bound the
        // translation by every member's clearance, retaining any smaller gap.
        for a in 0..2 {
            let b = 1 - a;
            let mut visited = vec![false; n];
            for &first in &order[a] {
                let id = group[first];
                if visited[id] {
                    continue;
                }
                visited[id] = true;
                let mut shift = pos[first][a];
                let mut neighbor = false;
                for &i in &members[id] {
                    for j in 0..n {
                        if group[j] == id || start[j][a] >= start[i][a] {
                            continue;
                        }
                        let distance = pos[i][a] - pos[j][a];
                        shift = shift.min(distance.max(0.));
                        let cross = (pos[i][b] - pos[j][b] - size[j][b])
                            .max(pos[j][b] - pos[i][b] - size[i][b]);
                        if cross < 0. {
                            neighbor = true;
                        }
                        if cross < 0. || cross + 1e-9 < g {
                            shift = shift.min((distance - size[j][a] - g).max(0.));
                        }
                    }
                }
                if neighbor && shift > 0. {
                    for &i in &members[id] {
                        pos[i][a] -= shift;
                    }
                }
            }
        }
        let span = |a: usize| (0..n).map(|i| pos[i][a] + size[i][a]).fold(0., f64::max);
        let (w, h) = (span(0), span(1));
        let k = edge / w.max(h);
        if !k.is_finite() || k <= 0. {
            return None;
        }
        if (g * k - gap).abs() < 1e-8 || step == 15 {
            return Some((
                w * k,
                h * k,
                pos.into_iter()
                    .map(|[x, y]| Placement {
                        x: x * k,
                        y: y * k,
                        k,
                    })
                    .collect(),
            ));
        }
        g = gap / k;
    }
    None
}

#[core::prelude::v1::test]
fn compact_topology() {
    let item = |id: &str, x: f64, kind: &str| BoardItem {
        id: id.into(),
        kind: kind.into(),
        asset_id: None,
        x,
        y: 10.,
        width: 20.,
        height: 20.,
        z_index: 0,
        flip_x: false,
        flip_y: false,
        grayscale: false,
        crop_json: None,
        depth_json: None,
        grade_json: None,
        note_text: String::new(),
    };

    let rect = |x, y, width, height| BoardItem {
        x,
        y,
        width,
        height,
        ..item("", x, "image")
    };
    let pack = |v: &[BoardItem]| {
        compress_gaps(&v.iter().collect::<Vec<_>>(), 16., 1920.)
            .unwrap()
            .2
    };
    let near = |v: f64| assert!(v.abs() < 1e-6, "{v}");
    let row = pack(&[
        rect(0., 2., 100., 100.),
        rect(5000., 0., 80., 90.),
        rect(9000., 1., 120., 60.),
    ]);
    for i in 1..3 {
        near(row[i].k - row[0].k);
        near(row[i].x - row[i - 1].x - [100., 80.][i - 1] * row[0].k - 16.);
    }
    near(row[0].y - 2. * row[0].k);
    let grid = pack(&[
        rect(0., 0., 100., 100.),
        rect(900., 0., 100., 100.),
        rect(0., 800., 100., 100.),
        rect(900., 800., 100., 100.),
    ]);
    for i in 0..4 {
        near(grid[i].x - (i % 2) as f64 * 968.);
        near(grid[i].y - (i / 2) as f64 * 968.);
    }
    // A wide top card removes every global X cut. The rows underneath
    // must still tighten, including when both right edges share an X.
    let rows = pack(&[
        rect(0., 0., 900., 50.),
        rect(0., 100., 100., 50.),
        rect(700., 100., 100., 50.),
        rect(0., 200., 100., 50.),
        rect(700., 200., 100., 50.),
    ]);
    near(rows[2].x - 100. * rows[0].k - 16.);
    near(rows[4].x - rows[2].x);
    let p = pack(&[
        rect(0., 0., 80., 600.),
        rect(500., 0., 100., 80.),
        rect(500., 500., 100., 80.),
        rect(510., 510., 30., 20.),
    ]);
    near(p[1].x - p[0].k * 80. - 16.);
    near(p[2].x - p[1].x);
    near(p[2].y - p[1].k * 80. - 16.);
    near(p[3].x - p[2].x - 10. * p[2].k);
    near(p[3].y - p[2].y - 10. * p[2].k);
}

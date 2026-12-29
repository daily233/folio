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
    order.sort_by(|&a, &b| {
        items[a]
            .y
            .total_cmp(&items[b].y)
            .then(items[a].x.total_cmp(&items[b].x))
    });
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
        "横向排成一行" => selected.sort_by(|a, b| a.x.total_cmp(&b.x)),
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
        grayscale: false,
        crop_json: None,
        depth_json: None,
        grade_json: None,
        note_text: String::new(),
    };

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

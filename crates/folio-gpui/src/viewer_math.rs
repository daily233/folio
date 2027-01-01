pub type Pair = (f32, f32);
pub const MAX: f32 = 16.;

pub fn zoom_around(
    pan: Pair,
    old_zoom: f32,
    new_zoom: f32,
    cursor_from_center: Pair,
    stage: Pair,
) -> Pair {
    let ratio = new_zoom / old_zoom.max(f32::EPSILON);
    let axis = |p: f32, c: f32| c - (c - p) * ratio;
    clamp_pan(
        (
            axis(pan.0, cursor_from_center.0),
            axis(pan.1, cursor_from_center.1),
        ),
        new_zoom,
        stage,
    )
}

pub fn clamp_pan(pan: Pair, zoom: f32, stage: Pair) -> Pair {
    let axis = |p: f32, n: f32| {
        let bound = (n * (zoom + 1.) / 2. - 48.).max(0.);
        p.clamp(-bound, bound)
    };
    (axis(pan.0, stage.0), axis(pan.1, stage.1))
}

#[derive(Clone, Copy, Default)]
pub struct Pane {
    pub size: Pair,
    pub cursor: Pair,
    pub right: bool,
}
impl Pane {
    pub fn new(mut size: Pair, mut local: Pair, side: bool, split: f32) -> Self {
        let right = local.0 >= size.0 * if side { 0.5 } else { split };
        if side {
            size.0 /= 2.;
            if right {
                local.0 -= size.0
            }
        }
        Self {
            size,
            cursor: (local.0 - size.0 / 2., local.1 - size.1 / 2.),
            right,
        }
    }
    pub fn pixel(self, pan: Pair, z: f32, (w, h): (u32, u32)) -> Option<(u32, u32)> {
        let scale = z * (self.size.0 / w as f32).min(self.size.1 / h as f32);
        let x = (self.cursor.0 - pan.0) / scale + w as f32 / 2.;
        let y = (self.cursor.1 - pan.1) / scale + h as f32 / 2.;
        (x >= 0. && y >= 0. && x < w as f32 && y < h as f32).then_some((x as u32, y as u32))
    }
}
pub fn hex([r, g, b, _]: [u8; 4]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

// A full six output pixels per source texel, including the one under the reticle.
pub fn lens_offset(n: u32) -> i64 {
    (i64::from(n) - 74 + 3).div_euclid(6)
}

pub fn placement(pos: Pair, size: Pair) -> Pair {
    let axis = |p: f32, n: f32, len: f32| {
        (if p + 18. + len <= n {
            p + 18.
        } else {
            p - 18. - len
        })
        .clamp(0., (n - len).max(0.))
    };
    (axis(pos.0, size.0, 149.), axis(pos.1, size.1, 181.))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anchored() {
        let c = (75., -55.);
        let mut p = (20., -10.);
        let mut z = 2.;
        for next in [MAX, 4., 2., 1., 0.5, 0.25, 1., 2.] {
            let q = zoom_around(p, z, next, c, (500., 300.));
            assert_eq!(
                ((c.0 - p.0) / z, (c.1 - p.1) / z),
                ((c.0 - q.0) / next, (c.1 - q.1) / next)
            );
            p = q;
            z = next;
        }
        assert_eq!(zoom_around(p, z, 4., (0., 0.), (500., 300.)), (40., -20.));
    }
    #[test]
    fn free_pan_and_sample() {
        let pane = Pane::new((200., 200.), (120., 105.), false, 1.);
        for z in [1., 0.5] {
            let p = clamp_pan((10., -5.), z, pane.size);
            assert_eq!(p, (10., -5.));
            let q = zoom_around(p, z, z / 2., pane.cursor, pane.size);
            assert_eq!(q, (15., 0.));
            assert_eq!(
                pane.pixel(p, z, (400, 200)),
                pane.pixel(q, z / 2., (400, 200))
            );
            assert_eq!(
                pane.pixel(p, z, (400, 200)),
                Some(if z == 1. { (220, 120) } else { (240, 140) })
            );
        }
        assert_eq!(clamp_pan((900., -900.), 2., (500., 300.)), (702., -402.));
    }
    #[test]
    fn contain() {
        let at = |x, y| Pane::new((200., 200.), (x, y), false, 1.);
        for (w, h, x, y) in [(400, 200, 100., 49.), (200, 400, 150., 100.)] {
            assert_eq!(at(x, y).pixel((0., 0.), 1., (w, h)), None);
        }
        assert_eq!(
            at(80., 120.).pixel((10., -5.), 2., (400, 200)),
            Some((170, 125))
        );
        assert_eq!(at(0., 50.).pixel((0., 0.), 1., (400, 200)), Some((0, 0)));
    }
    #[test]
    fn comparison() {
        let at = |x, side| Pane::new((400., 200.), (x, 100.), side, 0.3);
        assert_eq!(at(300., true).cursor, at(100., true).cursor);
        assert!(at(130., false).right);
        assert_eq!(at(130., false).cursor, (-70., 0.));
    }
    #[test]
    fn transformed_pixels() {
        // The cache stores the result of Effects::original, already oriented and graded.
        let p = Pane::new((200., 100.), (25., 50.), false, 1.);
        let (x, y) = p.pixel((0., 0.), 1., (2, 1)).unwrap();
        let mut row = [[0, 0, 0, 255], [56, 189, 248, 255]];
        row.reverse();
        assert_eq!(y, 0);
        assert_eq!(hex(row[x as usize]), "#38BDF8");
        let gray = row.map(|[r, g, b, a]| {
            let l = (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32).round() as u8;
            [l, l, l, a]
        });
        assert_eq!(hex(gray[x as usize]), "#A5A5A5");
    }
    #[test]
    fn loupe_center() {
        assert_eq!(lens_offset(74), 0);
        assert_eq!((0..149).filter(|&i| lens_offset(i) == 0).count(), 6);
        assert_eq!((lens_offset(68), lens_offset(80)), (-1, 1));
    }
    #[test]
    fn edges() {
        for x in [0., 400., 799.] {
            for y in [0., 599.] {
                let (l, t) = placement((x, y), (800., 600.));
                assert!(l >= 0. && l + 149. <= 800. && t >= 0. && t + 181. <= 600.);
            }
        }
    }
}

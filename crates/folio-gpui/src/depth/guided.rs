use super::*;

// Separable running sums with truncated windows at image boundaries.
fn mean(w: usize, h: usize, r: usize, f: impl Fn(usize) -> f32) -> Vec<f32> {
    let mut buf = vec![0.; w * h];
    for y in 0..h {
        let row = |x| f(y * w + x) as f64;
        let mut sum = 0.;
        for x in 0..w + r {
            if x < w {
                sum += row(x);
            }
            if x > 2 * r {
                sum -= row(x - 2 * r - 1);
            }
            if x >= r {
                buf[y * w + x - r] =
                    (sum / ((x + 1).min(w) - x.saturating_sub(2 * r)) as f64) as f32;
            }
        }
    }
    let mut col = vec![0.; h];
    for x in 0..w {
        let mut sum = 0.;
        for y in 0..h + r {
            if y < h {
                sum += buf[y * w + x] as f64;
            }
            if y > 2 * r {
                sum -= buf[(y - 2 * r - 1) * w + x] as f64;
            }
            if y >= r {
                col[y - r] = (sum / ((y + 1).min(h) - y.saturating_sub(2 * r)) as f64) as f32;
            }
        }
        for y in 0..h {
            buf[y * w + x] = col[y];
        }
    }
    buf
}
pub(super) fn refine(src: &RgbaImage, z: &mut Plane, strength: f32) {
    let (w, h) = (src.width() as usize, src.height() as usize);
    let r = 1 + (strength * (w.min(h) as f32 / 100.).clamp(1., 20.)) as usize;
    // Two box filters need a halo of 2r rows. Bound scratch space even on 8K photos.
    let rows = (1_048_576 / w).max(4 * r);
    let mut result = Vec::with_capacity(w * h);
    for first in (0..h).step_by(rows) {
        let last = (first + rows).min(h);
        let top = first.saturating_sub(2 * r);
        let bottom = (last + 2 * r).min(h);
        let range = top * w..bottom * w;
        let mut d = z.as_raw()[range.clone()].to_vec();
        refine_strip(
            w,
            bottom - top,
            r,
            &src.as_raw()[range.start * 4..range.end * 4],
            &mut d,
            strength,
        );
        result.extend_from_slice(&d[(first - top) * w..(last - top) * w]);
    }
    *z = Plane::from_raw(w as u32, h as u32, result).unwrap();
}
fn refine_strip(w: usize, h: usize, r: usize, src: &[u8], d: &mut [f32], strength: f32) {
    let l: Vec<_> = src
        .chunks_exact(4)
        .map(|p| (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32) / 255.)
        .collect();

    let ((ml, mut b), (var, mut a)) = rayon::join(
        || rayon::join(|| mean(w, h, r, |i| l[i]), || mean(w, h, r, |i| d[i])),
        || {
            rayon::join(
                || mean(w, h, r, |i| l[i] * l[i]),
                || mean(w, h, r, |i| l[i] * d[i]),
            )
        },
    );
    for i in 0..a.len() {
        a[i] = (a[i] - ml[i] * b[i]) / ((var[i] - ml[i] * ml[i]).max(0.) + 0.0001);
        b[i] -= a[i] * ml[i];
    }
    drop(var);
    drop(ml);
    let (ma, mb) = rayon::join(|| mean(w, h, r, |i| a[i]), || mean(w, h, r, |i| b[i]));
    for i in 0..d.len() {
        d[i] += (0.35 + 0.65 * strength) * (unit(ma[i] * l[i] + mb[i]) - d[i]);
    }
}

#[test]
fn running_means_match_clipped_windows() {
    for (w, h, r) in [(5, 3, 1), (1, 8, 3), (4, 2, 7)] {
        let means = mean(w, h, r, |i| i as f32);
        for (i, m) in means.into_iter().enumerate() {
            let (x, y) = (i % w, i / w);
            let window: Vec<_> = (0..w * h)
                .filter(|j| (j % w).abs_diff(x) <= r && (j / w).abs_diff(y) <= r)
                .collect();
            assert_eq!(m, window.iter().sum::<usize>() as f32 / window.len() as f32);
        }
    }
}

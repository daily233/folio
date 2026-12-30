use super::*;
use anyhow::Result;
use imageops::FilterType::CatmullRom;

pub(super) fn fit((w, h): (u32, u32), long: u32, short: u32, upscale: bool) -> (u32, u32) {
    let k = (long as f64 / w.max(h) as f64).min(short as f64 / w.min(h) as f64);
    let k = if upscale { k } else { k.min(1.) };
    let side = |v: u32| (v as f64 * k).round().max(1.) as u32;
    (side(w), side(h))
}

fn aligned(n: u32) -> u32 {
    ((n + 7) / 14).max(20) * 14
}

// Replicate boundary pixels instead of stretching the content to a patch grid.
fn resample(
    src: &RgbaImage,
    size: (u32, u32),
    filter: imageops::FilterType,
    infer: &impl Fn(&RgbaImage) -> Result<DepthField>,
) -> Result<Plane> {
    let (w, h) = size;
    let (pw, ph) = (aligned(w), aligned(h));
    let scale = (pw as f64 / w as f64).min(ph as f64 / h as f64).min(1.);
    let (iw, ih) = (
        (w as f64 * scale).round().max(1.) as u32,
        (h as f64 * scale).round().max(1.) as u32,
    );
    let img = imageops::resize(src, iw, ih, filter);
    let padded = if (pw, ph) == (iw, ih) {
        img
    } else {
        use rayon::prelude::*;
        let mut padded = RgbaImage::new(pw, ph);
        padded
            .as_flat_samples_mut()
            .samples
            .par_chunks_exact_mut(4 * pw as usize)
            .enumerate()
            .for_each(|(y, row)| {
                let start = y.min(ih as usize - 1) * iw as usize * 4;
                let end = start + iw as usize * 4;
                let (content, tail) = row.split_at_mut(iw as usize * 4);
                content.copy_from_slice(&img.as_raw()[start..end]);
                for pixel in tail.chunks_exact_mut(4) {
                    pixel.copy_from_slice(&img.as_raw()[end - 4..end])
                }
            });
        padded
    };
    let d = infer(&padded)?;
    let raw = Plane::from_raw(d.width, d.height, d.values).unwrap();
    let full = if raw.dimensions() == (pw, ph) {
        raw
    } else {
        imageops::resize(&raw, pw, ph, filter)
    };
    if size == (pw, ph) {
        return Ok(full);
    }
    let content = imageops::crop_imm(&full, 0, 0, iw, ih).to_image();
    if (iw, ih) == size {
        Ok(content)
    } else {
        Ok(imageops::resize(&content, w, h, filter))
    }
}
fn pass(
    src: &RgbaImage,
    size: (u32, u32),
    infer: &impl Fn(&RgbaImage) -> Result<DepthField>,
) -> Result<Plane> {
    resample(src, size, CatmullRom, infer)
}
pub(super) fn video(
    src: &RgbaImage,
    quality: DepthQuality,
    infer: impl Fn(&RgbaImage) -> Result<DepthField>,
) -> Result<DepthField> {
    let short = match quality {
        DepthQuality::Fast => 518,
        DepthQuality::Hd1k => 756,
        DepthQuality::Fine1080 => return estimate(src, quality, infer),
    };
    single(src, fit(src.dimensions(), 1568, short, true), infer)
}
fn single(
    src: &RgbaImage,
    size: (u32, u32),
    infer: impl Fn(&RgbaImage) -> Result<DepthField>,
) -> Result<DepthField> {
    let map = resample(src, size, imageops::FilterType::Triangle, &infer)?;
    Ok(DepthField {
        width: size.0,
        height: size.1,
        values: map.into_raw(),
    })
}
// Keep the fast path to one pass even on ultrawide video. Bound the
// long edge for extreme crops and align both axes to the model's patch grid.
pub(super) fn playback_size(dim: (u32, u32)) -> (u32, u32) {
    let (w, h) = fit(dim, 1568, 224, true);
    let patch = |x: u32| ((x + 7) / 14).max(16) * 14;
    (patch(w), patch(h))
}
pub(super) fn playback(
    src: &RgbaImage,
    infer: impl Fn(&RgbaImage) -> Result<DepthField>,
) -> Result<DepthField> {
    let size = playback_size(src.dimensions());
    let scaled;
    let input = if src.dimensions() == size {
        src
    } else {
        scaled = imageops::resize(src, size.0, size.1, imageops::FilterType::Triangle);
        &scaled
    };
    let field = infer(input)?;
    if (field.width, field.height) == size {
        return Ok(field);
    }
    let plane = Plane::from_raw(field.width, field.height, field.values).unwrap();
    Ok(DepthField {
        width: size.0,
        height: size.1,
        values: imageops::resize(&plane, size.0, size.1, imageops::FilterType::Triangle).into_raw(),
    })
}
pub(super) fn estimate(
    src: &RgbaImage,
    q: DepthQuality,
    infer: impl Fn(&RgbaImage) -> Result<DepthField>,
) -> Result<DepthField> {
    let dim = src.dimensions();
    let size = match q {
        DepthQuality::Fast => fit(dim, 924, 518, true),
        DepthQuality::Hd1k => fit(dim, 1036, 1036, false),
        DepthQuality::Fine1080 => fit(dim, 1920, 1080, false),
    };
    let (width, height) = size;
    let map = if width.max(height) <= 1036 {
        pass(src, size, &infer)?
    } else {
        let global = pass(src, fit(size, 896, 896, false), &infer)?;
        let global = imageops::resize(&global, width, height, CatmullRom);
        let work = imageops::resize(src, width, height, CatmullRom);
        fuse(&global, |x, y, w, h| {
            pass(
                &imageops::crop_imm(&work, x, y, w, h).to_image(),
                (w, h),
                &infer,
            )
        })?
    };
    Ok(DepthField {
        width,
        height,
        values: map.into_raw(),
    })
}
fn affine(tile: &Plane, global: &Plane, x: u32, y: u32) -> (f32, f32) {
    // Online centered moments avoid cancellation on nearly flat tiles.
    let (mut mx, mut my, mut var, mut cov) = (0., 0., 0., 0.);
    for (i, (u, v, p)) in tile.enumerate_pixels().enumerate() {
        let (a, b) = (p[0] as f64, global[(x + u, y + v)][0] as f64);
        let dx = a - mx;
        mx += dx / (i + 1) as f64;
        my += (b - my) / (i + 1) as f64;
        var += dx * (a - mx);
        cov += dx * (b - my);
    }
    let scale = (cov / var.max(1e-10)).clamp(1e-5, 10.);
    (scale as f32, (my - scale * mx) as f32)
}
fn fuse(
    global: &Plane,
    mut infer: impl FnMut(u32, u32, u32, u32) -> Result<Plane>,
) -> Result<Plane> {
    let (w, h) = global.dimensions();
    let tile = |n: u32| {
        (n * 100)
            .div_ceil(182 * 14)
            .saturating_mul(14)
            .min(1036)
            .min(n)
    };
    let (tw, th) = (tile(w), tile(h));
    let mut out = Plane::new(w, h);
    // Complementary ramps on each axis form a partition of unity.
    let ramp = |i: u32, n: u32, t: u32| {
        ((t - i) as f32 - 0.5).min((2 * t - n) as f32) / (2 * t - n) as f32
    };
    for (right, x) in [(false, 0), (true, w - tw)] {
        for (bottom, y) in [(false, 0), (true, h - th)] {
            let local = infer(x, y, tw, th)?;
            let (a, b) = affine(&local, global, x, y);
            for (u, v, p) in local.enumerate_pixels() {
                let wx = ramp(if right { tw - 1 - u } else { u }, w, tw);
                let wy = ramp(if bottom { th - 1 - v } else { v }, h, th);
                out[(x + u, y + v)][0] += (a * p[0] + b) * wx * wy;
            }
        }
    }
    let min = out.as_raw().iter().copied().fold(f32::INFINITY, f32::min);
    let max = out
        .as_raw()
        .iter()
        .copied()
        .fold(f32::NEG_INFINITY, f32::max);
    for v in out.as_mut() {
        *v = unit((*v - min) / (max - min).max(1e-8));
    }
    Ok(out)
}
#[test]
fn proportions() {
    for dim in [(1080, 1920), (1920, 1080), (2520, 1080), (3840, 2160)] {
        for (l, s) in [(924, 518), (1036, 1036), (1920, 1080)] {
            let (w, h) = fit(dim, l, s, false);
            assert!((w * dim.1).abs_diff(h * dim.0) <= dim.0.max(dim.1));
            assert_ne!(w, h);
            for n in [w, h] {
                assert_eq!(aligned(n) % 14, 0);
            }
        }
    }
    assert_eq!(fit((3840, 2160), 1920, 1080, false), (1920, 1080));
    assert_eq!(fit((800, 600), 1036, 1036, false), (800, 600));
}
#[test]
fn seamless() {
    let global = Plane::from_fn(1920, 1080, |x, y| Luma([(x + y) as f32 / 2998.]));
    let out = fuse(&global, |x, y, w, h| {
        assert!(aligned(w) <= 1036 && aligned(h) <= 1036);
        Ok(Plane::from_fn(w, h, |i, j| {
            Luma(
                [global[(x + i, y + j)][0] * (if x == 0 { 0.4 } else { 0.7 })
                    + if y == 0 { 0.1 } else { 0.2 }],
            )
        }))
    })
    .unwrap();
    assert_eq!(out.dimensions(), global.dimensions());
    assert!(
        out.iter()
            .zip(global.iter())
            .all(|(a, b)| (a - b).abs() < 1e-5)
    );
}

#[test]
fn fine_runs_one_global_and_four_bounded_tiles() {
    use std::cell::RefCell;
    let calls = RefCell::new(Vec::new());
    let input = RgbaImage::new(1080, 1920);
    let d = estimate(&input, DepthQuality::Fine1080, |img| {
        let (width, height) = img.dimensions();
        calls.borrow_mut().push((width, height));
        assert_eq!((width % 14, height % 14), (0, 0));
        assert!(width.max(height) <= 1036);
        Ok(DepthField {
            width,
            height,
            values: (0..width * height)
                .map(|i| (i % width) as f32 / width as f32)
                .collect(),
        })
    })
    .unwrap();
    assert_eq!((d.width, d.height), input.dimensions());
    assert_eq!(calls.borrow().len(), 5);
    assert_eq!(calls.borrow()[0], (504, 896));
    assert!(d.values.iter().all(|v| (0.0..=1.0).contains(v)));
}

#[test]
fn opposing_or_flat_tiles_cannot_invert_depth() {
    let g = Plane::from_fn(8, 4, |x, _| Luma([x as f32 / 7.]));
    for tile in [
        Plane::from_pixel(8, 4, Luma([0.4])),
        Plane::from_fn(8, 4, |x, _| Luma([1. - x as f32 / 7.])),
    ] {
        let (a, b) = affine(&tile, &g, 0, 0);
        assert!(a > 0. && b.is_finite());
    }
}

#[test]
fn playback_is_one_aligned_pass() {
    let calls = std::cell::Cell::new(0);
    let field = playback(&RgbaImage::new(360, 640), |src| {
        calls.set(calls.get() + 1);
        assert_eq!(src.dimensions(), (224, 392));
        Ok(DepthField {
            width: 1,
            height: 1,
            values: vec![0.5],
        })
    })
    .unwrap();
    assert_eq!(calls.get(), 1);
    assert_eq!((field.width, field.height), (224, 392));
}

#[test]
fn single_video_pass_and_stable_shapes() {
    for quality in [DepthQuality::Fast, DepthQuality::Hd1k] {
        let mut previous = None;
        for (w, h) in [(640, 360), (1920, 1080)] {
            let shape = std::cell::Cell::new(None);
            video(&RgbaImage::new(w, h), quality, |src| {
                assert!(shape.replace(Some(src.dimensions())).is_none());
                assert_eq!((src.width() % 14, src.height() % 14), (0, 0));
                Ok(DepthField {
                    width: 1,
                    height: 1,
                    values: vec![0.5],
                })
            })
            .unwrap();
            if previous.is_some() {
                assert_eq!(previous, shape.get())
            }
            previous = shape.get();
            assert!(previous.is_some())
        }
    }
}

use crate::{annotations::Mapping, media::Effects};
use cosmic_text::{Attrs, Buffer, Color, FontSystem, Metrics, Shaping, SwashCache, Weight};
use folio_core::db::annotations::Annotation;
use image::{Pixel, Rgba, RgbaImage};

type Rect = [f32; 4];

// Only geometry crosses the boundary into the generation worker.
pub(super) fn bounds(enabled: bool, rows: Option<&Vec<Annotation>>) -> Vec<Rect> {
    rows.filter(|_| enabled)
        .into_iter()
        .flatten()
        .map(|row| row.bounds)
        .collect()
}

pub(super) fn prompt(text: &str, marked: bool) -> String {
    if marked {
        format!(
            "参考图中标有带数字编号的矩形选框（1号框、2号框等）。请仅根据以下指令修改对应编号框内的区域，保持选框之外的画面内容与构图不变，且最终成图不要保留任何选框线条或数字编号。\n{text}"
        )
    } else {
        text.to_owned()
    }
}

const RED: Rgba<u8> = Rgba([255, 45, 32, 255]);
const WHITE: Rgba<u8> = Rgba([255; 4]);

pub(super) fn draw(img: &mut RgbaImage, fx: &Effects, regions: &[Rect]) -> bool {
    let (w, h) = img.dimensions();
    if regions.is_empty() || w == 0 || h == 0 {
        return false;
    }
    let map = Mapping::from(fx);
    let stroke = (w.min(h) / 260).clamp(2, 8);
    let mut fonts = None;
    let mut cache = SwashCache::new();
    for (index, rect) in regions.iter().enumerate() {
        let Some([l, t, r, b]) = map.visible(*rect) else {
            continue;
        };
        let pixel = |n: f32, len: u32| ((n * len as f32).round() as u32).min(len - 1);
        let (x, y, u, v) = (pixel(l, w), pixel(t, h), pixel(r, w), pixel(b, h));
        for inset in 0..stroke + stroke.div_ceil(2) {
            if inset * 2 > u - x || inset * 2 > v - y {
                break;
            }
            let color = if inset < stroke { RED } else { WHITE };
            for i in x + inset..=u - inset {
                img.put_pixel(i, y + inset, color);
                img.put_pixel(i, v - inset, color);
            }
            for j in y + inset..=v - inset {
                img.put_pixel(x + inset, j, color);
                img.put_pixel(u - inset, j, color);
            }
        }
        let fonts = fonts.get_or_insert_with(FontSystem::new);
        let size = (stroke * 9) as f32;
        let mut buf = Buffer::new(fonts, Metrics::new(size, size * 1.2));
        buf.set_text(
            fonts,
            &(index + 1).to_string(),
            &Attrs::new().weight(Weight::BOLD),
            Shaping::Advanced,
        );
        buf.shape_until_scroll(fonts, false);
        let width = buf.layout_runs().next().map_or(size, |run| run.line_w);
        let radius = (width.max(size) * 0.5 + size * 0.32).ceil() as i32;
        let center = |a: u32, b: u32, len: u32| {
            let margin = radius.min(len as i32 / 2);
            (a.midpoint(b) as i32).clamp(margin, len as i32 - margin)
        };
        let (cx, cy) = (center(x, u, w), center(y, v, h));
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let d = dx * dx + dy * dy;
                if d <= radius * radius
                    && let Some(p) = img.get_pixel_mut_checked((cx + dx) as u32, (cy + dy) as u32)
                {
                    *p = if d < (radius - 2).pow(2) { RED } else { WHITE };
                }
            }
        }
        buf.draw(
            fonts,
            &mut cache,
            Color::rgb(255, 255, 255),
            |x, y, w, h, color| {
                for j in y..y + h as i32 {
                    for i in x..x + w as i32 {
                        if let Some(p) = img.get_pixel_mut_checked(
                            (cx + i - (width / 2.).round() as i32) as u32,
                            (cy + j - (size * 0.6).round() as i32) as u32,
                        ) {
                            p.blend(&Rgba(color.as_rgba()));
                        }
                    }
                }
            },
        );
    }
    fonts.is_some()
}

#[test]
fn mapped_numbers_and_prompt_are_geometry_only() {
    let mut fx = Effects::default();
    fx.crop = Some(r#"{"x":0.25,"y":0,"w":0.5,"h":1}"#.into());
    fx.flip_x = true;
    let mut hidden = RgbaImage::new(200, 200);
    assert!(!draw(&mut hidden, &fx, &[[0., 0., 0.2, 1.]]));
    let rows = vec![Annotation {
        id: 57,
        bounds: [0.25, 0.2, 0.5, 0.8],
        text: "PRIVATE".into(),
    }];
    for (enabled, source, expected) in [
        (true, Some(&rows), true),
        (false, Some(&rows), false),
        (true, None, false),
    ] {
        let mut img = RgbaImage::new(200, 200);
        let marked = draw(&mut img, &fx, &bounds(enabled, source));
        assert_eq!(marked, expected);
        let result = prompt("修改", marked);
        assert!(!result.contains("PRIVATE"));
        assert_eq!(result.contains("1号框"), expected);
        if expected {
            assert_eq!(img[(100, 40)], RED);
            assert_eq!(img[(102, 42)], WHITE);
            assert_eq!(img[(50, 40)][3], 0);
            assert!((94..107).any(|y| (145..156).any(|x| img[(x, y)] == WHITE)));
        } else {
            assert_eq!(result, "修改");
        }
    }
}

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

pub(super) fn prompt(text: &str, enabled: bool, targets: &[String]) -> Result<String, String> {
    if !enabled {
        return Ok(text.to_owned());
    }
    if targets.is_empty() {
        return Err(
            "框选已开启，但参考图没有可见标注。请连接已框选的图片、检查裁切范围或关闭框选。".into(),
        );
    }
    let scope = if targets.len() == 1 {
        "只有一个有效选框，用户指令仅适用于该框内部。"
    } else {
        "若用户指定编号，仅修改指定编号的框内区域，其他框保持原样。"
    };
    Ok(format!(
        "局部编辑，输出构图与原图一致的完整图片。{scope}\n区域位置以各图左上角为原点，横向向右、纵向向下，按图宽和图高的百分比表示。\n{}\n用户修改要求：{text}\n严格限制：仅在目标框内实施修改。框外像素、位置、光影和细节保持原样，尤其不要同步修改框外相似、成对或左右对称的对象。红白框线与数字仅作定位，成图必须去除所有定位标记，不添加文字或编号。",
        targets.join("\n")
    ))
}

const RED: Rgba<u8> = Rgba([255, 45, 32, 255]);
const WHITE: Rgba<u8> = Rgba([255; 4]);

pub(super) fn draw(
    img: &mut RgbaImage,
    fx: &Effects,
    regions: &[Rect],
    reference: usize,
) -> Vec<String> {
    let mut targets = Vec::new();
    let (w, h) = img.dimensions();
    if regions.is_empty() || w == 0 || h == 0 {
        return targets;
    }
    let map = Mapping::from(fx);
    let stroke = (w.min(h) / 260).clamp(2, 8);
    let mut fonts = None;
    let mut cache = SwashCache::new();
    for (index, rect) in regions.iter().enumerate() {
        let Some([l, t, r, b]) = map.visible(*rect) else {
            continue;
        };
        targets.push(format!(
            "参考图{reference}，{}号框：左{:.2}%、上{:.2}%、右{:.2}%、下{:.2}%。",
            index + 1,
            l * 100.,
            t * 100.,
            r * 100.,
            b * 100.
        ));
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
        // Place the badge outside the target whenever possible, so it cannot
        // cover the very detail (e.g. an iris) being edited.
        let (cx, cy) = badge_position(
            [x, y, u, v],
            (w, h),
            radius,
            (center(x, u, w), center(y, v, h)),
        );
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
    targets
}

fn badge_position(
    [x, y, u, v]: [u32; 4],
    (w, h): (u32, u32),
    radius: i32,
    (cx, cy): (i32, i32),
) -> (i32, i32) {
    let gap = radius + 2;
    if y as i32 >= gap + radius {
        (cx, y as i32 - gap)
    } else if v as i32 + gap + radius < h as i32 {
        (cx, v as i32 + gap)
    } else if x as i32 >= gap + radius {
        (x as i32 - gap, cy)
    } else if u as i32 + gap + radius < w as i32 {
        (u as i32 + gap, cy)
    } else {
        (cx, cy)
    }
}

#[test]
fn mapped_numbers_and_prompt_are_geometry_only() {
    let mut fx = Effects::default();
    fx.crop = Some(r#"{"x":0.25,"y":0,"w":0.5,"h":1}"#.into());
    fx.flip_x = true;
    let mut hidden = RgbaImage::new(200, 200);
    let none = draw(&mut hidden, &fx, &[[0., 0., 0.2, 1.]], 1);
    assert!(none.is_empty());
    assert!(prompt("修改", true, &none).is_err());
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
        let targets = draw(&mut img, &fx, &bounds(enabled, source), 2);
        assert_eq!(!targets.is_empty(), expected);
        if enabled && !expected {
            assert!(prompt("修改", enabled, &targets).is_err());
            continue;
        }
        let result = prompt("修改", enabled, &targets).unwrap();
        assert!(!result.contains("PRIVATE"));
        assert_eq!(result.contains("1号框"), expected);
        if expected {
            assert_eq!(img[(100, 40)], RED);
            assert_eq!(img[(102, 42)], WHITE);
            assert_eq!(img[(50, 40)][3], 0);
            assert_eq!(img[(150, 100)][3], 0);
            assert!(result.contains("参考图2，1号框：左50.00%、上20.00%、右100.00%、下80.00%"));
            assert!((0..40).any(|y| (145..156).any(|x| img[(x, y)] == WHITE)));
        } else {
            assert_eq!(result, "修改");
        }
    }
}

#[test]
fn clipped_boxes_keep_their_numbers_and_reference_index() {
    let mut fx = Effects::default();
    fx.crop = Some(r#"{"x":0.5,"y":0,"w":0.5,"h":1}"#.into());
    let mut image = RgbaImage::new(200, 200);
    let targets = draw(
        &mut image,
        &fx,
        &[[0., 0., 0.1, 1.], [0.6, 0.3, 0.7, 0.5]],
        3,
    );
    let out = prompt("改变眼睛颜色", true, &targets).unwrap();
    assert!(out.contains("参考图3，2号框"));
    assert!(!out.contains("1号框"));
    assert!(out.contains("只有一个有效选框"));
    assert!(out.contains("改变眼睛颜色"));
    assert_eq!(prompt("原提示", false, &targets).unwrap(), "原提示");
}

use super::*;
use anyhow::{Context as _, Result, ensure};
use image::{Rgba, RgbaImage, imageops};

pub(super) const TITLE: &str = "导出画布拼图 PNG";
#[derive(Clone, Copy)]
pub(super) struct Options {
    canvas: bool,
    gap: u32,
    large: bool,
    transparent: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            canvas: false,
            gap: 16,
            large: false,
            transparent: false,
        }
    }
}
struct Layout {
    w: u32,
    h: u32,
    placements: Vec<layout::Placement>,
}
impl Options {
    fn layout<'a>(self, items: impl Iterator<Item = &'a BoardItem>) -> Option<Layout> {
        let items: Vec<_> = items.collect();
        let margin = if self.transparent { 0. } else { 24. };
        let edge = if self.large { 2560. } else { 1920. };
        let inside = edge - 2. * margin;
        let (w, h, mut placements) = if !self.canvas {
            layout::compress_gaps(&items, self.gap as f64, inside)?
        } else {
            let (mut x, mut y, mut r, mut b) = (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            );
            for i in &items {
                x = x.min(i.x);
                y = y.min(i.y);
                r = r.max(i.x + i.width);
                b = b.max(i.y + i.height);
            }
            let (w, h) = (r - x, b - y);
            if !(w > 0. && h > 0. && w.is_finite() && h.is_finite()) {
                return None;
            }

            let k = inside / w.max(h);
            let placements = items
                .iter()
                .map(|i| layout::Placement {
                    x: (i.x - x) * k,
                    y: (i.y - y) * k,
                    k,
                })
                .collect();
            (w * k, h * k, placements)
        };
        for p in &mut placements {
            p.x += margin;
            p.y += margin;
        }
        let side = |v: f64| (v + 2. * margin).round().max(1.) as u32;
        Some(Layout {
            w: side(w),
            h: side(h),
            placements,
        })
    }
}
struct Layer {
    item: BoardItem,
    asset: Option<Arc<Asset>>,
    frame: Option<video::Frame>,
}
impl Studio {
    fn collage_items(&self) -> impl Iterator<Item = &BoardItem> {
        self.board
            .active
            .iter()
            .flat_map(|b| &b.items)
            .filter(|i| self.board.selected.ids.contains(&i.id))
    }
    pub(super) fn collage_options(&self, cx: &Context<Self>) -> Div {
        let opt = self.board.collage;
        let mut root = stack()
            .gap_2()
            .child(format!("已选 {} 项", self.collage_items().count()));
        let mut modes = studio_panel::segments();
        for (name, canvas) in [("紧贴拼图", false), ("保持画布原位", true)] {
            modes = modes.child(studio_panel::segment(
                button(name, name, cx, move |s, _, _| {
                    s.board.collage.canvas = canvas
                }),
                opt.canvas == canvas,
            ));
        }
        root = root.child(modes);
        if !opt.canvas {
            let mut gaps = studio_panel::segments();
            for gap in [0, 8, 16, 24, 32] {
                gaps = gaps.child(studio_panel::segment(
                    button(
                        ("gap", gap as usize),
                        format!("{gap}px"),
                        cx,
                        move |s, _, _| s.board.collage.gap = gap,
                    ),
                    gap == opt.gap,
                ));
            }
            root = root.child(ui::heading("空隙")).child(gaps);
        }
        for (title, labels, active, res) in [
            (
                "输出分辨率",
                ["1080p · 长边 1920px", "2K · 长边 2560px"],
                opt.large,
                true,
            ),
            (
                "背景",
                ["深色画布 (#16161a)", "透明背景"],
                opt.transparent,
                false,
            ),
        ] {
            let mut row = studio_panel::segments();
            for (n, label) in labels.into_iter().enumerate() {
                let value = n == 1;
                row = row.child(studio_panel::segment(
                    button(label, label, cx, move |s, _, _| {
                        if res {
                            s.board.collage.large = value;
                        } else {
                            s.board.collage.transparent = value;
                        }
                    }),
                    active == value,
                ));
            }
            root = root.child(ui::heading(title)).child(row);
        }
        if let Some(l) = opt.layout(self.collage_items()) {
            root = root.child(format!("{} × {} px", l.w, l.h));
        }
        root
    }
    pub(super) fn export_collage(&mut self, copy: bool) {
        self.board.panel = "";
        let Some(b) = &self.board.active else { return };
        let name = format!(
            "{}_拼图.png",
            b.name
                .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_")
        );
        let gray = b.global_grayscale;
        let opt = self.board.collage;
        let done = self.done.clone();
        let layers: Vec<_> = self
            .collage_items()
            .map(|i| Layer {
                item: i.clone(),
                asset: external::resolve(i, &self.library),
                frame: self
                    .board
                    .movie
                    .as_ref()
                    .filter(|m| m.item == i.id)
                    .and_then(|m| m.frame()),
            })
            .collect();
        self.background(
            move || {
                if copy {
                    compose(layers, opt, gray)
                        .and_then(|img| controls::clipboard(Some(img), &[]))
                        .map_err(|e| format!("拼图复制失败 · {e:#}"))?;
                    return Ok(true);
                }
                let Some(path) = rfd::FileDialog::new()
                    .set_file_name(name)
                    .add_filter("PNG", &["png"])
                    .save_file()
                else {
                    return Ok(false);
                };
                let paths: Vec<_> = layers
                    .iter()
                    .filter_map(|l| l.asset.as_ref())
                    .flat_map(|a| {
                        std::iter::once(a.abs_path.clone()).chain(a.cover_path.clone().filter(
                            |p| a.file_type == "video" && std::path::Path::new(p).is_file(),
                        ))
                    })
                    .collect();
                let sources: Vec<_> = paths.iter().map(String::as_str).collect();
                let (path, policy) =
                    depth::destination(&done, &path, &sources).map_err(|e| e.to_string())?;
                compose(layers, opt, gray)
                    .and_then(|img| depth::save(&img, &path, policy, &sources))
                    .map_err(|e| format!("拼图导出失败 · {e:#}"))?;
                Ok(true)
            },
            move |s, saved, _| {
                if saved {
                    s.toast = Some((
                        if copy {
                            "已复制无损拼图原图"
                        } else {
                            "拼图 PNG 已导出"
                        },
                        std::time::Instant::now(),
                    ));
                }
            },
        );
    }
}
fn compose(mut layers: Vec<Layer>, opt: Options, gray: bool) -> Result<RgbaImage> {
    ensure!(layers.len() >= 2, "请至少选择两项");
    layers.sort_by_key(|v| v.item.z_index);
    let l = opt
        .layout(layers.iter().map(|v| &v.item))
        .context("画布尺寸无效")?;
    let mut out = RgbaImage::from_pixel(
        l.w,
        l.h,
        Rgba(if opt.transparent {
            [0; 4]
        } else {
            [22, 22, 26, 255]
        }),
    );
    let mut fonts = None;
    for (
        Layer {
            item: i,
            asset,
            frame,
        },
        layout::Placement { x, y, k },
    ) in layers.into_iter().zip(l.placements)
    {
        let w = ((x + i.width * k).round() - x.round()).clamp(1., l.w as f64) as u32;
        let h = ((y + i.height * k).round() - y.round()).clamp(1., l.h as f64) as u32;
        let pixels = match i.kind.as_str() {
            "note" => notes::raster(&i, w, h, k, &mut fonts),
            "stroke" => stroke(&i, w, h, k)?,
            _ => {
                let src = depth::collage_pixels(asset.context("找不到源素材")?, i, frame, gray)?;
                imageops::resize(&src, w, h, imageops::FilterType::CatmullRom)
            }
        };
        imageops::overlay(&mut out, &pixels, x.round() as i64, y.round() as i64);
    }
    Ok(out)
}
fn stroke(i: &BoardItem, w: u32, h: u32, k: f64) -> Result<RgbaImage> {
    use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};
    let s: paint::Stroke = serde_json::from_str(&i.note_text)?;
    let mut path = PathBuilder::new();
    for (j, (x, y)) in s.path().into_iter().enumerate() {
        let (x, y) = (((x - i.x) * k) as f32, ((y - i.y) * k) as f32);
        if j == 0 {
            path.move_to(x, y)
        } else {
            path.line_to(x, y)
        }
    }
    let mut pix = Pixmap::new(w, h).context("标注尺寸无效")?;
    let mut brush = Paint::default();
    let [_, r, g, b] = s.color.to_be_bytes();
    brush.set_color_rgba8(r, g, b, 255);
    let pen = Stroke {
        width: (s.width * k).max(0.65) as f32,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    pix.stroke_path(
        &path.finish().context("标注路径无效")?,
        &brush,
        &pen,
        Transform::identity(),
        None,
    );
    Ok(RgbaImage::from_fn(w, h, |x, y| {
        Rgba([r, g, b, pix.pixel(x, y).unwrap().alpha()])
    }))
}

#[core::prelude::v1::test]
fn export_geometry_effects_and_safety() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("original.png");
    let src = RgbaImage::from_fn(8, 2, |x, _| {
        Rgba([
            if x < 2 {
                30
            } else if x < 4 {
                90
            } else {
                240
            },
            10,
            0,
            255,
        ])
    });
    src.save(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let asset:Asset=serde_json::from_value(json!({
 "id":"photo","name":"original.png","relativePath":"","absPath":path,"folderId":"","fileType":"image","format":"png","sizeBytes":100,"rating":0,"pinned":false,"tags":[],"note":"","palette":[],"syncStatus":"","modifiedAt":"today"
 })).unwrap();
    let a = Arc::new(asset);
    let photo = BoardItem {
        id: "item".into(),
        asset_id: Some(a.id.clone()),
        kind: "image".into(),
        x: -20.,
        y: 0.,
        width: 80.,
        height: 20.,
        z_index: 1,
        flip_x: true,
        grayscale: false,
        crop_json: Some(r#"{"x":0,"y":0,"w":0.5,"h":1}"#.into()),
        grade_json: Some(r#"{"exposure":1}"#.into()),
        depth_json: None,
        note_text: String::new(),
    };
    let note = BoardItem {
        id: "note".into(),
        asset_id: None,
        kind: "note".into(),
        x: 40.,
        y: 10.,
        width: 40.,
        height: 20.,
        z_index: 2,
        crop_json: Some(r#"{"bg_color":16711935}"#.into()),
        ..photo.clone()
    };
    let layers = || {
        vec![
            Layer {
                item: note.clone(),
                asset: None,
                frame: None,
            },
            Layer {
                item: photo.clone(),
                asset: Some(a.clone()),
                frame: None,
            },
        ]
    };
    let distant = BoardItem {
        x: 1e6,
        ..note.clone()
    };
    let canvas = Options {
        canvas: true,
        transparent: true,
        ..Default::default()
    }
    .layout([&photo, &distant].into_iter())
    .unwrap();
    assert_eq!(canvas.w, 1920);
    assert!(canvas.placements[1].x > 1919.);
    for gap in [0, 16] {
        let mut pair = layers();
        pair[0].item.x = 1e6;
        let img = compose(
            pair,
            Options {
                gap,
                transparent: true,
                ..Default::default()
            },
            false,
        )
        .unwrap();
        let end = ((1920 - gap) as f64 * 4. / 6.).round() as u32;
        assert_eq!(img.width(), 1920);
        // The note starts ten world units below the photo. Sample the
        // gutter where both layers are present and verify the offset too.
        assert_eq!(img[(end + gap + 1, 40)][3], 0);
        assert_eq!(img[(end - 1, 200)][3], 255);
        for x in end..end + gap {
            assert_eq!(img[(x, 200)][3], 0)
        }
        assert_eq!(img[(end + gap + 1, 200)][3], 255);
    }
    let opaque = compose(
        layers(),
        Options {
            canvas: true,
            ..Default::default()
        },
        false,
    )
    .unwrap();
    assert_eq!(opaque.dimensions(), (1920, 610));
    assert_eq!(opaque[(0, 0)].0, [22, 22, 26, 255]);
    assert!(opaque[(210, 120)][0].abs_diff(180) <= 3);
    assert!(opaque[(1320, 120)][0].abs_diff(60) <= 3);
    assert_eq!(opaque[(1300, 300)].0, [0, 255, 0, 255]);
    let clear = compose(
        layers(),
        Options {
            canvas: true,
            gap: 16,
            large: true,
            transparent: true,
        },
        true,
    )
    .unwrap();
    assert_eq!(clear.dimensions(), (2560, 768));
    assert_eq!(clear[(2500, 5)][3], 0);
    assert_eq!(clear[(10, 10)][0], clear[(10, 10)][1]);
    assert!(
        depth::save(
            &clear,
            &path,
            depth::ConflictPolicy::Overwrite,
            &[&a.abs_path]
        )
        .is_err()
    );
    let dest = tmp.path().join("collage.png");
    depth::save(&opaque, &dest, depth::ConflictPolicy::Increment, &[]).unwrap();
    assert_eq!(image::open(dest).unwrap().into_rgba8(), opaque);
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
}

#[core::prelude::v1::test]
fn annotations_use_world_coordinates_and_note_alpha() {
    let mut i = BoardItem {
        id: "ink".into(),
        kind: "stroke".into(),
        asset_id: None,
        x: 100.,
        y: -50.,
        width: 100.,
        height: 100.,
        z_index: 0,
        flip_x: false,
        grayscale: false,
        crop_json: Some(r#"{"bg_color":0}"#.into()),
        grade_json: None,
        depth_json: None,
        note_text: String::new(),
    };
    let transparent = notes::raster(&i, 100, 100, 1., &mut None);
    assert_eq!(transparent[(20, 20)][3], 0);
    assert_eq!(transparent[(0, 20)][3], 255);
    for tool in ["Pen", "Rect", "Arrow"] {
        i.note_text =
            json!({"tool":tool,"color":0xff0000,"width":2.5,"points":[[110.,-40.],[190.,40.]]})
                .to_string();
        let img = stroke(&i, 200, 200, 2.).unwrap();
        assert_eq!(img[(20, 20)].0, [255, 0, 0, 255]);
        assert_eq!(img[(5, 5)][3], 0);
        assert!(img.pixels().any(|p| p[3] > 0 && p[3] < 255));
        assert_eq!(img[(100, 100)][3], if tool == "Rect" { 0 } else { 255 });
    }
}

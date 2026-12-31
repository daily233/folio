use super::*;
use anyhow::{Context as _, Result, ensure};
use image::{Rgba, RgbaImage, imageops};

pub(super) const TITLE: &str = "导出画布拼图 PNG";
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Resolution {
    #[default]
    Fhd1080,
    Qhd2k,
    Uhd4k,
    Uhd8k,
}
impl Resolution {
    const ALL: [Self; 4] = [Self::Fhd1080, Self::Qhd2k, Self::Uhd4k, Self::Uhd8k];
    fn label(self) -> &'static str {
        match self {
            Self::Fhd1080 => "1080p",
            Self::Qhd2k => "2K",
            Self::Uhd4k => "4K",
            Self::Uhd8k => "8K",
        }
    }
    fn edge(self) -> u32 {
        match self {
            Self::Fhd1080 => 1920,
            Self::Qhd2k => 2560,
            Self::Uhd4k => 3840,
            Self::Uhd8k => 8192,
        }
    }
}

const MAX_PIXELS: u64 = 90_000_000;
fn bounded_size(w: u32, h: u32) -> (u32, u32, f64) {
    let pixels = u64::from(w) * u64::from(h);
    if pixels <= MAX_PIXELS {
        return (w, h, 1.);
    }
    let k = (MAX_PIXELS as f64 / pixels as f64)
        .sqrt()
        .min(MAX_PIXELS as f64 / w.max(h) as f64);
    let side = |v: u32| (v as f64 * k).floor().max(1.) as u32;
    (side(w), side(h), k)
}

#[derive(Clone, Copy, Default)]
pub(super) struct Options {
    panorama: bool,
    canvas: bool,
    resolution: Resolution,
    transparent: bool,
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
        let edge = if self.panorama {
            8192.
        } else {
            self.resolution.edge() as f64
        };
        let inside = edge - 2. * margin;
        let (w, h, mut placements) = if !self.canvas {
            layout::compress_gaps(&items, 24., inside)?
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
        let side = |v: f64| (v + 2. * margin).round().max(1.) as u32;
        let (w, h, scale) = bounded_size(side(w), side(h));
        for p in &mut placements {
            p.x = (p.x + margin) * scale;
            p.y = (p.y + margin) * scale;
            p.k *= scale;
        }
        Some(Layout { w, h, placements })
    }
}
#[core::prelude::v1::test]
fn resolution_and_pixel_budget() {
    assert_eq!(
        Resolution::ALL.map(Resolution::label),
        ["1080p", "2K", "4K", "8K"]
    );
    let mut item = external::item("image", String::new(), 400., 200.);
    for (resolution, edge) in Resolution::ALL.into_iter().zip([1920, 2560, 3840, 8192]) {
        for canvas in [false, true] {
            let opt = Options {
                resolution,
                canvas,
                transparent: true,
                ..Default::default()
            };
            let l = opt.layout([&item].into_iter()).unwrap();
            assert_eq!((l.w, l.h), (edge, edge / 2));
            assert_eq!(l.placements[0].k, edge as f64 / 400.);
        }
    }
    item.height = 800.;
    let panorama = Options {
        panorama: true,
        canvas: true,
        ..Default::default()
    }
    .layout([&item].into_iter())
    .unwrap();
    assert_eq!(panorama.h, 8192);
    item.height = 400.;
    let l = Options {
        resolution: Resolution::Uhd8k,
        ..Default::default()
    }
    .layout([&item].into_iter())
    .unwrap();
    assert_eq!((l.w, l.h), (8192, 8192));
    assert!(u64::from(l.w) * u64::from(l.h) <= MAX_PIXELS);
    let (w, h, k) = bounded_size(16384, 8192);
    assert!(k < 1. && u64::from(w) * u64::from(h) <= MAX_PIXELS);
    assert!(w.abs_diff(2 * h) <= 1);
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
        let mut resolutions = studio_panel::segments();
        for resolution in Resolution::ALL {
            let label = resolution.label();
            resolutions = resolutions.child(studio_panel::segment(
                button(label, label, cx, move |s, _, _| {
                    s.board.collage.resolution = resolution
                })
                .min_w_0()
                .whitespace_nowrap(),
                opt.resolution == resolution,
            ));
        }
        let mut backgrounds = studio_panel::segments();
        for (label, transparent) in [("深色画布 (#16161a)", false), ("透明背景", true)] {
            backgrounds = backgrounds.child(studio_panel::segment(
                button(label, label, cx, move |s, _, _| {
                    s.board.collage.transparent = transparent
                }),
                opt.transparent == transparent,
            ));
        }
        root = root
            .child(modes)
            .child(
                bar()
                    .justify_between()
                    .child(ui::heading("输出分辨率"))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(0x8e92a4))
                            .child(format!("长边 {}px", opt.resolution.edge())),
                    ),
            )
            .child(resolutions)
            .child(ui::heading("背景"))
            .child(backgrounds);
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
    ensure!(!layers.is_empty(), "请至少选择一项");
    layers.sort_by_key(|v| (v.item.kind != "frame", v.item.z_index));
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
            "frame" => {
                let mut frame = RgbaImage::from_fn(w, h, |x, y| {
                    if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                        Rgba([88, 100, 122, 255])
                    } else {
                        Rgba([36, 40, 49, 255])
                    }
                });
                let title = notes::raster(
                    &i,
                    w,
                    (40. * k).ceil().clamp(1., h as f64) as u32,
                    k,
                    &mut fonts,
                );
                imageops::overlay(&mut frame, &title, 0, 0);
                frame
            }
            "note" => notes::raster(&i, w, h, k, &mut fonts),
            "stroke" => stroke(&i, w, h, k)?,
            kind if opt.panorama && !matches!(kind, "image" | "video") => {
                let text = asset
                    .as_ref()
                    .map_or_else(|| i.note_text.clone(), |a| a.name.clone());
                notes::raster(&label(text, true, 16), w, h, k, &mut fonts)
            }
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
    let s: paint::Stroke = serde_json::from_str(&i.note_text)?;
    let mut out = RgbaImage::new(w, h);
    let v = View {
        x: -i.x * k,
        y: -i.y * k,
        k,
    };
    if let Some(tile) = s.raster(v, w, h, 1.) {
        image::imageops::replace(&mut out, &tile.pixels, tile.left.into(), tile.top.into());
    }
    Ok(out)
}

#[core::prelude::v1::test]
fn export_geometry_effects_and_safety() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("original.png");
    let src = RgbaImage::from_fn(8, 2, |x, y| {
        Rgba([
            if x < 2 {
                30
            } else if x < 4 {
                90
            } else {
                240
            },
            10,
            (y * 100) as u8,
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
        flip_y: true,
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
    // Reuse the real crop/grade pipeline. The upper opaque image wins
    // even when supplied first, and the pen stays in world coordinates.
    let mut base = photo.clone();
    base.id = "a-image".into();
    base.x = 100.;
    let mut top = base.clone();
    top.id = "cover".into();
    top.z_index = 4;
    top.crop_json = None;
    top.grade_json = None;
    top.flip_x = false;
    top.flip_y = false;
    let mut caption = note.clone();
    caption.id = "a-note".into();
    caption.x = 0.;
    let mut pen = base.clone();
    pen.kind = "stroke".into();
    pen.id = "pen".into();
    pen.z_index = 5;
    pen.x = 120.;
    pen.width = 20.;
    pen.note_text =
        json!({"tool":"Pen","color":0xff0000,"width":3.,"points":[[122.,10.],[138.,10.]]})
            .to_string();
    let shots = pair(
        vec![top, caption, pen, base]
            .into_iter()
            .map(|item| Layer {
                item,
                asset: Some(a.clone()),
                frame: None,
            })
            .collect(),
    );
    let (_, frame, stack) = &shots[0];
    assert_eq!(
        stack.iter().map(|l| l.item.z_index).collect::<Vec<_>>(),
        [1, 4, 5]
    );
    let rendered = picture(frame.as_ref().unwrap(), stack, 80, 20, false, &mut None).unwrap();
    assert_eq!(rendered[(30, 10)].0, [255, 0, 0, 255]);
    assert_eq!(rendered[(75, 4)][0], 240);
    let mut sticker = shots[0].2[1].item.clone();
    sticker.x += 40.;
    sticker.width = 20.;
    let patch = picture(
        frame.as_ref().unwrap(),
        &[Layer {
            item: sticker,
            asset: Some(a.clone()),
            frame: None,
        }],
        80,
        20,
        false,
        &mut None,
    )
    .unwrap();
    assert_eq!(patch[(39, 10)][3], 0);
    assert_eq!(patch[(40, 10)][3], 255);
    assert_eq!(patch[(60, 10)][3], 0);
    let mut one = layers();
    one.truncate(1);
    assert!(compose(one, Options::default(), false).is_ok());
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
    {
        let gap = 24;
        let mut pair = layers();
        pair[0].item.x = 1e6;
        let img = compose(
            pair,
            Options {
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
    assert!(opaque[(210, 120)][2] > opaque[(210, 350)][2]);
    assert!(opaque[(1320, 120)][0].abs_diff(60) <= 3);
    assert_eq!(opaque[(1300, 300)].0, [0, 255, 0, 255]);
    let clear = compose(
        layers(),
        Options {
            canvas: true,
            resolution: Resolution::Qhd2k,
            panorama: false,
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
        flip_y: false,
        grayscale: false,
        crop_json: Some(r#"{"bg_color":0}"#.into()),
        grade_json: None,
        depth_json: None,
        note_text: String::new(),
    };
    let transparent = notes::raster(&i, 100, 100, 1., &mut None);
    assert_eq!(transparent[(20, 20)][3], 0);
    assert_eq!(transparent[(0, 20)][3], 0);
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

fn label(text: String, dark: bool, size: u8) -> BoardItem {
    let mut i = external::item("note", text, 1., 1.);
    i.crop_json = Some(
        json!({"font_size":size,"font_family":"Microsoft YaHei","bold":dark,
        "bg_color":if dark {0x222c3cffu32}else{0xf2f4f8ffu32},
        "text_color":if dark {0xffffff}else{0x263348}})
        .to_string(),
    );
    i
}

fn frames(b: &Board) -> Vec<Layer> {
    b.groups
        .iter()
        .filter_map(|g| {
            let (x, y, r, d) = b
                .items
                .iter()
                .filter(|i| g.members.contains(&i.id))
                .map(|i| (i.x, i.y, i.x + i.width, i.y + i.height))
                .chain(
                    b.nodes
                        .iter()
                        .filter(|i| g.members.contains(&i.id))
                        .map(|i| (i.x, i.y, i.x + i.w, i.y + i.h)),
                )
                .reduce(|a, p| (a.0.min(p.0), a.1.min(p.1), a.2.max(p.2), a.3.max(p.3)))?;
            let mut i = label(g.name.clone(), true, 15);
            i.kind = "frame".into();
            i.x = x - 16.;
            i.y = y - 48.;
            i.width = r - x + 32.;
            i.height = d - y + 64.;
            Some(Layer {
                item: i,
                asset: None,
                frame: None,
            })
        })
        .collect()
}

pub(super) const SHEET_TITLE: &str = "导出故事板";
fn extension(pdf: bool) -> &'static str {
    if pdf { "pdf" } else { "png" }
}
impl Studio {
    pub(super) fn choose_sheet(&mut self, snapshot: Option<Board>) {
        let snapshot = if let Some(snapshot) = snapshot {
            snapshot
        } else {
            let Some(mut b) = self.board.active.clone() else {
                return;
            };
            let selected = &self.board.selected.ids;
            if let Some(group) = b
                .groups
                .iter()
                .find(|g| selected.iter().all(|id| g.members.contains(id)))
            {
                b.name = group.name.clone();
            }
            retain_story(&mut b, &selected.iter().cloned().collect::<Vec<_>>());
            b
        };
        let count = anchors(&snapshot.items.iter().collect::<Vec<_>>()).len();
        self.board.sheet_snapshot = Some((snapshot, count));
        self.board.panel = SHEET_TITLE;
    }
    pub(super) fn sheet_options(&self, cx: &Context<Self>) -> Div {
        let mut modes = studio_panel::segments()
            .min_w_0()
            .min_h_0()
            .overflow_hidden();
        for (label, pdf) in [("PNG 长图", false), ("PDF", true)] {
            modes = modes.child(studio_panel::segment(
                button(label, label, cx, move |s, _, _| s.board.sheet_pdf = pdf).min_w_0(),
                self.board.sheet_pdf == pdf,
            ));
        }
        let count = self
            .board
            .sheet_snapshot
            .as_ref()
            .map_or(0, |(_, count)| *count);
        stack()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .gap_2()
            .child(modes)
            .child(div().text_xs().child(if self.board.sheet_pdf {
                "多页 A4，适合打印与发审"
            } else if count > 96 {
                "长图最多支持 96 镜，建议选择 PDF"
            } else {
                "无损长图，适合预览分享"
            }))
    }
    pub(super) fn export_sheet(&self, snapshot: Option<Board>, panorama: bool, pdf: bool) {
        let Some(b) = snapshot.as_ref().or(self.board.active.as_ref()) else {
            return;
        };
        let title = b.name.clone();
        let mut layers = if panorama { frames(b) } else { vec![] };
        layers.extend(b.items.iter().map(|i| {
            Layer {
                item: i.clone(),
                asset: external::resolve(i, &self.library),
                frame: self
                    .board
                    .movie
                    .as_ref()
                    .filter(|m| m.item == i.id)
                    .and_then(|m| m.frame()),
            }
        }));
        if panorama {
            for n in &b.nodes {
                let mut i = label(format!("{}\n{}", n.title, n.prompt), true, 15);
                i.x = n.x;
                i.y = n.y;
                i.width = n.w;
                i.height = n.h;
                layers.push(Layer {
                    item: i,
                    asset: None,
                    frame: None,
                });
            }
        }
        let gray = b.global_grayscale;
        let done = self.done.clone();
        self.background(
            move || {
                let ext = extension(pdf);
                let suffix = if panorama { "全景" } else { "分镜" };
                let name = title.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
                let Some(path) = rfd::FileDialog::new()
                    .set_file_name(format!("{name}_{suffix}.{ext}"))
                    .add_filter(ext, &[ext])
                    .save_file()
                else {
                    return Ok(false);
                };
                (|| -> Result<()> {
                    let paths: Vec<String> = layers
                        .iter()
                        .filter_map(|l| l.asset.as_ref())
                        .flat_map(|a| {
                            std::iter::once(a.abs_path.clone()).chain(a.cover_path.clone())
                        })
                        .collect();
                    let sources: Vec<_> = paths.iter().map(String::as_str).collect();
                    let (path, policy) = depth::destination(&done, &path, &sources)?;
                    if panorama {
                        let img = compose(
                            layers,
                            Options {
                                canvas: true,
                                panorama: true,
                                ..Default::default()
                            },
                            gray,
                        )?;
                        return depth::save(&img, &path, policy, &sources);
                    }
                    let rows = pair(layers);
                    ensure!(!rows.is_empty(), "未找到分镜便签");
                    let mut fonts = None;
                    let mut render = |start: usize, end: usize| {
                        sheet(&title, &rows, start, end, gray, pdf, &mut fonts)
                    };
                    if pdf {
                        let mut tmp =
                            tempfile::NamedTempFile::new_in(path.parent().context("路径无效")?)?;
                        write_pdf(&mut tmp, rows.len().div_ceil(3), |n| {
                            render(n * 3, rows.len().min(n * 3 + 3))
                        })?;
                        policy.commit(tmp, &path, &sources)
                    } else {
                        let img = render(0, rows.len())?;
                        depth::save(&img, &path, policy, &sources)
                    }
                })()
                .map_err(|e| format!("导出失败 · {e:#}"))?;
                Ok(true)
            },
            move |s, saved, _| {
                if saved {
                    s.toast = Some((
                        if panorama {
                            "画布全景图已导出"
                        } else if pdf {
                            "分镜 PDF 已导出"
                        } else {
                            "分镜长图已导出"
                        },
                        std::time::Instant::now(),
                    ))
                }
            },
        );
    }
}

type Shot = (BoardItem, Option<BoardItem>, Vec<Layer>);
fn shot_number(n: &BoardItem) -> Option<usize> {
    let text = n.note_text.trim_start().strip_prefix('镜')?;
    let digits = text
        .trim_start_matches('头')
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>();
    digits.parse().ok()
}
fn overlap(a: &BoardItem, b: &BoardItem) -> f64 {
    let w = (a.x + a.width).min(b.x + b.width) - a.x.max(b.x);
    let h = (a.y + a.height).min(b.y + b.height) - a.y.max(b.y);
    w.max(0.) * h.max(0.)
}
fn media_item(i: &BoardItem) -> bool {
    matches!(i.kind.as_str(), "image" | "video")
}
fn inside(i: &BoardItem, base: &BoardItem) -> bool {
    let area = overlap(i, base);
    let cx = i.x + i.width / 2.;
    let cy = i.y + i.height / 2.;
    area > 0.
        && (area >= 0.1 * (i.width * i.height).min(base.width * base.height)
            || ((base.x..=base.x + base.width).contains(&cx)
                && (base.y..=base.y + base.height).contains(&cy)))
}

// Resolve original IDs first. A replacement over an occupied frame must
// never become the primary image of the next empty row.
fn anchors<'a>(items: &[&'a BoardItem]) -> Vec<(&'a BoardItem, Option<&'a BoardItem>)> {
    let mut images: Vec<_> = items.iter().copied().filter(|i| media_item(i)).collect();
    images.sort_by(|a, b| {
        (b.width * b.height)
            .total_cmp(&(a.width * a.height))
            .then(a.z_index.cmp(&b.z_index))
    });
    let mut rows: Vec<_> = items
        .iter()
        .copied()
        .filter(|i| i.kind == "note")
        .map(|n| {
            let exact = n.id.strip_suffix("-note").and_then(|key| {
                images
                    .iter()
                    .copied()
                    .find(|i| i.id.strip_suffix("-image") == Some(key))
            });
            (n, exact)
        })
        .collect();
    // Caption notes inside an image are visuals, not extra shot rows.
    let frames: Vec<_> = rows.iter().filter_map(|(_, base)| *base).collect();
    rows.retain(|(n, base)| {
        base.is_some()
            || n.id.ends_with("-note")
            || (!frames.iter().any(|i| inside(n, i))
                && !images.iter().any(|i| {
                    (i.x < n.x || i.z_index < n.z_index)
                        && overlap(i, n) >= 0.5 * n.width * n.height
                }))
    });
    rows.sort_by(|(a, _), (b, _)| {
        a.y.total_cmp(&b.y)
            .then_with(|| shot_number(a).cmp(&shot_number(b)))
            .then(a.x.total_cmp(&b.x))
    });
    for i in images {
        if rows
            .iter()
            .any(|(_, base)| base.is_some_and(|b| inside(i, b)))
        {
            continue;
        }
        if let Some((_, base)) = rows
            .iter_mut()
            .filter(|(n, _)| i.x >= n.x && i.y < n.y + n.height && i.y + i.height > n.y)
            .min_by(|(a, _), (b, _)| (a.y - i.y).abs().total_cmp(&(b.y - i.y).abs()))
        {
            if base.is_none() {
                *base = Some(i);
            }
        }
    }
    rows
}

pub(super) fn retain_story(b: &mut Board, ids: &[String]) {
    let mut keep: HashSet<String> = ids.iter().cloned().collect();
    // A partial selection can omit the original image under a replacement.
    for id in ids {
        if let Some(key) = id.strip_suffix("-note") {
            keep.insert(format!("{key}-image"));
        }
    }
    // Fill missing shots before collecting their annotations.
    let mut seeds: Vec<_> = b.items.iter().filter(|i| keep.contains(&i.id)).collect();
    let rows = anchors(&seeds);
    for i in b
        .items
        .iter()
        .filter(|i| media_item(i) && !keep.contains(&i.id))
    {
        if rows.iter().any(|(n, base)| {
            base.is_none()
                && i.x >= n.x + n.width
                && i.x <= n.x + n.width + 500.
                && i.y < n.y + n.height
                && i.y + i.height > n.y
        }) {
            seeds.push(i);
        }
    }
    let rows = anchors(&seeds);
    for i in &b.items {
        if matches!(i.kind.as_str(), "image" | "video" | "stroke" | "note")
            && rows
                .iter()
                .any(|(_, base)| base.is_some_and(|frame| inside(i, frame)))
        {
            keep.insert(i.id.clone());
        }
    }
    b.items.retain(|i| keep.contains(&i.id));
}

fn pair(layers: Vec<Layer>) -> Vec<Shot> {
    let items: Vec<_> = layers.iter().map(|l| &l.item).collect();
    let mut rows: Vec<Shot> = anchors(&items)
        .into_iter()
        .map(|(n, b)| (n.clone(), b.cloned(), vec![]))
        .collect();
    for layer in layers {
        let i = &layer.item;
        if rows.iter().any(|r| r.0.id == i.id) {
            continue;
        }
        let target = rows
            .iter()
            .position(|r| r.1.as_ref().is_some_and(|b| b.id == i.id))
            .or_else(|| {
                rows.iter()
                    .enumerate()
                    .filter_map(|(j, r)| {
                        let base = r.1.as_ref()?;
                        inside(i, base).then_some((j, overlap(i, base)))
                    })
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|p| p.0)
            });
        if let Some(j) = target {
            rows[j].2.push(layer);
        }
    }
    for row in &mut rows {
        row.2.sort_by_key(|l| l.item.z_index);
    }
    rows
}

fn picture(
    base: &BoardItem,
    layers: &[Layer],
    w: u32,
    h: u32,
    gray: bool,
    fonts: &mut Option<cosmic_text::FontSystem>,
) -> Result<RgbaImage> {
    ensure!(base.width > 0. && base.height > 0., "分镜画面尺寸无效");
    let scale = (w as f64 / base.width).min(h as f64 / base.height);
    let mut out = RgbaImage::new(
        (base.width * scale).round().clamp(1., w as f64) as u32,
        (base.height * scale).round().clamp(1., h as f64) as u32,
    );
    for l in layers {
        let i = &l.item;
        let x = ((i.x - base.x) * scale).round();
        let y = ((i.y - base.y) * scale).round();
        let width = ((i.x + i.width - base.x) * scale).round() - x;
        let height = ((i.y + i.height - base.y) * scale).round() - y;
        ensure!(
            width * height <= MAX_PIXELS as f64 && width <= 65536. && height <= 65536.,
            "叠层尺寸过大，请缩小后导出"
        );
        let (iw, ih) = (width.max(1.) as u32, height.max(1.) as u32);
        let pixels = match i.kind.as_str() {
            "note" => notes::raster(i, iw, ih, scale, fonts),
            "stroke" => stroke(i, iw, ih, scale)?,
            "image" | "video" => {
                let src = depth::collage_pixels(
                    l.asset.clone().context("找不到分镜原图")?,
                    i.clone(),
                    l.frame.clone(),
                    gray,
                )?;
                imageops::resize(&src, iw, ih, imageops::FilterType::CatmullRom)
            }
            _ => continue,
        };
        imageops::overlay(&mut out, &pixels, x as i64, y as i64);
    }
    Ok(out)
}

fn sheet(
    title: &str,
    rows: &[Shot],
    start: usize,
    end: usize,
    gray: bool,
    pdf: bool,
    fonts: &mut Option<cosmic_text::FontSystem>,
) -> Result<RgbaImage> {
    let count = end - start;
    ensure!(pdf || count <= 96, "长图超过安全像素上限，请改用分页 PDF");
    let k = if pdf {
        1.
    } else {
        (90_000_000. / (2400. * (300. + count as f64 * 1032.)))
            .sqrt()
            .min(1.)
    };
    let px = |n: u32| (n as f64 * k).round() as u32;
    let mut out = RgbaImage::from_pixel(
        px(2400),
        if pdf {
            3396
        } else {
            px(300 + count as u32 * 1032)
        },
        Rgba([255; 4]),
    );
    let header = label(
        format!(
            "{}\n{}    /    共 {} 镜    ·    {:02} – {:02}",
            title,
            chrono::Local::now().format("%Y.%m.%d"),
            rows.len(),
            start + 1,
            end
        ),
        true,
        22,
    );
    imageops::overlay(
        &mut out,
        &notes::raster(&header, px(2400), px(234), 3. * k, fonts),
        0,
        0,
    );
    for (j, (n, img, layers)) in rows[start..end].iter().enumerate() {
        let y = px(270 + j as u32 * 1032);
        let (w, h) = (px(1360), px(990));
        let head = label(
            format!("镜号   {:02}", shot_number(n).unwrap_or(start + j + 1)),
            true,
            18,
        );
        imageops::overlay(
            &mut out,
            &notes::raster(&head, px(880), px(108), 3. * k, fonts),
            px(60).into(),
            y.into(),
        );
        let note = label(n.note_text.clone(), false, 17);
        let lines: usize = n
            .note_text
            .lines()
            .map(|l| l.chars().count().div_ceil(18).max(1))
            .sum();
        let scale = (13. / lines.max(1) as f64)
            .sqrt()
            .min(13. / n.note_text.lines().count().max(1) as f64)
            .min(1.);
        imageops::overlay(
            &mut out,
            &notes::raster(&note, px(880), px(882), 2.55 * k * scale, fonts),
            px(60).into(),
            (y + px(108)).into(),
        );
        let mut right = RgbaImage::from_pixel(w, h, Rgba([236, 239, 244, 255]));
        if let Some(base) = img {
            let picture = picture(base, layers, w, h, gray, fonts)?;
            imageops::overlay(
                &mut right,
                &picture,
                ((w - picture.width()) / 2).into(),
                ((h - picture.height()) / 2).into(),
            );
        } else {
            let empty = label("暂无分镜图".into(), false, 16);
            imageops::overlay(
                &mut right,
                &notes::raster(&empty, px(236), px(82), 2. * k, fonts),
                px(562).into(),
                px(454).into(),
            );
        }
        imageops::overlay(&mut out, &right, px(980).into(), y.into());
    }
    Ok(out)
}

fn write_pdf(
    mut out: impl std::io::Write + std::io::Seek,
    pages: usize,
    mut render: impl FnMut(usize) -> Result<RgbaImage>,
) -> Result<()> {
    out.write_all(b"%PDF-1.4\n%\xff\xff\xff\xff\n")?;
    let mut offsets = vec![];
    macro_rules! object {
        () => {{
            offsets.push(out.stream_position()?);
            writeln!(out, "{} 0 obj", offsets.len())?;
        }};
    }
    object!();
    writeln!(out, "<< /Type /Catalog /Pages 2 0 R >>\nendobj")?;
    object!();
    write!(out, "<< /Type /Pages /Count {pages} /Kids [")?;
    for n in 0..pages {
        write!(out, "{} 0 R ", 3 + 3 * n)?;
    }
    writeln!(out, "] >>\nendobj")?;
    for n in 0..pages {
        let id = 3 + 3 * n;
        object!();
        writeln!(
            out,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /XObject << /Im {} 0 R >> >> /Contents {} 0 R >>\nendobj",
            id + 1,
            id + 2
        )?;
        let img = image::DynamicImage::ImageRgba8(render(n)?).into_rgb8();
        let mut jpg = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 95).encode_image(&img)?;
        object!();
        writeln!(
            out,
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream",
            img.width(),
            img.height(),
            jpg.len()
        )?;
        out.write_all(&jpg)?;
        writeln!(out, "\nendstream\nendobj")?;
        object!();
        let ops = "q 595 0 0 842 0 0 cm /Im Do Q";
        writeln!(
            out,
            "<< /Length {} >>\nstream\n{ops}\nendstream\nendobj",
            ops.len()
        )?;
    }
    let x = out.stream_position()?;
    let size = offsets.len() + 1;
    writeln!(out, "xref\n0 {size}\n0000000000 65535 f ")?;
    for pos in offsets {
        writeln!(out, "{pos:010} 00000 n ")?;
    }
    writeln!(
        out,
        "trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{x}\n%%EOF"
    )?;
    Ok(())
}

#[core::prelude::v1::test]
fn sheet_format_selection() {
    let mut state = CanvasState::default();
    assert_eq!(extension(state.sheet_pdf), "png");
    state.sheet_pdf = true;
    assert_eq!(extension(state.sheet_pdf), "pdf");
    state.sheet_pdf = false;
    assert_eq!(extension(state.sheet_pdf), "png");
}
#[core::prelude::v1::test]
fn layered_rows() {
    let make = |kind: &str, id: &str, x: f64, y: f64, z: i64| {
        let mut item = external::item(kind, String::new(), 100., 100.);
        item.id = id.into();
        item.x = x;
        item.y = y;
        item.z_index = z;
        Layer {
            item,
            asset: None,
            frame: None,
        }
    };
    let rows = pair(vec![
        make("note", "a-note", 0., 0., 0),
        make("note", "b-note", 0., 100., 0),
        make("image", "a-image", 120., 0., 1),
        make("image", "b-image", 120., 100., 1),
        make("video", "cross", 120., 70., 4),
        make("image", "cover", 120., 0., 2),
        make("stroke", "ink", 120., 0., 3),
        make("note", "caption", 120., 0., 3),
    ]);
    assert_eq!(rows.len(), 2);
    let ids = |j: usize| {
        rows[j]
            .2
            .iter()
            .map(|l| l.item.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(0), ["a-image", "cover", "ink", "caption"]);
    assert_eq!(ids(1), ["b-image", "cross"]);
    assert_eq!([extension(false), extension(true)], ["png", "pdf"]);
}
#[core::prelude::v1::test]
fn sheets_and_panorama() {
    let layer = |kind: &str, y: f64| {
        let mut item = external::item(kind, String::new(), 100., 90.);
        item.y = y;
        Layer {
            item,
            asset: None,
            frame: None,
        }
    };
    let mut first = layer("note", 20.);
    first.item.note_text = "镜2 · 近景".into();
    first.item.id = "story-a-note".into();
    let mut second = layer("note", 20.);
    second.item.note_text = "镜1 · 远景".into();
    let mut moved = layer("image", -1000.);
    moved.item.id = "story-a-image".into();
    let numbered = pair(vec![first, second, moved]);
    assert_eq!(shot_number(&numbered[0].0), Some(1));
    assert!(numbered[1].1.is_some());
    let rows = pair(vec![
        layer("note", 300.),
        layer("image", 299.),
        layer("note", -400.),
    ]);
    assert!(rows[0].1.is_none() && rows[1].1.is_some());
    let l = Options {
        canvas: true,
        panorama: true,
        ..Default::default()
    }
    .layout(rows.iter().map(|r| &r.0))
    .unwrap();
    assert_eq!(l.h, 8192);
    assert!(l.w < 8192 && l.placements[0].y >= 24.);
    let mut pdf = std::io::Cursor::new(vec![]);
    write_pdf(&mut pdf, 2, |_| Ok(RgbaImage::new(8, 8))).unwrap();
    let bytes = pdf.into_inner();
    assert!(bytes.starts_with(b"%PDF-1.4") && bytes.ends_with(b"%%EOF\n"));
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("/Count 2"));
    assert_eq!(text.matches("/DCTDecode").count(), 2);
    let start: usize = text.lines().rev().nth(1).unwrap().parse().unwrap();
    let table = std::str::from_utf8(&bytes[start..]).unwrap();
    assert!(table.starts_with("xref\n0 9\n"));
    for (index, line) in table.lines().skip(3).take(8).enumerate() {
        let offset: usize = line[..10].parse().unwrap();
        assert!(bytes[offset..].starts_with(format!("{} 0 obj", index + 1).as_bytes()));
    }
}

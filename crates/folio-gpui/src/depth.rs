mod cache;
pub(crate) use cache::Purge;
mod conflict;
pub(crate) use conflict::{Conflict, destination};
mod disk;
mod engine;
mod fusion;
mod guided;
mod jobs;
pub(crate) use jobs::{
    ConflictPolicy, cached_segments, collage_pixels, decoder_installed, default_model, provider,
    purge, save, select_model,
};
#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Debug)]
pub enum DepthModel {
    #[default]
    #[serde(alias = "Base")]
    Large,
    SmallFp16,
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Debug)]
pub enum DepthQuality {
    Fast,
    Hd1k,
    #[default]
    Fine1080,
}

pub(crate) use engine::inspect_cache;
#[cfg(test)]
use image::Rgba;
use image::{ImageBuffer, Luma, RgbaImage, imageops};
pub use jobs::{Action, action, changed, preview, status};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Debug)]
pub enum DepthViewMode {
    #[default]
    PureDepth,
    Overlay,
    Original,
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct DepthParams {
    pub model: DepthModel,
    pub quality: DepthQuality,
    pub enabled: bool,
    pub near: f32,
    pub far: f32,
    pub gamma: f32,
    pub invert: bool,
    pub smooth: f32,
    pub feather: f32,
    pub view: DepthViewMode,
    pub overlay_opacity: f32,
}
impl Default for DepthParams {
    fn default() -> Self {
        Self {
            model: Default::default(),
            quality: Default::default(),
            enabled: false,
            near: 1.,
            far: 0.,
            gamma: 1.,
            invert: false,
            smooth: 0.5,
            feather: 0.,
            view: DepthViewMode::PureDepth,
            overlay_opacity: 0.55,
        }
    }
}
fn unit(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0., 1.) } else { 0. }
}
impl DepthParams {
    pub(crate) fn initial(video: bool, model: DepthModel) -> Self {
        Self {
            enabled: true,
            model,
            quality: if video {
                DepthQuality::Fast
            } else {
                DepthQuality::Fine1080
            },
            ..Default::default()
        }
    }

    pub(crate) fn for_item(item: &folio_core::models::BoardItem) -> Self {
        let raw = item.depth_json.as_deref();
        let mut p = Self::parse(raw);
        if item.kind == "video" {
            #[derive(Deserialize)]
            struct Saved {
                model: String,
            }
            if !raw
                .and_then(|s| serde_json::from_str::<Saved>(s).ok())
                .is_some_and(|s| s.model == "Large")
            {
                p.model = DepthModel::SmallFp16;
                if raw.is_none() {
                    p.quality = DepthQuality::Fast;
                }
            }
        } else {
            p.model = DepthModel::Large;
        }
        p
    }
    pub fn parse(s: Option<&str>) -> Self {
        s.and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default()
    }
    pub fn encode(self) -> Option<String> {
        if self == Self::default() {
            None
        } else {
            serde_json::to_string(&self).ok()
        }
    }
    pub fn slider(&mut self, n: usize) -> &mut f32 {
        match n {
            0 => &mut self.near,
            1 => &mut self.far,
            2 => &mut self.gamma,
            3 => &mut self.smooth,
            4 => &mut self.feather,
            _ => &mut self.overlay_opacity,
        }
    }
}
struct DepthField {
    width: u32,
    height: u32,
    values: Vec<f32>,
}
type Plane = ImageBuffer<Luma<f32>, Vec<f32>>;
impl DepthField {
    fn render(&self, src: &RgbaImage, p: DepthParams) -> RgbaImage {
        self.render_mode(src, p, false)
    }
    fn render_mode(&self, src: &RgbaImage, p: DepthParams, live: bool) -> RgbaImage {
        self.composite(src, p, live, live)
    }
    fn composite(&self, src: &RgbaImage, p: DepthParams, live: bool, video: bool) -> RgbaImage {
        use DepthViewMode::*;
        use rayon::prelude::*;
        if p.view == Original {
            return src.clone();
        }
        let (w, h) = src.dimensions();
        let raw = Plane::from_raw(self.width, self.height, self.values.clone()).unwrap();
        let mut z = if raw.dimensions() == (w, h) {
            raw
        } else {
            imageops::resize(
                &raw,
                w,
                h,
                if video {
                    imageops::FilterType::Triangle
                } else {
                    imageops::FilterType::CatmullRom
                },
            )
        };
        if !live && (p.smooth > 0. || self.width != w || self.height != h) {
            guided::refine(src, &mut z, unit(p.smooth));
        }
        let far = unit(p.far);
        let span = (unit(p.near) - far).max(1e-5);
        let power = if p.gamma.is_finite() {
            p.gamma.clamp(0.2, 4.).recip()
        } else {
            1.
        };
        z.as_mut().par_iter_mut().with_min_len(16384).for_each(|d| {
            let v = unit((*d - far) / span);
            let v = if power == 1. { v } else { v.powf(power) };
            *d = if p.invert { 1. - v } else { v };
        });
        if unit(p.feather) > 0. {
            z = imageops::blur(
                &z,
                (unit(p.feather) * w.min(h) as f32 / 100.).clamp(0.5, 24.),
            );
        }
        let mut out = RgbaImage::new(w, h);
        let alpha = unit(p.overlay_opacity);
        out.as_flat_samples_mut()
            .samples
            .par_chunks_exact_mut(4)
            .zip(z.as_raw().par_iter())
            .with_min_len(16384)
            .enumerate()
            .for_each(|(i, (pixel, &v))| {
                if p.view == PureDepth {
                    let gray = (v * 255.).round() as u8;
                    pixel.copy_from_slice(&[gray, gray, gray, 255]);
                } else {
                    pixel.copy_from_slice(&src.as_raw()[4 * i..4 * i + 4]);
                    for (c, t) in pixel.iter_mut().zip([v, 1. - (2. * v - 1.).abs(), 1. - v]) {
                        *c = (*c as f32 * (1. - alpha) + 255. * alpha * t).round() as u8;
                    }
                }
            });
        out
    }
}
#[test]
fn matte_curves_and_views() {
    let field = DepthField {
        width: 5,
        height: 1,
        values: vec![0., 0.25, 0.5, 0.75, 1.],
    };
    let src = RgbaImage::from_pixel(5, 1, Rgba([20, 40, 80, 255]));
    let mut p = DepthParams::default();
    assert!(p.encode().is_none());
    p.smooth = 0.;
    let values = |p| {
        field
            .render(&src, p)
            .pixels()
            .map(|v| v[0])
            .collect::<Vec<_>>()
    };
    assert_eq!(values(p), [0, 64, 128, 191, 255]);
    p.near = 0.75;
    p.far = 0.25;
    p.gamma = 2.;
    assert_eq!(values(p), [0, 0, 180, 255, 255]);
    p.invert = true;
    assert_eq!(values(p), [255, 255, 75, 0, 0]);
    p.view = DepthViewMode::Original;
    assert_eq!(field.render(&src, p), src);
    p.view = DepthViewMode::Overlay;
    p.overlay_opacity = 0.5;
    assert_eq!(field.render(&src, p)[(0, 0)].0, [138, 20, 40, 255]);
    assert_eq!(DepthParams::parse(p.encode().as_deref()), p);
    p.view = DepthViewMode::PureDepth;
    p.gamma = f32::NAN;
    for near in [p.far, 0., f32::NAN] {
        p.near = near;
        assert_eq!(values(p), [255, 255, 0, 0, 0]);
    }
}
#[test]
fn smoothing_respects_edges_and_feather_softens() {
    let f = DepthField {
        width: 5,
        height: 3,
        values: [0., 0.04, 0., 1., 1.].repeat(3),
    };
    let src = RgbaImage::from_fn(5, 3, |x, _| Rgba([if x < 3 { 0 } else { 255 }; 4]));
    let mut p = DepthParams {
        smooth: 1.,
        ..Default::default()
    };
    let img = f.render(&src, p);
    assert!(img[(1, 1)][0] < 10);
    assert_eq!(img[(3, 1)][0], 255);
    p.feather = 1.;
    assert!(f.render(&src, p)[(3, 1)][0] < 255);
}

#[test]
fn live_skips_guidance_while_precise_refines() {
    let src = RgbaImage::new(9, 9);
    let mut map = DepthField {
        width: 9,
        height: 9,
        values: vec![0.; 81],
    };
    map.values[40] = 1.;
    let p = DepthParams {
        smooth: 1.,
        ..Default::default()
    };
    assert_eq!(map.render_mode(&src, p, true)[(4, 4)][0], 255);
    assert!(map.render(&src, p)[(4, 4)][0] < 255);
}

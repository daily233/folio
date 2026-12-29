//! One colour pipeline for screen previews and original-resolution clipboard pixels.
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wheel {
    pub x: f32,
    pub y: f32,
    pub master: f32,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Grade {
    pub lift: Wheel,
    pub gamma: Wheel,
    pub gain: Wheel,
    pub exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub temperature: f32,
    pub tint: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<GradeMask>,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Ellipse,
    Rect,
    Linear,
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GradeMask {
    pub shape: Shape,
    pub cx: f32,
    pub cy: f32,
    pub rx: f32,
    pub ry: f32,
    pub angle: f32,
    pub feather: f32,
    pub invert: bool,
    pub show_outline: bool,
}
impl Default for GradeMask {
    fn default() -> Self {
        Self {
            shape: Shape::Ellipse,
            cx: 0.5,
            cy: 0.5,
            rx: 0.35,
            ry: 0.35,
            angle: 0.,
            feather: 0.25,
            invert: false,
            show_outline: true,
        }
    }
}
impl GradeMask {
    fn weight(self, x: f32, y: f32) -> f32 {
        let d = match self.shape {
            Shape::Ellipse => 1. - (x * x + y * y).sqrt(),
            Shape::Rect => 1. - x.abs().max(y.abs()),
            Shape::Linear => x,
        };
        let t = if self.feather <= 0. {
            if d >= 0. { 1. } else { 0. }
        } else if self.shape == Shape::Linear {
            0.5 + d / (2. * self.feather)
        } else {
            d / self.feather
        }
        .clamp(0., 1.);
        let w = t * t * (3. - 2. * t);
        if self.invert { 1. - w } else { w }
    }
}
pub fn hsv(x: f32, y: f32) -> [f32; 3] {
    let h = (y.atan2(x) / std::f32::consts::TAU).rem_euclid(1.) * 6.;
    let s = x.hypot(y).min(1.);
    [5., 3., 1.].map(|offset| {
        let k = (h + offset) % 6.;
        1. - s * k.min(4. - k).clamp(0., 1.)
    })
}
impl Wheel {
    fn bias(self) -> [f32; 3] {
        let rgb = hsv(self.x, self.y);
        let mean = rgb.iter().sum::<f32>() / 3.;
        rgb.map(|c| self.master.clamp(-1., 1.) + 1.5 * (c - mean))
    }
}
pub fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
impl Grade {
    pub fn parse(raw: Option<&str>) -> Self {
        let mut g: Self = raw
            .and_then(|v| serde_json::from_str(v).ok())
            .unwrap_or_default();
        if let Some(m) = &mut g.mask {
            m.cx = m.cx.clamp(0., 1.);
            m.cy = m.cy.clamp(0., 1.);
            m.rx = m.rx.clamp(0.02, 1.);
            m.ry = m.ry.clamp(0.02, 1.);
            m.angle = m.angle.clamp(-180., 180.);
            m.feather = m.feather.clamp(0., 1.);
        }
        g
    }
    pub fn encode(&self) -> Option<String> {
        (*self != Self::default()).then(|| serde_json::to_string(self).unwrap())
    }
    pub fn wheel(&mut self, n: usize) -> &mut Wheel {
        match n {
            0 => &mut self.lift,
            1 => &mut self.gamma,
            _ => &mut self.gain,
        }
    }
    pub fn slider(&mut self, n: usize) -> &mut f32 {
        match n {
            0..=2 => &mut self.wheel(n).master,
            3 => &mut self.exposure,
            4 => &mut self.contrast,
            5 => &mut self.saturation,
            6 => &mut self.temperature,
            7 => &mut self.tint,
            _ => {
                let m = self.mask.get_or_insert_with(GradeMask::default);
                match n {
                    8 => &mut m.cx,
                    9 => &mut m.cy,
                    10 => &mut m.rx,
                    11 => &mut m.ry,
                    12 => &mut m.angle,
                    _ => &mut m.feather,
                }
            }
        }
    }
    // Per-channel powers are evaluated just 3 × 256 times per adjustment.
    fn curves(self) -> [[f32; 256]; 3] {
        let (lift, gamma, gain) = (self.lift.bias(), self.gamma.bias(), self.gain.bias());
        let temp = self.temperature.clamp(-1., 1.) * 0.25;
        let tint = self.tint.clamp(-1., 1.) * 0.18;
        let balance = [temp + tint, -tint, -temp + tint];
        let exposure = self.exposure.clamp(-4., 4.).exp2();
        let contrast = 1. + self.contrast.clamp(-1., 1.);
        std::array::from_fn(|c| {
            let power = (-gamma[c]).exp2();
            let scale = gain[c].exp2();
            std::array::from_fn(|n| {
                let x = n as f32 / 255.;
                let lifted = (x + 0.4 * lift[c] * (1. - x).powi(2)).max(0.);
                let mid = lifted.powf(power);
                let high = mid * (1. + (scale - 1.) * mid.min(1.));
                ((high + balance[c]) * exposure - 0.5) * contrast + 0.5
            })
        })
    }
    pub fn apply(self, buf: &mut image::RgbaImage, gray: bool) {
        if (Self { mask: None, ..self }) == Self::default() && !gray {
            return;
        }
        let lut = self.curves();
        if !gray && self.mask.is_none() && self.saturation == 0. {
            let channels = lut.map(|curve| curve.map(|v| (v * 255.).round() as u8));
            for p in buf.chunks_exact_mut(4) {
                p[0] = channels[0][p[0] as usize];
                p[1] = channels[1][p[1] as usize];
                p[2] = channels[2][p[2] as usize];
            }
            return;
        }
        let sat = if gray {
            0.
        } else {
            1. + self.saturation.clamp(-1., 1.)
        };
        let (width, height) = buf.dimensions();
        if width == 0 || height == 0 {
            return;
        }
        let mask = self.mask.map(|m| (m, m.angle.to_radians().sin_cos()));
        let dx = 1. / width as f32;
        for (row, bytes) in buf.chunks_exact_mut(width as usize * 4).enumerate() {
            let y = (row as f32 + 0.5) / height as f32;
            for (col, p) in bytes.chunks_exact_mut(4).enumerate() {
                let weight = mask.map_or(1., |(m, (sin, cos))| {
                    let u = (col as f32 + 0.5) * dx - m.cx;
                    let v = y - m.cy;
                    m.weight((u * cos + v * sin) / m.rx, (v * cos - u * sin) / m.ry)
                });
                if weight == 0. && !gray {
                    continue;
                }
                let rgb = std::array::from_fn(|i| lut[i][p[i] as usize]);
                let lum = luma(rgb);
                let base_gray = if gray {
                    luma([p[0] as f32, p[1] as f32, p[2] as f32])
                } else {
                    0.
                };
                for i in 0..3 {
                    let base = if gray { base_gray } else { p[i] as f32 };
                    let graded = ((lum + (rgb[i] - lum) * sat) * 255.).clamp(0., 255.);
                    p[i] = (base + (graded - base) * weight).round() as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn power_windows() {
        let mut grade = Grade::parse(Some(r#"{"exposure":1}"#));
        assert_eq!(grade.mask, None);
        assert_eq!(grade.exposure, 1.);
        for shape in [Shape::Ellipse, Shape::Rect, Shape::Linear] {
            let mut m = GradeMask {
                shape,
                rx: 0.4,
                ry: 0.4,
                feather: 0.5,
                ..Default::default()
            };
            for invert in [false, true] {
                m.invert = invert;
                grade.mask = Some(m);
                assert_eq!(Grade::parse(grade.encode().as_deref()), grade);
                let mut img = image::RgbaImage::from_pixel(10, 1, image::Rgba([40, 60, 90, 137]));
                grade.apply(&mut img, false);
                let (outside, inside) = if invert { (80, 40) } else { (40, 80) };
                assert_eq!(img[(0, 0)][0], outside);
                assert_eq!(
                    img[(if shape == Shape::Linear { 9 } else { 5 }, 0)][0],
                    inside
                );
                assert_eq!(img[(0, 0)][3], 137);
            }
            m.invert = false;
            let mid = if shape == Shape::Linear { 0. } else { 0.75 };
            assert_eq!(m.weight(mid, 0.), 0.5);
            grade.mask = Some(GradeMask {
                cx: 0.5 - mid * 0.5,
                rx: 0.5,
                ..m
            });
            assert_eq!(pixel(grade, [40, 60, 90, 137]), [60, 90, 135, 137]);
        }
    }
    #[test]
    fn mask_rotation_and_hard_edge() {
        let mut grade = Grade {
            exposure: 1.,
            ..Default::default()
        };
        let mut mask = GradeMask {
            shape: Shape::Rect,
            angle: 90.,
            rx: 0.4,
            ry: 0.1,
            feather: 0.,
            ..Default::default()
        };
        grade.mask = Some(mask);
        let mut img = image::RgbaImage::from_pixel(5, 5, image::Rgba([20, 30, 40, 50]));
        grade.apply(&mut img, false);
        assert_eq!(img[(2, 1)].0, [40, 60, 80, 50]);
        assert_eq!(img[(1, 2)].0, [20, 30, 40, 50]);
        assert_eq!(mask.weight(0.8, 0.8), 1.);
        mask.shape = Shape::Ellipse;
        assert_eq!(mask.weight(0.8, 0.8), 0.);
    }
    fn pixel(g: Grade, p: [u8; 4]) -> [u8; 4] {
        let mut buf = image::RgbaImage::from_pixel(1, 1, image::Rgba(p));
        g.apply(&mut buf, false);
        buf.get_pixel(0, 0).0
    }
    #[test]
    fn identity_and_primaries() {
        let p = [32, 45, 110, 17];
        assert_eq!(pixel(Grade::default(), p), p);
        assert_eq!(
            pixel(
                Grade {
                    exposure: 1.,
                    ..Default::default()
                },
                p
            ),
            [64, 90, 220, 17]
        );
        assert_eq!(
            pixel(
                Grade {
                    saturation: -1.,
                    ..Default::default()
                },
                [255, 0, 0, 87]
            ),
            [54, 54, 54, 87]
        );
    }
    #[test]
    fn tonal_ranges() {
        for (n, angle) in [0., std::f32::consts::TAU / 3., -std::f32::consts::TAU / 3.]
            .into_iter()
            .enumerate()
        {
            let rgb = hsv(angle.cos(), angle.sin());
            assert!(rgb[n] > 0.99 && rgb[(n + 1) % 3] < 0.01 && rgb[(n + 2) % 3] < 0.01)
        }
        let mut g = Grade::default();
        g.lift.x = 1.;
        assert!(pixel(g, [0; 4])[0] > 80);
        assert_eq!(pixel(g, [255; 4]), [255; 4]);
        g = Grade::default();
        g.gamma.master = 1.;
        assert_eq!(pixel(g, [64; 4]), [128, 128, 128, 64]);
        g = Grade::default();
        g.gain.master = 1.;
        assert_eq!(pixel(g, [0; 4]), [0; 4]);
        assert!(pixel(g, [150; 4])[0] > 225);
        for n in 0..3 {
            let mut g = Grade::default();
            g.wheel(n).x = 0.6;
            let p = pixel(g, [110; 4]);
            assert!(p[0] > p[1]);
            assert_eq!(Grade::parse(g.encode().as_deref()), g)
        }
    }
}

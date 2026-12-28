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
        raw.and_then(|v| serde_json::from_str(v).ok())
            .unwrap_or_default()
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
            _ => &mut self.tint,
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
        if self == Self::default() && !gray {
            return;
        }
        let lut = self.curves();
        let sat = if gray {
            0.
        } else {
            1. + self.saturation.clamp(-1., 1.)
        };
        for p in buf.pixels_mut() {
            let rgb = std::array::from_fn(|i| lut[i][p[i] as usize]);
            let y = luma(rgb);
            for i in 0..3 {
                p[i] = ((y + (rgb[i] - y) * sat) * 255.).round() as u8
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

use super::{dimensions, resolution, ApiProviderConfig};
use std::io::Cursor;

pub(super) fn legacy_fixed_size(name: &str) -> bool {
    name == "dall-e-2" || name == "dall-e-3" || name.starts_with("gpt-image-1")
}

/// Modern OpenAI-compatible image models (gpt-image-2 / 2.5 / 2.6, sunburst /
/// flare, and custom relay model aliases such as `Openai2.6`) accept explicit
/// 16-multiple custom `WxH` dimensions up to 4K. Only known legacy fixed-size
/// models stay on the old 1K enum.
pub(super) fn supports(c: &ApiProviderConfig) -> bool {
    if c.kind != super::OpenAiImage || super::seedream(c) {
        return false;
    }
    !legacy_fixed_size(&super::short_model_name(c))
}

fn pixels(data: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
        .filter(|(w, h)| *w > 0 && *h > 0)
}

fn preset(ratio: &str, res: &str) -> (u32, u32) {
    if resolution(res) == "4K" {
        match ratio {
            "16:9" | "9:16" => dimensions(ratio, res),
            "21:9" => (3808, 1632),
            "4:3" => (3264, 2448),
            "3:2" => (3504, 2336),
            _ => (2880, 2880),
        }
    } else {
        dimensions(ratio, res)
    }
}

fn fit((w, h): (u32, u32), res: &str) -> (u32, u32) {
    let ratio = (w.max(h) as f64 / w.min(h) as f64).min(3.);
    let orient = |(x, y)| if w < h { (y, x) } else { (x, y) };
    for (key, value) in [
        ("1:1", 1.),
        ("4:3", 4. / 3.),
        ("3:2", 1.5),
        ("16:9", 16. / 9.),
        ("21:9", 21. / 9.),
    ] {
        if (ratio - value).abs() < 0.001 {
            return orient(preset(key, res));
        }
    }
    // Work in 16-pixel blocks. Rounding down keeps area within the API ceiling.
    let budget = match resolution(res) {
        "1K" => 4096.,
        "4K" => 32400.,
        _ => 16384.,
    };
    let long = (budget * ratio).sqrt().floor().min(240.) as u32;
    let short = ((long as f64 / ratio).floor() as u32).max(long.div_ceil(3));
    orient((long * 16, short * 16))
}

pub(super) fn requested(refs: &[Vec<u8>], ratio: &str, res: &str) -> (u32, u32) {
    if ratio == "auto" {
        if let Some(size) = refs.first().and_then(|data| pixels(data)) {
            return fit(size, res);
        }
    }
    preset(ratio, res)
}

pub fn size_notice(
    c: &ApiProviderConfig,
    refs: &[Vec<u8>],
    ratio: &str,
    res: &str,
    bytes: &[u8],
) -> Option<String> {
    let wire = super::image_request_size(c, refs, ratio, res)?;
    let (x, y) = pixels(bytes)?;
    if !supports(c) {
        let below = match resolution(res) {
            "4K" => x.max(y) < 2800,
            "2K" => x.max(y) < 2000,
            _ => false,
        };
        return below.then(|| format!("选择 {res}，发送尺寸 {wire}，实际返回 {x} × {y}。"));
    }
    let (w, h) = requested(refs, ratio, res);
    ((x, y) != (w, h)).then(|| format!("请求 {w} × {h}，接口返回 {x} × {y}，已保留实际成图。"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        image::DynamicImage::new_luma8(w, h)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        buf.into_inner()
    }
    #[test]
    fn geometry_limits() {
        for res in ["1K", "2K", "4K"] {
            for i in 1..=4000 {
                for size in [(i, 1000), (1000, i)] {
                    let (w, h) = fit(size, res);
                    assert!(
                        w % 16 == 0
                            && h % 16 == 0
                            && w.max(h) <= 3840
                            && w.max(h) <= 3 * w.min(h)
                            && (655360..=8294400).contains(&(w * h)),
                        "{size:?} {res} {w} {h}"
                    );
                }
            }
        }
    }
    #[test]
    fn generation_and_edit_sizes() {
        let mut c = ApiProviderConfig::new(super::super::OpenAiImage);
        for id in [
            "openai/gpt-image-2.6-sunburst",
            "GPT-IMAGE-2.6-FLARE",
            "gpt-image-2.6",
            "gpt-image-2.5-sunburst",
            "gpt-image-2.5-flare",
            "Openai2.6",
        ] {
            c.model = id.into();
            assert!(super::super::image_qualities(&c).contains(&"max"), "{id}");
            for (ratio, res, refs, size) in [
                ("auto", "2K", vec![], "2048x2048"),
                ("auto", "2K", vec![png(90, 160), png(32, 32)], "1440x2560"),
                ("16:9", "2K", vec![png(90, 160)], "2560x1440"),
                ("auto", "4K", vec![], "2880x2880"),
                ("16:9", "4K", vec![], "3840x2160"),
                ("1:1", "1K", vec![], "1024x1024"),
            ] {
                let (_, body) =
                    super::super::image_body(&c, "p", &refs, ratio, "max", res).unwrap();
                assert_eq!(body["size"], size, "{id} {ratio} {res}");
                assert_eq!(body["quality"], "max", "{id}");
            }
        }
        c.model = "gpt-image-2".into();
        assert_eq!(
            super::super::image_qualities(&c),
            &["low", "medium", "high"]
        );
        let (_, body) = super::super::image_body(&c, "p", &[], "16:9", "max", "2K").unwrap();
        assert_eq!(body["size"], "2560x1440");
        assert_eq!(body["quality"], "high");

        c.model = "Openai2.6".into();
        let result = png(1024, 1024);
        assert!(size_notice(&c, &[], "auto", "2K", &result)
            .unwrap()
            .contains("1024 × 1024"));
        assert!(size_notice(&c, &[], "auto", "1K", &result).is_none());
        c.model = "gpt-image-1".into();
        assert!(size_notice(&c, &[], "auto", "2K", &result)
            .unwrap()
            .contains("发送尺寸 auto"));
        c.model = "dall-e-3".into();
        assert!(size_notice(&c, &[], "1:1", "2K", &result)
            .unwrap()
            .contains("发送尺寸 1024x1024"));
    }
}

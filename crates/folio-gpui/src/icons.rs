use gpui::*;
pub struct Icons;
impl AssetSource for Icons {
    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(vec![])
    }
    fn load(&self, path: &str) -> anyhow::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        let data: &'static [u8] = match path {
            "preview" => include_bytes!("../icons/preview.svg"),
            "compare" => include_bytes!("../icons/compare.svg"),
            "copy-image" => include_bytes!("../icons/copy-image.svg"),
            "link" => include_bytes!("../icons/link.svg"),
            "ai-tag" => include_bytes!("../icons/ai-tag.svg"),
            "folder-add" => include_bytes!("../icons/folder-add.svg"),
            "folder-open" => include_bytes!("../icons/folder-open.svg"),
            "cover" => include_bytes!("../icons/cover.svg"),
            "agent" => include_bytes!("../icons/agent.svg"),
            "refresh" => include_bytes!("../icons/refresh.svg"),
            "send" => include_bytes!("../icons/send.svg"),
            "stop" => include_bytes!("../icons/stop.svg"),
            "cursor" => include_bytes!("../icons/cursor.svg"),
            "group" => include_bytes!("../icons/group.svg"),
            "usage" => include_bytes!("../icons/usage.svg"),
            "lines-all" => include_bytes!("../icons/lines-all.svg"),
            "lines-compact" => include_bytes!("../icons/lines-compact.svg"),
            "lines-hidden" => include_bytes!("../icons/lines-hidden.svg"),
            "expand-output" => include_bytes!("../icons/expand-output.svg"),
            "brand-banana" => include_bytes!("../icons/brand-banana.svg"),
            "brand-gemini" => include_bytes!("../icons/brand-gemini.svg"),
            "brand-seedream" => include_bytes!("../icons/brand-seedream.svg"),
            "brand-comfy" => include_bytes!("../icons/brand-comfy.svg"),
            "brand-flux" => include_bytes!("../icons/brand-flux.svg"),
            "brand-deepseek" => include_bytes!("../icons/brand-deepseek.svg"),
            "brand-kimi" => include_bytes!("../icons/brand-kimi.svg"),
            "brand-glm" => include_bytes!("../icons/brand-glm.svg"),
            "brand-qwen" => include_bytes!("../icons/brand-qwen.svg"),
            "brand-openai" => include_bytes!("../icons/brand-openai.svg"),
            "brand-claude" => include_bytes!("../icons/brand-claude.svg"),
            "nodes" => include_bytes!("../icons/nodes.svg"),
            "collage" => include_bytes!("../icons/collage.svg"),
            "palette" => include_bytes!("../icons/palette.svg"),
            "depth" => include_bytes!("../icons/depth.svg"),
            "crop" => include_bytes!("../icons/crop.svg"),
            "flip" => include_bytes!("../icons/flip.svg"),
            "grayscale" => include_bytes!("../icons/grayscale.svg"),
            "align-left" => include_bytes!("../icons/align-left.svg"),
            "align-center-h" => include_bytes!("../icons/align-center-h.svg"),
            "align-right" => include_bytes!("../icons/align-right.svg"),
            "align-top" => include_bytes!("../icons/align-top.svg"),
            "align-center-v" => include_bytes!("../icons/align-center-v.svg"),
            "align-bottom" => include_bytes!("../icons/align-bottom.svg"),
            "arrange-row" => include_bytes!("../icons/arrange-row.svg"),
            "arrange-col" => include_bytes!("../icons/arrange-col.svg"),
            "nav-back" => include_bytes!("../icons/nav-back.svg"),
            "nav-forward" => include_bytes!("../icons/nav-forward.svg"),
            "flip-v" => include_bytes!("../icons/flip-v.svg"),
            "import" => include_bytes!("../icons/import.svg"),
            "note" => include_bytes!("../icons/note.svg"),
            "focus-item" => include_bytes!("../icons/focus-item.svg"),
            "annotate" => include_bytes!("../icons/annotate.svg"),
            "rotate-right" => include_bytes!("../icons/rotate-right.svg"),
            "actual-size" => include_bytes!("../icons/actual-size.svg"),
            "fit" => include_bytes!("../icons/fit.svg"),
            "reset" => include_bytes!("../icons/reset.svg"),
            "export" => include_bytes!("../icons/export.svg"),
            "arrow" => include_bytes!("../icons/arrow.svg"),
            "rect" => include_bytes!("../icons/rect.svg"),
            "eraser" => include_bytes!("../icons/eraser.svg"),
            "fill" => include_bytes!("../icons/fill.svg"),
            "transparent" => include_bytes!("../icons/transparent.svg"),
            "brush" => include_bytes!("../icons/brush.svg"),
            "copy" => include_bytes!("../icons/copy.svg"),
            "play" => include_bytes!("../icons/play.svg"),
            "pause" => include_bytes!("../icons/pause.svg"),
            "repeat" => include_bytes!("../icons/repeat.svg"),
            "volume" => include_bytes!("../icons/volume.svg"),
            "mute" => include_bytes!("../icons/mute.svg"),
            "grid" => include_bytes!("../icons/grid.svg"),
            "list" => include_bytes!("../icons/list.svg"),
            "filter" => include_bytes!("../icons/filter.svg"),
            "search" => include_bytes!("../icons/search.svg"),
            "settings" => include_bytes!("../icons/settings.svg"),
            "min" => include_bytes!("../icons/min.svg"),
            "max" => include_bytes!("../icons/max.svg"),
            "restore" => include_bytes!("../icons/restore.svg"),
            "close" => include_bytes!("../icons/close.svg"),
            "left" => include_bytes!("../icons/left.svg"),
            "right" => include_bytes!("../icons/right.svg"),
            "down" => include_bytes!("../icons/down.svg"),
            "add" => include_bytes!("../icons/add.svg"),
            "all" => include_bytes!("../icons/all.svg"),
            "loose" => include_bytes!("../icons/loose.svg"),
            "cg" => include_bytes!("../icons/cg.svg"),
            "board" => include_bytes!("../icons/board.svg"),
            "image" => include_bytes!("../icons/image.svg"),
            "video" => include_bytes!("../icons/video.svg"),
            "doc" => include_bytes!("../icons/doc.svg"),
            "model3d" => include_bytes!("../icons/model3d.svg"),
            "project" => include_bytes!("../icons/project.svg"),
            "audio" => include_bytes!("../icons/audio.svg"),
            "folder" => include_bytes!("../icons/folder.svg"),
            "star-fill" => include_bytes!("../icons/star-fill.svg"),
            "star-half" => include_bytes!("../icons/star-half.svg"),
            "star" => include_bytes!("../icons/star.svg"),
            "pin" => include_bytes!("../icons/pin.svg"),
            "delete" => include_bytes!("../icons/delete.svg"),
            "open" => include_bytes!("../icons/open.svg"),
            "locate" => include_bytes!("../icons/locate.svg"),
            "minus" => include_bytes!("../icons/minus.svg"),
            "base" => include_bytes!("../icons/base.svg"),
            "letter" => include_bytes!("../icons/letter.svg"),
            "fold" => include_bytes!("../icons/fold.svg"),
            "film" => include_bytes!("../icons/film.svg"),
            "mountain" => include_bytes!("../icons/mountain.svg"),
            "playBox" => include_bytes!("../icons/playBox.svg"),
            "photos" => include_bytes!("../icons/photos.svg"),
            "book" => include_bytes!("../icons/book.svg"),
            "lamp" => include_bytes!("../icons/lamp.svg"),
            "nib" => include_bytes!("../icons/nib.svg"),
            "layers" => include_bytes!("../icons/layers.svg"),
            "tray" => include_bytes!("../icons/tray.svg"),
            "slides" => include_bytes!("../icons/slides.svg"),
            "person" => include_bytes!("../icons/person.svg"),
            "cube3d" => include_bytes!("../icons/cube3d.svg"),
            "compact" => include_bytes!("../icons/compact.svg"),
            _ => return Ok(None),
        };
        Ok(Some(std::borrow::Cow::Borrowed(data)))
    }
}
pub fn icon(n: &'static str) -> Svg {
    svg()
        .path(n)
        .text_color(rgb(0xc9cbd5))
        .size(px(16.))
        .flex_shrink_0()
}
pub fn logo() -> Div {
    div().relative().size(px(24.)).children(
        [("base", 0x1d1d22), ("letter", 0xf4f4f5), ("fold", 0x38bdf8)]
            .map(|(n, c)| icon(n).absolute().size_full().text_color(rgb(c))),
    )
}
pub const FOLDER_ICON_KEYS: [&str; 14] = [
    "folder", "film", "mountain", "playBox", "photos", "book", "lamp", "nib", "layers", "tray",
    "slides", "person", "cube3d", "audio",
];
pub const FOLDER_COLORS: [&str; 7] = [
    "#f59e0b", "#4ade80", "#60a5fa", "#a78bfa", "#ec4899", "#f87171", "#22d3ee",
];
pub fn folder(key: &str) -> Svg {
    icon(
        FOLDER_ICON_KEYS
            .iter()
            .copied()
            .find(|k| *k == key)
            .unwrap_or("folder"),
    )
}

use folio_core::ai::{ApiProviderConfig as Provider, ProviderKind};
pub fn friendly_model_name(p: &Provider) -> String {
    if p.kind == ProviderKind::ComfyUi {
        return match (p.name.trim(), p.model.trim()) {
            ("" | "ComfyUi" | "ComfyUI" | "ComfyUI (本机)", model) if !model.is_empty() => {
                model.into()
            }
            ("", _) => "ComfyUI".into(),
            (name, _) => name.into(),
        };
    }
    let raw = p.model.trim().rsplit('/').next().unwrap_or_default();
    if raw.is_empty() {
        return p.name.clone();
    }
    let mut parts: Vec<_> = raw.split(['-', '_']).collect();
    while parts.last().is_some_and(|s| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "preview" | "latest" | "t2i"
        ) || ((6..=8).contains(&s.len()) && s.bytes().all(|v| v.is_ascii_digit()))
    }) {
        parts.pop();
    }
    let clean = parts.join("-");
    let lower = clean.to_lowercase();
    let tokens: Vec<_> = lower.split(['-', ' ', '.']).collect();
    let has = |s: &str| tokens.contains(&s);
    let mut nums = tokens
        .iter()
        .filter(|s| s.len() <= 3 && !s.is_empty() && s.bytes().all(|v| v.is_ascii_digit()));
    let major = nums.next().copied().unwrap_or("");
    let minor = nums.next().copied();
    let label = |name: &str, decimal: bool, suffix: &str| {
        let mut result = name.to_string();
        if !major.is_empty() {
            result.push(' ');
            result.push_str(major);
            if let Some(m) = minor.or(decimal.then_some("0")) {
                result.push('.');
                result.push_str(m)
            }
        }
        if !suffix.is_empty() {
            result.push(' ');
            result.push_str(suffix)
        }
        result
    };
    let variant = if has("pro") {
        "Pro"
    } else if has("lite") {
        "Lite"
    } else if has("flash") {
        "Flash"
    } else {
        ""
    };
    if lower.contains("banana") || (has("gemini") && has("image")) {
        return label(
            "Nano Banana",
            has("gemini"),
            if has("gemini") && variant == "Flash" {
                ""
            } else {
                variant
            },
        );
    }
    if lower.contains("seedream") {
        return label("Seedream", true, variant);
    }
    if has("imagen") {
        return label("Imagen", false, "");
    }
    if has("gemini") {
        return label("Gemini", false, variant);
    }
    if has("gpt") && has("image") {
        return label("GPT Image", false, variant);
    }
    if has("dall") {
        return label("DALL·E", false, "");
    }
    if has("gpt") && !major.is_empty() {
        return label(
            "GPT",
            false,
            if has("astra") {
                "Astra"
            } else if has("mini") {
                "Mini"
            } else {
                variant
            },
        );
    }
    if has("flux") {
        return label(
            "FLUX",
            true,
            if has("schnell") {
                "Schnell"
            } else if has("dev") {
                "Dev"
            } else {
                variant
            },
        );
    }
    if has("cogview") {
        return label("CogView", false, "");
    }
    if has("claude") {
        return label(
            "Claude",
            false,
            if has("sonnet") {
                "Sonnet"
            } else if has("opus") {
                "Opus"
            } else if has("haiku") {
                "Haiku"
            } else {
                variant
            },
        );
    }
    if has("deepseek") {
        if has("reasoner") {
            return "DeepSeek R1".into();
        }
        if let Some(s) = lower.strip_prefix("deepseek-") {
            return format!("DeepSeek {}", s.to_uppercase());
        }
    }
    if clean.is_empty() { raw.into() } else { clean }
}
pub fn brand_key(p: &Provider) -> &'static str {
    let text = format!("{} {}", p.model, p.name).to_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|s| text.contains(s));
    if p.kind == ProviderKind::ComfyUi {
        return "brand-comfy";
    }
    if has(&["seedream", "即梦", "jimeng"]) {
        return "brand-seedream";
    }
    if has(&["flux"]) {
        return "brand-flux";
    }
    if has(&["imagen"]) {
        return "brand-gemini";
    }
    if has(&["banana", "gemini-3-pro-image"])
        || p.kind == ProviderKind::GeminiImage
        || has(&["gemini"]) && has(&["image"])
    {
        return "brand-banana";
    }
    if has(&["gemini"]) {
        return "brand-gemini";
    }
    if has(&["claude", "anthropic"]) {
        return "brand-claude";
    }
    if has(&["deepseek"]) {
        return "brand-deepseek";
    }
    if has(&["kimi", "moonshot"]) {
        return "brand-kimi";
    }
    if has(&["glm", "cogview", "智谱"]) {
        return "brand-glm";
    }
    if has(&["qwen", "通义", "百炼"]) {
        return "brand-qwen";
    }
    if p.kind == ProviderKind::CodexCli || has(&["openai", "gpt", "dall", "codex"]) {
        return "brand-openai";
    }
    "nodes"
}
pub fn saved_brand(key: &str) -> Svg {
    let (key, color) = match key {
        "brand-comfy" => ("brand-comfy", 0x84e4a6),
        "brand-seedream" => ("brand-seedream", 0xca9dff),
        "brand-flux" => ("brand-flux", 0xf8f9ff),
        "brand-gemini" => ("brand-gemini", 0x83b6ff),
        "brand-banana" => ("brand-banana", 0xffd75a),
        "brand-claude" => ("brand-claude", 0xff956c),
        "brand-deepseek" => ("brand-deepseek", 0x729aff),
        "brand-kimi" => ("brand-kimi", 0xb4d6ff),
        "brand-glm" => ("brand-glm", 0x88aaff),
        "brand-qwen" => ("brand-qwen", 0xa695ff),
        "brand-openai" => ("brand-openai", 0x9be4cb),
        _ => ("nodes", 0xb3bfce),
    };
    icon(key).text_color(rgb(color))
}
pub fn brand(p: &Provider) -> Svg {
    saved_brand(brand_key(p))
}
pub fn full_model(p: &Provider) -> String {
    if p.model.is_empty() {
        p.name.clone()
    } else {
        format!("{} · {}", p.name, p.model)
    }
}
pub fn model_row(row: Stateful<Div>, p: &Provider) -> Stateful<Div> {
    let tip = full_model(p);
    row.child(brand(p))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(friendly_model_name(p)),
        )
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
}
#[core::prelude::v1::test]
fn brand_versions() {
    for (raw, label, key) in [
        (
            "models/gemini-3-pro-image-preview",
            "Nano Banana 3.0 Pro",
            "brand-banana",
        ),
        (
            "gemini-3.1-flash-image-preview",
            "Nano Banana 3.1",
            "brand-banana",
        ),
        (
            "doubao-seedream-5-5-251128",
            "Seedream 5.5",
            "brand-seedream",
        ),
        (
            "doubao-seedream-5-0-pro",
            "Seedream 5.0 Pro",
            "brand-seedream",
        ),
        ("openai/gpt-image-1.5", "GPT Image 1.5", "brand-openai"),
        ("claude-sonnet-4-6", "Claude 4.6 Sonnet", "brand-claude"),
        ("vendor/Cosmos-7.1-20261231", "Cosmos-7.1", "nodes"),
        ("flux.1-schnell", "FLUX 1.0 Schnell", "brand-flux"),
        ("deepseek-v3", "DeepSeek V3", "brand-deepseek"),
        ("gpt-6.3-astra", "GPT 6.3 Astra", "brand-openai"),
    ] {
        let mut p = Provider::new(ProviderKind::OpenAiChat);
        p.name.clear();
        p.model = raw.into();
        assert_eq!(friendly_model_name(&p), label);
        assert_eq!(brand_key(&p), key);
        assert!(Icons.load(key).unwrap().is_some());
    }
}

#[core::prelude::v1::test]
fn studio_action_icons() {
    for key in [
        "send",
        "stop",
        "cursor",
        "preview",
        "compare",
        "copy-image",
        "link",
        "ai-tag",
        "folder-add",
        "folder-open",
        "cover",
        "agent",
        "refresh",
    ] {
        let bytes = Icons.load(key).unwrap().unwrap();
        let svg = std::str::from_utf8(&bytes).unwrap();
        assert!(svg.contains("fill=\"none\"") && svg.contains("stroke=\"white\""));
    }
}

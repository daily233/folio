use super::{workflow, ApiProviderConfig, ComfyUi, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComfyUpscaleKind {
    ResizeImageMask,
    IntegerScale,
    FloatScale,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ComfyCapabilities {
    pub has_prompt: bool,
    pub ref_slots: usize,
    pub upscale: Option<ComfyUpscaleKind>,
}
impl ComfyCapabilities {
    pub fn is_upscale_only(&self) -> bool {
        self.upscale.is_some() && !self.has_prompt
    }
}
impl ApiProviderConfig {
    pub fn upscale_only(&self) -> Option<ComfyUpscaleKind> {
        if self.kind != ComfyUi {
            return None;
        }
        let caps = comfy_capabilities(&self.workflow_json);
        caps.upscale.filter(|_| caps.is_upscale_only())
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpscaleMode {
    #[default]
    Scale,
    Resolution,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ComfyUpscaleOptions {
    pub mode: UpscaleMode,
    pub scale: f32,
    pub target_long: u32,
    pub src_dims: Option<(u32, u32)>,
}
impl Default for ComfyUpscaleOptions {
    fn default() -> Self {
        Self {
            mode: UpscaleMode::Scale,
            scale: 2.,
            target_long: 3840,
            src_dims: None,
        }
    }
}
impl ComfyUpscaleOptions {
    pub fn effective_scale(self, kind: ComfyUpscaleKind) -> f32 {
        let scale = match (self.mode, self.src_dims) {
            (UpscaleMode::Resolution, Some((w, h))) => {
                self.target_long as f32 / w.max(h).max(1) as f32
            }
            _ => self.scale,
        };
        if kind == ComfyUpscaleKind::IntegerScale {
            scale.round().clamp(2., 4.)
        } else {
            scale
        }
    }
}
pub fn estimate_output_dims(
    src: (u32, u32),
    kind: ComfyUpscaleKind,
    mut opts: ComfyUpscaleOptions,
) -> (u32, u32) {
    opts.src_dims = Some(src);
    let scale = opts.effective_scale(kind);
    let scaled = |n: u32| ((n as f32 * scale).round() as u32).max(1);
    (scaled(src.0), scaled(src.1))
}

fn id(v: &Value) -> Result<String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        _ => Err("网页工作流节点或连线 ID 无效".into()),
    }
}
pub(super) fn api_graph(mut graph: Value) -> Result<Value> {
    let (Some(nodes), Some(links)) = (graph["nodes"].as_array(), graph["links"].as_array()) else {
        if let Some(nodes) = graph.as_object_mut() {
            if nodes.values().any(|n| n["class_type"] == "SaveImage") {
                nodes.retain(|_, n| {
                    !n["class_type"]
                        .as_str()
                        .is_some_and(|class| class.contains("ImageCompare"))
                });
            }
        }
        return Ok(graph);
    };
    let mut wires = HashMap::new();
    for l in links {
        let slot = l[2].as_u64().ok_or("网页工作流输出端口无效")?;
        wires.insert(id(&l[0])?, json!([id(&l[1])?, slot]));
    }
    let mut api = Map::new();
    for n in nodes {
        let class = n["type"].as_str().ok_or("网页工作流缺少节点类型")?;
        if class.contains("ImageCompare") || matches!(class, "Note" | "MarkdownNote") {
            continue;
        }
        let mut inputs = n["widgets_values_named"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        let mut missing = false;
        for port in n["inputs"].as_array().into_iter().flatten() {
            if port["link"].is_null() {
                missing |= !port["widget"].is_null()
                    && !inputs.contains_key(port["name"].as_str().unwrap_or(""));
                continue;
            }
            let name = port["name"].as_str().ok_or("网页工作流输入缺少名称")?;
            let wire = wires
                .get(&id(&port["link"])?)
                .ok_or("网页工作流引用了不存在的连线")?;
            inputs.insert(name.into(), wire.clone());
        }
        if missing
            || (!n["widgets_values_named"].is_object()
                && (n["widgets_values"]
                    .as_array()
                    .is_some_and(|v| !v.is_empty())
                    || matches!(
                        class,
                        "LoadImage" | "ResizeImageMaskNode" | "ImageScaleBy" | "VOSR2Upscale"
                    )))
        {
            return Err(format!("节点 {class} 缺少 widgets_values_named，无法可靠还原参数，请从 ComfyUI 导出 API 格式 JSON"));
        }
        if inputs.is_empty() {
            continue;
        }
        api.insert(id(&n["id"])?, json!({"class_type":class,"inputs":inputs}));
    }
    if api.is_empty() {
        return Err("网页工作流没有可执行节点，请导出 API 格式 JSON".into());
    }
    Ok(Value::Object(api))
}
fn expand(raw: &str, scale: f32, long: u32) -> String {
    let mut text = raw.to_owned();
    for (token, value) in [
        ("{{scale}}", scale.to_string()),
        ("{{longer_size}}", long.to_string()),
    ] {
        if text.contains(token) {
            text = text
                .replace(&format!("\"{token}\""), &value)
                .replace(token, &value);
        }
    }
    text
}
pub fn comfy_capabilities(raw_json: &str) -> ComfyCapabilities {
    use ComfyUpscaleKind::*;
    let mut caps = ComfyCapabilities {
        has_prompt: raw_json.contains("{{prompt}}"),
        ..Default::default()
    };
    if raw_json.contains("{{scale}}") || raw_json.contains("{{longer_size}}") {
        caps.upscale = Some(FloatScale)
    }
    if let Ok(graph) = serde_json::from_str::<Value>(&expand(raw_json, 2., 3840)) {
        let mut visit = |class: &Value| match class.as_str() {
            Some("LoadImage") => caps.ref_slots += 1,
            Some("ResizeImageMaskNode") => caps.upscale = Some(ResizeImageMask),
            Some("VOSR2Upscale") if caps.upscale != Some(ResizeImageMask) => {
                caps.upscale = Some(IntegerScale)
            }
            Some("ImageScaleBy") if caps.upscale.is_none() => caps.upscale = Some(FloatScale),
            _ => (),
        };
        if let Some(nodes) = graph["nodes"].as_array() {
            for node in nodes {
                visit(&node["type"])
            }
        } else if let Some(nodes) = graph.as_object() {
            for node in nodes.values() {
                visit(&node["class_type"])
            }
        }
    }
    caps
}
pub fn reference_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}
pub(super) fn prepare(
    c: &ApiProviderConfig,
    prompt: &str,
    refs: &[Vec<u8>],
    options: Option<ComfyUpscaleOptions>,
) -> Result<Value> {
    let raw = &c.workflow_json;
    let caps = comfy_capabilities(raw);
    let Some(kind) = caps.upscale else {
        return workflow(raw, prompt, &c.model);
    };
    if caps.is_upscale_only() && refs.is_empty() {
        return Err("请添加待放大的原图".into());
    }
    if options.is_none() && !raw.contains("{{scale}}") && !raw.contains("{{longer_size}}") {
        return workflow(raw, prompt, &c.model);
    }
    let mut opts = options.unwrap_or_default();
    opts.src_dims = refs
        .first()
        .and_then(|r| reference_dims(r))
        .or(opts.src_dims);
    if opts.src_dims.is_none()
        && ((opts.mode == UpscaleMode::Resolution
            && (kind != ComfyUpscaleKind::ResizeImageMask || raw.contains("{{scale}}")))
            || (opts.mode == UpscaleMode::Scale && raw.contains("{{longer_size}}")))
    {
        return Err("无法读取参考图尺寸，请重新选择原图".into());
    }
    let scale = opts.effective_scale(kind);
    let long = match (opts.mode, opts.src_dims) {
        (UpscaleMode::Scale, Some(src)) => {
            let (w, h) = estimate_output_dims(src, kind, opts);
            w.max(h)
        }
        _ => opts.target_long,
    };
    let mut graph = workflow(&expand(raw, scale, long), prompt, &c.model)?;
    if options.is_some() {
        for node in graph.as_object_mut().ok_or("需要节点工作流")?.values_mut() {
            if matches!(
                node["class_type"].as_str(),
                Some("ResizeImageMaskNode" | "VOSR2Upscale" | "ImageScaleBy")
            ) && !node["inputs"].is_object()
            {
                return Err("放大节点缺少有效的 inputs 参数".into());
            }
            match node["class_type"].as_str() {
                Some("ResizeImageMaskNode") => {
                    let inputs = node["inputs"]
                        .as_object_mut()
                        .ok_or("放大节点缺少 inputs")?;
                    inputs.retain(|k, _| !k.starts_with("resize_type."));
                    let (mode, key, value) = match opts.mode {
                        UpscaleMode::Scale => (
                            "scale by multiplier",
                            "resize_type.multiplier",
                            json!(scale),
                        ),
                        UpscaleMode::Resolution => (
                            "scale longer dimension",
                            "resize_type.longer_size",
                            json!(long),
                        ),
                    };
                    inputs.insert("resize_type".into(), json!(mode));
                    inputs.insert(key.into(), value);
                }
                Some("VOSR2Upscale") => {
                    node["inputs"]["upscale"] =
                        json!(opts.effective_scale(ComfyUpscaleKind::IntegerScale) as u32)
                }
                Some("ImageScaleBy") => node["inputs"]["scale_by"] = json!(scale),
                _ => (),
            }
        }
    }
    Ok(graph)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ComfyUpscaleKind::*;
    fn provider(graph: Value) -> ApiProviderConfig {
        let mut c = ApiProviderConfig::new(ComfyUi);
        c.workflow_json = graph.to_string();
        c
    }
    #[test]
    fn web_graph_links_and_comparison() {
        for (class, kind, widgets) in [
            (
                "ResizeImageMaskNode",
                ResizeImageMask,
                json!({"resize_type":"scale by multiplier","resize_type.multiplier":2}),
            ),
            ("VOSR2Upscale", IntegerScale, json!({"upscale":3})),
        ] {
            let c = provider(json!({"nodes":[
                {"id":1,"type":"LoadImage","inputs":[],"widgets_values_named":{"image":"src.png"}},
                {"id":2,"type":class,"inputs":[{"name":"image","link":7}],"widgets_values_named":widgets},
                {"id":3,"type":"ImageCompare","inputs":[{"name":"before","link":7}],"widgets_values":[1]},
                {"id":4,"type":"SaveImage","inputs":[{"name":"images","link":9}],"widgets_values_named":{"filename_prefix":"result"}}
            ],"links":[[7,1,0,2,0,"IMAGE"],[9,2,1,4,0,"IMAGE"]]}));
            let caps = comfy_capabilities(&c.workflow_json);
            assert!(caps.is_upscale_only());
            assert_eq!(caps.upscale, Some(kind));
            assert_eq!(caps.ref_slots, 1);
            let graph = workflow(&c.workflow_json, "", "").unwrap();
            assert_eq!(graph.as_object().unwrap().len(), 3);
            assert!(graph.get("3").is_none());
            assert_eq!(graph["2"]["class_type"], class);
            assert_eq!(graph["2"]["inputs"]["image"], json!(["1", 0]));
            assert_eq!(graph["4"]["inputs"]["images"], json!(["2", 1]));
            assert_eq!(graph["1"]["inputs"]["image"], "src.png");
        }
        let err = api_graph(
            json!({"nodes":[{"type":"LoadImage","id":1,"widgets_values":["a"]}],"links":[]}),
        )
        .unwrap_err();
        assert!(err.contains("widgets_values_named"));
    }
    #[test]
    fn scale_templates_and_prompt() {
        let ordinary = comfy_capabilities(
            r#"{"1":{"class_type":"CLIPTextEncode","inputs":{"text":"{{prompt}}"}}}"#,
        );
        assert!(ordinary.has_prompt && !ordinary.is_upscale_only());
        assert_eq!(ordinary.upscale, None);
        let mut c = provider(json!({"1":{"class_type":"ImageScaleBy","inputs":{"scale_by":3}}}));
        assert_eq!(c.upscale_only(), Some(FloatScale));
        let opts = ComfyUpscaleOptions {
            mode: UpscaleMode::Resolution,
            src_dims: Some((960, 1536)),
            ..Default::default()
        };
        assert!(prepare(&c, "", &[], Some(opts)).is_err());
        let refs = [vec![]];
        let g = prepare(&c, "", &refs, Some(opts)).unwrap();
        assert_eq!(g["1"]["inputs"]["scale_by"], json!(2.5));
        c.workflow_json = r#"{"1":{"inputs":{"s":{{scale}},"l":"{{longer_size}}"}}}"#.into();
        assert_eq!(c.upscale_only(), Some(FloatScale));
        let g = prepare(&c, "", &refs, Some(opts)).unwrap();
        assert_eq!(g["1"]["inputs"], json!({"s":2.5,"l":3840}));
        assert_eq!(
            estimate_output_dims((960, 1536), FloatScale, opts),
            (2400, 3840)
        );
    }
    #[test]
    fn resize_branches_and_integer_limits() {
        let mut opts = ComfyUpscaleOptions {
            scale: 1.5,
            src_dims: Some((1024, 512)),
            ..Default::default()
        };
        let refs = [vec![]];
        let resize = provider(json!({"1":{"class_type":"ResizeImageMaskNode","inputs":{
            "resize_type.width":32,"resize_type.height":12,"resize_type.shorter_size":40,
            "resize_type.longer_size":300,"resize_type.multiplier":4,"image":["2",0]}}}));
        let integer = provider(json!({"1":{"class_type":"VOSR2Upscale","inputs":{"upscale":3}}}));
        let inputs = |c: &ApiProviderConfig, o| {
            prepare(c, "", &refs, Some(o)).unwrap()["1"]["inputs"].clone()
        };
        assert_eq!(
            inputs(&resize, opts),
            json!({"resize_type":"scale by multiplier","resize_type.multiplier":1.5,"image":["2",0]})
        );
        assert_eq!(
            estimate_output_dims((1024, 512), ResizeImageMask, opts),
            (1536, 768)
        );
        assert_eq!(inputs(&integer, opts)["upscale"], 2);
        opts.scale = 3.;
        assert_eq!(inputs(&integer, opts)["upscale"], 3);
        opts.mode = UpscaleMode::Resolution;
        assert_eq!(
            inputs(&resize, opts),
            json!({"resize_type":"scale longer dimension","resize_type.longer_size":3840,"image":["2",0]})
        );
        assert_eq!(
            estimate_output_dims((1024, 512), ResizeImageMask, opts),
            (3840, 1920)
        );
        assert_eq!(inputs(&integer, opts)["upscale"], 4);
        assert_eq!(
            estimate_output_dims((1024, 512), IntegerScale, opts),
            (4096, 2048)
        );
        assert_eq!(
            estimate_output_dims((4000, 2000), IntegerScale, opts),
            (8000, 4000)
        );
        assert_eq!(
            estimate_output_dims((200, 400), IntegerScale, opts),
            (800, 1600)
        );
    }
    #[test]
    fn old_board_defaults() {
        use crate::models::{BoardNode, ImageDefaults};
        let node: BoardNode = serde_json::from_str(r#"{"id":"legacy"}"#).unwrap();
        let defaults: ImageDefaults = serde_json::from_str("{}").unwrap();
        assert_eq!(node.upscale, ComfyUpscaleOptions::default());
        assert_eq!(defaults.upscale, node.upscale);
        assert!(node.upscale_model.is_none());
    }
}

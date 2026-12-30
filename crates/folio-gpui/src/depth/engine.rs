use super::*;
use anyhow::{Context, Result, ensure};
use half::f16;
use ort::{session::Session, tensor::TensorElementType};
use rayon::prelude::*;
use ring::digest::{Context as Hash, SHA256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

impl DepthModel {
    fn pin(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::SmallFp16 => (
                "small",
                "4472b7362082ad9968fee890ca0f1e5aca36b93d",
                "2df6223f206b5164e21f664ace61dabeb9bb6a49b8b5a3e00510b4807d0f5b04",
            ),
            Self::Large => (
                "large",
                "0306443f3d6bd5eab8723897d5201f2c8aac95de",
                "a93aa89b5e92e30e0afbe0f7c3ec692b35cfca791ae9004a190fb0ca2010e905",
            ),
        }
    }
    pub(super) fn hash(self) -> &'static str {
        self.pin().2
    }
}
pub(super) fn root() -> Result<PathBuf> {
    let cache = folio_core::thumbnails::cache_directory()
        .map(|d| {
            if d.ends_with("thumbnails") {
                d.parent().unwrap().to_owned()
            } else {
                d
            }
        })
        .or_else(|| dirs::config_dir().map(|d| d.join("com.daily233.folio/cache")))
        .context("缓存目录不可用")?
        .join("depth");
    fs::create_dir_all(&cache)?;
    Ok(cache)
}
fn verify(path: &Path, expected: &str) -> Result<()> {
    let mut f = fs::File::open(path)?;
    let mut buf = [0; 65536];
    let mut hash = Hash::new(&SHA256);
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    let hex: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    ensure!(hex == expected, "SHA-256 校验失败");
    Ok(())
}
fn install(mut input: impl Read, path: &Path, hash: &str, size: u64) -> Result<()> {
    let mut file = tempfile::Builder::new()
        .suffix(".part")
        .tempfile_in(path.parent().unwrap())?;
    let mut buf = [0; 65536];
    let mut done = 0;
    loop {
        jobs::check()?;
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        done += n as u64;
        jobs::progress(
            format!(
                "{} · {} MB",
                path.file_name().unwrap().to_string_lossy(),
                done / 1000000
            ),
            done as f32 / size.max(1) as f32,
        );
    }
    file.flush()?;
    verify(file.path(), hash)?;
    jobs::check()?;
    file.persist(path)?;
    Ok(())
}
fn fetch(url: &str, path: &Path, hash: &str) -> Result<()> {
    let response = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(900))
        .build()?
        .get(url)
        .send()?
        .error_for_status()?;
    let size = response.content_length().unwrap_or(0);
    install(response, path, hash, size)
}
pub(super) fn model(m: DepthModel) -> Result<PathBuf> {
    let (name, rev, _) = m.pin();
    Ok(root()?.join(format!("{name}-{rev}.onnx")))
}
pub(super) fn verified_model(m: DepthModel) -> bool {
    model(m).and_then(|path| verify(&path, m.hash())).is_ok()
}
pub(crate) fn inspect_cache(m: DepthModel) {
    std::thread::spawn(move || {
        if model(m).is_ok_and(|p| p.is_file()) {
            if let Err(e) = with_session(m, |_| Ok(())) {
                jobs::preview_result(m, format!("{e:#}"));
            }
        }
    });
}
pub(super) fn setup(m: DepthModel, local: Option<PathBuf>) -> Result<()> {
    let (name, rev, hash) = m.pin();
    let path = model(m)?;
    if let Some(source) = &local {
        let f = fs::File::open(source)?;
        let size = f.metadata()?.len();
        install(f, &path, hash, size)?;
    } else if verify(&path, hash).is_err() {
        let file = if m == DepthModel::SmallFp16 {
            "model_fp16.onnx"
        } else {
            "model.onnx"
        };
        let get = |host: &str| {
            fetch(
                &format!(
                    "https://{host}/onnx-community/depth-anything-v2-{name}/resolve/{rev}/onnx/{file}"
                ),
                &path,
                hash,
            )
        };
        get("huggingface.co").or_else(|_| {
            jobs::check()?;
            get("hf-mirror.com")
        })?;
    }
    #[cfg(windows)]
    runtime(true, local.as_deref().and_then(Path::parent))?;
    with_session(m, |_| Ok(()))
}
#[cfg(windows)]
fn runtime(download: bool, offline: Option<&Path>) -> Result<PathBuf> {
    let exe = std::env::current_exe()?.with_file_name("onnxruntime.dll");
    if exe.is_file() {
        return Ok(exe);
    }
    let dir = root()?.join("runtime/1.22.0");
    fs::create_dir_all(&dir)?;
    for (name, v, sha, files) in [
        (
            "microsoft.ml.onnxruntime.directml",
            "1.22.0",
            "29f9872d786236b79aa83f94482f3a17c14297e4833768d6d0ed4883ee732e60",
            &[
                (
                    "runtimes/win-x64/native/onnxruntime.dll",
                    "95366724919f4e95ecc60010912ed538ad9804b6683fbd0aad389749102834b9",
                ),
                (
                    "runtimes/win-x64/native/onnxruntime_providers_shared.dll",
                    "dea79756b1ef0deb317115aa5da45eca8946eafcf1be2dbd9fa3b309551faae5",
                ),
            ][..],
        ),
        (
            "microsoft.ai.directml",
            "1.15.4",
            "4e7cb7ddce8cf837a7a75dc029209b520ca0101470fcdf275c1f49736a3615b9",
            &[(
                "bin/x64-win/DirectML.dll",
                "9c9e6d822561c6c41b90e6994b3e8857cf1d66dbfb1e0c4c799c7c89b4e92da1",
            )][..],
        ),
    ] {
        let target = |file: &str| dir.join(Path::new(file).file_name().unwrap());
        if files.iter().all(|(f, h)| verify(&target(f), h).is_ok()) {
            continue;
        }
        ensure!(download, "请下载运行时");
        if let Some(source) = offline {
            for &(entry, hash) in files {
                let dest = target(entry);
                if verify(&dest, hash).is_ok() {
                    continue;
                }
                let input = fs::File::open(source.join(dest.file_name().unwrap()))
                    .context("离线导入需在模型旁放置已验证的运行时 DLL，或点击下载模型")?;
                let len = input.metadata()?.len();
                install(input, &dest, hash, len)?;
            }
            continue;
        }
        let tmp = tempfile::tempdir_in(&dir)?;
        let package = tmp.path().join(format!("{name}.nupkg"));
        fetch(
            &format!("https://api.nuget.org/v3-flatcontainer/{name}/{v}/{name}.{v}.nupkg"),
            &package,
            sha,
        )?;
        let mut zip = zip::ZipArchive::new(fs::File::open(package)?)?;
        for &(file, hash) in files {
            let input = zip.by_name(file)?;
            let size = input.size();
            install(input, &target(file), hash, size)?;
        }
    }
    Ok(dir.join("onnxruntime.dll"))
}
fn fallback<T>(
    gpu: impl FnOnce() -> Result<T>,
    cpu: impl FnOnce() -> Result<T>,
) -> Result<(T, Option<String>)> {
    // ort can panic when a dynamically loaded provider lacks a required symbol.
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(gpu)) {
        Ok(Ok(s)) => Ok((s, None)),
        Ok(Err(e)) => Ok((cpu()?, Some(format!("{e:#}")))),
        Err(_) => Ok((
            cpu()?,
            Some("运行时初始化异常，请检查驱动和 DirectML.dll".into()),
        )),
    }
}
fn open(m: DepthModel, cpu: bool) -> Result<Session> {
    let path = model(m)?;
    verify(&path, m.hash()).context("请下载或导入模型")?;
    #[cfg(windows)]
    let lib = runtime(false, None)?;
    #[cfg(not(windows))]
    let lib = std::env::var_os("ORT_DYLIB_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("libonnxruntime.so"));
    #[cfg(windows)]
    let dml = {
        // Retain the provider for the lifetime of ort's process-global library.
        // Resolve only from the verified cache or the application directory.
        static DML: std::sync::OnceLock<libloading::Library> = std::sync::OnceLock::new();
        if DML.get().is_none() {
            if let Ok(library) =
                unsafe { libloading::Library::new(lib.with_file_name("DirectML.dll")) }
            {
                let _ = DML.set(library);
            }
        }
        DML.get()
    };
    ort::init_from(lib.to_string_lossy()).commit()?;
    let (session, reason) = fallback(
        || {
            #[cfg(windows)]
            {
                ensure!(!cpu, "GPU 推理失败");
                ensure!(dml.is_some(), "无法加载 DirectML.dll");
                let ep = ort::execution_providers::DirectMLExecutionProvider::default()
                    .build()
                    .error_on_failure();
                return Ok(Session::builder()?
                    .with_parallel_execution(false)?
                    .with_memory_pattern(false)?
                    .with_execution_providers([ep])?
                    .commit_from_file(&path)?);
            }
            #[cfg(not(windows))]
            anyhow::bail!("DirectML 仅支持 Windows")
        },
        || {
            let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
            Ok(Session::builder()?
                .with_intra_threads(threads)?
                .commit_from_file(&path)?)
        },
    )?;
    jobs::backend(
        m,
        if reason.is_some() {
            "CPU"
        } else {
            "DirectML GPU"
        },
    );
    if !cpu && let Some(reason) = reason {
        jobs::report_fallback(m, &reason);
    }
    Ok(session)
}
fn with_session<T>(m: DepthModel, f: impl Fn(&mut Session) -> Result<T>) -> Result<T> {
    static SESSION: Mutex<Option<(DepthModel, Session)>> = Mutex::new(None);
    let mut guard = SESSION.lock().unwrap_or_else(|e| e.into_inner());
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if guard.as_ref().is_none_or(|v| v.0 != m) {
            *guard = None;
            *guard = Some((m, open(m, false)?));
        }
        let run = |s: &mut Session| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(s)))
                .unwrap_or_else(|_| Err(anyhow::anyhow!("推理失败")))
        };
        let result = run(&mut guard.as_mut().unwrap().1);
        if result.is_err() && jobs::provider(m) == "DirectML GPU" {
            *guard = None;
            let reason = format!("推理失败，{:#}", result.as_ref().err().unwrap());
            *guard = Some((m, open(m, true)?));
            jobs::report_fallback(m, &reason);
            return run(&mut guard.as_mut().unwrap().1);
        }
        result
    }))
    .unwrap_or_else(|_| {
        *guard = None;
        Err(anyhow::anyhow!(
            "ONNX Runtime 1.22 加载失败，请检查运行时或 ORT_DYLIB_PATH"
        ))
    })
}
pub(super) trait Estimator {
    fn persistent(&self) -> bool {
        false
    }
    fn infer(&self, src: &RgbaImage) -> Result<DepthField>;
    fn video(&self, src: &RgbaImage) -> Result<DepthField> {
        self.infer(src)
    }
    fn playback(&self, src: &RgbaImage) -> Result<DepthField> {
        self.infer(src)
    }
}
pub(super) struct Onnx(pub DepthParams);
impl Estimator for Onnx {
    fn persistent(&self) -> bool {
        true
    }
    fn infer(&self, src: &RgbaImage) -> Result<DepthField> {
        fusion::estimate(src, self.0.quality, |rgb| self.pass(rgb))
    }
    fn playback(&self, src: &RgbaImage) -> Result<DepthField> {
        fusion::playback(src, |rgb| self.pass(rgb))
    }
    fn video(&self, src: &RgbaImage) -> Result<DepthField> {
        fusion::video(src, self.0.quality, |rgb| self.pass(rgb))
    }
}
impl Onnx {
    fn pass(&self, rgb: &RgbaImage) -> Result<DepthField> {
        let (w, h) = (rgb.width() as usize, rgb.height() as usize);
        let mut data = vec![0.; 3 * w * h];
        let plane = w * h;
        data.par_chunks_mut(plane)
            .enumerate()
            .for_each(|(c, channel)| {
                let mean = [0.485, 0.456, 0.406][c];
                let std = [0.229, 0.224, 0.225][c];
                for (x, p) in channel.iter_mut().zip(rgb.as_raw().chunks_exact(4)) {
                    *x = (p[c] as f32 / 255. - mean) / std;
                }
            });
        with_session(self.0.model, |session| {
            let shape = [1, 3, h, w];
            let half;
            let result = match session
                .inputs
                .first()
                .context("模型缺少输入")?
                .input_type
                .tensor_type()
            {
                Some(TensorElementType::Float16) => {
                    half = data
                        .par_iter()
                        .map(|&x| f16::from_f32(x))
                        .collect::<Vec<_>>();
                    let input = ort::value::TensorRef::from_array_view((shape, half.as_slice()))?;
                    session.run(ort::inputs![input])?
                }
                Some(TensorElementType::Float32) => {
                    let input = ort::value::TensorRef::from_array_view((shape, data.as_slice()))?;
                    session.run(ort::inputs![input])?
                }
                _ => anyhow::bail!("不支持的深度输入类型"),
            };
            ensure!(result.len() > 0, "模型缺少输出");
            let converted;
            let (shape, d) = match result[0].dtype().tensor_type() {
                Some(TensorElementType::Float16) => {
                    let (shape, raw) = result[0].try_extract_tensor::<f16>()?;
                    converted = raw.par_iter().map(|x| x.to_f32()).collect::<Vec<_>>();
                    (shape, converted.as_slice())
                }
                Some(TensorElementType::Float32) => result[0].try_extract_tensor::<f32>()?,
                _ => anyhow::bail!("不支持的深度输出类型"),
            };
            ensure!(shape.len() >= 2);
            let (w, h) = (shape[shape.len() - 1] as u32, shape[shape.len() - 2] as u32);
            ensure!(
                w > 0
                    && h > 0
                    && d.len() == w as usize * h as usize
                    && d.iter().all(|x| x.is_finite())
            );
            let min = d.iter().copied().fold(f32::INFINITY, f32::min);
            let max = d.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            Ok(DepthField {
                width: w,
                height: h,
                values: d
                    .par_iter()
                    .map(|v| unit((v - min) / (max - min).max(1e-8)))
                    .collect(),
            })
        })
    }
}
#[test]
fn integrity_and_cpu() {
    let f = tempfile::NamedTempFile::new().unwrap();
    let sha = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    verify(f.path(), sha).unwrap();
    fs::write(f.path(), b"x").unwrap();
    assert!(verify(f.path(), sha).is_err());
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("model");
    install(&b""[..], &dest, sha, 0).unwrap();
    assert!(install(&b"invalid"[..], &dest, sha, 7).is_err());
    verify(&dest, sha).unwrap();
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    assert_eq!(
        fallback(|| anyhow::bail!("no GPU"), || Ok(7)).unwrap(),
        (7, Some("no GPU".into()))
    );
}

#[test]
fn verified_registry_and_legacy_settings() {
    let legacy: DepthParams = serde_json::from_str(r#"{"enabled":true,"gamma":1.7}"#).unwrap();
    assert!(legacy.enabled);
    assert_eq!(legacy.gamma, 1.7);
    assert_eq!(legacy.model, DepthModel::Large);
    assert_eq!(legacy.quality, DepthQuality::Fine1080);
    assert!(serde_json::from_str::<DepthModel>(r#""Small""#).is_err());
    let invalid = tempfile::NamedTempFile::new().unwrap();
    for (m, name, sha) in [
        (
            DepthModel::SmallFp16,
            "small",
            "2df6223f206b5164e21f664ace61dabeb9bb6a49b8b5a3e00510b4807d0f5b04",
        ),
        (
            DepthModel::Large,
            "large",
            "a93aa89b5e92e30e0afbe0f7c3ec692b35cfca791ae9004a190fb0ca2010e905",
        ),
    ] {
        let (repo, rev, hash) = m.pin();
        assert_eq!(repo, name);
        assert_eq!(rev.len(), 40);
        assert_eq!(hash, sha);
        assert!(verify(invalid.path(), hash).is_err());
        let p = DepthParams {
            model: m,
            quality: DepthQuality::Hd1k,
            ..legacy
        };
        assert_eq!(DepthParams::parse(p.encode().as_deref()), p);
    }
}

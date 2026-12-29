//! Optional Windows decoder bundle. Never download without an explicit click.
use super::{find_ffmpeg, find_ffprobe};
use crate::{Studio, bar, button, stack};
use anyhow::{Context as _, Result, ensure};
use gpui::{Context, Div, div, prelude::*, px, relative, rgb};
use ring::digest::{Context as Hash, SHA256};
use std::{
    fs,
    io::{Read, Seek, Write},
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

const URL: &str =
    "https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip";
const SHA: &str = "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd";
const BIN: &str = "ffmpeg-9.1-essentials_build/bin";
#[derive(Clone)]
enum State {
    Unknown,
    Checking,
    Missing,
    Downloading(f32),
    Failed(String),
    Ready,
}
static STATE: Mutex<State> = Mutex::new(State::Unknown);
static GENERATION: AtomicUsize = AtomicUsize::new(0);
pub(crate) fn generation() -> usize {
    GENERATION.load(Relaxed)
}
pub(crate) fn cache_changed() {
    let mut state = STATE.lock().unwrap();
    if !matches!(*state, State::Downloading(_)) {
        *state = State::Unknown;
    }
}
static DIRTY: AtomicBool = AtomicBool::new(false);
fn set(state: State) {
    *STATE.lock().unwrap() = state;
    DIRTY.store(true, Relaxed);
}
pub(crate) fn changed() -> bool {
    DIRTY.swap(false, Relaxed)
}
pub(crate) fn missing() {
    let mut state = STATE.lock().unwrap();
    if matches!(*state, State::Ready | State::Unknown) {
        *state = State::Missing;
        DIRTY.store(true, Relaxed);
    }
}

fn install(
    mut input: impl Read,
    dir: &Path,
    expected: &str,
    len: u64,
    progress: impl Fn(f32),
) -> Result<()> {
    fs::create_dir_all(dir)?;
    let mut part = tempfile::Builder::new().suffix(".part").tempfile_in(dir)?;
    let mut hash = Hash::new(&SHA256);
    let mut buf = [0; 65536];
    let mut total = 0;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        ensure!(total <= 256 << 20, "解码器下载超出上限");
        hash.update(&buf[..n]);
        part.write_all(&buf[..n])?;
        progress((total as f32 / len.max(1) as f32).min(1.) * 0.9);
    }
    let digest: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    ensure!(digest == expected, "FFmpeg SHA-256 校验失败");
    part.rewind()?;
    let mut archive = zip::ZipArchive::new(part)?;
    let mut staged = Vec::new();
    // Extract only the two pinned members, never use archive paths as destinations.
    for name in ["ffprobe.exe", "ffmpeg.exe"] {
        let mut entry = archive.by_name(&format!("{BIN}/{name}"))?;
        let mut file = tempfile::Builder::new().suffix(".part").tempfile_in(dir)?;
        let size = std::io::copy(&mut entry, &mut file)?;
        ensure!(size > 0 && size == entry.size(), "解码器文件不完整");
        file.as_file().sync_all()?;
        staged.push((name, file));
        progress(0.9 + staged.len() as f32 * 0.05);
    }
    for (name, file) in staged {
        file.persist(dir.join(name))?;
    }
    Ok(())
}

fn download() -> Result<()> {
    let dir = folio_core::video_tools::managed_dir().context("缓存目录不可用")?;
    let response = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(900))
        .user_agent(concat!("Folio-GPUI/", env!("CARGO_PKG_VERSION")))
        .build()?
        .get(URL)
        .send()?
        .error_for_status()?;
    let len = response.content_length().unwrap_or(119_000_000);
    install(response, &dir, SHA, len, |n| set(State::Downloading(n)))?;
    ensure!(
        find_ffmpeg().is_some() && find_ffprobe().is_some(),
        "缓存目录已更改，请重试"
    );
    Ok(())
}
fn start(s: &mut Studio) {
    if matches!(*STATE.lock().unwrap(), State::Downloading(_)) {
        return;
    }
    set(State::Downloading(0.));
    s.background(
        || Ok(download()),
        |s, result, _| match result {
            Err(e) => set(State::Failed(format!("下载失败 · {e}"))),
            Ok(()) => {
                set(State::Ready);
                crate::depth::decoder_installed();
                if s.player.tracks.iter().any(|t| t.ended && !t.fresh) || s.player.audio_failed {
                    s.player.seek(s.player.position);
                    s.player.playing = true;
                }
                if let Some(movie) = &mut s.board.movie
                    && movie.track.current.is_none()
                {
                    movie.track = super::Track::new(movie.track.a.clone(), movie.offset);
                }
                // Change video cache keys without walking the whole library on the UI thread.
                GENERATION.fetch_add(1, Relaxed);
                s.toast = Some(("FFmpeg 已安装", Instant::now()));
            }
        },
    );
}

pub(crate) fn control(id: usize, cx: &Context<Studio>) -> Div {
    let mut row = stack().gap_1().flex_shrink_0().text_xs();
    if !cfg!(windows) {
        return row;
    }
    let state = STATE.lock().unwrap().clone();
    match state {
        State::Unknown => {
            set(State::Checking);
            std::thread::spawn(|| {
                set(if find_ffmpeg().is_some() && find_ffprobe().is_some() {
                    State::Ready
                } else {
                    State::Missing
                })
            });
        }
        State::Checking => {}
        State::Ready => {
            if id == 0 {
                row = row.child("FFmpeg 与 FFprobe 已就绪");
            }
        }
        State::Downloading(f) => {
            row = row
                .w(px(240.))
                .child(format!("正在安装 FFmpeg · {:.0}%", f * 100.))
                .child(
                    div()
                        .h(px(4.))
                        .w_full()
                        .rounded_full()
                        .bg(rgb(0x393945))
                        .child(div().h_full().w(relative(f.min(1.))).bg(rgb(0x7dd3fc))),
                );
        }
        State::Failed(_) | State::Missing => {
            if let State::Failed(msg) = state {
                row = row.child(div().text_color(rgb(0xfca5a5)).child(msg));
            }
            row = row.child(
                bar().child(
                    button(
                        ("ffmpeg-download", id),
                        "下载内置解码器 (FFmpeg)",
                        cx,
                        |s, _, _| start(s),
                    )
                    .bg(rgb(0x264b6b)),
                ),
            );
        }
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verified_pair_only() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for name in ["ffmpeg.exe", "ffprobe.exe", "ffplay.exe"] {
            writer.start_file(
                format!("{BIN}/{name}"),
                zip::write::SimpleFileOptions::default(),
            )?;
            writer.write_all(name.as_bytes())?;
        }
        let bytes = writer.finish()?.into_inner();
        let digest: String = ring::digest::digest(&SHA256, &bytes)
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(install(&bytes[..], dir.path(), SHA, 1, |_| {}).is_err());
        assert_eq!(dir.path().read_dir()?.count(), 0);
        install(&bytes[..], dir.path(), &digest, 1, |_| {})?;
        assert_eq!(dir.path().read_dir()?.count(), 2);
        for name in ["ffmpeg.exe", "ffprobe.exe"] {
            assert_eq!(fs::read(dir.path().join(name))?, name.as_bytes());
        }
        if let Some(path) = std::env::var_os("FOLIO_TEST_FFMPEG_ZIP") {
            install(fs::File::open(path)?, dir.path(), SHA, 1, |_| {})?;
            for name in ["ffmpeg.exe", "ffprobe.exe"] {
                let mut header = [0; 2];
                fs::File::open(dir.path().join(name))?.read_exact(&mut header)?;
                assert_eq!(&header, b"MZ");
            }
        }
        Ok(())
    }
}

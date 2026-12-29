use super::*;
use std::io::Write;
use tempfile::TempPath;

pub(super) struct Preview {
    key: String,
    generation: uuid::Uuid,
    pub cover: String,
    task: Option<tokio::task::AbortHandle>,
    file: Option<(Arc<Asset>, TempPath)>,
    error: Option<String>,
}
impl Drop for Preview {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}
fn cache_video(
    dir: &std::path::Path,
    bytes: Vec<u8>,
    ext: &str,
    title: String,
) -> anyhow::Result<(Arc<Asset>, TempPath)> {
    anyhow::ensure!(
        bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
            || matches!(
                bytes.get(4..8),
                Some(b"ftyp" | b"moov" | b"mdat" | b"wide" | b"free")
            ),
        "站点未返回可播放的视频"
    );

    std::fs::create_dir_all(&dir)?;
    let mut tmp = tempfile::Builder::new()
        .suffix(&format!(".{ext}"))
        .tempfile_in(dir)?;
    tmp.write_all(&bytes)?;
    let path = tmp.into_temp_path();
    let mut asset = media::local_asset(&path, title)?;
    if asset.duration_sec.is_none() {
        asset.duration_sec = audio::duration(&asset.abs_path);
    }
    Ok((Arc::new(asset), path))
}
async fn load(
    item: Item,
    done: Sender<Completion>,
    generation: uuid::Uuid,
) -> Result<(Arc<Asset>, TempPath), String> {
    let page = &item.clip.page_url;
    let url = if item.clip.source_site == "bilibili" {
        discover::bili_video(page, move |url| {
            let _ = done.send(Box::new(move |s, _| {
                if let Some(p) =
                    s.cg.playback
                        .as_mut()
                        .filter(|p| p.generation == generation)
                {
                    p.cover = url;
                }
            }));
        })
        .await?
    } else {
        item.video_url.ok_or("站点未提供视频直链")?
    };
    let ext = discover::video_extension(&url).unwrap_or("mp4");
    let bytes = folio_core::clip::video_bytes(&url, page).await?;
    let dir = media::cache_child("explore-preview").ok_or("缓存目录不可用")?;
    tokio::task::spawn_blocking(move || cache_video(&dir, bytes, ext, item.clip.title))
        .await
        .map_err(|_| "视频加载失败")?
        .map_err(|e| e.to_string())
}
impl Studio {
    pub(crate) fn close_explore_preview(&mut self, cx: &mut App) {
        if self.cg.playback.is_some() {
            self.player.clear(cx);
            self.cg.playback = None;
        }
    }
    pub(crate) fn sync_explore_player(&mut self, cx: &mut Context<Self>) {
        let video = self
            .cg
            .detail
            .filter(|_| self.cg.open)
            .and_then(|i| self.cg.items.get(i))
            .filter(|v| v.is_video);
        if self
            .cg
            .playback
            .as_ref()
            .is_some_and(|p| video.is_none_or(|i| i.clip.page_url != p.key))
        {
            self.player.clear(cx);
            self.cg.playback = None;
        }
        if let Some(p) = &mut self.cg.playback
            && p.file
                .as_ref()
                .is_some_and(|(a, _)| self.player.decode_failed(&a.id))
        {
            self.player.clear(cx);
            p.file = None;
            p.error = Some("视频解码失败，请在浏览器播放".into());
        }
        if let Some(item) = video
            && self.cg.playback.is_none()
        {
            let item = item.clone();
            let generation = uuid::Uuid::new_v4();
            let mut preview = Preview {
                generation,
                key: item.clip.page_url.clone(),
                cover: item.detail_preview.clone(),
                task: None,
                file: None,
                error: None,
            };
            match runtime() {
                Err(e) => preview.error = Some(e),
                Ok(rt) => {
                    let done = self.done.clone();
                    preview.task = Some(
                        rt.spawn(async move {
                            let result = load(item, done.clone(), generation).await;
                            let _ = done.send(Box::new(move |s, _| {
                                if let Some(p) =
                                    s.cg.playback
                                        .as_mut()
                                        .filter(|p| p.generation == generation)
                                {
                                    p.task = None;
                                    match result {
                                        Ok(file) => p.file = Some(file),
                                        Err(e) => p.error = Some(e),
                                    }
                                }
                            }));
                        })
                        .abort_handle(),
                    );
                }
            }
            self.cg.playback = Some(preview);
        }
    }
    pub(crate) fn explore_video(&self) -> Option<Arc<Asset>> {
        self.cg
            .playback
            .as_ref()?
            .file
            .as_ref()
            .map(|v| v.0.clone())
    }
    pub(super) fn playback_controls(&self, cx: &Context<Self>) -> Div {
        let mut row = bar().flex_wrap().justify_center().py_1();
        let Some(p) = &self.cg.playback else {
            return row;
        };
        if p.task.is_some() {
            row = row.child("正在解析并缓冲视频…").child(button(
                "stop-preview",
                "取消",
                cx,
                |s, _, _| {
                    if let Some(p) = s.cg.playback.as_mut() {
                        p.generation = uuid::Uuid::new_v4();
                        if let Some(task) = p.task.take() {
                            task.abort();
                        }
                        p.error = Some("已取消".into());
                    }
                },
            ));
        } else if let Some(msg) = &p.error {
            row = row
                .child(msg.clone())
                .child(button("retry-preview", "播放", cx, |s, _, _| {
                    s.cg.playback = None
                }));
        }
        row
    }
}

#[core::prelude::v1::test]
fn managed_video_lifetime() {
    use std::process::Command;
    let dir = tempfile::tempdir().unwrap();
    assert!(
        cache_video(
            dir.path(),
            b"<html>blocked</html>".to_vec(),
            "mp4",
            "test".into()
        )
        .is_err()
    );
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        return;
    }
    let output = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=48x32:d=0.4",
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "libx264",
            "-movflags",
            "frag_keyframe+empty_moov",
            "-f",
            "mp4",
            "pipe:1",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    let (asset, path) = cache_video(dir.path(), output.stdout, "mp4", "test".into()).unwrap();
    assert!(path.starts_with(dir.path()));
    assert_eq!(asset.file_type, "video");
    assert_eq!(video::poster(asset.clone()).unwrap().width(), 48);
    drop(path);
    assert!(!std::path::Path::new(&asset.abs_path).exists());
}

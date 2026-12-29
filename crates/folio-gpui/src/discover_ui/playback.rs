use super::*;
mod stream;

pub(super) struct Preview {
    page: String,
    video_url: Option<String>,
    generation: uuid::Uuid,
    pub cover: String,
    task: Option<tokio::task::AbortHandle>,
    stream: Option<(Arc<Asset>, stream::Server)>,
    error: Option<String>,
}
impl Drop for Preview {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}
async fn load(
    item: Item,
    done: Sender<Completion>,
    generation: uuid::Uuid,
) -> Result<(Arc<Asset>, stream::Server), String> {
    let page = &item.clip.page_url;
    let resolved = if item.clip.source_site == "bilibili" {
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
        discover::BiliStream {
            video_url: item.video_url.ok_or("站点未提供视频直链")?,
            ..Default::default()
        }
    };
    let dash = resolved.audio_url.is_some();
    match open_media(page, &item.clip.title, resolved).await {
        Err(_) if dash => {
            open_media(
                page,
                &item.clip.title,
                discover::bili_progressive(page).await?,
            )
            .await
        }
        result => result,
    }
}
async fn open_media(
    page: &str,
    title: &str,
    resolved: discover::BiliStream,
) -> Result<(Arc<Asset>, stream::Server), String> {
    let (mut asset, server) = stream::open(
        stream::Source {
            url: resolved.video_url,
            page: page.to_owned(),
            #[cfg(test)]
            proxy: None,
        },
        resolved.audio_url,
        title.to_owned(),
    )
    .await?;
    if resolved.width > 0 && resolved.height > 0 {
        let a = Arc::make_mut(&mut asset);
        a.width = Some(resolved.width);
        a.height = Some(resolved.height);
    }
    Ok((asset, server))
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
        if self.cg.playback.as_ref().is_some_and(|p| {
            video.is_none_or(|i| i.clip.page_url != p.page || i.video_url != p.video_url)
        }) {
            self.player.clear(cx);
            self.cg.playback = None;
        }
        if let Some(p) = &mut self.cg.playback
            && p.stream
                .as_ref()
                .is_some_and(|(a, _)| self.player.decode_failed(&a.id))
        {
            self.player.clear(cx);
            p.stream = None;
            p.error = Some("视频解码失败，请在浏览器播放".into());
        }
        if let Some(item) = video
            && self.cg.playback.is_none()
        {
            let item = item.clone();
            let generation = uuid::Uuid::new_v4();
            let mut preview = Preview {
                generation,
                page: item.clip.page_url.clone(),
                video_url: item.video_url.clone(),
                cover: item.detail_preview.clone(),
                task: None,
                stream: None,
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
                                        Ok(stream) => p.stream = Some(stream),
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
    pub(crate) fn explore_audio(&self, id: &str) -> Option<String> {
        let (asset, server) = self.cg.playback.as_ref()?.stream.as_ref()?;
        if asset.id != id {
            return None;
        }
        Some(server.audio.as_ref()?.0.clone())
    }
    pub(crate) fn explore_video(&self) -> Option<Arc<Asset>> {
        self.cg
            .playback
            .as_ref()?
            .stream
            .as_ref()
            .map(|v| v.0.clone())
    }
    pub(super) fn playback_controls(&self, cx: &Context<Self>) -> Div {
        let mut row = bar().flex_wrap().justify_center().py_1();
        let Some(p) = &self.cg.playback else {
            return row;
        };
        if p.task.is_some() {
            row = row.child("正在连接视频…").child(button(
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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        Router,
        body::{Body, Bytes},
        http::{HeaderMap, Method, StatusCode, header::*},
        response::Response,
        routing::get,
    };
    use std::time::Duration;

    #[core::prelude::v1::test]
    fn stream_ranges_and_signatures() {
        assert!(stream::format(b"<html>blocked</html>", "test.mp4").is_none());
        assert_eq!(
            stream::format(b"\x00\x00\x00\x14ftypqt  ", "test")
                .unwrap()
                .0,
            "mov"
        );
        assert_eq!(
            stream::format(b"\x1a\x45\xdf\xa3", "test").unwrap().0,
            "webm"
        );
        assert_eq!(stream::range("bytes=-3", 12), Some((9, 11)));
        assert_eq!(stream::range("bytes=4-", 12), Some((4, 11)));
        assert_eq!(stream::range("bytes=12-", 12), None);
        assert_eq!(stream::range("bytes=1-2,4-6", 12), None);
    }

    #[core::prelude::v1::test]
    fn large_stream_reads_only_requested_ranges() {
        runtime().unwrap().block_on(async {
            let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let proxy =
                reqwest::Proxy::all(format!("http://{}", socket.local_addr().unwrap())).unwrap();
            let app = Router::new()
                .route("/blocked", get(|| async { StatusCode::FORBIDDEN }))
                .route("/html", get(|| async { "<html>denied</html>" }))
                .route(
                    "/large",
                    get(|h: HeaderMap| async move {
                        let (span, bytes) = match h[RANGE].to_str().unwrap() {
                            "bytes=0-65535" => {
                                let mut prefix = vec![0; 65536];
                                prefix[..12].copy_from_slice(b"\x00\x00\x00\x14ftypisom");
                                ("0-65535", prefix)
                            }
                            "bytes=1073741820-1073741823" => {
                                ("1073741820-1073741823", b"tail".to_vec())
                            }
                            _ => panic!("unexpected upstream range"),
                        };
                        Response::builder()
                            .status(206)
                            .header(CONTENT_RANGE, format!("bytes {span}/1073741824"))
                            .body(Body::from(bytes))
                            .unwrap()
                    }),
                );
            let upstream = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
            let source = |name: &str| stream::Source {
                url: format!("http://cdn.invalid/{name}"),
                page: "https://example.org/".into(),
                proxy: Some(proxy.clone()),
            };
            for name in ["blocked", "html"] {
                assert!(
                    stream::open(source(name), None, String::new())
                        .await
                        .is_err()
                );
            }
            let (asset, _guard) = stream::open(source("large"), None, String::new())
                .await
                .unwrap();
            assert_eq!(asset.size_bytes, 1 << 30);
            let response = reqwest::Client::builder()
                .no_proxy()
                .build()
                .unwrap()
                .get(&asset.abs_path)
                .header(RANGE, "bytes=-4")
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 206);
            assert_eq!(response.headers()[CONTENT_LENGTH], "4");
            assert_eq!(response.bytes().await.unwrap().as_ref(), b"tail");
            upstream.abort();
        });
    }

    #[core::prelude::v1::test]
    fn explore_stream_end_to_end() {
        let Some(bin) = video::find_ffmpeg() else {
            return;
        };
        if video::find_ffprobe().is_none() {
            return;
        }
        let output = video::command(&bin)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x240:rate=25:duration=3",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=3",
                "-c:v",
                "libx264",
                "-g",
                "12",
                "-c:a",
                "aac",
                "-movflags",
                "frag_keyframe+empty_moov",
                "-f",
                "mp4",
                "pipe:1",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let mp4 = Bytes::from(output.stdout);
        assert!(mp4.len() > 80000);
        runtime().unwrap().block_on(async move {
            let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let proxy =
                reqwest::Proxy::all(format!("http://{}", socket.local_addr().unwrap())).unwrap();
            let data = mp4.clone();
            let stalled = Arc::new(tokio::sync::Semaphore::new(0));
            let block = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let blocked = block.clone();
            let signal = stalled.clone();
            let app = Router::new().route(
                "/movie.mp4",
                get(move |method: Method, h: HeaderMap| {
                    let data = data.clone();
                    let signal = signal.clone();
                    let blocked = blocked.clone();
                    async move {
                        assert_eq!(h[REFERER], "https://www.bilibili.com/");
                        assert!(h[USER_AGENT].to_str().unwrap().contains("Chrome/"));
                        assert_eq!(h[ACCEPT_ENCODING], "identity");
                        if blocked.load(std::sync::atomic::Ordering::Acquire) {
                            signal.add_permits(1);
                            std::future::pending::<()>().await;
                        }
                        let size = data.len();
                        let mut res = Response::builder().header(CONTENT_TYPE, "video/mp4");
                        let slice = if let Some(v) = h.get(RANGE) {
                            let (a, b) = stream::range(v.to_str().unwrap(), size as u64).unwrap();
                            res = res
                                .status(206)
                                .header(CONTENT_RANGE, format!("bytes {a}-{b}/{size}"));
                            data.slice(a as usize..=b as usize)
                        } else {
                            data
                        };
                        res.header(CONTENT_LENGTH, slice.len())
                            .body(if method == Method::HEAD {
                                Body::empty()
                            } else {
                                Body::from(slice)
                            })
                            .unwrap()
                    }
                }),
            );
            let upstream = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
            let page = "https://www.bilibili.com/video/BV123".to_owned();
            let source = stream::Source {
                url: "http://cdn.invalid/movie.mp4".into(),
                page: page.clone(),
                proxy: Some(proxy),
            };
            let cache = media::cache_child("explore-preview");
            let files = || {
                cache.as_ref().and_then(|dir| dir.read_dir().ok()).map(|r| {
                    r.flatten()
                        .map(|entry| entry.path())
                        .collect::<std::collections::BTreeSet<_>>()
                })
            };
            let before = files();
            let (asset, server) = stream::open(
                source,
                Some("http://cdn.invalid/movie.mp4?audio".into()),
                "preview".into(),
            )
            .await
            .unwrap();
            let audio_url = server.audio.as_ref().unwrap().0.clone();
            assert_eq!(audio_url, asset.abs_path.replace("/video", "/audio"));
            let preview = Preview {
                page,
                video_url: None,
                generation: uuid::Uuid::new_v4(),
                cover: String::new(),
                task: None,
                stream: Some((asset.clone(), server)),
                error: None,
            };
            let url = &asset.abs_path;
            assert!(url.starts_with("http://127.0.0.1:"));
            assert_eq!(asset.size_bytes, mp4.len() as u64);
            let client = reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(5))
                .build()
                .unwrap();
            let sound_range = client
                .get(&audio_url)
                .header(RANGE, "bytes=70000-71000")
                .send()
                .await
                .unwrap();
            assert_eq!(sound_range.status(), 206);
            assert_eq!(sound_range.headers()[CONTENT_TYPE], "audio/mp4");
            assert_eq!(sound_range.bytes().await.unwrap(), mp4.slice(70000..=71000));
            let head = client.head(url).send().await.unwrap();
            assert_eq!(head.status(), 200);
            assert_eq!(head.headers()[CONTENT_LENGTH], mp4.len().to_string());
            for (a, b) in [(3, 88), (65500, 65600), (70000, 71000)] {
                let response = client
                    .get(url)
                    .header(RANGE, format!("bytes={a}-{b}"))
                    .send()
                    .await
                    .unwrap();
                assert_eq!(response.status(), 206);
                assert_eq!(
                    response.headers()[CONTENT_RANGE],
                    format!("bytes {a}-{b}/{}", mp4.len())
                );
                assert_eq!(response.headers()[ACCEPT_RANGES], "bytes");
                assert_eq!(response.headers()[CONTENT_TYPE], "video/mp4");
                assert_eq!(response.bytes().await.unwrap(), mp4.slice(a..=b));
            }
            assert_eq!(
                client
                    .get(url)
                    .header(RANGE, "bytes=999999999-")
                    .send()
                    .await
                    .unwrap()
                    .status(),
                StatusCode::RANGE_NOT_SATISFIABLE
            );
            assert_eq!(client.post(url).send().await.unwrap().status(), 405);
            assert_eq!(
                client.get(format!("{url}x")).send().await.unwrap().status(),
                404
            );
            assert_eq!(
                client.get(url).send().await.unwrap().bytes().await.unwrap(),
                mp4
            );
            let a = asset.clone();
            let decoder = bin.clone();
            tokio::task::spawn_blocking(move || {
                let info = video::probe(&a.abs_path).unwrap();
                assert_eq!((info.width, info.height), (320, 240));
                assert!(info.duration.unwrap() > 2.9);
                assert_eq!(video::poster(a.clone()).unwrap().width(), 320);
                let mut cmd = video::command(&bin);
                video::input_options(&mut cmd, &a.abs_path);
                let frame = cmd
                    .args([
                        "-v",
                        "error",
                        "-ss",
                        "1.2",
                        "-i",
                        &a.abs_path,
                        "-frames:v",
                        "1",
                        "-pix_fmt",
                        "rgba",
                        "-f",
                        "rawvideo",
                        "pipe:1",
                    ])
                    .output()
                    .unwrap();
                assert_eq!(
                    frame.stdout.len(),
                    320 * 240 * 4,
                    "{}",
                    String::from_utf8_lossy(&frame.stderr)
                );
                let pcm = audio::decode_pcm(&a.abs_path, 1.)
                    .unwrap()
                    .wait_with_output()
                    .unwrap();
                assert!(pcm.status.success() && pcm.stdout.len() > 10000);
                #[cfg(windows)]
                {
                    let mut seen = false;
                    crate::mf::stream(&a.abs_path, 1., |_, _, _, _, _| {
                        seen = true;
                        false
                    })
                    .unwrap();
                    assert!(seen);
                }
            })
            .await
            .unwrap();
            assert_eq!(files(), before);
            // Both decoders must have reached the upstream before closing.
            block.store(true, std::sync::atomic::Ordering::Release);
            let mut cmd = video::command(&decoder);
            video::input_options(&mut cmd, url);
            let mut picture = cmd
                .args(["-v", "quiet", "-i", url, "-an", "-f", "null", "-"])
                .spawn()
                .unwrap();
            let mut sound = audio::decode_pcm(&audio_url, 0.).unwrap();
            let waiting = tokio::spawn(client.get(url).header(RANGE, "bytes=70707-70708").send());
            tokio::time::timeout(Duration::from_secs(5), stalled.acquire_many(3))
                .await
                .unwrap()
                .unwrap()
                .forget();
            assert!(picture.try_wait().unwrap().is_none() && sound.try_wait().unwrap().is_none());
            drop(preview);
            tokio::time::timeout(Duration::from_secs(2), async {
                assert!(waiting.await.unwrap().is_err());
                while picture.try_wait().unwrap().is_none() || sound.try_wait().unwrap().is_none() {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .expect("preview close must release HTTP, video and audio readers");
            let addr = reqwest::Url::parse(url)
                .unwrap()
                .socket_addrs(|| None)
                .unwrap()[0];
            assert!(tokio::net::TcpStream::connect(addr).await.is_err());
            upstream.abort();
        });
    }
}

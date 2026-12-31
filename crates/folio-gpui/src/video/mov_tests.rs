use super::*;

#[core::prelude::v1::test]
fn mov_prores_alpha_roundtrip() {
    let (Some(bin), Some(_)) = (find_ffmpeg(), find_ffprobe()) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("portrait alpha.mov");
    assert!(
        command(&bin)
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=red@0.5:s=64x96:r=5:d=0.6,format=yuva444p10le",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=48000:cl=stereo:d=0.6",
                "-c:v",
                "prores_ks",
                "-profile:v",
                "4",
                "-threads",
                "1",
                "-c:a",
                "pcm_s24le"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let a = Arc::new(media::local_record(
        &path,
        "portrait alpha.mov".into(),
        "video",
        "MOV".into(),
        path.metadata().unwrap().len(),
    ));
    assert_eq!((a.width, a.height, a.duration_sec), (None, None, None));
    let info = probe(&a.abs_path).unwrap();
    assert_eq!(info.dimensions(false), (64, 96));
    assert_eq!(info.fps(), Some(5.));
    assert!(info.alpha);
    assert!((info.duration.unwrap() - 0.6).abs() < 0.001);
    let samples = sample_frames_png(&a, 1, 48, &AtomicBool::new(false)).unwrap();
    assert_eq!((samples.width, samples.height), (Some(64), Some(96)));
    assert_eq!(samples.duration, info.duration);
    assert_eq!(samples.fps, Some(5.));
    assert!(!samples.fallback_cover);
    assert_eq!(samples.frames.len(), 1);
    let frame = image::load_from_memory(&samples.frames[0].1)
        .unwrap()
        .into_rgba8();
    assert_eq!(frame.dimensions(), (32, 48));
    let pixel = frame[(10, 10)];
    assert!(pixel[0] > 200 && pixel[2] < 50);
    let pcm = audio::decode_pcm(&a.abs_path, 0.2)
        .unwrap()
        .wait_with_output()
        .unwrap();
    assert!(pcm.status.success());
    assert_eq!(pcm.stdout.len(), 19200 * 4);
    let cover = poster(a.clone()).unwrap().into_rgba8();
    assert_eq!(cover.dimensions(), (64, 96));
    assert!(cover[(10, 10)][3].abs_diff(127) < 4);
    let rx = stream(a.clone(), 0., false);
    for n in 0..3 {
        let frame = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!((frame.w, frame.h), (64, 96));
        assert_eq!(frame.duration, info.duration);
        assert!((frame.time - n as f64 / 5.).abs() < 0.001);
        assert!(frame.rgba().unwrap()[(10, 10)][3].abs_diff(127) < 4);
    }
    assert!(matches!(
        rx.recv_timeout(Duration::from_secs(10)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    let scrub = decode(a.clone(), 0., true, Some(0.5));
    let hover = scrub.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(matches!(
        scrub.recv_timeout(Duration::from_secs(10)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    assert!((hover.time - 0.3).abs() < 0.001);
    // Replace the file at the same path. An obsolete cached probe must not survive.
    std::fs::write(&path, b"invalid").unwrap();
    assert!(probe(&a.abs_path).is_none());
}

#[core::prelude::v1::test]
fn playback_dimensions_and_fallback_rate() {
    let mut info = Info {
        width: 3840,
        height: 2160,
        duration: None,
        rate: None,
        rotated: false,
        alpha: false,
    };
    assert_eq!(info.dimensions(true), (1920, 1080));
    assert_eq!(info.dimensions(false), (3840, 2160));
    info.rotated = true;
    assert_eq!(info.dimensions(true), (1080, 1920));
    info.height = 3840;
    assert_eq!(info.dimensions(true), (1920, 1920));
    assert_eq!(probe::parse_rate("0/0"), None);
    assert_eq!(probe::parse_rate("30000/1001"), Some(30000. / 1001.));
    let a = media::local_record(
        std::path::Path::new("unknown.mov"),
        "unknown.mov".into(),
        "video",
        "MOV".into(),
        0,
    );
    assert_eq!(fps(&a), 30.);
}

#[core::prelude::v1::test]
fn mov_live_preview_and_native_capture() {
    let (Some(bin), Some(_)) = (find_ffmpeg(), find_ffprobe()) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("animation.mov");
    assert!(
        command(&bin)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=blue@0.75:s=2048x1024:r=5:d=0.4,format=argb",
                "-c:v",
                "qtrle",
                "-threads",
                "1"
            ])
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let a = Arc::new(media::local_asset(&path, "animation.mov".into()).unwrap());
    let frame = stream(a.clone(), 0., false)
        .recv_timeout(Duration::from_secs(10))
        .unwrap();
    assert_eq!((frame.w, frame.h), (1920, 960));
    let full = frame.native(a).unwrap();
    assert_eq!((full.w, full.h), (2048, 1024));
    assert!(full.rgba().unwrap()[(0, 0)][3].abs_diff(191) < 4);
}

// Exercise extra encoders when available on the build host. The decoder
// download is never triggered by tests.
#[core::prelude::v1::test]
fn mov_codec_matrix() {
    let (Some(bin), Some(_)) = (find_ffmpeg(), find_ffprobe()) else {
        return;
    };
    let list = command(&bin)
        .args(["-hide_banner", "-encoders"])
        .output()
        .unwrap();
    let encoders = String::from_utf8_lossy(&list.stdout);
    let supports = |codec: &str| {
        encoders
            .lines()
            .any(|line| line.split_whitespace().nth(1) == Some(codec))
    };
    let dir = tempfile::tempdir().unwrap();
    for (codec, audio_codec, options) in [
        ("mpeg4", "aac", &["-pix_fmt", "yuv420p"][..]),
        (
            "prores_ks",
            "alac",
            &["-profile:v", "2", "-pix_fmt", "yuv422p10le"],
        ),
        (
            "dnxhd",
            "pcm_s24le",
            &["-profile:v", "dnxhr_sq", "-pix_fmt", "yuv422p"],
        ),
        (
            "libx265",
            "aac",
            &[
                "-tag:v",
                "hvc1",
                "-x265-params",
                "pools=none:frame-threads=1:log-level=error",
            ],
        ),
    ] {
        if !supports(codec) || !supports(audio_codec) {
            continue;
        }
        let path = dir.path().join(format!("{codec}.mov"));
        let status = command(&bin)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=blue:s=320x240:r=10:d=0.4",
                "-f",
                "lavfi",
                "-i",
                "anullsrc=r=48000:cl=stereo:d=0.4",
                "-c:v",
                codec,
                "-threads",
                "1",
                "-c:a",
                audio_codec,
            ])
            .args(options)
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "{codec}");
        let a = Arc::new(media::local_asset(&path, format!("{codec}.mov")).unwrap());
        let pcm = audio::decode_pcm(&a.abs_path, 0.)
            .unwrap()
            .wait_with_output()
            .unwrap();
        assert!(
            pcm.status.success() && !pcm.stdout.is_empty(),
            "{audio_codec}"
        );
        let frame = stream(a, 0., false)
            .recv_timeout(Duration::from_secs(10))
            .unwrap();
        assert_eq!((frame.w, frame.h), (320, 240), "{codec}");
    }
}

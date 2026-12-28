//! Keep WASAPI and the synchronous reader off the UI thread. The sink
//! controls are shared so stop never waits for a blocked decoder.
use rodio::{OutputStream, Sink, Source, buffer::SamplesBuffer};
use std::{
    io::Read,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
// Sink::get_pos resets on each append in rodio 0.20. Count media frames
// before the sink applies speed and pause, including the last queued block.
struct Counted {
    inner: SamplesBuffer<i16>,
    clock: Arc<AtomicU64>,
    total: u64,
    start: f64,
    samples: u64,
}
impl Iterator for Counted {
    type Item = i16;
    fn next(&mut self) -> Option<i16> {
        let v = self.inner.next()?;
        self.samples += 1;
        if self.samples % (128 * self.channels() as u64) == 0 || self.samples == self.total {
            let pos = self.start
                + self.samples as f64 / self.channels() as f64 / self.sample_rate() as f64;
            self.clock.store(pos.to_bits(), Ordering::Relaxed);
        }
        Some(v)
    }
}
impl Source for Counted {
    fn current_frame_len(&self) -> Option<usize> {
        self.inner.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.inner.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
}
fn command(bin: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = Command::new(bin);
        cmd.creation_flags(0x08000000);
        cmd
    }
    #[cfg(not(windows))]
    Command::new(bin)
}

pub fn duration(path: &str) -> Option<f64> {
    #[cfg(windows)]
    if let Ok(seconds) = crate::mf::duration(path)
        && seconds > 0.
    {
        return Some(seconds);
    }
    for bin in [
        "ffprobe",
        "C:/ffmpeg/bin/ffprobe.exe",
        "C:/Program Files/ffmpeg/bin/ffprobe.exe",
    ] {
        if let Ok(out) = command(bin)
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "default=nw=1:nk=1",
                path,
            ])
            .output()
            && out.status.success()
            && let Ok(seconds) = String::from_utf8_lossy(&out.stdout).trim().parse::<f64>()
            && seconds.is_finite()
            && seconds > 0.
        {
            return Some(seconds);
        }
    }
    None
}
struct Control {
    finished: bool,
    failed: bool,
    sink: Option<Arc<Sink>>,
    stopped: bool,
    volume: f32,
    playing: bool,
    clock: Arc<AtomicU64>,
}
pub struct Audio(Arc<Mutex<Control>>);
impl Drop for Audio {
    fn drop(&mut self) {
        let mut c = self.0.lock().unwrap();
        c.stopped = true;
        if let Some(s) = c.sink.take() {
            s.stop()
        }
    }
}
impl Audio {
    pub fn new(path: String, start: f64, speed: f64, volume: f32) -> Self {
        let state = Arc::new(Mutex::new(Control {
            finished: false,
            failed: false,
            sink: None,
            stopped: false,
            volume,
            playing: true,
            clock: Arc::new(AtomicU64::new(f64::NAN.to_bits())),
        }));
        let shared = state.clone();
        std::thread::spawn(move || {
            struct Playback(Arc<Mutex<Control>>);
            impl Drop for Playback {
                fn drop(&mut self) {
                    let mut state = self.0.lock().unwrap();
                    state.finished = true;
                    state.failed = !f64::from_bits(state.clock.load(Ordering::Relaxed)).is_finite();
                }
            }
            let _playback = Playback(shared.clone());
            let Ok((_stream, handle)) = OutputStream::try_default() else {
                return;
            };
            let Ok(sink) = Sink::try_new(&handle) else {
                return;
            };
            let sink = Arc::new(sink);
            sink.set_speed(speed as f32);
            {
                let mut c = shared.lock().unwrap();
                if c.stopped {
                    return;
                }
                sink.set_volume(c.volume);
                if !c.playing {
                    sink.pause()
                }
                c.sink = Some(sink.clone());
            }
            let mut next = start;

            let mut append = |channels: u16, rate: u32, pcm: Vec<i16>| {
                loop {
                    let c = shared.lock().unwrap();
                    if c.stopped {
                        return false;
                    }
                    if sink.len() < 5 {
                        let block_start = next;
                        next += pcm.len() as f64 / channels as f64 / rate as f64;
                        sink.append(Counted {
                            total: pcm.len() as u64,
                            inner: SamplesBuffer::new(channels, rate, pcm),
                            clock: c.clock.clone(),
                            samples: 0,
                            start: block_start,
                        });
                        return true;
                    }
                    drop(c);
                    std::thread::sleep(Duration::from_millis(6));
                }
            };
            #[cfg(not(windows))]
            let sent = false;
            #[cfg(windows)]
            let sent = {
                let mut sent = false;
                let (tx, rx) = std::sync::mpsc::sync_channel(4);
                let input = path.clone();
                std::thread::spawn(move || {
                    if let Err(e) =
                        crate::mf::audio(&input, start, |n, r, v| tx.send((n, r, v)).is_ok())
                    {
                        eprintln!("Media Foundation audio: {e:#}");
                    }
                });
                for (n, r, v) in rx {
                    sent = true;
                    if !append(n, r, v) {
                        return;
                    }
                }
                sent
            };
            if !sent && !shared.lock().unwrap().stopped {
                for bin in [
                    "ffmpeg",
                    "C:/ffmpeg/bin/ffmpeg.exe",
                    "C:/Program Files/ffmpeg/bin/ffmpeg.exe",
                ] {
                    let Ok(mut child) = command(bin)
                        .args([
                            "-nostdin",
                            "-v",
                            "error",
                            "-ss",
                            &start.to_string(),
                            "-i",
                            &path,
                            "-vn",
                            "-f",
                            "s16le",
                            "-ac",
                            "2",
                            "-ar",
                            "48000",
                            "pipe:1",
                        ])
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .spawn()
                    else {
                        continue;
                    };
                    let mut pipe = child.stdout.take().unwrap();
                    let mut buf = [0; 7680];
                    loop {
                        let mut len = 0;
                        while len < buf.len() {
                            match pipe.read(&mut buf[len..]) {
                                Ok(0) | Err(_) => break,
                                Ok(n) => len += n,
                            }
                        }
                        if len < 4
                            || !append(
                                2,
                                48000,
                                buf[..len / 4 * 4]
                                    .chunks_exact(2)
                                    .map(|p| i16::from_le_bytes([p[0], p[1]]))
                                    .collect(),
                            )
                        {
                            break;
                        }
                    }
                    drop(pipe);
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
            }
            sink.sleep_until_end();
        });
        Self(state)
    }
    pub fn completion(&self) -> Option<bool> {
        let state = self.0.lock().unwrap();
        state.finished.then_some(!state.failed)
    }
    pub fn update(&self, playing: bool, volume: f32) -> Option<f64> {
        let mut c = self.0.lock().unwrap();
        if c.finished {
            return None;
        }
        c.volume = volume;
        c.playing = playing;
        if let Some(s) = &c.sink {
            s.set_volume(volume);
            if playing { s.play() } else { s.pause() }
        }
        let pos = f64::from_bits(c.clock.load(Ordering::Relaxed));
        pos.is_finite().then_some(pos)
    }
}

#[test]
fn consumed_frames_clock() {
    let clock = Arc::new(AtomicU64::new(0));
    for start in [5., 5.01] {
        let source = Counted {
            inner: SamplesBuffer::new(2, 48000, vec![0i16; 960]),
            clock: clock.clone(),
            total: 960,
            samples: 0,
            start,
        };
        assert_eq!(source.count(), 960);
        assert!((f64::from_bits(clock.load(Ordering::Relaxed)) - start - 0.01).abs() < 1e-9);
    }
}

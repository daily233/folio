//! Keep WASAPI and the synchronous reader off the UI thread. The sink
//! controls are shared so stop never waits for a blocked decoder.
use rodio::{OutputStream, Sink, buffer::SamplesBuffer};
use std::{
    io::Read,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::Duration,
};
struct Control {
    sink: Option<Arc<Sink>>,
    stopped: bool,
    volume: f32,
    playing: bool,
    clock: Option<f64>,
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
    pub fn new(path: String, start: f64, speed: f64, volume: f32, ffmpeg: bool) -> Self {
        let state = Arc::new(Mutex::new(Control {
            sink: None,
            stopped: false,
            volume,
            playing: true,
            clock: None,
        }));
        let shared = state.clone();
        std::thread::spawn(move || {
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
            let mut queue = std::collections::VecDeque::new();
            let mut append = |channels: u16, rate: u32, pcm: Vec<i16>| {
                loop {
                    let mut c = shared.lock().unwrap();
                    if c.stopped {
                        return false;
                    }
                    let pending = sink.len();
                    while queue.len() > pending {
                        queue.pop_front();
                    }
                    if let Some(first) = queue.front() {
                        c.clock = Some(*first + sink.get_pos().as_secs_f64() * speed)
                    }
                    if pending < 5 {
                        queue.push_back(next);
                        next += pcm.len() as f64 / channels as f64 / rate as f64;
                        sink.append(SamplesBuffer::new(channels, rate, pcm));
                        return true;
                    }
                    drop(c);
                    std::thread::sleep(Duration::from_millis(6));
                }
            };
            let mut sent = false;
            if !ffmpeg {
                let _ = crate::mf::audio(&path, start, |n, r, v| {
                    sent = true;
                    append(n, r, v)
                });
            }
            if !sent && !shared.lock().unwrap().stopped {
                for bin in [
                    "ffmpeg",
                    "C:/ffmpeg/bin/ffmpeg.exe",
                    "C:/Program Files/ffmpeg/bin/ffmpeg.exe",
                ] {
                    let Ok(mut child) = Command::new(bin)
                        .creation_flags(0x08000000)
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
            shared.lock().unwrap().clock = None;
            sink.sleep_until_end();
        });
        Self(state)
    }
    pub fn update(&self, playing: bool, volume: f32) -> Option<f64> {
        let mut c = self.0.lock().unwrap();
        c.volume = volume;
        c.playing = playing;
        if let Some(s) = &c.sink {
            s.set_volume(volume);
            if playing { s.play() } else { s.pause() }
        }
        c.clock
    }
}

//! Seek past media payloads. Only descend into known container metadata.
use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};

#[derive(Default)]
pub struct Video {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration: Option<f64>,
    pub codec: Option<String>,
    pub fps: Option<String>,
}
fn positive(x: f64) -> Option<f64> {
    (x.is_finite() && x > 0.).then_some(x)
}
fn rate(x: f64) -> Option<String> {
    positive(x).map(|x| {
        format!(
            "{} fps",
            format!("{x:.2}")
                .trim_end_matches('0')
                .trim_end_matches('.')
        )
    })
}
fn codec(id: &[u8]) -> Option<String> {
    let name = String::from_utf8_lossy(id)
        .chars()
        .filter(|c| c.is_ascii_graphic())
        .collect::<String>();
    Some(
        match name.as_str() {
            "" => return None,
            "avc1" | "avc3" | "h264" | "V_MPEG4/ISO/AVC" => "H.264 (AVC)",
            "hvc1" | "hev1" | "hevc" | "V_MPEGH/ISO/HEVC" => "H.265 (HEVC)",
            "av01" | "av1" | "V_AV1" => "AV1",
            "vp09" | "vp9" | "V_VP9" => "VP9",
            "vp08" | "vp8" | "V_VP8" => "VP8",
            "mp4v" | "mpeg4" | "V_MPEG4/ISO/ASP" => "MPEG-4",
            "apch" | "apcn" | "apcs" | "apco" | "ap4h" | "ap4x" | "prores" | "V_PRORES" => "ProRes",
            _ => return Some(name),
        }
        .into(),
    )
}

#[derive(Clone, Copy)]
struct Span {
    start: u64,
    end: u64,
}
struct Reader {
    file: BufReader<File>,
    position: u64,
    budget: usize,
}
impl Reader {
    // Keep nearby table lookups in BufReader instead of refilling it for every field.
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Option<()> {
        self.budget = self.budget.checked_sub(buf.len())?;
        let delta = i64::try_from(offset).ok()? - i64::try_from(self.position).ok()?;
        self.file.seek_relative(delta).ok()?;
        self.file.read_exact(buf).ok()?;
        self.position = offset + buf.len() as u64;
        Some(())
    }
    fn bytes<const N: usize>(&mut self, s: Span, offset: u64) -> Option<[u8; N]> {
        if s.end - s.start < offset + N as u64 {
            return None;
        }
        let mut buf = [0; N];
        self.read_at(s.start + offset, &mut buf)?;
        Some(buf)
    }
    fn word(&mut self, s: Span, n: u64) -> Option<u32> {
        Some(u32::from_be_bytes(self.bytes(s, n)?))
    }
    fn atom(&mut self, s: &mut Span) -> Option<([u8; 4], Span)> {
        let tag = self.bytes(*s, 4)?;
        let (header, size) = match self.word(*s, 0)? {
            0 => (8, s.end - s.start),
            1 => (16, u64::from_be_bytes(self.bytes(*s, 8)?)),
            n => (8, n as u64),
        };
        if size < header || size > s.end - s.start {
            return None;
        }
        let body = Span {
            start: s.start + header,
            end: s.start + size,
        };
        s.start = body.end;
        Some((tag, body))
    }
    fn find(&mut self, mut s: Span, id: &[u8; 4]) -> Option<Span> {
        while let Some((tag, body)) = self.atom(&mut s) {
            if &tag == id {
                return Some(body);
            }
        }
        None
    }
    fn seconds(&mut self, s: Span) -> Option<f64> {
        let (scale, ticks) = match self.bytes::<1>(s, 0)?[0] {
            0 => (
                self.word(s, 12)?,
                self.word(s, 16).filter(|&n| n != u32::MAX)? as u64,
            ),
            1 => (self.word(s, 20)?, u64::from_be_bytes(self.bytes(s, 24)?)),
            _ => return None,
        };
        if ticks == u64::MAX {
            return None;
        }
        positive(ticks as f64 / scale as f64)
    }
    fn samples(&mut self, table: Span) -> Option<u64> {
        if let Some(sz) = self.find(table, b"stsz") {
            if let Some(count) = self.word(sz, 8).filter(|&n| n > 0) {
                return Some(count as u64);
            }
        }
        let stts = self.find(table, b"stts")?;
        let rows = self.word(stts, 4)? as u64;
        if rows > 65536 || 8 + rows * 8 > stts.end - stts.start {
            return None;
        }
        let mut count = 0;
        for i in 0..rows {
            count += self.word(stts, 8 + i * 8)? as u64
        }
        Some(count)
    }
    fn track(&mut self, tr: Span, duration: Option<f64>) -> Option<Video> {
        let mdia = self.find(tr, b"mdia")?;
        if let Some(handler) = self.find(mdia, b"hdlr") {
            if &self.bytes::<4>(handler, 8)? != b"vide" {
                return None;
            }
        }
        let tk = self.find(tr, b"tkhd")?;
        let matrix = if self.bytes::<1>(tk, 0)?[0] == 1 {
            52
        } else {
            40
        };
        let mut width = self.word(tk, matrix + 36)? >> 16;
        let mut height = self.word(tk, matrix + 40)? >> 16;
        if width == 0 || height == 0 {
            return None;
        }
        if self.word(tk, matrix)? == 0
            && self.word(tk, matrix + 4)? != 0
            && self.word(tk, matrix + 12)? != 0
        {
            std::mem::swap(&mut width, &mut height)
        }
        let seconds = self
            .find(mdia, b"mdhd")
            .and_then(|s| self.seconds(s))
            .or(duration);
        let mut video = Video {
            width: Some(width),
            height: Some(height),
            duration: duration.or(seconds),
            ..Default::default()
        };
        if let Some(table) = self.find(mdia, b"minf").and_then(|m| self.find(m, b"stbl")) {
            video.codec = self
                .find(table, b"stsd")
                .and_then(|s| self.bytes::<4>(s, 12))
                .and_then(|id| codec(&id));
            video.fps = self
                .samples(table)
                .zip(seconds)
                .and_then(|(n, d)| rate(n as f64 / d));
        }
        Some(video)
    }
    fn mp4(&mut self, file: Span) -> Option<Video> {
        let mut movie = self.find(file, b"moov")?;
        let duration = self.find(movie, b"mvhd").and_then(|m| self.seconds(m));
        while let Some(tr) = self.find(movie, b"trak") {
            if let Some(v) = self.track(tr, duration) {
                return Some(v);
            }
            movie.start = tr.end;
        }
        None
    }

    fn uint(&mut self, s: Span) -> Option<u64> {
        let n = (s.end - s.start) as usize;
        if !(1..=8).contains(&n) {
            return None;
        }
        let mut buf = [0; 8];
        self.read_at(s.start, &mut buf[8 - n..])?;
        Some(u64::from_be_bytes(buf))
    }
    fn vint(&mut self, s: &mut Span, size: bool) -> Option<u64> {
        let n = self.bytes::<1>(*s, 0)?[0].leading_zeros() + 1;
        if n > 8 || n as u64 > s.end - s.start {
            return None;
        }
        let end = s.start + n as u64;
        let raw = self.uint(Span {
            start: s.start,
            end,
        })?;
        s.start = end;
        if !size {
            return Some(raw);
        }
        let mask = (1u64 << (7 * n)) - 1;
        Some(if raw & mask == mask {
            s.end - s.start
        } else {
            raw & mask
        })
    }
    fn element(&mut self, s: &mut Span) -> Option<(u64, Span)> {
        let id = self.vint(s, false)?;
        let len = self.vint(s, true)?;
        if len > s.end - s.start {
            return None;
        }
        let body = Span {
            start: s.start,
            end: s.start + len,
        };
        s.start = body.end;
        Some((id, body))
    }
    fn ebml_track(&mut self, mut track: Span) -> Option<Video> {
        let mut v = Video::default();
        while let Some((id, mut field)) = self.element(&mut track) {
            match id {
                0x83 if self.uint(field)? != 1 => return None,
                0x86 if field.end - field.start <= 128 => {
                    let mut bytes = Vec::new();
                    while field.start < field.end {
                        bytes.push(self.bytes::<1>(field, 0)?[0]);
                        field.start += 1
                    }
                    v.codec = codec(&bytes);
                }
                0x23e383 => v.fps = rate(1e9 / self.uint(field)? as f64),
                0xe0 => {
                    while let Some((id, s)) = self.element(&mut field) {
                        match id {
                            0xb0 => v.width = self.uint(s)?.try_into().ok(),
                            0xba => v.height = self.uint(s)?.try_into().ok(),
                            _ => (),
                        }
                    }
                }
                _ => (),
            }
        }
        v.width.zip(v.height).map(|_| v)
    }
    fn mkv(&mut self, mut file: Span) -> Option<Video> {
        let mut segment = loop {
            let (id, s) = self.element(&mut file)?;
            if id == 0x18538067 {
                break s;
            }
        };
        let mut scale = 1_000_000.;
        let mut duration = None;
        let mut video = None;
        let mut info = false;
        while let Some((id, mut body)) = self.element(&mut segment) {
            match id {
                0x1549a966 => {
                    info = true;
                    while let Some((key, s)) = self.element(&mut body) {
                        match key {
                            0x2ad7b1 => scale = self.uint(s)? as f64,
                            0x4489 => {
                                duration = match s.end - s.start {
                                    4 => Some(f32::from_bits(self.word(s, 0)?) as f64),
                                    8 => Some(f64::from_bits(self.uint(s)?)),
                                    _ => None,
                                }
                            }
                            _ => (),
                        }
                    }
                }
                0x1654ae6b => {
                    while let Some((id, tr)) = self.element(&mut body) {
                        if id != 0xae {
                            continue;
                        }
                        video = self.ebml_track(tr);
                        if video.is_some() {
                            break;
                        }
                    }
                }
                _ => (),
            }
            if info && video.is_some() {
                break;
            }
        }
        let mut v = video?;
        v.duration = duration.and_then(|t| positive(t * scale / 1e9));
        Some(v)
    }
}

fn probe(path: &Path) -> Option<Video> {
    let mut command = std::process::Command::new("ffprobe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let out = command
        .args([
            "-v",
            "quiet",
            "-protocol_whitelist",
            "file",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,codec_name,avg_frame_rate:format=duration",
            "-of",
            "json",
            "-i",
        ])
        .arg(path)
        .output()
        .ok()?;
    let data: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let stream = data["streams"].get(0)?;
    let fps = stream["avg_frame_rate"].as_str().and_then(|r| {
        let (a, b) = r.split_once('/')?;
        rate(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?)
    });
    Some(Video {
        width: stream["width"].as_u64()?.try_into().ok(),
        height: stream["height"].as_u64()?.try_into().ok(),
        codec: stream["codec_name"]
            .as_str()
            .and_then(|s| codec(s.as_bytes())),
        fps,
        duration: data["format"]["duration"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .and_then(positive),
    })
}

pub fn inspect(path: &Path, format: &str) -> Video {
    File::open(path)
        .ok()
        .and_then(|file| {
            let span = Span {
                start: 0,
                end: file.metadata().ok()?.len(),
            };
            let mut reader = Reader {
                file: BufReader::new(file),
                position: 0,
                budget: 1024 * 1024,
            };
            match format {
                "MP4" | "MOV" | "M4V" => reader.mp4(span),
                "MKV" | "WEBM" => reader.mkv(span),
                _ => None,
            }
        })
        .or_else(|| probe(path))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn atom(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
        [&((8 + data.len()) as u32).to_be_bytes()[..], tag, data].concat()
    }
    fn word(buf: &mut [u8], offset: usize, n: u32) {
        buf[offset..offset + 4].copy_from_slice(&n.to_be_bytes())
    }
    #[test]
    fn rotated_avc_tail_or_front() {
        let ftyp = atom(b"ftyp", b"isom\0\0\0\0isom");
        let mut header = [0; 100];
        word(&mut header, 12, 1000);
        word(&mut header, 16, 2000);
        let mut tk = [0; 84];
        word(&mut tk, 44, 65536);
        word(&mut tk, 52, (-65536i32) as u32);
        word(&mut tk, 72, 1 << 30);
        word(&mut tk, 76, 2560 << 16);
        word(&mut tk, 80, 1440 << 16);
        let mut desc = vec![0; 8];
        word(&mut desc, 4, 1);
        desc.extend(atom(b"avc1", &[0; 78]));
        let mut sizes = [0; 12];
        word(&mut sizes, 4, 1);
        word(&mut sizes, 8, 120);
        let table = atom(
            b"stbl",
            &[atom(b"stsd", &desc), atom(b"stsz", &sizes)].concat(),
        );
        let media = atom(
            b"mdia",
            &[
                atom(b"mdhd", &header[..24]),
                atom(b"hdlr", b"\0\0\0\0\0\0\0\0vide"),
                atom(b"minf", &table),
            ]
            .concat(),
        );
        let track = atom(b"trak", &[atom(b"tkhd", &tk), media].concat());
        let movie = atom(b"moov", &[atom(b"mvhd", &header), track].concat());
        let data = atom(b"mdat", &[0; 120]);
        for parts in [[&ftyp, &data, &movie], [&ftyp, &movie, &data]] {
            let tmp = tempfile::NamedTempFile::new().unwrap();
            std::fs::write(tmp.path(), parts.map(Vec::as_slice).concat()).unwrap();
            let v = inspect(tmp.path(), "MP4");
            assert_eq!((v.width, v.height), (Some(1440), Some(2560)));
            assert_eq!(v.duration, Some(2.));
            assert_eq!(v.codec.as_deref(), Some("H.264 (AVC)"));
            assert_eq!(v.fps.as_deref(), Some("60 fps"));
        }
    }
    #[test]
    fn webm_unknown_segment_size() {
        fn el(id: &[u8], body: &[u8]) -> Vec<u8> {
            [id, &[0x80 | body.len() as u8], body].concat()
        }
        let info = el(
            &[0x15, 0x49, 0xa9, 0x66],
            &el(&[0x44, 0x89], &1500f32.to_be_bytes()),
        );
        let fields = [
            el(&[0x83], &[1]),
            el(&[0x86], b"V_VP9"),
            el(&[0x23, 0xe3, 0x83], &40000000u32.to_be_bytes()),
            el(&[0xe0], &[0xb0, 0x82, 0x05, 0, 0xba, 0x82, 2, 0xd0]),
        ]
        .concat();
        let tracks = el(&[0x16, 0x54, 0xae, 0x6b], &el(&[0xae], &fields));
        let tmp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(
            tmp.path(),
            [vec![0x18, 0x53, 0x80, 0x67, 0xff], info, tracks].concat(),
        )
        .unwrap();
        let v = inspect(tmp.path(), "WEBM");
        assert_eq!((v.width, v.height), (Some(1280), Some(720)));
        assert_eq!(v.duration, Some(1.5));
        assert_eq!(v.codec.as_deref(), Some("VP9"));
        assert_eq!(v.fps.as_deref(), Some("25 fps"));
    }
}

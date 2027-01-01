use std::{
    fs::File,
    io::{self, Read, Seek},
};

type Media = (&'static str, &'static str, &'static str);

pub(super) fn detect(file: &mut File) -> io::Result<Option<Media>> {
    file.rewind()?;
    let mut header = Vec::new();
    file.take(8192).read_to_end(&mut header)?;
    file.rewind()?;
    Ok(sniff_media(&header))
}

fn sniff_media(h: &[u8]) -> Option<Media> {
    use image::ImageFormat::*;
    if let Ok(fmt) = image::guess_format(h) {
        let (name, ext) = match fmt {
            Png => ("PNG", "png"),
            Jpeg => ("JPG", "jpg"),
            Gif => ("GIF", "gif"),
            WebP => ("WEBP", "webp"),
            Bmp => ("BMP", "bmp"),
            Tiff => ("TIFF", "tiff"),
            Ico => ("ICO", "ico"),
            Avif => ("AVIF", "avif"),
            Hdr => ("HDR", "hdr"),
            Tga => ("TGA", "tga"),
            Qoi => ("QOI", "qoi"),
            OpenExr => ("EXR", "exr"),
            Dds => ("DDS", "dds"),
            Pnm => ("PNM", "pnm"),
            Farbfeld => ("FARBFELD", "ff"),
            _ => return None,
        };
        return Some(("image", name, ext));
    }
    if h.get(4..8) == Some(b"ftyp") {
        return Some(match h.get(8..12)? {
            b"heic" | b"heix" | b"mif1" | b"msf1" => ("image", "HEIC", "heic"),
            b"avif" | b"avis" => ("image", "AVIF", "avif"),
            b"qt  " => ("video", "MOV", "mov"),
            b"M4V " => ("video", "M4V", "m4v"),
            b"M4A " => ("audio", "M4A", "m4a"),
            b"isom" | b"iso2" | b"iso4" | b"iso5" | b"iso6" | b"mp41" | b"mp42" | b"avc1"
            | b"dash" => ("video", "MP4", "mp4"),
            _ => return None,
        });
    }
    if h.starts_with(b"RIFF") {
        return match h.get(8..12)? {
            b"AVI " => Some(("video", "AVI", "avi")),
            b"WAVE" => Some(("audio", "WAV", "wav")),
            _ => None,
        };
    }
    if h.starts_with(b"\x1a\x45\xdf\xa3") {
        return Some(if h.windows(4).any(|s| s == b"webm") {
            ("video", "WEBM", "webm")
        } else {
            ("video", "MKV", "mkv")
        });
    }
    for (prefix, media) in [
        (&b"FLV\x01"[..], ("video", "FLV", "flv")),
        (b"fLaC", ("audio", "FLAC", "flac")),
        (b"OggS", ("audio", "OGG", "ogg")),
        (b"ID3", ("audio", "MP3", "mp3")),
        (b"%PDF-", ("doc", "PDF", "pdf")),
        (b"8BPS", ("project", "PSD", "psd")),
        (b"glTF", ("model3d", "GLB", "glb")),
        (b"BLENDER", ("model3d", "BLEND", "blend")),
    ] {
        if h.starts_with(prefix) {
            return Some(media);
        }
    }
    if matches!(h,[0xff,b,..] if b & 0xe0 == 0xe0) {
        return Some(("audio", "MP3", "mp3"));
    }
    // TGA has no fixed prefix. Check the unpaletted header and dimensions.
    if h.len() >= 18
        && h[1] == 0
        && matches!(h[2], 2 | 3 | 10 | 11)
        && h[3..8] == [0; 5]
        && h[12..14] != [0; 2]
        && h[14..16] != [0; 2]
        && matches!(h[16], 8 | 16 | 24 | 32)
    {
        return Some(("image", "TGA", "tga"));
    }
    let text = std::str::from_utf8(h)
        .ok()?
        .trim_start_matches('\u{feff}')
        .trim_start();
    (text.starts_with("<svg") || (text.starts_with("<?xml") && text.contains("<svg")))
        .then_some(("image", "SVG", "svg"))
}

#[test]
fn signatures() {
    for (header, ext) in [
        (&b"    ftypheix"[..], "heic"),
        (b"    ftypqt  ", "mov"),
        (b"    ftypM4A ", "m4a"),
        (b"    ftypmp42", "mp4"),
        (b"RIFF    AVI ", "avi"),
        (b"RIFF    WAVE", "wav"),
        (b"\x1a\x45\xdf\xa3webm", "webm"),
        (b"\x1a\x45\xdf\xa3", "mkv"),
        (b" <?xml?><svg/>", "svg"),
        (b"\x76\x2f\x31\x01", "exr"),
        (b"%PDF-", "pdf"),
        (b"8BPS", "psd"),
        (b"glTF", "glb"),
        (b"BLENDER", "blend"),
        (b"ID3", "mp3"),
    ] {
        assert_eq!(sniff_media(header).unwrap().2, ext)
    }
    for h in [&b""[..], b"MZ", b"    ftyp", b"RIFF", b"arbitrary"] {
        assert!(sniff_media(h).is_none())
    }
}

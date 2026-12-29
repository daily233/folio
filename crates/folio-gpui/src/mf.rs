//! Synchronous source reader, used exclusively on a dedicated MTA worker.
use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::Com::{
            COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize, StructuredStorage::PROPVARIANT,
        },
    },
    core::{GUID, HSTRING},
};

fn aperture(format: &IMFMediaType) -> Option<(u32, u32, u32, u32)> {
    for key in [MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_GEOMETRIC_APERTURE] {
        let mut bytes = [0; size_of::<MFVideoArea>()];
        let mut len = 0;
        // MFVideoArea contains only integers. Blob storage need not be aligned.
        let area = unsafe {
            if format.GetBlob(&key, &mut bytes, Some(&mut len)).is_err()
                || len as usize != bytes.len()
            {
                continue;
            }
            bytes.as_ptr().cast::<MFVideoArea>().read_unaligned()
        };
        return Some((
            area.OffsetX.value.try_into().ok()?,
            area.OffsetY.value.try_into().ok()?,
            area.Area.cx.try_into().ok()?,
            area.Area.cy.try_into().ok()?,
        ));
    }
    None
}
struct Com(bool);
impl Com {
    fn enter() -> anyhow::Result<Self> {
        use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr != RPC_E_CHANGED_MODE {
            hr.ok()?;
        }
        Ok(Self(hr == S_OK || hr == S_FALSE))
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}
struct Media;
impl Drop for Media {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}
struct Locked<'a>(&'a IMFMediaBuffer);
impl Drop for Locked<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Unlock();
        }
    }
}
pub fn stream(
    path: &str,
    start: f64,
    mut send: impl FnMut(u32, u32, Vec<u8>, f64, Option<f64>) -> bool,
) -> anyhow::Result<()> {
    // SAFETY: COM and MF are balanced in reverse order after releasing reader and samples.
    unsafe {
        let _com = Com::enter()?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let _mf = Media;
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs = attrs.unwrap();
        attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), &attrs)?;
        let index = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(index, true)?;
        let ty = MFCreateMediaType()?;
        ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        ty.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        if reader.SetCurrentMediaType(index, None, &ty).is_err() {
            ty.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_ARGB32)?;
            reader.SetCurrentMediaType(index, None, &ty)?;
        }
        let mut format = reader.GetCurrentMediaType(index)?;
        let mut area = aperture(&format);
        let duration = reader
            .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
            .ok()
            .and_then(|v| u64::try_from(&v).ok())
            .map(|v| v as f64 / 1e7)
            .filter(|v| *v > 0.);
        let target = (start * 1e7) as i64;
        if target > 0 {
            // Fresh reader starts at zero. On unseekable MOVs, trim preroll below.
            let _ = reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(target));
        }
        loop {
            let (mut flags, mut stamp, mut sample) = (0, 0, None);
            reader.ReadSample(
                index,
                0,
                None,
                Some(&mut flags),
                Some(&mut stamp),
                Some(&mut sample),
            )?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
            anyhow::ensure!(flags & MF_SOURCE_READERF_ERROR.0 as u32 == 0, "解码失败");
            if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                format = reader.GetCurrentMediaType(index)?;
                area = aperture(&format);
            }
            let Some(sample) = sample else { continue };
            if stamp.saturating_add(200000) < target {
                continue;
            }
            let subtype = format.GetGUID(&MF_MT_SUBTYPE)?;
            anyhow::ensure!(
                subtype == MFVideoFormat_RGB32 || subtype == MFVideoFormat_ARGB32,
                "视频像素格式已更改"
            );
            let dims = format.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (w, h) = ((dims >> 32) as u32, dims as u32);
            anyhow::ensure!(w > 0 && h > 0 && (w as u64 * h as u64) <= 40_000_000);
            let stride = format
                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                .map(|s| s as i32)
                .or_else(|_| MFGetStrideForBitmapInfoHeader(subtype.data1, w))?;
            let buf = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut len) = (std::ptr::null_mut(), 0);
            buf.Lock(&mut data, None, Some(&mut len))?;
            let guard = Locked(&buf);
            anyhow::ensure!(!data.is_null());
            let bytes = std::slice::from_raw_parts(data, len as usize);
            let rect = area.unwrap_or((0, 0, w, h));
            let mut frame = crate::crop::copy_bgra(bytes, (w, h), stride, rect)
                .ok_or_else(|| anyhow::anyhow!("视频裁剪区域或行步长无效"))?;
            let (_, _, w, h) = rect;
            drop(guard);
            if subtype == MFVideoFormat_RGB32 {
                for a in frame.iter_mut().skip(3).step_by(4) {
                    *a = 255;
                }
            }
            if !send(w, h, frame, stamp as f64 / 1e7, duration) {
                break;
            }
        }
        Ok(())
    }
}

/// A separate synchronous source reader on the audio worker. Trim decoder
/// preroll in complete interleaved sample frames before starting the sink.
pub fn duration(path: &str) -> anyhow::Result<f64> {
    // The worker owns the reader and releases it before shutting down MF and COM.
    unsafe {
        let _com = Com::enter()?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let _mf = Media;
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), None)?;
        let v = reader
            .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)?;
        Ok(u64::try_from(&v)? as f64 / 1e7)
    }
}
pub fn audio(
    path: &str,
    start: f64,
    mut send: impl FnMut(u16, u32, Vec<i16>) -> bool,
) -> anyhow::Result<()> {
    unsafe {
        let _com = Com::enter()?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let _mf = Media;
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), None)?;
        let index = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(index, true)?;
        for (kind, bits) in [
            (MFAudioFormat_PCM, 16),
            (MFAudioFormat_PCM, 0),
            (MFAudioFormat_Float, 32),
        ] {
            let ty = MFCreateMediaType()?;
            ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            ty.SetGUID(&MF_MT_SUBTYPE, &kind)?;
            if bits != 0 {
                ty.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, bits)?;
            }
            match reader.SetCurrentMediaType(index, None, &ty) {
                Ok(()) => break,
                Err(e) if kind == MFAudioFormat_Float => return Err(e.into()),
                Err(_) => continue,
            }
        }
        let target = (start * 1e7) as i64;
        if target > 0 {
            // Fresh reader starts at zero. On unseekable MOVs, trim preroll below.
            let _ = reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(target));
        }
        loop {
            let (mut flags, mut stamp, mut sample) = (0, 0, None);
            reader.ReadSample(
                index,
                0,
                None,
                Some(&mut flags),
                Some(&mut stamp),
                Some(&mut sample),
            )?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
            anyhow::ensure!(flags & MF_SOURCE_READERF_ERROR.0 as u32 == 0);
            if sample.is_none() && flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 == 0 {
                continue;
            }
            let format = reader.GetCurrentMediaType(index)?;
            let rate = format.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
            let channels = format.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?;
            anyhow::ensure!((1..=16).contains(&channels) && (8000..=384000).contains(&rate));
            let kind = format.GetGUID(&MF_MT_SUBTYPE)?;
            let bits = format.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)?;
            let float = kind == MFAudioFormat_Float;
            anyhow::ensure!(
                (float && bits == 32)
                    || (kind == MFAudioFormat_PCM && matches!(bits, 16 | 24 | 32))
            );
            let width = bits / 8;
            let Some(sample) = sample else { continue };
            let buf = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut len) = (std::ptr::null_mut(), 0);
            buf.Lock(&mut data, None, Some(&mut len))?;
            let guard = Locked(&buf);
            anyhow::ensure!(!data.is_null() && len % (channels * width) == 0);
            let skip = ((target.saturating_sub(stamp).max(0) as f64 / 1e7) * rate as f64) as usize;
            // Copy while locked. Never hold an MF buffer while waiting on WASAPI.
            let bytes = std::slice::from_raw_parts(data, len as usize);
            let pcm: Vec<_> = bytes
                .chunks_exact(width as usize)
                .skip(skip.saturating_mul(channels as usize))
                .map(|p| sample_i16(p, float))
                .collect();
            drop(guard);
            if !pcm.is_empty() && !send(channels as u16, rate, pcm) {
                break;
            }
        }
        Ok(())
    }
}

// Caller checks the negotiated subtype and width before locking the sample.
fn sample_i16(p: &[u8], float: bool) -> i16 {
    if float {
        (f32::from_le_bytes(p.try_into().unwrap()) * 32768.).round() as i16
    } else {
        i16::from_le_bytes([p[p.len() - 2], p[p.len() - 1]])
    }
}
#[test]
fn negotiated_samples() {
    for p in [&[0, 128][..], &[0, 0, 128], &[0, 0, 0, 128]] {
        assert_eq!(sample_i16(p, false), i16::MIN);
    }
    for (v, expected) in [(1f32, i16::MAX), (-1., i16::MIN), (0.5, 16384)] {
        assert_eq!(sample_i16(&v.to_le_bytes(), true), expected);
    }
}

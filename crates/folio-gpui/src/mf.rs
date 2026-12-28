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
struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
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
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _com = Com;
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
        reader.SetCurrentMediaType(index, None, &ty)?;
        let duration = reader
            .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
            .ok()
            .and_then(|v| u64::try_from(&v).ok())
            .map(|v| v as f64 / 1e7)
            .filter(|v| *v > 0.);
        let target = (start * 1e7) as i64;
        if target > 0 {
            reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(target))?;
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
            let Some(sample) = sample else { continue };
            if stamp.saturating_add(200000) < target {
                continue;
            }
            let format = reader.GetCurrentMediaType(index)?;
            let dims = format.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (w, h) = ((dims >> 32) as u32, dims as u32);
            anyhow::ensure!(w > 0 && h > 0 && (w as u64 * h as u64) <= 40_000_000);
            let stride = format.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or(w * 4) as i32;
            let pitch = stride.unsigned_abs() as usize;
            let buf = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut len) = (std::ptr::null_mut(), 0);
            buf.Lock(&mut data, None, Some(&mut len))?;
            let guard = Locked(&buf);
            anyhow::ensure!(
                !data.is_null() && pitch >= w as usize * 4 && pitch * h as usize <= len as usize
            );
            // Only borrow validated rows while the contiguous sample is locked.
            let bytes = std::slice::from_raw_parts(data, len as usize);
            let mut frame = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h {
                let offset = (if stride < 0 { h - 1 - y } else { y }) as usize * pitch;
                frame.extend_from_slice(&bytes[offset..offset + w as usize * 4]);
            }
            drop(guard);
            for a in frame.iter_mut().skip(3).step_by(4) {
                *a = 255;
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
pub fn audio(
    path: &str,
    start: f64,
    mut send: impl FnMut(u16, u32, Vec<i16>) -> bool,
) -> anyhow::Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _com = Com;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let _mf = Media;
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), None)?;
        let index = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(index, true)?;
        let ty = MFCreateMediaType()?;
        ty.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        ty.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        ty.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        reader.SetCurrentMediaType(index, None, &ty)?;
        let target = (start * 1e7) as i64;
        if target > 0 {
            reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(target))?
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
            let Some(sample) = sample else { continue };
            let format = reader.GetCurrentMediaType(index)?;
            let rate = format.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
            let channels = format.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?;
            anyhow::ensure!(
                (1..=16).contains(&channels)
                    && (8000..=384000).contains(&rate)
                    && format.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)? == 16
            );
            let buf = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut len) = (std::ptr::null_mut(), 0);
            buf.Lock(&mut data, None, Some(&mut len))?;
            let guard = Locked(&buf);
            anyhow::ensure!(!data.is_null() && len % (channels * 2) == 0);
            let skip = ((target.saturating_sub(stamp).max(0) as f64 / 1e7) * rate as f64) as usize;
            // Copy while locked. Never hold an MF buffer while waiting on WASAPI.
            let bytes = std::slice::from_raw_parts(data, len as usize);
            let pcm: Vec<_> = bytes
                .chunks_exact(2)
                .skip(skip.saturating_mul(channels as usize))
                .map(|p| i16::from_le_bytes([p[0], p[1]]))
                .collect();
            drop(guard);
            if !pcm.is_empty() && !send(channels as u16, rate, pcm) {
                break;
            }
        }
        Ok(())
    }
}

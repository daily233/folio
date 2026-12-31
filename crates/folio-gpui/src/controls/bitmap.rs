const BUSY: &str = "剪贴板正被其他程序占用，请稍后重试";
const MEMORY: &str = "图片内存分配失败，建议先保存为 PNG 文件";

fn png(img: &image::RgbaImage) -> anyhow::Result<Vec<u8>> {
    use image::ImageEncoder;
    let mut buf = Vec::new();
    image::codecs::png::PngEncoder::new(&mut buf)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|_| anyhow::anyhow!("图片编码失败，请先保存为 PNG 文件"))?;
    Ok(buf)
}

// BITMAPINFOHEADER followed by positive-height BI_RGB scanlines.
fn dib(w: u32, h: u32, rgba: &[u8], out: &mut [u8]) {
    out[..40].fill(0);
    for (at, n) in [(0, 40u32), (4, w), (8, h), (20, rgba.len() as u32)] {
        out[at..at + 4].copy_from_slice(&n.to_le_bytes());
    }
    out[12] = 1;
    out[14] = 32;
    let stride = w as usize * 4;
    for (src, dst) in rgba
        .rchunks_exact(stride)
        .zip(out[40..].chunks_exact_mut(stride))
    {
        for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            d.copy_from_slice(&[s[2], s[1], s[0], s[3]]);
        }
    }
}
#[test]
fn bitmap_layout() {
    let mut out = [255; 48];
    dib(1, 2, &[1, 2, 3, 4, 5, 6, 7, 8], &mut out);
    assert_eq!(
        &out[..16],
        &[40, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0]
    );
    assert_eq!(out[20], 8);
    assert_eq!(&out[40..], &[7, 6, 5, 8, 3, 2, 1, 4]);
    assert!(BUSY.contains("占用") && MEMORY.contains("内存"));
}
#[test]
fn lossless() {
    let img = image::RgbaImage::from_pixel(2, 3, image::Rgba([11, 22, 33, 44]));
    assert_eq!(
        image::load_from_memory(&png(&img).unwrap())
            .unwrap()
            .to_rgba8(),
        img
    );
}

#[cfg(windows)]
pub(super) fn write(img: image::RgbaImage) -> anyhow::Result<()> {
    use anyhow::{Result, ensure};
    use windows::{
        Win32::{
            Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND},
            System::{DataExchange::*, Memory::*, Ole::CF_DIB},
            UI::WindowsAndMessaging::*,
        },
        core::w,
    };
    struct Owner(HWND);
    impl Drop for Owner {
        fn drop(&mut self) {
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }
    struct Open;
    impl Drop for Open {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }
    struct Block(HGLOBAL);
    impl Drop for Block {
        fn drop(&mut self) {
            unsafe {
                let _ = GlobalFree(Some(self.0));
            }
        }
    }
    impl Block {
        fn new(len: usize, fill: impl FnOnce(&mut [u8])) -> Result<Self> {
            unsafe {
                let block =
                    Self(GlobalAlloc(GMEM_MOVEABLE, len).map_err(|_| anyhow::anyhow!(MEMORY))?);
                let ptr = GlobalLock(block.0);
                ensure!(!ptr.is_null(), MEMORY);
                fill(std::slice::from_raw_parts_mut(ptr.cast(), len));
                // A zero lock count also returns FALSE.
                let _ = GlobalUnlock(block.0);
                Ok(block)
            }
        }
        fn publish(self, format: u32) -> Result<()> {
            unsafe {
                SetClipboardData(format, Some(HANDLE(self.0.0)))
                    .map_err(|_| anyhow::anyhow!("剪贴板写入失败，请先保存为 PNG 文件"))?;
            }
            std::mem::forget(self);
            Ok(())
        }
    }
    let (w, h) = img.dimensions();
    ensure!(w > 0 && h > 0, "图片尺寸无效");
    let bytes = png(&img)?;
    let primary = Block::new(bytes.len(), |dst| dst.copy_from_slice(&bytes))?;
    drop(bytes);
    let compat = if img.as_raw().len() <= 128 * 1024 * 1024 {
        Block::new(40 + img.as_raw().len(), |dst| dib(w, h, img.as_raw(), dst)).ok()
    } else {
        None
    };
    // EmptyClipboard needs a non-null owner even on a background thread.
    unsafe {
        let format = RegisterClipboardFormatW(w!("PNG"));
        ensure!(format != 0, "无法注册 PNG 剪贴板格式");
        let owner = Owner(
            CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!(""),
                Default::default(),
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )
            .map_err(|_| anyhow::anyhow!("无法创建剪贴板窗口"))?,
        );
        for attempt in 0..10 {
            if OpenClipboard(Some(owner.0)).is_ok() {
                let _guard = Open;
                EmptyClipboard().map_err(|_| anyhow::anyhow!(BUSY))?;
                primary.publish(format)?;
                if let Some(block) = compat {
                    let _ = block.publish(CF_DIB.0.into());
                }
                return Ok(());
            }
            if attempt < 9 {
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        }
    }
    anyhow::bail!(BUSY)
}

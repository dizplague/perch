use windows::{
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
            GetDIBits, GetObjectW, HBITMAP, ReleaseDC,
        },
        UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_RESIZETOFIT},
    },
    core::HSTRING,
};

use super::shell::Com;
use crate::clipboard::encode_png;

struct Bitmap(HBITMAP);

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: we own the bitmap and delete it once.
        let _ = unsafe { DeleteObject(self.0.into()) };
    }
}

/// The icon of an app or file, or a thumbnail for pictures, as PNG data.
#[must_use]
pub fn icon_png(target: &str, size: i32) -> Option<Vec<u8>> {
    let _com = Com::new();
    // SAFETY: the string outlives the call, and on success we own the returned bitmap.
    let bitmap = unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
        Bitmap(
            factory
                .GetImage(SIZE { cx: size, cy: size }, SIIGBF_RESIZETOFIT)
                .ok()?,
        )
    };
    let (pixels, width, height) = read_pixels(&bitmap)?;
    encode_png(&pixels, width, height)
}

fn read_pixels(bitmap: &Bitmap) -> Option<(Vec<u8>, u32, u32)> {
    let mut info = BITMAP::default();
    let info_size = i32::try_from(size_of::<BITMAP>()).ok()?;
    // SAFETY: `info` is exactly the size that is passed.
    if unsafe { GetObjectW(bitmap.0.into(), info_size, Some((&raw mut info).cast())) } == 0 {
        return None;
    }
    let (width, height) = (info.bmWidth, info.bmHeight.abs());
    if !(1..=1024).contains(&width) || !(1..=1024).contains(&height) {
        return None;
    }
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: u32::try_from(size_of::<BITMAPINFOHEADER>()).ok()?,
            biWidth: width,
            // Negative: rows from top to bottom.
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let (width, height) = (width.unsigned_abs(), height.unsigned_abs());
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: `pixels` holds `height` rows of `width` 32-bit pixels, as the header states, and the
    // screen context is released right away.
    let lines = unsafe {
        let screen = GetDC(None);
        let lines = GetDIBits(
            screen,
            bitmap.0,
            0,
            height,
            Some(pixels.as_mut_ptr().cast()),
            &raw mut header,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, screen);
        lines
    };
    if u32::try_from(lines).ok()? != height {
        return None;
    }
    to_straight_rgba(&mut pixels);
    Some((pixels, width, height))
}

/// Windows returns blue-green-red with colours already multiplied by alpha; PNG wants neither.
fn to_straight_rgba(pixels: &mut [u8]) {
    let opaque = pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        if opaque {
            // The image has no alpha channel at all.
            pixel[3] = 255;
        } else if pixel[3] != 0 {
            let alpha = u16::from(pixel[3]);
            for colour in &mut pixel[..3] {
                *colour = u8::try_from((u16::from(*colour) * 255 / alpha).min(255)).unwrap_or(255);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_pixels() {
        let mut pixels = [0, 0, 64, 128, 0, 0, 0, 0];
        to_straight_rgba(&mut pixels);
        assert_eq!(pixels, [127, 0, 0, 128, 0, 0, 0, 0]);
        let mut no_alpha = [1, 2, 3, 0];
        to_straight_rgba(&mut no_alpha);
        assert_eq!(no_alpha, [3, 2, 1, 255]);
    }

    #[test]
    fn reads_a_real_icon() {
        let png = icon_png("C:\\Windows\\explorer.exe", 64).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
    }
}

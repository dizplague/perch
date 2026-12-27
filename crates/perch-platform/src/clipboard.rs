//! Reading and writing the clipboard.

use std::{
    borrow::Cow, fs::File, io::BufReader, path::Path, path::PathBuf, thread, time::Duration,
};

use arboard::{Clipboard, ImageData, Set};
use perch_core::{Result, clipboard::Capture, model::Content};

use crate::failed;

/// Saved contents, to be put back later. Formatting such as bold text is not preserved.
pub enum Snapshot {
    Text(String),
    Image(ImageData<'static>),
    Files(Vec<PathBuf>),
    Empty,
}

/// Another program may hold the clipboard for a moment, so try a few times.
fn retry<T>(
    mut operation: impl FnMut(&mut Clipboard) -> Result<T, arboard::Error>,
) -> Result<T, arboard::Error> {
    let mut attempt = 0;
    loop {
        attempt += 1;
        match Clipboard::new().and_then(|mut c| operation(&mut c)) {
            Err(arboard::Error::ClipboardOccupied) if attempt < 5 => {
                thread::sleep(Duration::from_millis(20));
            }
            other => return other,
        }
    }
}

#[must_use]
pub fn text() -> Option<String> {
    retry(Clipboard::get_text).ok()
}

#[must_use]
pub fn snapshot() -> Snapshot {
    retry(|c| {
        if let Ok(files) = c.get().file_list()
            && !files.is_empty()
        {
            return Ok(Snapshot::Files(files));
        }
        match c.get_text() {
            Ok(text) => Ok(Snapshot::Text(text)),
            Err(arboard::Error::ContentNotAvailable) => {
                Ok(c.get_image().map_or(Snapshot::Empty, Snapshot::Image))
            }
            Err(e) => Err(e),
        }
    })
    .unwrap_or(Snapshot::Empty)
}

/// Asks clipboard managers, including Perch and Windows itself, not to record what is set.
fn private(set: Set<'_>) -> Set<'_> {
    #[cfg(windows)]
    {
        use arboard::SetExtWindows;
        set.exclude_from_monitoring()
            .exclude_from_history()
            .exclude_from_cloud()
    }
    #[cfg(not(windows))]
    set
}

pub fn restore(snapshot: &Snapshot) -> Result<()> {
    retry(|c| match snapshot {
        Snapshot::Text(text) => private(c.set()).text(text.as_str()),
        Snapshot::Image(image) => private(c.set()).image(image.clone()),
        Snapshot::Files(files) => private(c.set()).file_list(files),
        Snapshot::Empty => c.clear(),
    })
    .map_err(|e| failed("Cannot restore the clipboard", e))
}

/// `hidden` keeps the contents out of clipboard histories.
pub fn set(content: &Content, hidden: bool) -> Result<()> {
    let image = match content {
        Content::Image(path) => Some(read_png(path)?),
        _ => None,
    };
    retry(|c| {
        let set = if hidden { private(c.set()) } else { c.set() };
        match (content, &image) {
            (Content::Text(text), _) => set.text(text.as_str()),
            (Content::Files(files), _) => set.file_list(files),
            (Content::Image(_), Some(image)) => set.image(image.clone()),
            (Content::Image(_), None) => Ok(()),
        }
    })
    .map_err(|e| failed("Cannot use the clipboard", e))
}

/// Reads the clipboard for the history, only looking at the kinds that are wanted.
#[must_use]
pub fn capture(want_text: bool, want_images: bool, want_files: bool) -> Option<Capture> {
    retry(|c| {
        if let Ok(files) = c.get().file_list()
            && !files.is_empty()
        {
            let files = files
                .into_iter()
                .map(|f| f.to_string_lossy().into_owned())
                .collect();
            return Ok(want_files.then_some(Capture::Files(files)));
        }
        if want_text {
            match c.get_text() {
                Ok(text) => return Ok(Some(Capture::Text(text))),
                Err(arboard::Error::ContentNotAvailable) => {}
                Err(e) => return Err(e),
            }
        }
        if want_images {
            match c.get_image() {
                Ok(image) => return Ok(write_png(&image).map(Capture::Image)),
                Err(arboard::Error::ContentNotAvailable) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(None)
    })
    .inspect_err(|e| log::debug!("clipboard not captured: {e}"))
    .ok()
    .flatten()
}

fn write_png(image: &ImageData) -> Option<Vec<u8>> {
    encode_png(
        &image.bytes,
        u32::try_from(image.width).ok()?,
        u32::try_from(image.height).ok()?,
    )
}

pub(crate) fn encode_png(rgba: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(out)
}

fn read_png(path: &Path) -> Result<ImageData<'static>> {
    let error = |e: &dyn std::fmt::Display| failed("Cannot read the saved image", e);
    let file = File::open(path).map_err(|e| error(&e))?;
    let mut reader = png::Decoder::new(BufReader::new(file))
        .read_info()
        .map_err(|e| error(&e))?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| error(&"it is too large"))?;
    let mut bytes = vec![0; size];
    let info = reader.next_frame(&mut bytes).map_err(|e| error(&e))?;
    // Only files written by `encode_png` are stored.
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(error(&"unexpected format"));
    }
    bytes.truncate(info.buffer_size());
    Ok(ImageData {
        width: info.width as usize,
        height: info.height as usize,
        bytes: Cow::Owned(bytes),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_survive_a_round_trip() {
        let path = std::env::temp_dir().join(format!("perch-png-{}.png", std::process::id()));
        let pixels = [255, 0, 0, 255, 0, 255, 0, 128];
        std::fs::write(&path, encode_png(&pixels, 2, 1).unwrap()).unwrap();
        let image = read_png(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            (image.width, image.height, &*image.bytes),
            (2, 1, &pixels[..])
        );
    }
}

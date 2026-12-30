//! Pictures: small copies drawn with half blocks in the chat, and those pasted from the clipboard.
use crate::text::{Seg, ink};
use anyhow::{Context, Result};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{DynamicImage, ImageFormat, codecs::jpeg::JpegEncoder, imageops::FilterType};
use phx_domain::session;
use ratatui::style::Color;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Cursor;

/// What the models accept for one picture.
const MAX_BYTES: usize = 3_500_000;
const MAX_SIDE: u32 = 2000;

/// `cells`: the colours of the top and the bottom half of each one.
#[derive(Clone, Debug, PartialEq)]
pub struct Thumb {
    cells: Vec<Vec<(Color, Color)>>,
    pub width: u32,
    pub height: u32,
}

impl Thumb {
    fn new(picture: &DynamicImage, cols: u32, max_rows: u32) -> Self {
        let (width, height) = (picture.width(), picture.height());
        // A cell is about twice as tall as it is wide, and holds two pixels.
        let ratio = f64::from(height) / f64::from(width.max(1));
        let rows = ((f64::from(cols) * ratio / 2.0).round() as u32).clamp(2, max_rows);
        let small = picture.resize_exact(cols, rows * 2, FilterType::Triangle).to_rgb8();
        let color = |x, y| {
            let [r, g, b] = small.get_pixel(x, y).0;
            Color::Rgb(r, g, b)
        };
        let cells = (0..rows).map(|r| (0..cols).map(|c| (color(c, r * 2), color(c, r * 2 + 1))).collect()).collect();
        Self { cells, width, height }
    }

    pub fn rows(&self, cols: usize) -> impl Iterator<Item = Vec<Seg>> {
        self.cells.iter().map(move |r| r.iter().take(cols).map(|(top, below)| ink("▀", *top).bg(*below)).collect())
    }

    /// Of a picture in an answer.
    pub fn of_answer(bytes: &[u8]) -> Option<Self> {
        Some(Self::new(&image::load_from_memory(bytes).ok()?, 48, 14))
    }

    /// Of a picture sent in a message.
    pub fn of_message(image: &session::Image) -> Option<Self> {
        Some(Self::new(&image::load_from_memory(&STANDARD.decode(&image.data).ok()?).ok()?, 36, 12))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Preview {
    Missing,
    /// There, but not a picture phx can draw.
    Unreadable,
    Ready(Thumb),
}

/// The previews made so far. Drawing asks for one; the loop makes those asked for and draws again.
#[derive(Default)]
pub struct Previews {
    made: HashMap<String, Option<Preview>>,
    wanted: RefCell<Vec<String>>,
    /// Grows with each one that is ready.
    pub version: usize,
}

impl Previews {
    pub fn get(&self, key: &str) -> Option<&Preview> {
        let made = self.made.get(key);
        if made.is_none() && !self.wanted.borrow().iter().any(|k| k == key) {
            self.wanted.borrow_mut().push(key.into());
        }
        made?.as_ref()
    }

    /// Those to make now.
    pub fn take_wanted(&mut self) -> Vec<String> {
        let wanted = self.wanted.take();
        self.made.extend(wanted.iter().map(|k| (k.clone(), None)));
        wanted
    }

    pub fn ready(&mut self, key: String, preview: Preview) {
        self.made.insert(key, Some(preview));
        self.version += 1;
    }
}

/// A picture to send with the next message.
#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    pub image: session::Image,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
}

impl Attachment {
    /// One too big for the models, or in a format they do not read, is converted.
    pub fn new(bytes: Vec<u8>) -> Result<Self> {
        let format = image::guess_format(&bytes).context("this is not a picture phx can read")?;
        let picture = image::load_from_memory_with_format(&bytes, format).context("could not read the picture")?;
        let (width, height) = (picture.width(), picture.height());
        let mut out = Cursor::new(vec![]);
        let accepted = matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif);
        let (data, format) = if bytes.len() > MAX_BYTES {
            let small = picture.thumbnail(MAX_SIDE.min(width), MAX_SIDE.min(height)).to_rgb8();
            small.write_with_encoder(JpegEncoder::new_with_quality(&mut out, 85))?;
            (out.into_inner(), ImageFormat::Jpeg)
        } else if accepted {
            (bytes, format)
        } else {
            picture.write_to(&mut out, ImageFormat::Png)?;
            (out.into_inner(), ImageFormat::Png)
        };
        let image = session::Image { mime: format.to_mime_type().into(), data: STANDARD.encode(&data) };
        Ok(Self { image, width, height, bytes: data.len() })
    }

    pub fn size(&self) -> String {
        match self.bytes as f64 {
            n if n > 1e6 => format!("{:.1} MB", n / 1e6),
            n => format!("{:.0} KB", n / 1e3),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::width_of;

    fn picture(format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(vec![]);
        DynamicImage::new_rgb8(40, 20).write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn sends_what_the_models_read() {
        assert_eq!(Attachment::new(picture(ImageFormat::Png)).unwrap().image.mime, "image/png");
        let bmp = Attachment::new(picture(ImageFormat::Bmp)).unwrap();
        assert_eq!((bmp.image.mime.as_str(), bmp.width, bmp.height), ("image/png", 40, 20));
        assert!(Attachment::new(b"text".to_vec()).is_err());
    }

    #[test]
    fn a_preview_is_asked_for_once() {
        let mut all = Previews::default();
        assert!(all.get("a").is_none() && all.get("a").is_none());
        assert_eq!(all.take_wanted(), ["a"]);
        assert!(all.get("a").is_none() && all.take_wanted().is_empty());
        all.ready("a".into(), Preview::Ready(Thumb::of_answer(&picture(ImageFormat::Png)).unwrap()));
        let Some(Preview::Ready(thumb)) = all.get("a") else { panic!("ready") };
        assert_eq!((thumb.rows(100).count(), width_of(&thumb.rows(10).next().unwrap())), (12, 10));
    }
}

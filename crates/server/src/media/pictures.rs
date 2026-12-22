//! Uploaded pictures: what they are, how they are stored, and the smaller versions pages use.

use crate::error::{Error, Result};
use baihu_core::crop::Crop;
use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
use image::metadata::Orientation;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, imageops::FilterType};
use std::io::Cursor;

const LONGEST_SIDE: u32 = 2560;
const STORED_QUALITY: u8 = 92;
const SHOWN_QUALITY: u8 = 90;
/// Files under this size are kept as they are when they hold no camera metadata.
const SMALL: usize = 500 * 1024;

/// Recognises a file by its first bytes; names and declared types are not trusted.
pub fn sniff(bytes: &[u8]) -> Option<&'static str> {
    let starts = |prefix: &[u8]| bytes.starts_with(prefix);
    Some(match bytes {
        _ if starts(&[0xff, 0xd8, 0xff]) => "image/jpeg",
        _ if starts(b"\x89PNG\r\n\x1a\n") => "image/png",
        _ if starts(b"GIF8") => "image/gif",
        _ if starts(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") => "image/webp",
        _ if starts(b"%PDF-") => "application/pdf",
        _ if starts(b"ID3") => "audio/mpeg",
        [0xff, second, ..] if second & 0xe0 == 0xe0 && second & 0x06 != 0 => "audio/mpeg",
        _ => return None,
    })
}

pub fn extension(mime: &str) -> &'static str {
    match mime {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "application/pdf" => "pdf",
        "audio/mpeg" => "mp3",
        _ => "bin",
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    pub width: u32,
    pub height: u32,
    pub animated: bool,
}

fn animated(bytes: &[u8], mime: &str) -> bool {
    match mime {
        "image/gif" => {
            GifDecoder::new(Cursor::new(bytes)).is_ok_and(|decoder| decoder.into_frames().take(2).filter(|frame| frame.is_ok()).count() > 1)
        }
        "image/webp" => WebPDecoder::new(Cursor::new(bytes)).is_ok_and(|decoder| decoder.has_animation()),
        "image/png" => PngDecoder::new(Cursor::new(bytes)).is_ok_and(|decoder| decoder.is_apng().unwrap_or(false)),
        _ => false,
    }
}

/// Size as shown, with the camera's rotation applied.
pub fn shape(bytes: &[u8]) -> Option<Shape> {
    let mime = sniff(bytes).filter(|mime| mime.starts_with("image/"))?;
    let mut decoder = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    let turned = matches!(
        decoder.orientation().ok()?,
        Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH
    );
    let (width, height) = if turned { (height, width) } else { (width, height) };
    Some(Shape { width, height, animated: animated(bytes, mime) })
}

/// Decodes a picture upright. Refuses ones that would take unreasonable memory.
fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    let unreadable = |_| Error::invalid("讀不出這張圖片，檔案可能壞掉了。請用 JPEG、PNG、WebP 或 GIF。");
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_000);
    limits.max_image_height = Some(16_000);
    limits.max_alloc = Some(400 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(unreadable)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    picture.apply_orientation(orientation);
    Ok(picture)
}

pub fn encode_webp(picture: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = image_webp::WebPEncoder::new(&mut out);
    let mut params = image_webp::EncoderParams::default();
    params.use_lossy = true;
    params.lossy_quality = quality;
    encoder.set_params(params);
    let (width, height) = (picture.width(), picture.height());
    let opaque = !picture.color().has_alpha() || picture.to_rgba8().pixels().all(|pixel| pixel.0[3] == 255);
    let encoded = if opaque {
        encoder.encode(picture.to_rgb8().as_raw(), width, height, image_webp::ColorType::Rgb8)
    } else {
        encoder.encode(picture.to_rgba8().as_raw(), width, height, image_webp::ColorType::Rgba8)
    };
    encoded.map_err(Error::internal)?;
    Ok(out)
}

pub fn encode_jpeg(picture: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality).encode_image(&picture.to_rgb8())?;
    Ok(out)
}

pub struct Stored {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    pub shape: Shape,
}

/// Prepares an upload for keeping: turned upright, shrunk to a sensible size and without the
/// camera's metadata, which can include where a photo was taken. Animations are left alone.
pub fn store(bytes: Vec<u8>) -> Result<Stored> {
    let mime = sniff(&bytes).filter(|mime| mime.starts_with("image/"));
    let mime = mime.ok_or_else(|| Error::invalid("這不是能用的圖片。請用 JPEG、PNG、WebP 或 GIF。"))?;
    let known = shape(&bytes).ok_or_else(|| Error::invalid("讀不出這張圖片，檔案可能壞掉了。"))?;
    let picture = decode(&bytes)?;
    let plain = mime != "image/jpeg" && !bytes.windows(4).any(|part| part == b"EXIF" || part == b"eXIf");
    if known.animated || (plain && bytes.len() <= SMALL && known.width.max(known.height) <= LONGEST_SIDE) {
        return Ok(Stored { bytes, mime, shape: known });
    }
    let picture = if picture.width().max(picture.height()) > LONGEST_SIDE {
        picture.resize(LONGEST_SIDE, LONGEST_SIDE, FilterType::CatmullRom)
    } else {
        picture
    };
    let shape = Shape { width: picture.width(), height: picture.height(), animated: false };
    Ok(Stored { bytes: encode_webp(&picture, STORED_QUALITY)?, mime: "image/webp", shape })
}

/// A smaller version of a stored picture, cut to a frame when `frame` has a crop and a ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Variant {
    pub width: u32,
    pub frame: Option<(Crop, f64)>,
}

impl Variant {
    /// Part of the address of the picture, so every crop has its own.
    pub fn key(self) -> String {
        match self.frame {
            None => format!("w{}", self.width),
            Some((crop, ratio)) => format!("w{}r{ratio:.3}x{:.2}y{:.2}z{:.3}", self.width, crop.x, crop.y, crop.scale),
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        let rest = key.strip_prefix('w')?;
        let Some((width, rest)) = rest.split_once('r') else {
            return Some(Self { width: rest.parse().ok()?, frame: None });
        };
        let (ratio, rest) = rest.split_once('x')?;
        let (x, rest) = rest.split_once('y')?;
        let (y, scale) = rest.split_once('z')?;
        let crop = Crop::new(x.parse().ok()?, y.parse().ok()?, scale.parse().ok()?);
        Some(Self { width: width.parse().ok()?, frame: Some((crop, ratio.parse().ok()?)) })
    }

    pub fn render(self, bytes: &[u8]) -> Result<Vec<u8>> {
        let picture = self.cut(&decode(bytes)?);
        encode_webp(&picture, SHOWN_QUALITY)
    }

    pub fn cut(self, picture: &DynamicImage) -> DynamicImage {
        let (width, height) = (picture.width(), picture.height());
        let Some((crop, ratio)) = self.frame else {
            let target = self.width.min(width).max(1);
            let scaled = (f64::from(height) * f64::from(target) / f64::from(width)).round().max(1.0) as u32;
            return picture.resize_exact(target, scaled, FilterType::CatmullRom);
        };
        let [left, top, w, h] = crop.region(width.into(), height.into(), ratio);
        let part = picture.crop_imm(left.round() as u32, top.round() as u32, (w.round() as u32).max(1), (h.round() as u32).max(1));
        // Never larger than the source: the browser scales up just as well.
        let target = self.width.min(part.width()).max(1);
        part.resize_exact(target, (f64::from(target) / ratio).round().max(1.0) as u32, FilterType::CatmullRom)
    }
}

pub fn open(bytes: &[u8]) -> Result<DynamicImage> {
    decode(bytes)
}

/// Whether the format is one the server can make smaller versions of.
pub fn resizable(mime: &str) -> bool {
    ImageFormat::from_mime_type(mime).is_some_and(|format| format.reading_enabled())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    fn picture(width: u32, height: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| Rgb([(x * 255 / width) as u8, (y * 255 / height) as u8, 90])))
    }

    fn file(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        picture.write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn recognises_files() {
        for (format, mime) in [
            (ImageFormat::Png, "image/png"),
            (ImageFormat::Jpeg, "image/jpeg"),
            (ImageFormat::Gif, "image/gif"),
            (ImageFormat::WebP, "image/webp"),
        ] {
            let bytes = file(&picture(40, 20), format);
            assert_eq!(sniff(&bytes), Some(mime));
            assert_eq!(shape(&bytes), Some(Shape { width: 40, height: 20, animated: false }));
        }
        assert_eq!(sniff(b"%PDF-1.7"), Some("application/pdf"));
        assert_eq!(sniff(b"ID3\x04"), Some("audio/mpeg"));
        assert_eq!(sniff(&[0xff, 0xfb, 0x90]), Some("audio/mpeg"));
        for bad in [&b"<?php"[..], b"", b"<svg", b"RIFFxxxxWAVE"] {
            assert_eq!(sniff(bad), None);
        }
    }

    #[test]
    fn stores_photos_smaller_and_without_metadata() {
        let stored = store(file(&picture(4000, 2000), ImageFormat::Jpeg)).unwrap();
        assert_eq!((stored.mime, stored.shape.width, stored.shape.height), ("image/webp", 2560, 1280));
        let small = file(&picture(40, 20), ImageFormat::Png);
        assert_eq!(store(small.clone()).unwrap().bytes, small);
        assert!(store(b"<?php system($_GET['c']);".to_vec()).is_err());
        assert!(store(b"\x89PNG\r\n\x1a\nbroken".to_vec()).is_err());
    }

    /// A JPEG whose metadata says "turn 90° clockwise" comes out upright.
    #[test]
    fn turns_photos_upright() {
        let plain = file(&picture(60, 20), ImageFormat::Jpeg);
        let exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
        let mut turned = plain[..2].to_vec();
        turned.extend([0xff, 0xe1]);
        turned.extend((exif.len() as u16 + 2).to_be_bytes());
        turned.extend(exif);
        turned.extend(&plain[2..]);
        assert_eq!(shape(&turned).map(|s| (s.width, s.height)), Some((20, 60)));
        let stored = store(turned).unwrap();
        assert_eq!((stored.shape.width, stored.shape.height), (20, 60));
        assert!(!stored.bytes.windows(4).any(|part| part == b"Exif"));
    }

    #[test]
    fn variants() {
        let cover = Variant { width: 480, frame: Some((Crop::new(50.0, 100.0, 1.0), 4.0)) };
        assert_eq!(Variant::parse(&cover.key()), Some(cover));
        assert_eq!(Variant::parse("w640"), Some(Variant { width: 640, frame: None }));
        for bad in ["", "640", "wx", "w1r4", "w1r4x5y6"] {
            assert_eq!(Variant::parse(bad), None, "{bad}");
        }
        let cut = cover.cut(&picture(1600, 900));
        assert_eq!((cut.width(), cut.height()), (480, 120));
        // The bottom of the picture has the most green.
        assert!(cut.to_rgb8().get_pixel(10, 110).0[1] > 230);
        assert_eq!(cover.cut(&picture(100, 100)).width(), 100, "never larger than the source");
        assert!(sniff(&cover.render(&file(&picture(800, 400), ImageFormat::Png)).unwrap()) == Some("image/webp"));
    }
}

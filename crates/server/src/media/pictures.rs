//! Uploaded pictures: what they are, how they are stored, and the smaller versions pages use.

use crate::error::{Error, Result};
use baihu_core::crop::Crop;
use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
use image::metadata::Orientation;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbImage, RgbaImage, imageops::FilterType};
use image_webp::{ColorType, EncoderParams, WebPEncoder};
use std::io::{Cursor, Read};
use std::path::Path;

const LONGEST_SIDE: u32 = 2560;
/// How good a picture is as a JPEG and as a WebP. The two encoders count differently.
type Quality = [u8; 2];
const STORED: Quality = [92, 92];
const SHOWN: Quality = [85, 90];
/// Files under this size are kept as they are when they hold no camera metadata.
const SMALL: usize = 500 * 1024;
/// Begins the address of every smaller version. Browsers keep those for a year, so a change to
/// how they are made needs another one.
const MADE: &str = "v2";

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

fn shines_through(picture: &DynamicImage) -> bool {
    picture.color().has_alpha() && picture.to_rgba8().pixels().any(|pixel| pixel.0[3] < 255)
}

/// JPEG keeps a sky much smoother than the WebP encoder here does, which is only for pictures
/// that something shines through.
fn encode(picture: &DynamicImage, [jpeg, webp]: Quality) -> Result<Vec<u8>> {
    if shines_through(picture) { encode_webp(picture, webp) } else { encode_jpeg(picture, jpeg) }
}

/// Whether the beginning of its file tells that nothing shines through a stored picture.
pub fn opaque(path: &Path) -> bool {
    let mut start = Vec::new();
    let read = std::fs::File::open(path).and_then(|file| file.take(32).read_to_end(&mut start));
    read.is_ok() && says_opaque(&start)
}

fn says_opaque(start: &[u8]) -> bool {
    let flag = |at: usize| start.get(at).is_some_and(|byte| byte & 0x10 == 0);
    match (sniff(start), start.get(12..16)) {
        (Some("image/jpeg"), _) | (Some("image/webp"), Some(b"VP8 ")) => true,
        (Some("image/webp"), Some(b"VP8X")) => flag(20),
        (Some("image/webp"), Some(b"VP8L")) => flag(24),
        _ => false,
    }
}

fn lossy(pixels: &[u8], width: u32, height: u32, colours: ColorType, quality: u8) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = WebPEncoder::new(&mut out);
    let mut params = EncoderParams::default();
    params.use_lossy = true;
    params.lossy_quality = quality;
    encoder.set_params(params);
    encoder.encode(pixels, width, height, colours).map_err(Error::internal)?;
    Ok(out)
}

/// WebP pictures consist of blocks of 16 × 16 pixels. The encoder leaves what is missing in the
/// last ones empty, which is green and stains the edge, and with an odd size it even forgets the
/// last pixels. So it gets whole blocks, filled up with the edge, and the size is put right
/// afterwards.
fn whole_blocks(picture: &RgbImage, quality: u8) -> Result<Vec<u8>> {
    let (width, height) = picture.dimensions();
    let filled = RgbImage::from_fn(width.next_multiple_of(16), height.next_multiple_of(16), |x, y| {
        *picture.get_pixel(x.min(width - 1), y.min(height - 1))
    });
    let mut file = lossy(filled.as_raw(), filled.width(), filled.height(), ColorType::Rgb8, quality)?;
    // It stands behind the 12 bytes of the file, 8 of the chunk and 6 of the frame.
    for (at, size) in [(26, width), (28, height)] {
        file[at..at + 2].copy_from_slice(&(size as u16).to_le_bytes());
    }
    Ok(file)
}

pub fn encode_webp(picture: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let colours = whole_blocks(&picture.to_rgb8(), quality)?;
    if !shines_through(picture) {
        return Ok(colours);
    }
    // What can be seen through has a chunk of its own, in front of the one with the colours.
    let mut file = lossy(picture.to_rgba8().as_raw(), picture.width(), picture.height(), ColorType::Rgba8, quality)?;
    let mut at = 12;
    while file.get(at..at + 4).is_some_and(|name| name != b"VP8 ") {
        let size = u32::from_le_bytes([file[at + 4], file[at + 5], file[at + 6], file[at + 7]]);
        at += 8 + size.next_multiple_of(2) as usize;
    }
    file.truncate(at);
    file.extend(&colours[12..]);
    let size = file.len() as u32 - 8;
    file[4..8].copy_from_slice(&size.to_le_bytes());
    Ok(file)
}

/// Keeps every pixel as it is. For drawings with few colours this is a lot smaller than what the
/// other encoder makes of them, and takes longer.
pub fn exactly(picture: &RgbaImage) -> Result<Vec<u8>> {
    let mut params = webp::WebPConfig::new().map_err(|()| Error::internal("no settings for WebP"))?;
    (params.lossless, params.exact, params.quality, params.method) = (1, 1, 100.0, 6);
    let encoder = webp::Encoder::from_rgba(picture.as_raw(), picture.width(), picture.height());
    encoder.encode_advanced(&params).map(|file| file.to_vec()).map_err(|error| Error::internal(format!("{error:?}")))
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
    let bytes = encode(&picture, STORED)?;
    Ok(Stored { mime: sniff(&bytes).unwrap_or(mime), bytes, shape })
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
            None => format!("{MADE}w{}", self.width),
            Some((crop, ratio)) => format!("{MADE}w{}r{ratio:.3}x{:.2}y{:.2}z{:.3}", self.width, crop.x, crop.y, crop.scale),
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        let rest = key.strip_prefix(MADE)?.strip_prefix('w')?;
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
        encode(&self.cut(&decode(bytes)?), SHOWN)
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
        assert_eq!((stored.mime, stored.shape.width, stored.shape.height), ("image/jpeg", 2560, 1280));
        let mut glass = picture(4000, 2000).to_rgba8();
        glass.put_pixel(9, 9, image::Rgba([0; 4]));
        let glass = store(file(&DynamicImage::ImageRgba8(glass), ImageFormat::Png)).unwrap();
        assert_eq!((glass.mime, glass.shape), ("image/webp", stored.shape));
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
    fn edges_keep_their_colours() {
        let off = |a: &DynamicImage, b: &DynamicImage, x: u32, y: u32| {
            use image::GenericImageView;
            a.get_pixel(x, y).0.into_iter().zip(b.get_pixel(x, y).0).map(|(a, b)| u32::from(a.abs_diff(b))).max().unwrap()
        };
        for (width, height) in [(64, 48), (65, 49), (79, 63), (72, 56), (33, 1), (1, 1)] {
            let full = DynamicImage::ImageRgb8(RgbImage::from_pixel(width, height, Rgb([200, 120, 190])));
            let clear = |x: u32, y: u32| image::Rgba([200, 120, 190, if (x + y).is_multiple_of(40) { 0 } else { 255 }]);
            let glass = DynamicImage::ImageRgba8(image::RgbaImage::from_fn(width, height, clear));
            let veiled = DynamicImage::ImageRgba8(full.to_rgba8());
            for (picture, bytes, mime, solid) in [
                (&full, encode(&full, SHOWN), "image/jpeg", true),
                (&full, encode(&veiled, SHOWN), "image/jpeg", true),
                (&full, encode_webp(&full, 90), "image/webp", true),
                (&glass, encode(&glass, SHOWN), "image/webp", false),
            ] {
                let bytes = bytes.unwrap();
                assert_eq!((sniff(&bytes), says_opaque(&bytes)), (Some(mime), solid));
                assert_eq!(shape(&bytes), Some(Shape { width, height, animated: false }));
                let shown = decode(&bytes).unwrap();
                let worst = (0..width).flat_map(|x| (0..height).map(move |y| (x, y))).map(|(x, y)| off(picture, &shown, x, y)).max();
                assert!(worst <= Some(6), "{mime} {width} × {height}: {worst:?}");
            }
        }
    }

    #[test]
    fn variants() {
        let cover = Variant { width: 480, frame: Some((Crop::new(50.0, 100.0, 1.0), 4.0)) };
        assert_eq!(Variant::parse(&cover.key()), Some(cover));
        assert_eq!(Variant::parse("v2w640"), Some(Variant { width: 640, frame: None }));
        for bad in ["", "640", "w640", "v2", "v2wx", "v2w1r4", "v2w1r4x5y6"] {
            assert_eq!(Variant::parse(bad), None, "{bad}");
        }
        let cut = cover.cut(&picture(1600, 900));
        assert_eq!((cut.width(), cut.height()), (480, 120));
        // The bottom of the picture has the most green.
        assert!(cut.to_rgb8().get_pixel(10, 110).0[1] > 230);
        assert_eq!(cover.cut(&picture(100, 100)).width(), 100, "never larger than the source");
        assert_eq!(sniff(&cover.render(&file(&picture(800, 400), ImageFormat::Png)).unwrap()), Some("image/jpeg"));
    }
}

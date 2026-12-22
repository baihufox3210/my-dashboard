//! Pictures for link previews, 1200 × 630.

use super::pictures::{self, Variant, encode_jpeg};
use super::{font, moon};
use crate::error::{Error, Result};
use ab_glyph::{Font, FontRef, Glyph, PxScale, ScaleFont, point};
use baihu_core::crop::Crop;
use baihu_core::sky::{Sky, rgb};
use baihu_core::text::{is_cjk, is_cjk_punctuation};
use image::{DynamicImage, Rgb, RgbImage, imageops};

const WIDTH: u32 = 1200;
const HEIGHT: u32 = 630;

/// A cover cut to the shape of a preview, around the part chosen for the site.
pub fn from_cover(bytes: &[u8], crop: Crop) -> Result<Vec<u8>> {
    let ratio = f64::from(WIDTH) / f64::from(HEIGHT);
    let cut = Variant { width: WIDTH, frame: Some((Crop::new(crop.x, crop.y, 1.0), ratio)) }.cut(&pictures::open(bytes)?);
    encode_jpeg(&cut, 84)
}

/// For pages without a picture: the title next to the moon as it was when the post came out.
pub fn from_title(title: &str, site: &str, phase: f64) -> Result<Vec<u8>> {
    let palette = Sky::Night.palette();
    let (sky, ink, soft) = (rgb(palette.sky), rgb(palette.ink), rgb(palette.soft));
    let mut card = RgbImage::from_pixel(WIDTH, HEIGHT, Rgb(sky));
    let disc = moon::draw(moon::step(phase), 380);
    for (x, y, light) in disc.enumerate_pixels() {
        let pixel = card.get_pixel_mut(x + 70, y + 125);
        for channel in &mut pixel.0 {
            let (a, b) = (u32::from(*channel), u32::from(light.0[0]));
            *channel = (255 - (255 - a) * (255 - b) / 255) as u8;
        }
    }
    let font = FontRef::try_from_slice(font::full()).map_err(Error::internal)?;
    let (left, room) = (520.0, 610.0);
    let mut size = 68.0;
    let mut lines = wrap(&font, title, size, room);
    while lines.len() > 4 && size > 40.0 {
        size -= 6.0;
        lines = wrap(&font, title, size, room);
    }
    if lines.len() > 5 {
        lines.truncate(5);
        if let Some(last) = lines.last_mut() {
            last.pop();
            last.push('…');
        }
    }
    let line_height = size * 1.42;
    let mut baseline = (HEIGHT as f32 - line_height * lines.len() as f32) / 2.0 + size * 0.98;
    for line in &lines {
        write(&mut card, &font, line, size, left, baseline, ink);
        baseline += line_height;
    }
    write(&mut card, &font, site, 28.0, left, 560.0, soft);
    encode_jpeg(&DynamicImage::ImageRgb8(card), 88)
}

pub fn preview_size(bytes: &[u8]) -> Result<Vec<u8>> {
    let picture = pictures::open(bytes)?;
    encode_jpeg(&picture.resize(600, 600, imageops::FilterType::CatmullRom), 86)
}

fn advance(font: &FontRef, c: char, size: f32) -> f32 {
    let scaled = font.as_scaled(PxScale::from(size));
    scaled.h_advance(font.glyph_id(c))
}

/// Breaks between any two Chinese characters and between words, never before closing punctuation.
fn wrap(font: &FontRef, text: &str, size: f32, room: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut width = 0.0;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let mut word = String::from(c);
        while let Some(&next) = chars.peek() {
            let joined = !is_cjk(c) && !c.is_whitespace() && !is_cjk(next) && !next.is_whitespace();
            if !(joined || (is_cjk_punctuation(next) && !matches!(next, '「' | '『' | '（' | '《' | '〈'))) {
                break;
            }
            word.push(next);
            chars.next();
        }
        let needed: f32 = word.chars().map(|c| advance(font, c, size)).sum();
        if width + needed > room && !line.is_empty() {
            lines.push(std::mem::take(&mut line).trim_end().to_owned());
            width = 0.0;
            if word.trim().is_empty() {
                continue;
            }
        }
        line.push_str(&word);
        width += needed;
    }
    if !line.trim().is_empty() {
        lines.push(line.trim_end().to_owned());
    }
    lines
}

fn write(card: &mut RgbImage, font: &FontRef, text: &str, size: f32, left: f32, baseline: f32, colour: [u8; 3]) {
    let scale = PxScale::from(size);
    let mut x = left;
    for c in text.chars() {
        let glyph: Glyph = font.glyph_id(c).with_scale_and_position(scale, point(x, baseline));
        x += advance(font, c, size);
        let Some(outline) = font.outline_glyph(glyph) else { continue };
        let bounds = outline.px_bounds();
        outline.draw(|gx, gy, coverage| {
            let (px, py) = (bounds.min.x as i64 + i64::from(gx), bounds.min.y as i64 + i64::from(gy));
            if px < 0 || py < 0 || px >= i64::from(WIDTH) || py >= i64::from(HEIGHT) {
                return;
            }
            let pixel = card.get_pixel_mut(px as u32, py as u32);
            for (channel, ink) in pixel.0.iter_mut().zip(colour) {
                let mixed = f32::from(*channel) + (f32::from(ink) - f32::from(*channel)) * coverage.clamp(0.0, 1.0);
                *channel = mixed.round() as u8;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_chinese_and_words() {
        let font = FontRef::try_from_slice(font::full()).unwrap();
        let lines = wrap(&font, "把 Discord bot 從輪詢改成事件驅動，然後呢？", 60.0, 400.0);
        assert!(lines.len() > 2, "{lines:?}");
        assert!(lines.iter().all(|line| !line.starts_with(['，', '？', ' '])), "{lines:?}");
        assert!(lines.iter().any(|line| line.contains("Discord")), "words stay whole: {lines:?}");
        assert!(wrap(&font, "", 60.0, 400.0).is_empty());
    }

    #[test]
    fn cards_have_the_right_size() {
        let size = |bytes: &[u8]| pictures::shape(bytes).map(|s| (s.width, s.height));
        assert_eq!(size(&from_title("116 成大資工特選心得", "baihu", 0.4).unwrap()), Some((WIDTH, HEIGHT)));
        let mut cover = std::io::Cursor::new(Vec::new());
        DynamicImage::new_rgb8(1600, 1200).write_to(&mut cover, image::ImageFormat::Png).unwrap();
        assert_eq!(size(&from_cover(cover.get_ref(), Crop::default()).unwrap()), Some((WIDTH, HEIGHT)));
    }

    #[test]
    #[ignore = "writes a sample to look at"]
    fn sample() {
        let target = std::env::var("CARD").unwrap();
        std::fs::write(target, from_title("把 Discord bot 從輪詢改成事件驅動的一些心得", "Baihu Personal Website", 0.38).unwrap()).unwrap();
    }
}

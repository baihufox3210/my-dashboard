//! The moon as it looks tonight, lit from the side the sun is on.
//!
//! The surface comes from a public-domain map (USGS Astrogeology and NASA's Clementine mission).
//! The picture is white light, and what is behind it shines through where the light is weak, so
//! the unlit part disappears the way it does outside. Pages show it like any other picture:
//! browsers do not agree on how to blend one or to cut it out by its brightness.

use crate::app::App;
use crate::error::Result;
use crate::media::pictures::exactly;
use image::{GrayImage, Luma, Rgba, RgbaImage};
use std::f32::consts::{FRAC_PI_2, PI};
use std::path::PathBuf;
use std::sync::OnceLock;

pub use baihu_core::astro::{MOON_STEPS as STEPS, MOON_WIDTH as WIDTH, moon_step as step};

/// Light comes in this many steps, closer together where it is weak. Nobody sees them, and the
/// file is a lot smaller.
const LEVELS: f32 = 48.0;

static MAP: &[u8] = include_bytes!("../../assets/moon/near-side.webp");

fn map() -> &'static GrayImage {
    static DECODED: OnceLock<GrayImage> = OnceLock::new();
    DECODED
        .get_or_init(|| image::load_from_memory(MAP).map(|map| map.to_luma8()).unwrap_or_else(|_| GrayImage::from_pixel(2, 2, Luma([200]))))
}

/// Brightness of the surface at a longitude and latitude, from 0 to 1.
fn surface(map: &GrayImage, longitude: f32, latitude: f32) -> f32 {
    let (width, height) = (map.width() as f32 - 1.0, map.height() as f32 - 1.0);
    let x = ((longitude / PI + 0.5) * width).clamp(0.0, width - 0.001);
    let y = ((0.5 - latitude / PI) * height).clamp(0.0, height - 0.001);
    let (left, top, fx, fy) = (x as u32, y as u32, x.fract(), y.fract());
    let at = |dx, dy| f32::from(map.get_pixel(left + dx, top + dy).0[0]);
    let upper = at(0, 0) * (1.0 - fx) + at(1, 0) * fx;
    let lower = at(0, 1) * (1.0 - fx) + at(1, 1) * fx;
    (upper * (1.0 - fy) + lower * fy) / 255.0
}

/// Light coming from one point of the disc; `x` and `y` run from -1 to 1.
fn light(map: &GrayImage, x: f32, y: f32, sun: (f32, f32), earthshine: f32) -> f32 {
    let r2 = x * x + y * y;
    if r2 >= 1.0 {
        return 0.0;
    }
    let z = (1.0 - r2).sqrt();
    let (longitude, latitude) = (x.atan2(z), y.asin());
    let albedo = ((surface(map, longitude, latitude) - 0.32) / 0.54).clamp(0.0, 1.0).powf(1.25) * 0.86 + 0.12;
    // Slopes guessed from the changes in brightness give the shadow line its rough edge.
    let near = 2.0 * PI / map.width() as f32;
    let slope_x = surface(map, (longitude + near).min(FRAC_PI_2), latitude) - surface(map, (longitude - near).max(-FRAC_PI_2), latitude);
    let slope_y = surface(map, longitude, (latitude + near).min(FRAC_PI_2)) - surface(map, longitude, (latitude - near).max(-FRAC_PI_2));
    let normal = (x - slope_x * 1.6 * z, y - slope_y * 1.6 * z, z + slope_x * 1.6 * x);
    let length = (normal.0 * normal.0 + normal.1 * normal.1 + normal.2 * normal.2).sqrt();
    let facing = ((normal.0 * sun.0 + normal.2 * sun.1) / length).clamp(0.0, 1.0);
    // Lommel–Seeliger: dust scatters light back, so a full moon is not darker at its edge.
    let scattered = (2.0 * facing / (facing + z + 0.001)).min(1.25);
    let edge = ((x * sun.0 + z * sun.1) * 9.0 + 0.35).clamp(0.0, 1.0);
    (albedo * scattered * edge).max(albedo * earthshine)
}

pub fn draw(step: u32, size: u32) -> GrayImage {
    const SAMPLES: u32 = 2;
    const MARGIN: f32 = 1.01;
    let map = map();
    let phase = step as f32 / STEPS as f32 * 2.0 * PI;
    let sun = (phase.sin(), -phase.cos());
    // Sunlight reflected by the Earth shows the dark part, most of all around the new moon.
    let lit = (1.0 - phase.cos()) / 2.0;
    let earthshine = 0.02 + 0.10 * (1.0 - lit).powi(2);
    let scale = 2.0 * MARGIN / (size * SAMPLES) as f32;
    GrayImage::from_fn(size, size, |px, py| {
        let mut sum = 0.0;
        for sy in 0..SAMPLES {
            for sx in 0..SAMPLES {
                let x = ((px * SAMPLES + sx) as f32 + 0.5) * scale - MARGIN;
                let y = MARGIN - ((py * SAMPLES + sy) as f32 + 0.5) * scale;
                sum += light(map, x, y, sun, earthshine);
            }
        }
        let value = (sum / (SAMPLES * SAMPLES) as f32).clamp(0.0, 1.0).powf(1.0 / 1.35);
        Luma([(value * 255.0).round() as u8])
    })
}

pub fn webp(step: u32, size: u32) -> Result<Vec<u8>> {
    let light = draw(step % STEPS, size);
    let levels: [u8; 256] = std::array::from_fn(|light| {
        let level = ((light as f32 / 255.0).sqrt() * LEVELS).round() / LEVELS;
        (level * level * 255.0).round() as u8
    });
    let picture = RgbaImage::from_fn(size, size, |x, y| Rgba([255, 255, 255, levels[usize::from(light.get_pixel(x, y).0[0])]]));
    exactly(&picture)
}

/// The picture from the cache. To make one takes a few seconds.
pub async fn kept(app: &App, step: u32, width: u32) -> Result<Vec<u8>> {
    let name = PathBuf::from("moons").join(width.to_string()).join(format!("{step}.webp"));
    app.cached(name, move || webp(step, width)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halves(step: u32) -> (f32, f32) {
        let moon = draw(step, 64);
        let sum = |range: std::ops::Range<u32>| {
            range.flat_map(|x| (0..64).map(move |y| (x, y))).map(|(x, y)| f32::from(moon.get_pixel(x, y).0[0])).sum::<f32>()
        };
        (sum(0..32), sum(32..64))
    }

    #[test]
    fn the_right_side_is_lit() {
        let (left, right) = halves(step(0.25));
        assert!(right > left * 4.0, "first quarter: {left} {right}");
        let (left, right) = halves(step(0.75));
        assert!(left > right * 4.0, "last quarter: {left} {right}");
        let (left, right) = halves(step(0.5));
        assert!((left / right - 1.0).abs() < 0.3, "full: {left} {right}");
        let (new, full) = (halves(0).0, halves(STEPS / 2).0);
        assert!(new > 0.0 && new < full / 3.0, "earthshine only: {new} {full}");
    }

    #[test]
    fn the_sky_shines_through_the_dark_part() {
        let moon = image::load_from_memory(&webp(step(0.25), 96).unwrap()).unwrap().to_rgba8();
        assert_eq!(moon.dimensions(), (96, 96));
        let light = |x, y| moon.get_pixel(x, y).0[3];
        assert_eq!((light(0, 0), light(95, 95)), (0, 0), "nothing around it");
        assert!(light(20, 48) < 40 && light(76, 48) > 90, "{} {}", light(20, 48), light(76, 48));
        assert!(moon.pixels().all(|pixel| pixel.0[..3].iter().all(|colour| *colour > 250)), "the light is white");
    }
}

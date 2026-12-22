//! Padoru: a fountain of them from each lower corner, meeting in the middle of the screen.

use crate::effects::{canvas, screen};
use baihu_dom::wasm_bindgen_futures::JsFuture;
use baihu_dom::web_sys::{CanvasRenderingContext2d, HtmlImageElement};
use baihu_dom::{Ext, body, find, frames, random, spawn};
use std::f64::consts::TAU;

/// How long the fountains run, in seconds.
const RUNNING: f64 = 3.4;
/// How many come out of a corner in a second.
const RATE: f64 = 8.0;
/// In screen heights per second, per second.
const GRAVITY: f64 = 1.5;
/// How quickly the air stops them on their way to the side.
const AIR: f64 = 1.4;

struct Drop {
    x: f64,
    y: f64,
    aside: f64,
    up: f64,
    height: f64,
    turned: f64,
    turning: f64,
    /// 1 when it looks to the right, as in the picture, and -1 when it is mirrored.
    side: f64,
}

/// Something between two numbers.
fn between(low: f64, high: f64) -> f64 {
    low + (high - low) * random(1_000) as f64 / 1_000.0
}

impl Drop {
    /// Leaves the corner so that it reaches the middle of the screen at its highest point.
    fn new(side: f64, width: f64, height: f64) -> Self {
        let gravity = GRAVITY * height;
        let up = (2.0 * gravity * height * between(0.48, 0.96)).sqrt();
        let aside = width * between(0.32, 0.6) * AIR / (1.0 - (-AIR * up / gravity).exp());
        let tall = (width.min(height) * 0.17).clamp(72.0, 150.0) * between(0.75, 1.3);
        Self {
            x: if side > 0.0 { -tall / 2.0 } else { width + tall / 2.0 },
            y: height + tall / 2.0,
            aside: aside * side,
            up,
            height: tall,
            turned: between(-0.5, 0.5),
            turning: between(-2.4, 2.4),
            side,
        }
    }

    /// `false` when it has fallen out of the picture.
    fn fall(&mut self, seconds: f64, height: f64) -> bool {
        self.up -= GRAVITY * height * seconds;
        self.aside *= (-AIR * seconds).exp();
        self.x += self.aside * seconds;
        self.y -= self.up * seconds;
        self.turned = (self.turned + self.turning * seconds) % TAU;
        self.up > 0.0 || self.y < height + self.height
    }

    fn paint(&self, pen: &CanvasRenderingContext2d, picture: &HtmlImageElement) {
        let width = self.height * f64::from(picture.natural_width()) / f64::from(picture.natural_height().max(1));
        pen.save();
        let _ = pen.translate(self.x, self.y);
        let _ = pen.rotate(self.turned);
        let _ = pen.scale(self.side, 1.0);
        let _ = pen.draw_image_with_html_image_element_and_dw_and_dh(picture, -width / 2.0, -self.height / 2.0, width, self.height);
        pen.restore();
    }
}

pub fn play() {
    if let Some(running) = find(".padoru") {
        running.remove();
    }
    let (width, height) = screen();
    let (Ok(picture), Some((layer, pen))) = (HtmlImageElement::new(), canvas(width, height)) else { return };
    layer.set_class_name("egg padoru");
    layer.set("aria-hidden", "true");
    body().add(&layer);
    picture.set_src("/eggs/padoru.webp");
    spawn(async move {
        if JsFuture::from(picture.decode()).await.is_err() {
            return layer.remove();
        }
        let mut drops: Vec<Drop> = Vec::new();
        let (mut last, mut passed, mut side) = (None, 0.0, 1.0);
        frames(move |at| {
            let seconds = (at - last.replace(at).unwrap_or(at)).clamp(0.0, 50.0) / 1_000.0;
            passed += seconds;
            while passed < RUNNING && (drops.len() as f64) < passed * RATE * 2.0 {
                drops.push(Drop::new(side, width, height));
                side = -side;
            }
            pen.clear_rect(0.0, 0.0, width, height);
            let mut falling = false;
            for drop in &mut drops {
                if drop.fall(seconds, height) {
                    drop.paint(&pen, &picture);
                    falling = true;
                }
            }
            if passed >= RUNNING && !falling {
                layer.remove();
            }
            layer.is_connected()
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meets_in_the_middle_and_comes_down() {
        for (width, height) in [(1_440.0, 900.0), (390.0, 844.0)] {
            // `random` needs a browser, so this one is made by hand, halfway between the extremes.
            let up = (2.0 * GRAVITY * height * height * 0.72_f64).sqrt();
            let aside = width * 0.46 * AIR / (1.0 - (-AIR * up / (GRAVITY * height)).exp());
            let mut drop = Drop { x: 0.0, y: height, aside, up, height: 100.0, turned: 0.0, turning: 0.0, side: 1.0 };
            let (mut top, mut steps) = ((0.0, height), 0);
            while drop.fall(1.0 / 60.0, height) {
                if drop.y < top.1 {
                    top = (drop.x, drop.y);
                }
                steps += 1;
            }
            assert!((0.4..0.55).contains(&(top.0 / width)), "{top:?}");
            assert!((0.2..0.35).contains(&(top.1 / height)), "{top:?}");
            assert!((90..180).contains(&steps), "{steps}");
        }
    }
}

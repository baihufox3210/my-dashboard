//! How a picture is framed. The same numbers place it with CSS in the editor and cut it on the server.

/// `x` and `y` are where the frame sits along the hidden part (0 is the left or top edge,
/// 100 the right or bottom edge); `scale` is the zoom on top of filling the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    pub x: f64,
    pub y: f64,
    pub scale: f64,
}

pub const CENTER: Crop = Crop { x: 50.0, y: 50.0, scale: 1.0 };
pub const MAX_SCALE: f64 = 3.0;

/// Covers are always this wide for one unit of height.
pub const COVER_RATIO: f64 = 4.0;

impl Default for Crop {
    fn default() -> Self {
        CENTER
    }
}

impl Crop {
    pub fn new(x: f64, y: f64, scale: f64) -> Self {
        let clean = |value: f64, low: f64, high: f64, other: f64| if value.is_finite() { value.clamp(low, high) } else { other };
        Self { x: clean(x, 0.0, 100.0, 50.0), y: clean(y, 0.0, 100.0, 50.0), scale: clean(scale, 1.0, MAX_SCALE, 1.0) }
    }

    /// Reads the `"50% 30%"` form used by the old site.
    pub fn parse(position: &str, scale: f64) -> Self {
        let mut parts = position.split_whitespace().map(|part| part.trim_end_matches('%').parse().unwrap_or(50.0));
        Self::new(parts.next().unwrap_or(50.0), parts.next().unwrap_or(50.0), scale)
    }

    /// The part of a `width` × `height` picture that shows in a frame of the given ratio: left, top, width, height.
    pub fn region(self, width: f64, height: f64, ratio: f64) -> [f64; 4] {
        let fit = (ratio / width).max(1.0 / height);
        let w = (ratio / fit / self.scale).min(width);
        let h = (1.0 / fit / self.scale).min(height);
        [(width - w) * self.x / 100.0, (height - h) * self.y / 100.0, w, h]
    }

    /// The framing after the picture was pulled by some pixels, so that it stays under the
    /// pointer. Sizes are width and height; the frame is measured in the same pixels.
    pub fn dragged(self, by: (f64, f64), picture: (f64, f64), frame: (f64, f64)) -> Self {
        let shown = self.shown(picture, frame);
        let axis = |at: f64, by: f64, shown: f64, frame: f64| if shown - frame < 0.5 { at } else { at - by / (shown - frame) * 100.0 };
        Self::new(axis(self.x, by.0, shown.0, frame.0), axis(self.y, by.1, shown.1, frame.1), self.scale)
    }

    /// The framing after zooming, with the point `at` of the frame staying where it is.
    pub fn zoomed(self, scale: f64, at: (f64, f64), picture: (f64, f64), frame: (f64, f64)) -> Self {
        let before = self.shown(picture, frame);
        let next = Self::new(self.x, self.y, scale);
        let after = next.shown(picture, frame);
        let axis = |percent: f64, at: f64, before: f64, after: f64, frame: f64| {
            if after - frame < 0.5 {
                return percent;
            }
            let point = (at - percent / 100.0 * (frame - before)) / before;
            (at - point * after) / (frame - after) * 100.0
        };
        Self::new(axis(self.x, at.0, before.0, after.0, frame.0), axis(self.y, at.1, before.1, after.1, frame.1), next.scale)
    }

    /// How large the whole picture is on the screen when it fills the frame at this zoom.
    fn shown(self, picture: (f64, f64), frame: (f64, f64)) -> (f64, f64) {
        let fit = (frame.0 / picture.0.max(1.0)).max(frame.1 / picture.1.max(1.0)) * self.scale;
        (picture.0 * fit, picture.1 * fit)
    }

    /// Inline style with the same result, for a picture that fills its frame.
    pub fn style(self) -> String {
        let at = format!("{:.2}% {:.2}%", self.x, self.y);
        format!("object-position:{at};transform-origin:{at};transform:scale({:.3})", self.scale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_stay_inside_the_picture() {
        for (w, h) in [(1600.0, 900.0), (900.0, 1600.0), (4000.0, 1000.0), (4000.0, 500.0)] {
            for (x, y, s) in [(0.0, 0.0, 1.0), (100.0, 100.0, 3.0), (33.0, 71.0, 1.7)] {
                let [left, top, cw, ch] = Crop::new(x, y, s).region(w, h, COVER_RATIO);
                assert!(left >= -1e-9 && top >= -1e-9 && left + cw <= w + 1e-6 && top + ch <= h + 1e-6);
                assert!((cw / ch - COVER_RATIO).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn edges_and_zoom() {
        assert_eq!(Crop::new(50.0, 0.0, 1.0).region(1600.0, 900.0, 4.0), [0.0, 0.0, 1600.0, 400.0]);
        assert_eq!(Crop::new(50.0, 100.0, 1.0).region(1600.0, 900.0, 4.0), [0.0, 500.0, 1600.0, 400.0]);
        assert_eq!(Crop::new(100.0, 50.0, 2.0).region(1600.0, 900.0, 4.0), [800.0, 350.0, 800.0, 200.0]);
    }

    #[test]
    fn reads_the_old_form() {
        assert_eq!(Crop::parse("12.5% 80%", 1.4), Crop::new(12.5, 80.0, 1.4));
        assert_eq!(Crop::parse("center", f64::NAN), CENTER);
        assert_eq!(Crop::parse("-5% 500%", 9.0), Crop::new(0.0, 100.0, 3.0));
    }

    /// Where a point of the picture (0 to 1) is in a frame of 400 × 100.
    fn place(crop: Crop, point: (f64, f64)) -> (f64, f64) {
        let [left, top, width, height] = crop.region(1600.0, 900.0, 4.0);
        ((point.0 * 1600.0 - left) / width * 400.0, (point.1 * 900.0 - top) / height * 100.0)
    }

    #[test]
    fn dragging_follows_the_pointer_exactly() {
        let (picture, frame) = ((1600.0, 900.0), (400.0, 100.0));
        for start in [Crop::new(50.0, 50.0, 1.0), Crop::new(40.0, 60.0, 2.5)] {
            let before = place(start, (0.5, 0.5));
            let after = place(start.dragged((3.0, -7.0), picture, frame), (0.5, 0.5));
            let sideways = if start.scale > 1.0 { 3.0 } else { 0.0 };
            assert!((after.0 - before.0 - sideways).abs() < 1e-6 && (after.1 - before.1 + 7.0).abs() < 1e-6, "{before:?} {after:?}");
        }
        assert_eq!(CENTER.dragged((0.0, 9_999.0), picture, frame).y, 0.0);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let (picture, frame) = ((1600.0, 900.0), (400.0, 100.0));
        let start = Crop::new(50.0, 50.0, 1.5);
        let point = (0.45, 0.52);
        let at = place(start, point);
        let zoomed = start.zoomed(2.4, at, picture, frame);
        let now = place(zoomed, point);
        assert!((now.0 - at.0).abs() < 1e-6 && (now.1 - at.1).abs() < 1e-6 && zoomed.scale == 2.4, "{at:?} {now:?}");
        assert_eq!(start.zoomed(0.2, at, picture, frame).scale, 1.0);
    }
}

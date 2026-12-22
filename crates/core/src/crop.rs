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
}

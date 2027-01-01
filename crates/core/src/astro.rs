use crate::time::DAY;
use std::f64::consts::TAU;

pub fn julian_day(ms: i64) -> f64 {
    ms as f64 / DAY as f64 + 2_440_587.5
}

fn centuries(jd: f64) -> f64 {
    (jd - 2_451_545.0) / 36_525.0
}

pub fn sun_longitude(jd: f64) -> f64 {
    let t = centuries(jd);
    let mean = 280.46646 + 36000.76983 * t + 0.0003032 * t * t;
    let m = (357.52911 + 35999.05029 * t - 0.0001537 * t * t).to_radians();
    let center =
        (1.914602 - 0.004817 * t - 0.000014 * t * t) * m.sin() + (0.019993 - 0.000101 * t) * (2.0 * m).sin() + 0.000289 * (3.0 * m).sin();
    let omega = (125.04 - 1934.136 * t).to_radians();
    (mean + center - 0.00569 - 0.00478 * omega.sin()).rem_euclid(360.0)
}

pub fn sun_altitude(ms: i64, latitude: f64, longitude: f64) -> f64 {
    let jd = julian_day(ms);
    let lambda = sun_longitude(jd).to_radians();
    let tilt = (23.439_291 - 0.013_004_2 * centuries(jd)).to_radians();
    let right_ascension = (tilt.cos() * lambda.sin()).atan2(lambda.cos());
    let declination = (tilt.sin() * lambda.sin()).asin();
    let sidereal = (280.460_618_37 + 360.985_647_366_29 * (jd - 2_451_545.0)).to_radians();
    let hour_angle = sidereal + longitude.to_radians() - right_ascension;
    let latitude = latitude.to_radians();
    (latitude.sin() * declination.sin() + latitude.cos() * declination.cos() * hour_angle.cos()).asin().to_degrees()
}

pub fn moon_phase(ms: i64) -> f64 {
    let t = centuries(julian_day(ms));
    let d = (297.850_192_1 + 445_267.111_403_4 * t - 0.001_881_9 * t * t).rem_euclid(360.0);
    let sun = (357.529_109_2 + 35_999.050_290_9 * t).to_radians();
    let moon = (134.963_396_4 + 477_198.867_505_5 * t + 0.008_741_4 * t * t).to_radians();
    let dr = d.to_radians();
    let elongation = d + 6.289 * moon.sin() - 2.100 * sun.sin()
        + 1.274 * (2.0 * dr - moon).sin()
        + 0.658 * (2.0 * dr).sin()
        + 0.214 * (2.0 * moon).sin()
        + 0.110 * dr.sin();
    (elongation / 360.0).rem_euclid(1.0)
}

pub fn illumination(phase: f64) -> f64 {
    (1.0 - (phase * TAU).cos()) / 2.0
}

pub const MOON_STEPS: u32 = 240;

pub fn moon_step(phase: f64) -> u32 {
    (phase * f64::from(MOON_STEPS)).round() as u32 % MOON_STEPS
}

pub const MOON_WIDTH: u32 = 960;

fn moon_address(phase: f64, width: u32) -> String {
    format!("/moon/{width}/{}.webp", moon_step(phase))
}

pub fn moon_picture(phase: f64) -> String {
    moon_address(phase, MOON_WIDTH)
}

pub fn moon_pictures(phase: f64) -> String {
    let widths = [MOON_WIDTH / 2, MOON_WIDTH];
    widths.map(|width| format!("{} {width}w", moon_address(phase, width))).join(", ")
}

pub fn lit_path(phase: f64, r: f64) -> String {
    let phase = phase.rem_euclid(1.0);
    let bulge = r * (phase * TAU).cos().abs();
    let waxing = phase < 0.5;
    let crescent = !(0.25..0.75).contains(&phase);
    let limb = u8::from(waxing);
    let terminator = u8::from(waxing != crescent);
    format!("M0 {top:.2}A{r:.2} {r:.2} 0 0 {limb} 0 {r:.2}A{bulge:.2} {r:.2} 0 0 {terminator} 0 {top:.2}", top = -r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::parse_iso;

    fn at(text: &str) -> i64 {
        parse_iso(text).unwrap()
    }

    #[test]
    fn known_phases() {
        for (when, expected) in
            [("2026-01-03T10:03:00Z", 0.5), ("2026-08-12T17:37:00Z", 0.0), ("2026-08-28T04:18:00Z", 0.5), ("2026-12-24T01:28:00Z", 0.5)]
        {
            let phase = moon_phase(at(when));
            let error = (phase - expected + 0.5).rem_euclid(1.0) - 0.5;
            assert!(error.abs() < 0.004, "{when}: {phase}");
        }
    }

    #[test]
    fn illumination_follows_the_phase() {
        assert!(illumination(0.0) < 1e-9);
        assert!((illumination(0.25) - 0.5).abs() < 1e-9);
        assert!((illumination(0.5) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn pictures_go_round() {
        assert_eq!(moon_picture(0.5), "/moon/960/120.webp");
        assert_eq!(moon_picture(0.9999), "/moon/960/0.webp");
        assert_eq!(moon_pictures(0.5), "/moon/480/120.webp 480w, /moon/960/120.webp 960w");
    }

    #[test]
    fn sun_over_xinzhuang() {
        let altitude = |text| sun_altitude(at(text), 25.04, 121.45);
        assert!(altitude("2026-12-22T06:35:00+08:00").abs() < 1.5);
        assert!(altitude("2026-12-22T17:10:00+08:00").abs() < 1.5);
        assert!((altitude("2026-12-22T11:53:00+08:00") - 41.5).abs() < 0.5);
        assert!(altitude("2026-12-22T00:00:00+08:00") < -80.0);
    }

    #[test]
    fn lit_side_faces_the_right_way() {
        assert!(lit_path(0.1, 7.0).starts_with("M0 -7.00A7.00 7.00 0 0 1 0 7.00"));
        assert!(lit_path(0.9, 7.0).starts_with("M0 -7.00A7.00 7.00 0 0 0 0 7.00"));
        assert!(lit_path(0.1, 7.0).contains(" 0 0 0 0 -7.00"));
        assert!(lit_path(0.4, 7.0).contains(" 0 0 1 0 -7.00"));
    }
}

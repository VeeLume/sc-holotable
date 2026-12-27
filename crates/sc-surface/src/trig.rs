//! The client's own arcsine and arctangent. They are approximations, off by
//! about 12 m on the ground, and the terrain is laid out with them: exact
//! functions move the height by metres on a slope.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn asin(x: f64) -> f64 {
    let a = x.abs().min(1.0);
    let poly = ((0.074_773_699_045_181_27 - 0.018_823_599_442_839_622 * a) * a
        - 0.212_532_892_823_219_3)
        * a
        + FRAC_PI_2;
    (FRAC_PI_2 - (1.0 - a).sqrt() * poly).copysign(x)
}

fn atan2(y: f64, x: f64) -> f64 {
    let (ay, ax) = (y.abs(), x.abs());
    let long = ax.max(ay);
    if long == 0.0 {
        return 0.0;
    }
    let t = ax.min(ay) / long;
    let s = t * t;
    // Highest power first.
    let angle = t * [
        0.008_006_907_068_192_959,
        -0.037_442_997_097_969_055,
        0.084_354_102_611_541_75,
        -0.135_121_762_752_532_96,
        0.198_873_206_973_075_87,
        -0.333_270_132_541_656_5,
        0.999_999_403_953_552_2,
    ]
    .iter()
    .fold(0.0, |sum, c| sum * s + c);
    let angle = if ay > ax { FRAC_PI_2 - angle } else { angle };
    let angle = if x < 0.0 { PI - angle } else { angle };
    if y < 0.0 { -angle } else { angle }
}

/// Longitude and latitude of a unit direction as map coordinates: `u` 0..1
/// eastwards from +X, `v` 0 at the north pole and 1 at the south pole.
pub(crate) fn map_coordinates(dir: [f64; 3]) -> [f64; 2] {
    let u = atan2(-dir[1], -dir[0]) / TAU + 0.5;
    [u.rem_euclid(1.0), 0.5 - asin(dir[2]) / PI]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Close to the exact functions, and not equal to them.
    #[test]
    fn approximates_the_exact_functions() {
        let mut worst = 0.0f64;
        for i in 0..1000 {
            let x = f64::from(i) / 500.0 - 1.0;
            let a = f64::from(i) / 1000.0 * TAU - PI;
            worst = worst.max((asin(x) - x.asin()).abs());
            worst = worst.max((atan2(a.sin(), a.cos()) - a).abs());
        }
        assert!((1e-6..1e-4).contains(&worst), "{worst}");
    }

    #[test]
    fn map_coordinates_run_east_and_south() {
        let at = |d| map_coordinates(d).map(|c| (c * 1000.0).round() / 1000.0);
        assert_eq!(at([0.0, 1.0, 0.0]), [0.25, 0.5]);
        assert_eq!(at([-1.0, 0.0, 0.0]), [0.5, 0.5]);
        assert_eq!(at([0.0, -1.0, 0.0]), [0.75, 0.5]);
        assert_eq!(map_coordinates([0.0, 0.0, 1.0])[1], 0.0);
        assert_eq!(map_coordinates([0.0, 0.0, -1.0])[1], 1.0);
    }
}

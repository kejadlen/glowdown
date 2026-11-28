//! A rainbow that climbs: the hue follows each LED's height and shifts with time.

use crate::effect::EffectLed;
use crate::effect::Rgb;

use super::hsv::hsv_to_rgb;

const BANDS: f64 = 1.5;
const CYCLES_PER_SECOND: f64 = 0.2;

pub fn color(led: &EffectLed, t: f64) -> Rgb {
    let hue = (led.h * BANDS - t * CYCLES_PER_SECOND).rem_euclid(1.0);
    Rgb::clamped(hsv_to_rgb(hue, 1.0, 1.0).map(|c| c * 255.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::positions::Led;

    fn at_height(h: f64) -> EffectLed {
        let led =
            Led { index: 0, x: 0.0, y: 0.0, z: 0.0, views: 1, suspect: false, extrapolated: false };
        EffectLed { led, h, r: 0.0, theta: 0.0, nx: 0.0, ny: 0.0, nz: 0.0 }
    }

    #[test]
    fn hue_climbs_with_height_and_falls_with_time() {
        // Hue 0 is red, a third of the way around is green, and five sixths is magenta.
        assert_eq!(color(&at_height(0.0), 0.0), Rgb([255, 0, 0]));
        assert_eq!(color(&at_height(2.0 / 9.0), 0.0), Rgb([0, 255, 0]));
        assert_eq!(color(&at_height(0.0), 5.0 / 6.0), Rgb([255, 0, 255]));
    }
}

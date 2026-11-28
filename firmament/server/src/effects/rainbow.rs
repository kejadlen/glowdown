//! A rainbow that climbs: the hue follows each LED's height and shifts with time.

use super::hsv_to_rgb;
use crate::effect::{Effect, EffectError, EffectLed, Rgb};

const BANDS: f64 = 1.5;
const CYCLES_PER_SECOND: f64 = 0.2;

pub struct Rainbow;

impl Effect for Rainbow {
    fn name(&self) -> &str {
        "rainbow"
    }

    fn color(&mut self, led: &EffectLed, t: f64) -> Result<Rgb, EffectError> {
        let hue = (led.h * BANDS - t * CYCLES_PER_SECOND).rem_euclid(1.0);
        Ok(hsv_to_rgb(hue, 1.0, 1.0).map(|c| c * 255.0))
    }
}

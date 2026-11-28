//! A vertical wipe: a line rises from the lowest LED to the highest, painting over the last color.

use crate::effect::{Effect, EffectError, EffectLed, Rgb};

const SECONDS_PER_PASS: f64 = 3.0;
const COLORS: [Rgb; 3] = [[255.0, 0.0, 0.0], [0.0, 255.0, 0.0], [0.0, 0.0, 255.0]];

pub struct Wipe;

impl Effect for Wipe {
    fn name(&self) -> &str {
        "wipe"
    }

    fn color(&mut self, led: &EffectLed, t: f64) -> Result<Rgb, EffectError> {
        let progress = t / SECONDS_PER_PASS;
        let passes = progress.floor();
        let line = progress - passes;
        let pick = |n: f64| COLORS[(n as i64).rem_euclid(COLORS.len() as i64) as usize];
        Ok(if led.h <= line { pick(passes) } else { pick(passes - 1.0) })
    }
}

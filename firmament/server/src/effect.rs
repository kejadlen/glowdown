//! The effect interface, and rendering an effect into RGB frames.
//!
//! An effect computes one LED's color from where the LED is and the time. That's
//! the whole contract, so an effect can live in Rust (see `effects`) or, later,
//! in a script: a Lua effect would implement [`Effect`] by calling the script's
//! `color(led, t)` with an [`EffectLed`] as a table. [`Effect::color`] returns a
//! `Result` and its channels are unclamped floats for that reason; a script can
//! raise, or return NaN, and the renderer is what checks and clamps.

use std::fmt;

use crate::positions::Led;

/// An LED as an effect sees it: its position, plus normalized and cylindrical coordinates.
///
/// Positions are in SPEC.md's start view: x right, y up, z back toward the starting camera.
/// The axis is vertical, through the middle of the map's horizontal bounding box.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectLed {
    pub index: usize,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// How many observations placed the LED; 0 means interpolated.
    pub views: u32,
    /// Height, 0 at the lowest LED to 1 at the highest.
    pub h: f64,
    /// Distance from the axis, 0 to 1 at the farthest LED.
    pub r: f64,
    /// Around the axis, -pi to pi; 0 faces the start view, positive to its right.
    pub theta: f64,
    /// `nx`, `ny`, `nz`: centered on the map, scaled so the largest span is -1 to 1.
    pub nx: f64,
    pub ny: f64,
    pub nz: f64,
}

/// Red, green, and blue, nominally 0 to 255; the renderer rounds and clamps.
pub type Rgb = [f64; 3];

#[derive(Debug, Clone, PartialEq)]
pub struct EffectError(pub String);

impl fmt::Display for EffectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EffectError {}

pub trait Effect {
    /// What `stream` calls the effect, and the name to pick it by.
    fn name(&self) -> &str;

    /// One LED's color at `t` seconds since the stream started.
    fn color(&mut self, led: &EffectLed, t: f64) -> Result<Rgb, EffectError>;
}

pub fn effect_leds(leds: &[Led]) -> Vec<EffectLed> {
    let axis = |f: fn(&Led) -> f64| {
        let lo = leds.iter().map(f).fold(f64::INFINITY, f64::min);
        let hi = leds.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
        (lo, hi)
    };
    let bounds = [axis(|l| l.x), axis(|l| l.y), axis(|l| l.z)];
    let [cx, cy, cz] = bounds.map(|(lo, hi)| (lo + hi) / 2.0);
    let half_span = bounds.iter().map(|(lo, hi)| (hi - lo) / 2.0).fold(0.0, f64::max);
    let (bottom, top) = bounds[1];
    let height = top - bottom;
    let radius = |led: &Led| (led.x - cx).hypot(led.z - cz);
    let farthest = leds.iter().map(radius).fold(0.0, f64::max);
    // A map with no extent along some direction (all LEDs level, or on the axis) gets 0 there.
    let ratio = |a: f64, b: f64| if b != 0.0 { a / b } else { 0.0 };

    leds.iter()
        .map(|led| EffectLed {
            index: led.index,
            x: led.x,
            y: led.y,
            z: led.z,
            views: led.views,
            h: ratio(led.y - bottom, height),
            r: ratio(radius(led), farthest),
            theta: (led.x - cx).atan2(led.z - cz),
            nx: ratio(led.x - cx, half_span),
            ny: ratio(led.y - cy, half_span),
            nz: ratio(led.z - cz, half_span),
        })
        .collect()
}

/// One RGB frame, rounding each channel and clamping it to 0 to 255.
pub fn render(effect: &mut dyn Effect, leds: &[EffectLed], t: f64) -> Result<Vec<u8>, EffectError> {
    let mut frame = Vec::with_capacity(3 * leds.len());
    for led in leds {
        let rgb = effect.color(led, t)?;
        if !rgb.iter().all(|c| c.is_finite()) {
            return Err(EffectError(format!(
                "{} returned {rgb:?} for LED {}; expected numbers",
                effect.name(),
                led.index
            )));
        }
        // Ties to even, as Python's round does, matching the Python streamer this replaced.
        frame.extend(rgb.map(|c| c.clamp(0.0, 255.0).round_ties_even() as u8));
    }
    Ok(frame)
}

/// Scale a frame for WLED's brightness, 0 to 255.
pub fn scale(frame: &[u8], brightness: u8) -> Vec<u8> {
    frame
        .iter()
        .map(|&c| (f64::from(c) * f64::from(brightness) / 255.0).round_ties_even() as u8)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;

    fn led(index: usize, x: f64, y: f64, z: f64, views: u32) -> Led {
        Led { index, x, y, z, views }
    }

    struct Fixed(fn(&EffectLed, f64) -> Rgb);

    impl Effect for Fixed {
        fn name(&self) -> &str {
            "fixed"
        }
        fn color(&mut self, led: &EffectLed, t: f64) -> Result<Rgb, EffectError> {
            Ok((self.0)(led, t))
        }
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    #[test]
    fn renders_each_led_from_its_position_and_time() {
        let leds = effect_leds(&[led(0, 0.0, 0.0, 0.0, 1), led(1, 0.0, 1.0, 0.0, 0)]);
        let mut effect = Fixed(|led, t| [led.index as f64, led.y * 100.0, t]);
        assert_eq!(render(&mut effect, &leds, 7.0).unwrap(), [0, 0, 7, 1, 100, 7]);
    }

    #[test]
    fn clamps_and_rounds_channels_half_to_even() {
        let leds = effect_leds(&[led(0, 0.0, 0.0, 0.0, 1), led(1, 0.0, 1.0, 0.0, 0)]);
        let mut effect = Fixed(|_, _| [-5.0, 300.0, 12.5]);
        assert_eq!(render(&mut effect, &leds[..1], 0.0).unwrap(), [0, 255, 12]);
    }

    #[test]
    fn rejects_channels_that_arent_numbers() {
        let leds = effect_leds(&[led(0, 0.0, 0.0, 0.0, 1), led(1, 0.0, 1.0, 0.0, 0)]);
        let mut effect = Fixed(|_, _| [1.0, 2.0, f64::NAN]);
        let e = render(&mut effect, &leds, 0.0).unwrap_err();
        assert!(e.0.ends_with("for LED 0; expected numbers"), "{e}");
    }

    #[test]
    fn effect_leds_add_normalized_and_cylindrical_coordinates() {
        let leds = [
            led(0, 1.0, 0.0, 0.0, 1),
            led(1, -1.0, 2.0, 0.0, 1),
            led(2, 0.0, 1.0, -1.0, 0),
            led(3, 0.0, 1.0, 1.0, 0),
        ];
        let expected = [
            [0.0, 1.0, PI / 2.0, 1.0, -1.0, 0.0],
            [1.0, 1.0, -PI / 2.0, -1.0, 1.0, 0.0],
            [0.5, 1.0, PI, 0.0, 0.0, -1.0],
            [0.5, 1.0, 0.0, 0.0, 0.0, 1.0],
        ];
        for (e, want) in effect_leds(&leds).iter().zip(expected) {
            let got = [e.h, e.r, e.theta, e.nx, e.ny, e.nz];
            assert!(got.iter().zip(want).all(|(a, b)| close(*a, b)), "{got:?} != {want:?}");
        }
    }

    #[test]
    fn effect_leds_give_flat_maps_zeros() {
        let leds = effect_leds(&[led(0, 0.0, 1.0, 0.0, 1), led(1, 0.0, 1.0, 0.0, 1)]);
        assert!(leds.iter().all(|l| [l.h, l.r, l.nx, l.ny, l.nz] == [0.0; 5]));
    }

    #[test]
    fn scales_for_brightness() {
        assert_eq!(scale(&[0, 255, 128, 2], 64), [0, 64, 32, 1]);
        assert_eq!(scale(&[0, 255, 128], 255), [0, 255, 128]);
    }
}

//! What an effect sees of each LED, and rendering an effect into RGB frames.
//!
//! An effect computes one LED's color from where the LED is and the time, its `color(led, t)`.

use crate::cone::Cone;
use crate::positions::Led;

/// Red, green, and blue, each 0 to 255, as WLED takes them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rgb(pub [u8; 3]);

impl Rgb {
    pub const BLACK: Self = Self([0; 3]);

    /// The nearest color to `channels`, each rounded and clamped to 0 to 255.
    pub fn clamped(channels: [f64; 3]) -> Self {
        Self(channels.map(channel))
    }
}

/// An LED as an effect sees it: its position, plus normalized and cylindrical coordinates.
///
/// Positions are in SPEC.md's start view: x right, y up, z back toward the starting camera.
/// The axis is the cone's when the map has one, and otherwise a vertical line through the
/// middle of the map's horizontal bounding box.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectLed {
    pub led: Led,
    /// Height, 0 at the lowest LED to 1 at the highest.
    pub h: f64,
    /// Distance from the axis, 0 to 1 at the farthest LED.
    pub r: f64,
    /// Around the axis, -pi to pi; 0 faces the start view, increasing clockwise seen from above.
    pub theta: f64,
    /// `nx`, `ny`, `nz`: centered on the map, scaled so the largest span is -1 to 1.
    pub nx: f64,
    pub ny: f64,
    pub nz: f64,
}

/// Add normalized and cylindrical coordinates, measured around `cone`'s axis if given.
///
/// The ranges span only the LEDs that can light. An extrapolated LED is never lit, and its
/// guessed position can run far past the tree, squashing every real LED into a corner of the
/// range; it gets coordinates past 0 to 1 instead.
pub fn effect_leds(leds: &[Led], cone: Option<&Cone>) -> Vec<EffectLed> {
    let lit: Vec<&Led> = leds.iter().filter(|led| !led.extrapolated).collect();
    let lit = if lit.is_empty() { leds.iter().collect() } else { lit };
    let bounds = |coordinate: fn(&Led) -> f64| {
        let lo = lit.iter().map(|led| coordinate(led)).fold(f64::INFINITY, f64::min);
        let hi = lit.iter().map(|led| coordinate(led)).fold(f64::NEG_INFINITY, f64::max);
        (lo, hi)
    };
    let extents = [bounds(|l| l.x), bounds(|l| l.y), bounds(|l| l.z)];
    let [cx, cy, cz] = extents.map(|(lo, hi)| (lo + hi) / 2.0);
    let half_span = extents.iter().map(|(lo, hi)| (hi - lo) / 2.0).fold(0.0, f64::max);
    let [_, (bottom, top), _] = extents;
    let (ax, az) = cone.map_or((cx, cz), |c| (c.axis_x, c.axis_z));
    let radius = |led: &Led| (led.x - ax).hypot(led.z - az);
    let farthest = lit.iter().map(|led| radius(led)).fold(0.0, f64::max);

    leds.iter()
        .map(|led| EffectLed {
            h: ratio(led.y - bottom, top - bottom),
            r: ratio(radius(led), farthest),
            theta: (led.x - ax).atan2(led.z - az),
            nx: ratio(led.x - cx, half_span),
            ny: ratio(led.y - cy, half_span),
            nz: ratio(led.z - cz, half_span),
            led: led.clone(),
        })
        .collect()
}

/// One RGB frame, a triple per LED, or the first error `color` returns.
///
/// An extrapolated LED stays black: its position is a guess past the end of the string, so
/// there's nothing to paint. It keeps its place in the frame, which has one triple per LED.
pub fn render<E>(
    mut color: impl FnMut(&EffectLed, f64) -> Result<Rgb, E>,
    leds: &[EffectLed],
    t: f64,
) -> Result<Vec<u8>, E> {
    let mut frame = Vec::with_capacity(leds.len().saturating_mul(3));
    for led in leds {
        let Rgb(rgb) = if led.led.extrapolated { Rgb::BLACK } else { color(led, t)? };
        frame.extend(rgb);
    }
    Ok(frame)
}

/// Scale a frame for WLED's brightness, 0 to 255.
pub fn scale(frame: &[u8], brightness: u8) -> Vec<u8> {
    frame.iter().map(|&c| channel(f64::from(c) * f64::from(brightness) / 255.0)).collect()
}

/// A map with no extent along some direction (all LEDs level, or on the axis) gets 0 there.
fn ratio(a: f64, b: f64) -> f64 {
    if b == 0.0 { 0.0 } else { a / b }
}

/// Round ties to even, as Python's `round` does, so frames match the Python streamer's.
fn channel(c: f64) -> u8 {
    // Clamped to 0 to 255 first, so the cast can't truncate; NaN casts to 0.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let c = c.clamp(0.0, 255.0).round_ties_even() as u8;
    c
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;

    fn led(index: usize, [x, y, z]: [f64; 3], extrapolated: bool) -> Led {
        Led { index, x, y, z, views: 1, suspect: false, extrapolated }
    }

    fn close(a: &[f64], b: &[f64]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-12)
    }

    #[test]
    fn renders_each_led_from_its_position_and_time() {
        let leds = effect_leds(&[led(0, [0.0; 3], false), led(1, [0.0, 1.0, 0.0], false)], None);
        let frame = render(
            |e, t| Ok::<_, ()>(Rgb::clamped([e.led.index as f64, e.h * 100.0, t])),
            &leds,
            7.0,
        );
        assert_eq!(frame, Ok(vec![0, 0, 7, 1, 100, 7]));
    }

    #[test]
    fn stops_at_the_first_led_color_fails_for() {
        let leds = effect_leds(&[led(0, [0.0; 3], false), led(1, [0.0, 1.0, 0.0], false)], None);
        let mut calls = Vec::new();
        let frame = render(
            |e, _| {
                calls.push(e.led.index);
                if e.led.index == 1 { Err("no") } else { Ok(Rgb::BLACK) }
            },
            &leds,
            0.0,
        );
        assert_eq!((frame, calls), (Err("no"), vec![0, 1]));
    }

    #[test]
    fn clamps_and_rounds_channels_half_to_even() {
        assert_eq!(Rgb::clamped([-5.0, 300.0, 12.5]), Rgb([0, 255, 12]));
        assert_eq!(Rgb::clamped([13.5, 0.4, f64::NAN]), Rgb([14, 0, 0]));
    }

    #[test]
    fn leaves_an_extrapolated_led_black_and_keeps_its_place() {
        let leds = effect_leds(
            &[
                led(0, [0.0; 3], false),
                led(1, [0.0, 1.0, 0.0], true),
                led(2, [0.0, 2.0, 0.0], false),
            ],
            None,
        );
        assert_eq!(
            render(|_, _| Ok::<_, ()>(Rgb([255; 3])), &leds, 0.0),
            Ok(vec![255, 255, 255, 0, 0, 0, 255, 255, 255])
        );
    }

    #[test]
    fn effect_leds_add_normalized_and_cylindrical_coordinates() {
        let leds = [
            led(0, [1.0, 0.0, 0.0], false),
            led(1, [-1.0, 2.0, 0.0], false),
            led(2, [0.0, 1.0, -1.0], false),
            led(3, [0.0, 1.0, 1.0], false),
        ];
        let expected = [
            [0.0, 1.0, PI / 2.0, 1.0, -1.0, 0.0],
            [1.0, 1.0, -PI / 2.0, -1.0, 1.0, 0.0],
            [0.5, 1.0, PI, 0.0, 0.0, -1.0],
            [0.5, 1.0, 0.0, 0.0, 0.0, 1.0],
        ];
        let effect_leds = effect_leds(&leds, None);
        for (e, want) in effect_leds.iter().zip(expected) {
            let got = [e.h, e.r, e.theta, e.nx, e.ny, e.nz];
            assert!(close(&got, &want), "{got:?} != {want:?}");
        }
        assert_eq!(
            effect_leds.iter().map(|e| &e.led).collect::<Vec<_>>(),
            leds.iter().collect::<Vec<_>>()
        );
    }

    #[test]
    fn effect_leds_measure_r_and_theta_around_the_cones_axis() {
        // The bounding box is centered at x=1.5, but the cone's axis is at x=1: the LEDs sit on
        // the cone's front (+z) and right (+x) sides, so theta is 0 and pi/2 around it.
        let cone = Cone { axis_x: 1.0, axis_z: 0.0, apex_y: 2.0, slope: 0.5 };
        let leds = [led(0, [1.0, 0.0, 1.0], false), led(1, [2.0, 0.0, 0.0], false)];
        let [front, right] = effect_leds(&leds, Some(&cone)).try_into().unwrap();
        assert!(close(&[front.r, front.theta, right.r, right.theta], &[1.0, 0.0, 1.0, PI / 2.0]));
        // h and the normalized positions stay centered on the bounding box, a 1 m square.
        assert_eq!([front.h, front.nx, front.nz], [0.0, -1.0, 1.0]);
        assert_eq!([right.h, right.nx, right.nz], [0.0, 1.0, -1.0]);

        // Around the bounding box's center instead, they sit at -45 and 135 degrees.
        let [front, right] = effect_leds(&leds, None).try_into().unwrap();
        assert!(close(&[front.theta, right.theta], &[-0.25 * PI, 0.75 * PI]));
        assert_eq!([front.r, right.r], [1.0, 1.0]);
    }

    #[test]
    fn an_extrapolated_led_doesnt_stretch_the_ranges() {
        // A guess 5 m past the end of the string would otherwise put the real LEDs at h <= 1/6.
        let cone = Cone { axis_x: 0.0, axis_z: 0.0, apex_y: 2.0, slope: 0.5 };
        let leds = [
            led(0, [1.0, 0.0, 0.0], false),
            led(1, [0.5, 1.0, 0.0], false),
            led(2, [4.0, 6.0, 0.0], true),
        ];
        let [low, high, guess] = effect_leds(&leds, Some(&cone)).try_into().unwrap();
        assert_eq!(
            [low.h, high.h, low.r, high.r, low.ny, high.ny],
            [0.0, 1.0, 1.0, 0.5, -1.0, 1.0]
        );
        assert_eq!([guess.h, guess.r], [6.0, 4.0]);
    }

    #[test]
    fn a_map_of_only_extrapolated_leds_still_gets_coordinates() {
        let leds = [led(0, [0.0; 3], true), led(1, [0.0, 1.0, 0.0], true)];
        assert_eq!(effect_leds(&leds, None).iter().map(|e| e.h).collect::<Vec<_>>(), [0.0, 1.0]);
    }

    #[test]
    fn a_map_with_no_extent_gets_zeros() {
        let leds =
            effect_leds(&[led(0, [0.0, 1.0, 0.0], false), led(1, [0.0, 1.0, 0.0], false)], None);
        assert!(leds.iter().all(|l| [l.h, l.r, l.nx, l.ny, l.nz] == [0.0; 5]));
    }

    #[test]
    fn scales_for_brightness() {
        assert_eq!(scale(&[0, 255, 128, 2], 64), [0, 64, 32, 1]);
        assert_eq!(scale(&[0, 255, 128], 255), [0, 255, 128]);
    }
}

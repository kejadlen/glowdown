//! The built-in effects, written in Rust for now.
//!
//! Each one implements [`Effect`] and nothing else, so it could be rewritten as a
//! script without the streamer noticing. [`find`] and [`NAMES`] are the only way
//! the rest of the server reaches them; a script loader would sit beside them.

mod rainbow;
mod wipe;

use crate::effect::Effect;

pub use rainbow::Rainbow;
pub use wipe::Wipe;

/// Every built-in effect's name, in the order `stream --help` lists them.
pub const NAMES: [&str; 2] = ["rainbow", "wipe"];

pub fn find(name: &str) -> Option<Box<dyn Effect>> {
    match name {
        "rainbow" => Some(Box::new(Rainbow)),
        "wipe" => Some(Box::new(Wipe)),
        _ => None,
    }
}

/// Hue, saturation, and value from 0 to 1, to red, green, and blue from 0 to 1.
///
/// The same as Python's `colorsys.hsv_to_rgb`.
pub fn hsv_to_rgb(h: f64, s: f64, v: f64) -> [f64; 3] {
    if s == 0.0 {
        return [v, v, v];
    }
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match (i as i64).rem_euclid(6) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_finds_an_effect_by_that_name() {
        for name in NAMES {
            assert_eq!(find(name).map(|e| e.name().to_owned()), Some(name.to_owned()));
        }
        assert!(find("sparkle").is_none());
    }

    #[test]
    fn hsv_matches_colorsys() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), [1.0, 0.0, 0.0]);
        assert_eq!(hsv_to_rgb(0.5, 1.0, 1.0), [0.0, 1.0, 1.0]);
        assert_eq!(hsv_to_rgb(0.25, 0.5, 0.8), [0.6000000000000001, 0.8, 0.4]);
        assert_eq!(hsv_to_rgb(0.9, 0.0, 0.3), [0.3, 0.3, 0.3]);
    }
}

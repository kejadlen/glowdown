/// Hue, saturation, and value from 0 to 1, to red, green, and blue from 0 to 1.
///
/// The same as Python's `colorsys.hsv_to_rgb`, so frames match the Python streamer's.
pub fn hsv_to_rgb(h: f64, s: f64, v: f64) -> [f64; 3] {
    if s == 0.0 {
        return [v, v, v];
    }
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match sector(i) {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

/// Which sixth of the hue circle `i`, a whole number of sixths, falls in, from 0 to 5.
fn sector(i: f64) -> u8 {
    // rem_euclid leaves 0 to 6, and float rounding can't push a whole number past 5.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let sector = i.rem_euclid(6.0) as u8;
    sector
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_colorsys() {
        // From colorsys.hsv_to_rgb, one hue in each sector.
        let cases = [
            ((0.0, 1.0, 1.0), [1.0, 0.0, 0.0]),
            ((0.25, 0.5, 0.8), [0.6000000000000001, 0.8, 0.4]),
            ((0.4, 1.0, 1.0), [0.0, 1.0, 0.40000000000000036]),
            ((0.5, 1.0, 1.0), [0.0, 1.0, 1.0]),
            ((0.6, 0.5, 1.0), [0.5, 0.7000000000000002, 1.0]),
            ((0.75, 1.0, 0.5), [0.25, 0.0, 0.5]),
            ((0.9, 1.0, 1.0), [1.0, 0.0, 0.5999999999999996]),
            ((1.1, 1.0, 1.0), [1.0, 0.6000000000000005, 0.0]),
            ((0.9, 0.0, 0.3), [0.3, 0.3, 0.3]),
        ];
        for ((h, s, v), rgb) in cases {
            assert_eq!(hsv_to_rgb(h, s, v), rgb, "{h}, {s}, {v}");
        }
    }
}

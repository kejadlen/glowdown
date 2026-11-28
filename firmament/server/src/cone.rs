/// An upright cone, apex up, fitted to the LEDs by `firmament solve`: a vertical axis through
/// (`axis_x`, `axis_z`) and a radius that reaches 0 at `apex_y`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cone {
    pub axis_x: f64,
    pub axis_z: f64,
    pub apex_y: f64,
    /// Radius shrinks by this many meters per meter of height.
    pub slope: f64,
}

impl Cone {
    pub fn radius(&self, y: f64) -> f64 {
        self.slope * (self.apex_y - y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radius_shrinks_to_zero_at_the_apex() {
        let cone = Cone { axis_x: 9.0, axis_z: 9.0, apex_y: 2.0, slope: 0.25 };
        assert_eq!([cone.radius(2.0), cone.radius(0.0), cone.radius(-2.0)], [0.0, 0.5, 1.0]);
    }
}

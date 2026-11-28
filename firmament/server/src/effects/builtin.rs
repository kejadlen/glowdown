use crate::effect::EffectLed;
use crate::effect::Rgb;

use super::rainbow;

/// An effect built into the server, picked by name on the command line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Builtin {
    /// A rainbow that climbs the tree.
    Rainbow,
}

impl Builtin {
    /// What the command line calls it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Rainbow => "rainbow",
        }
    }

    /// One LED's color at `t` seconds since the stream started.
    pub fn color(self, led: &EffectLed, t: f64) -> Rgb {
        match self {
            Self::Rainbow => rainbow::color(led, t),
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::ValueEnum as _;

    use super::*;

    #[test]
    fn each_name_picks_its_effect_on_the_command_line() {
        for &builtin in Builtin::value_variants() {
            assert_eq!(Builtin::from_str(builtin.name(), false), Ok(builtin));
        }
    }
}

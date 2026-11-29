//! The effect files in `effects/`.
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

use camino::Utf8PathBuf;
use firmament_server::cone::Cone;
use firmament_server::effect::EffectLed;
use firmament_server::effect::effect_leds;
use firmament_server::effect::render;
use firmament_server::positions::Led;
use firmament_server::script::Script;
use hegel::TestCase;
use hegel::generators as gs;

fn effects_dir() -> Utf8PathBuf {
    Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("effects")
}

/// Every effect, by name; `lib/` holds modules they share, not effects.
fn effects() -> Vec<String> {
    let mut names: Vec<String> = fs_err::read_dir(effects_dir())
        .unwrap()
        .map(|entry| Utf8PathBuf::from_path_buf(entry.unwrap().path()).unwrap())
        .filter(|path| path.extension() == Some("fnl"))
        .map(|path| path.file_stem().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

fn load(name: &str, leds: &[EffectLed]) -> Script {
    Script::load(&effects_dir().join(format!("{name}.fnl")), leds).unwrap()
}

/// A tree-shaped map: LEDs on a cone, a few of them extrapolated or suspect.
#[hegel::composite]
fn tree(tc: &TestCase) -> Vec<EffectLed> {
    let count = tc.draw(gs::integers::<usize>().min_value(2).max_value(60));
    let leds: Vec<Led> = (0..count)
        .map(|index| {
            let y = tc.draw(gs::floats::<f64>().min_value(0.0).max_value(1.8));
            let theta = tc.draw(gs::floats::<f64>().min_value(-3.2).max_value(3.2));
            let r = 0.33 * (2.0 - y);
            Led {
                index,
                x: r * theta.sin(),
                y,
                z: r * theta.cos(),
                views: tc.draw(gs::integers::<u32>().max_value(4)),
                suspect: tc.draw(gs::booleans()),
                extrapolated: tc.draw(gs::booleans()),
            }
        })
        .collect();
    let cone = Cone { axis_x: 0.0, axis_z: 0.0, apex_y: 2.0, slope: 0.33 };
    effect_leds(&leds, tc.draw(gs::booleans()).then_some(&cone))
}

#[test]
fn the_effects_are_the_examples() {
    let expected = [
        "cane",
        "drift",
        "fill",
        "fire",
        "fireflies",
        "fireworks",
        "heart",
        "rainbow",
        "ring",
        "ripples",
        "shuffle",
        "snow",
        "sun",
        "sweep",
    ];
    assert_eq!(effects(), expected);
}

#[hegel::test(test_cases = 20)]
fn every_effect_renders_any_tree_at_any_time(tc: TestCase) {
    let leds = tc.draw(tree());
    let times: Vec<f64> = tc
        .draw(gs::vecs(gs::floats::<f64>().min_value(0.0).max_value(1e5)).min_size(1).max_size(5));

    for name in effects() {
        let script = load(&name, &leds);
        for &t in &times {
            let frame = render(|led, t| script.color(led, t), &leds, t);
            assert!(frame.is_ok(), "{name} at {t}: {}", frame.err().unwrap());
        }
    }
}

#[hegel::test(test_cases = 20)]
fn shuffle_plays_one_effect_from_its_start_between_crossfades(tc: TestCase) {
    let leds = tc.draw(tree());
    let slot = tc.draw(gs::integers::<u32>().max_value(200));
    let into = tc.draw(gs::floats::<f64>().min_value(2.0).max_value(29.9));
    let t = 30.0 * f64::from(slot) + into;

    let frame = |script: &Script, t| render(|led, t| script.color(led, t), &leds, t).unwrap();
    let shuffled = frame(&load("shuffle", &leds), t);
    let playing: Vec<String> = effects()
        .into_iter()
        .filter(|name| name != "shuffle" && frame(&load(name, &leds), into) == shuffled)
        .collect();
    // Two effects could agree on a tiny map; at least one must be the one playing.
    assert!(!playing.is_empty(), "slot {slot}, {into} s in: no effect matches");
}

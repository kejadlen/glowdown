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

use std::f64::consts::PI;
use std::io::Write as _;

use camino::Utf8Path;
use firmament_server::Error;
use firmament_server::catalog::Catalog;
use firmament_server::catalog::Effect;
use firmament_server::cone::Cone;
use firmament_server::ddp;
use firmament_server::effect::EffectLed;
use firmament_server::effect::Rgb;
use firmament_server::effect::effect_leds;
use firmament_server::effect::render;
use firmament_server::effect::scale;
use firmament_server::light::Command;
use firmament_server::light::Light;
use firmament_server::positions;
use firmament_server::positions::Led;
use firmament_server::positions::Positions;
use firmament_server::script::Script;
use hegel::TestCase;
use hegel::generators as gs;

/// A coordinate in meters, on a centimeter grid so a map's nonzero extents can't be so small
/// that float rounding swamps them.
fn coordinate(tc: &TestCase) -> f64 {
    f64::from(tc.draw(gs::integers::<i32>().min_value(-10_000).max_value(10_000))) / 100.0
}

#[hegel::composite]
fn leds(tc: &TestCase) -> Vec<Led> {
    let count = tc.draw(gs::integers::<usize>().min_value(positions::MIN_LEDS).max_value(40));
    (0..count)
        .map(|index| Led {
            index,
            x: coordinate(tc),
            y: coordinate(tc),
            z: coordinate(tc),
            views: tc.draw(gs::integers::<u32>()),
            suspect: tc.draw(gs::booleans()),
            extrapolated: tc.draw(gs::booleans()),
        })
        .collect()
}

#[hegel::composite]
fn cones(tc: &TestCase) -> Option<Cone> {
    tc.draw(gs::booleans()).then(|| Cone {
        axis_x: coordinate(tc),
        axis_z: coordinate(tc),
        apex_y: coordinate(tc),
        slope: tc.draw(gs::floats::<f64>().min_value(0.01).max_value(10.0)),
    })
}

#[hegel::test]
fn packets_carry_the_whole_frame_at_their_offsets_and_push_only_the_last(tc: TestCase) {
    let pixels = tc.draw(gs::integers::<usize>().min_value(1).max_value(3 * positions::MAX_LEDS));
    let frame: Vec<u8> = (0..pixels * 3).map(|_| tc.draw(gs::integers::<u8>())).collect();
    let sequence = tc.draw(gs::integers::<u8>().min_value(1).max_value(15));

    let packets = ddp::packets(&frame, sequence).unwrap();

    let mut data = Vec::new();
    for (i, packet) in packets.iter().enumerate() {
        let (header, chunk) = packet.split_at(ddp::HEADER_SIZE);
        let push = i + 1 == packets.len();
        assert_eq!(header[..4], [0x40 | u8::from(push), sequence, 0x0B, 1]);
        assert_eq!(u32::from_be_bytes(header[4..8].try_into().unwrap()) as usize, data.len());
        assert_eq!(u16::from_be_bytes(header[8..10].try_into().unwrap()) as usize, chunk.len());
        assert!(!chunk.is_empty() && chunk.len() <= ddp::MAX_DATA);
        data.extend_from_slice(chunk);
    }
    assert_eq!(data, frame);
}

#[hegel::test]
fn packets_reject_partial_pixels_and_sequences_outside_1_to_15(tc: TestCase) {
    let len = tc.draw(gs::integers::<usize>().max_value(3000));
    let sequence = tc.draw(gs::integers::<u8>());
    let frame = vec![0; len];

    match ddp::packets(&frame, sequence) {
        Ok(_) => assert!(len > 0 && len.is_multiple_of(3) && (1..=15).contains(&sequence)),
        Err(Error::Frame { len: reported }) => {
            assert!(reported == len && (len == 0 || !len.is_multiple_of(3)))
        }
        Err(Error::Sequence { sequence: reported }) => {
            assert!(
                reported == sequence
                    && !(1..=15).contains(&sequence)
                    && len > 0
                    && len.is_multiple_of(3)
            );
        }
        Err(e) => panic!("unexpected error: {e}"),
    }
}

#[hegel::test]
fn scale_rounds_each_channel_times_brightness_over_255(tc: TestCase) {
    let frame: Vec<u8> = tc.draw(gs::vecs(gs::integers::<u8>()).max_size(30));
    let brightness = tc.draw(gs::integers::<u8>());

    // 255 is odd, so c * b / 255 is never exactly half way between whole numbers.
    let expected: Vec<u8> = frame
        .iter()
        .map(|&c| ((2 * u32::from(c) * u32::from(brightness) + 255) / 510) as u8)
        .collect();
    assert_eq!(scale(&frame, brightness), expected);
}

#[hegel::test]
fn render_gives_one_triple_per_led_and_black_for_extrapolated(tc: TestCase) {
    let leds = effect_leds(&tc.draw(leds()), None);
    let lit = [0, 1, 2].map(|_| tc.draw(gs::integers::<u8>()));

    let frame = render(|_, _| Ok::<_, ()>(Rgb(lit)), &leds, 0.0).unwrap();

    assert_eq!(frame.len(), 3 * leds.len());
    for (led, triple) in leds.iter().zip(frame.chunks(3)) {
        let expected = if led.led.extrapolated { [0; 3] } else { lit };
        assert_eq!(triple, expected, "LED {}", led.led.index);
    }
}

#[hegel::test]
fn clamped_rounds_to_the_nearest_byte_with_ties_to_even(tc: TestCase) {
    let channels = [0, 1, 2].map(|_| tc.draw(gs::floats::<f64>()));

    let Rgb(rgb) = Rgb::clamped(channels);

    for (c, byte) in channels.into_iter().zip(rgb) {
        let nearest = if c.is_nan() { 0.0 } else { c.clamp(0.0, 255.0) };
        // No byte is closer, and a tie goes to the even one.
        let distance = (f64::from(byte) - nearest).abs();
        assert!(distance <= 0.5, "{c} -> {byte}");
        assert!(distance < 0.5 || byte % 2 == 0, "{c} -> {byte}");
    }
}

#[hegel::test]
fn effect_leds_keep_every_led_and_put_the_lit_ones_in_range(tc: TestCase) {
    let leds = tc.draw(leds());
    let cone = tc.draw(cones());

    let placed = effect_leds(&leds, cone.as_ref());

    assert_eq!(placed.iter().map(|e| &e.led).collect::<Vec<_>>(), leds.iter().collect::<Vec<_>>());
    let any_lit = leds.iter().any(|l| !l.extrapolated);
    let eps = 1e-9;
    for e in placed.iter().filter(|e| !any_lit || !e.led.extrapolated) {
        assert!((-eps..=1.0 + eps).contains(&e.h), "h {}", e.h);
        assert!((-eps..=1.0 + eps).contains(&e.r), "r {}", e.r);
        for n in [e.nx, e.ny, e.nz] {
            assert!((-1.0 - eps..=1.0 + eps).contains(&n), "n {n}");
        }
    }
    for e in &placed {
        assert!((-PI..=PI).contains(&e.theta), "theta {}", e.theta);
    }
}

#[hegel::test]
fn effect_leds_dont_move_when_the_whole_map_does(tc: TestCase) {
    let leds = tc.draw(leds());
    let cone = tc.draw(cones());
    let [dx, dy, dz] = [0, 1, 2].map(|_| coordinate(&tc));

    let shifted: Vec<Led> =
        leds.iter().map(|l| Led { x: l.x + dx, y: l.y + dy, z: l.z + dz, ..l.clone() }).collect();
    let shifted_cone = cone.map(|c| Cone {
        axis_x: c.axis_x + dx,
        axis_z: c.axis_z + dz,
        apex_y: c.apex_y + dy,
        ..c
    });

    let coordinates = |e: &EffectLed| [e.h, e.r, e.nx, e.ny, e.nz];
    let before = effect_leds(&leds, cone.as_ref());
    let after = effect_leds(&shifted, shifted_cone.as_ref());
    for (b, a) in before.iter().zip(&after) {
        for (x, y) in coordinates(b).iter().zip(coordinates(a)) {
            // Shifting by up to 100 m loses a few ulps of a 100 m coordinate, scaled up by
            // however small the map's extent is; compare relative to that.
            assert!(
                (x - y).abs() <= 1e-6 * (1.0 + x.abs()),
                "{:?} != {:?}",
                coordinates(b),
                coordinates(a)
            );
        }
    }
}

#[hegel::test]
fn rainbow_is_fully_saturated_and_bright(tc: TestCase) {
    let leds = effect_leds(&tc.draw(leds()), None);
    let t = tc.draw(gs::floats::<f64>().min_value(0.0).max_value(1e6));

    let script = Script::load(&Effect::builtin("rainbow").unwrap(), &leds).unwrap();
    for led in &leds {
        let Rgb(rgb) = script.color(led, t).unwrap();
        assert_eq!((rgb.iter().min(), rgb.iter().max()), (Some(&0), Some(&255)), "{rgb:?}");
    }
}

#[hegel::test]
fn positions_read_back_what_was_written(tc: TestCase) {
    let finite = || gs::floats::<f64>().allow_nan(false).allow_infinity(false);
    let leds: Vec<Led> = tc
        .draw(leds())
        .into_iter()
        .map(|led| Led { x: tc.draw(finite()), y: tc.draw(finite()), z: tc.draw(finite()), ..led })
        .collect();
    let cone = tc.draw(cones());

    let mut text = String::from("index,x,y,z,views,suspect,extrapolated");
    if cone.is_some() {
        text.push_str(",cone_axis_x,cone_axis_z,cone_apex_y,cone_slope");
    }
    text.push('\n');
    for led in &leds {
        let flag = |b: bool| u8::from(b);
        text.push_str(&format!(
            "{},{},{},{},{},{},{}",
            led.index,
            led.x,
            led.y,
            led.z,
            led.views,
            flag(led.suspect),
            flag(led.extrapolated)
        ));
        if let Some(c) = &cone {
            text.push_str(&format!(",{},{},{},{}", c.axis_x, c.axis_z, c.apex_y, c.slope));
        }
        text.push('\n');
    }
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(text.as_bytes()).unwrap();

    let read = positions::read(Utf8Path::from_path(file.path()).unwrap()).unwrap();

    assert_eq!(read, Positions { leds, cone });
}

#[hegel::composite]
fn light(tc: &TestCase) -> Light {
    let names: Vec<String> = Catalog::builtin().names().map(str::to_owned).collect();
    Light {
        on: tc.draw(gs::booleans()),
        brightness: tc.draw(gs::integers::<u8>()),
        effect: tc.draw(gs::sampled_from(names)),
    }
}

#[hegel::test]
fn a_light_picks_up_where_its_state_left_off(tc: TestCase) {
    let light = tc.draw(light());
    let mut restored = Light::off("rainbow".to_owned());
    let command = Command::parse(light.state().as_bytes()).unwrap();
    restored.apply(command, &Catalog::builtin()).unwrap();
    assert_eq!(restored, light);
}

#[hegel::test]
fn a_command_changes_just_the_fields_it_names(tc: TestCase) {
    let catalog = Catalog::builtin();
    let before = tc.draw(light());
    let on = tc.draw(gs::optional(gs::booleans()));
    let brightness = tc.draw(gs::optional(gs::integers::<u8>()));
    let mut names: Vec<String> = catalog.names().map(str::to_owned).collect();
    names.push("sparkle".to_owned());
    let effect = tc.draw(gs::optional(gs::sampled_from(names)));
    let mut json = serde_json::Map::new();
    if let Some(on) = on {
        json.insert("state".into(), (if on { "ON" } else { "OFF" }).into());
    }
    if let Some(brightness) = brightness {
        json.insert("brightness".into(), brightness.into());
    }
    if let Some(effect) = &effect {
        json.insert("effect".into(), effect.as_str().into());
    }

    let mut after = before.clone();
    let command = Command::parse(serde_json::Value::Object(json).to_string().as_bytes()).unwrap();
    let result = after.apply(command, &catalog);

    assert_eq!(after.on, on.unwrap_or(before.on));
    assert_eq!(after.brightness, brightness.unwrap_or(before.brightness));
    let unknown = effect.as_ref().is_some_and(|name| catalog.get(name).is_none());
    assert_eq!(result.is_err(), unknown);
    let expected = effect.filter(|_| !unknown).unwrap_or(before.effect);
    assert_eq!(after.effect, expected);
}

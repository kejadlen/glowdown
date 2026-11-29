//! One version of an effect file: Fennel, compiled and run in its own embedded Lua.

use camino::Utf8Path;
use mlua::Function;
use mlua::Lua;
use mlua::MultiValue;
use mlua::Table;
use mlua::Value;

use crate::catalog::Effect;
use crate::catalog::builtin_module;
use crate::effect::EffectLed;
use crate::effect::Rgb;
use crate::error::EffectError;

/// The Fennel compiler, version 1.6.1, from <https://fennel-lang.org/downloads>.
const FENNEL: &str = include_str!("../vendor/fennel.lua");

/// Finds `(require :lib.noise)` at `lib/noise.fnl` beside the effect, if it's a file, or else
/// built in, and names it that in errors; Fennel's own searcher names the whole path, which Lua
/// cuts short.
const SEARCHER: &str = r#"
local fennel, dir, builtin = ...
table.insert(package.searchers, 2, function(name)
  local relative = name:gsub("%.", "/") .. ".fnl"
  local source, found
  if dir then
    local file = io.open(dir .. "/" .. relative, "rb")
    if file then
      source, found = file:read("a"), dir .. "/" .. relative
      file:close()
    end
  end
  if not source then
    source, found = builtin(relative), "built-in " .. relative
  end
  if not source then
    return "\n\tno file '" .. relative .. "' beside the effect or built in"
  end
  return function(...)
    return fennel.eval(source, {filename = relative, correlate = true}, ...)
  end, found
end)
"#;

/// An effect, loaded: its `color` function, and a table for each LED to call it with.
pub struct Script {
    color: Function,
    leds: Vec<Table>,
    // The functions and tables above live in this state.
    _lua: Lua,
}

impl Script {
    /// Run the effect, which evaluates to its `color` function or a table holding it, and give
    /// it a table for each of `leds`. It can `require` Fennel modules, as `(require :lib.noise)`
    /// loads `lib/noise.fnl`: an effect file's from beside it, then the built-in ones.
    pub fn load(effect: &Effect, leds: &[EffectLed]) -> Result<Self, EffectError> {
        let (source, dir) = match effect {
            Effect::File(path) => {
                let dir = path.parent().map_or("", Utf8Path::as_str);
                let dir = if dir.is_empty() { "." } else { dir };
                (fs_err::read_to_string(path).map_err(EffectError::Read)?, Some(dir))
            }
            Effect::Builtin { source, .. } => ((*source).to_owned(), None),
        };
        let file = effect.file_name();

        let lua = Lua::new();
        let fennel: Table = lua.load(FENNEL).set_name("@fennel.lua").eval().map_err(script)?;
        let builtin = lua
            .create_function(|_, relative: String| Ok(builtin_module(&relative)))
            .map_err(script)?;
        lua.load(SEARCHER)
            .set_name("@searcher.lua")
            .call::<()>((&fennel, dir, builtin))
            .map_err(script)?;
        let options = lua.create_table().map_err(script)?;
        options.set("filename", file.as_str()).map_err(script)?;
        // Compile so Lua's line numbers in runtime errors are the Fennel file's.
        options.set("correlate", true).map_err(script)?;
        let eval: Function = fennel.get("eval").map_err(script)?;
        let module: Value = eval.call((source, options)).map_err(script)?;
        let color = match module {
            Value::Function(color) => Some(color),
            Value::Table(module) => match module.get("color").map_err(script)? {
                Value::Function(color) => Some(color),
                _ => None,
            },
            _ => None,
        }
        .ok_or(EffectError::NoColor { file })?;

        let leds = leds.iter().map(|led| led_table(&lua, led)).collect::<Result<_, _>>();
        Ok(Self { color, leds: leds.map_err(script)?, _lua: lua })
    }

    /// One LED's color at `t` seconds since the stream started.
    pub fn color(&self, led: &EffectLed, t: f64) -> Result<Rgb, EffectError> {
        let index = led.led.index;
        // The tables were made from the same LEDs, so every index has one.
        let Some(table) = self.leds.get(index) else { return Ok(Rgb::BLACK) };
        let returned: MultiValue = self.color.call((table, t)).map_err(script)?;
        let [r, g, b] = <[Value; 3]>::try_from(returned.iter().cloned().collect::<Vec<_>>())
            .map_err(|_| EffectError::NotRgb { returned: show(&returned), index })?;
        match [number(&r), number(&g), number(&b)] {
            [Some(r), Some(g), Some(b)] if [r, g, b].iter().all(|c| c.is_finite()) => {
                Ok(Rgb::clamped([r, g, b]))
            }
            _ => Err(EffectError::NotNumbers { returned: show(&returned), index }),
        }
    }
}

/// An LED as an effect sees it, with the same fields as [`EffectLed`].
fn led_table(lua: &Lua, led: &EffectLed) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    // An index is at most 499, and views count a capture's cycles.
    #[allow(clippy::cast_possible_wrap)]
    let (index, views) = (led.led.index as i64, i64::from(led.led.views));
    table.set("index", index)?;
    table.set("views", views)?;
    table.set("suspect", led.led.suspect)?;
    table.set("extrapolated", led.led.extrapolated)?;
    for (name, value) in [
        ("x", led.led.x),
        ("y", led.led.y),
        ("z", led.led.z),
        ("h", led.h),
        ("r", led.r),
        ("theta", led.theta),
        ("nx", led.nx),
        ("ny", led.ny),
        ("nz", led.nz),
    ] {
        table.set(name, value)?;
    }
    Ok(table)
}

/// The first line of a Lua or Fennel error, which names the file and line. Fennel's compile
/// errors go on with the offending code and suggestions, and Lua's with a traceback.
fn script(error: mlua::Error) -> EffectError {
    let message = match &error {
        mlua::Error::RuntimeError(message) | mlua::Error::SyntaxError { message, .. } => {
            message.clone()
        }
        // mlua's own failures, such as running out of memory; a script's all arrive as above.
        other => other.to_string(), // cov-excl-line
    };
    EffectError::Script(message.lines().next().unwrap_or_default().to_owned())
}

fn number(value: &Value) -> Option<f64> {
    match value {
        // Lua integers hold what a color can.
        #[allow(clippy::cast_precision_loss)]
        Value::Integer(i) => Some(*i as f64),
        Value::Number(n) => Some(*n),
        _ => None,
    }
}

/// What `color` returned, for an error message.
fn show(returned: &MultiValue) -> String {
    if returned.is_empty() {
        return "nothing".to_owned();
    }
    let shown: Vec<String> = returned
        .iter()
        .map(|value| match value {
            Value::Nil => "nil".to_owned(),
            Value::Boolean(b) => b.to_string(),
            Value::Integer(i) => i.to_string(),
            Value::Number(n) => n.to_string(),
            Value::String(s) => format!("{:?}", s.to_string_lossy()),
            other => other.type_name().to_owned(),
        })
        .collect();
    shown.join(", ")
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;
    use crate::effect::effect_leds;
    use crate::positions::Led;

    fn leds() -> Vec<EffectLed> {
        let led = |index, y, extrapolated| Led {
            index,
            x: 0.0,
            y,
            z: 0.0,
            views: 2,
            suspect: index == 1,
            extrapolated,
        };
        effect_leds(&[led(0, 0.0, false), led(1, 1.0, false), led(2, 2.0, true)], None)
    }

    fn effect(source: &str) -> tempfile::NamedTempFile {
        let mut file = tempfile::Builder::new().suffix(".fnl").tempfile().unwrap();
        file.write_all(source.as_bytes()).unwrap();
        file
    }

    fn load(source: &str) -> Result<Script, EffectError> {
        let file = effect(source);
        Script::load(&file_effect(file.path()), &leds())
    }

    fn file_effect(path: &std::path::Path) -> Effect {
        Effect::File(Utf8Path::from_path(path).unwrap().to_owned())
    }

    fn colors(script: &Script, t: f64) -> Vec<Rgb> {
        leds().iter().map(|led| script.color(led, t).unwrap()).collect()
    }

    #[test]
    fn gives_color_each_leds_fields_and_the_time() {
        let script = load(
            "; LED 2 is extrapolated, so the heights only span LEDs 0 and 1.
             (fn color [led t]
               (values (* 100 led.h) (if led.suspect 1 0) (+ t led.index led.views led.x led.y led.z)))
             {: color}",
        )
        .unwrap();
        assert_eq!(colors(&script, 7.0), [Rgb([0, 0, 9]), Rgb([100, 1, 11]), Rgb([200, 0, 13])]);

        let script = load(
            "(fn [led] (values (if led.extrapolated 1 0) (+ led.r led.theta) (+ led.nx led.ny led.nz 2)))",
        )
        .unwrap();
        assert_eq!(colors(&script, 0.0), [Rgb([0, 0, 1]), Rgb([0, 0, 3]), Rgb([1, 0, 5])]);
    }

    #[test]
    fn rounds_and_clamps_what_color_returns() {
        let script = load("(fn [] (values -5 300.5 12.5))").unwrap();
        assert_eq!(script.color(&leds()[0], 0.0).unwrap(), Rgb([0, 255, 12]));
    }

    #[test]
    fn rejects_returns_that_arent_three_numbers() {
        let cases = [
            ("(fn [] (values 1 2))", "color returned 1, 2 for LED 0; expected r, g, b"),
            ("(fn [] nil)", "color returned nil for LED 0; expected r, g, b"),
            ("(fn [])", "color returned nothing for LED 0; expected r, g, b"),
            ("(fn [] (values 1 2 3 4))", "color returned 1, 2, 3, 4 for LED 0; expected r, g, b"),
            (
                "(fn [] (values 1 2 \"3\"))",
                "color returned 1, 2, \"3\" for LED 0; expected numbers",
            ),
            (
                "(fn [] (values true 2.5 {}))",
                "color returned true, 2.5, table for LED 0; expected numbers",
            ),
            ("(fn [] (values 1 2 (/ 0 0)))", "for LED 0; expected numbers"),
            ("(fn [] (values (/ 1 0) 2 3))", "for LED 0; expected numbers"),
        ];
        for (source, expected) in cases {
            let error = load(source).unwrap().color(&leds()[0], 0.0).unwrap_err().to_string();
            assert!(error.contains(expected), "{source}: {error}");
        }
    }

    #[test]
    fn names_the_file_and_line_of_an_error() {
        let file = effect("(fn color [led t]\n\n  (+ led.missing 1))\n{: color}");
        let name = file.path().file_name().unwrap().to_str().unwrap().to_owned();
        let script = Script::load(&file_effect(file.path()), &leds()).unwrap();
        let error = script.color(&leds()[0], 0.0).unwrap_err().to_string();
        assert!(error.starts_with(&format!("{name}:3: attempt to perform arithmetic")), "{error}");
        assert!(!error.contains('\n'), "{error}");

        let cases = [
            (
                "(fn color [led t]\n  (values 1 2 3)",
                ":2:16: Parse error: expected closing delimiter",
            ),
            (
                "(fn color [led t]\n  (oops led))\n{: color}",
                ":2:3: Compile error: unknown identifier: oops",
            ),
            ("\n(error \"no\")", ":2: no"),
        ];
        for (source, expected) in cases {
            let error = load(source).err().unwrap().to_string();
            assert!(error.contains(expected) && !error.contains('\n'), "{source}: {error}");
        }
    }

    #[test]
    fn requires_modules_beside_the_effect() {
        let dir = tempfile::tempdir().unwrap();
        let dir_path = Utf8Path::from_path(dir.path()).unwrap();
        fs_err::create_dir(dir_path.join("lib")).unwrap();
        fs_err::write(dir_path.join("lib/twice.fnl"), "(fn twice [x] (* 2 x))\n{: twice}").unwrap();
        fs_err::write(
            dir_path.join("e.fnl"),
            "(local {: twice} (require :lib.twice))\n(fn [] (values (twice 3) 0 (twice nil)))",
        )
        .unwrap();
        let script = Script::load(&Effect::File(dir_path.join("e.fnl")), &leds()).unwrap();
        let error = script.color(&leds()[0], 0.0).unwrap_err().to_string();
        assert!(error.starts_with("lib/twice.fnl:1: attempt to perform arithmetic"), "{error}");
        let error = load("(require :missing)").err().unwrap().to_string();
        assert!(error.contains("module 'missing' not found"), "{error}");
    }

    #[test]
    fn requires_builtin_modules_unless_one_is_beside_the_effect() {
        let noise = "(local {: noise} (require :lib.noise))\n(fn [] (values (* 255 (noise 0.5 0.5 0.5)) 0 0))";
        let builtin = load(noise).unwrap().color(&leds()[0], 0.0).unwrap();
        assert_ne!(builtin, Rgb::BLACK);

        let dir = tempfile::tempdir().unwrap();
        let dir_path = Utf8Path::from_path(dir.path()).unwrap();
        fs_err::create_dir(dir_path.join("lib")).unwrap();
        fs_err::write(dir_path.join("lib/noise.fnl"), "{:noise (fn [] 0)}").unwrap();
        fs_err::write(dir_path.join("e.fnl"), noise).unwrap();
        let beside = Script::load(&Effect::File(dir_path.join("e.fnl")), &leds()).unwrap();
        assert_eq!(beside.color(&leds()[0], 0.0).unwrap(), Rgb::BLACK);
    }

    #[test]
    fn loads_builtin_effects_with_their_builtin_modules() {
        let shuffle = Script::load(&Effect::builtin("shuffle").unwrap(), &leds()).unwrap();
        shuffle.color(&leds()[0], 0.0).unwrap();
        let broken = Effect::Builtin { name: "broken", source: "(fn [] (+ nil 1))" };
        let error = Script::load(&broken, &leds()).unwrap().color(&leds()[0], 0.0).unwrap_err();
        assert!(error.to_string().starts_with("broken.fnl:1:"), "{error}");
    }

    #[test]
    fn needs_a_color_function() {
        for source in ["{:colour (fn [])}", "{:color 1}", "42"] {
            let error = load(source).err().unwrap();
            assert!(matches!(error, EffectError::NoColor { .. }), "{source}: {error}");
        }
        let missing = Effect::File("no/such/effect.fnl".into());
        let error = Script::load(&missing, &leds()).err().unwrap();
        assert!(error.to_string().contains("no/such/effect.fnl"), "{error}");
    }

    #[test]
    fn rainbow_matches_colorsys_in_each_sixth_of_the_hue_circle() {
        let script = Script::load(&Effect::builtin("rainbow").unwrap(), &leds()).unwrap();
        // LED 0 is at h=0, so the hue is -0.2 t, wrapped; from Python's colorsys.
        let at = |t: f64| script.color(&leds()[0], t).unwrap();
        assert_eq!(at(0.0), Rgb([255, 0, 0]));
        assert_eq!(at(4.75), Rgb([255, 76, 0]));
        assert_eq!(at(4.0), Rgb([204, 255, 0]));
        assert_eq!(at(3.0), Rgb([0, 255, 102]));
        assert_eq!(at(2.25), Rgb([0, 178, 255]));
        assert_eq!(at(1.25), Rgb([128, 0, 255]));
        assert_eq!(at(0.5), Rgb([255, 0, 153]));
    }
}

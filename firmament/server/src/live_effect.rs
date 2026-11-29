use std::rc::Rc;
use std::time::SystemTime;

use crate::catalog::Effect;
use crate::effect::EffectLed;
use crate::effect::render;
use crate::error::Error;
use crate::script::Script;

/// An effect that reloads when its file changes, and falls back to the last version that worked.
/// A built-in effect loads once.
pub struct LiveEffect {
    effect: Effect,
    loaded: bool,
    modified: Option<SystemTime>,
    current: Option<Rc<Script>>,
    working: Option<Rc<Script>>,
}

/// Something the stream should tell whoever's editing the effect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    Reloaded { file: String },
    Problem(String),
}

impl LiveEffect {
    /// `effect`, loaded on the first frame.
    pub fn open(effect: Effect) -> Result<Self, Error> {
        if let Effect::File(path) = &effect
            && !path.is_file()
        {
            return Err(Error::NoEffectFile { path: path.clone() });
        }
        Ok(Self { effect, loaded: false, modified: None, current: None, working: None })
    }

    pub fn effect(&self) -> &Effect {
        &self.effect
    }

    /// One RGB frame at `t` seconds, from the newest version of the file that loads and renders,
    /// or black if none has since the file last changed.
    pub fn frame(
        &mut self,
        leds: &[EffectLed],
        t: f64,
        report: &mut impl FnMut(Report),
    ) -> Vec<u8> {
        self.reload_if_changed(leds, report);
        while let Some(current) = self.current.clone() {
            match render(|led, t| current.color(led, t), leds, t) {
                Ok(frame) => {
                    self.working = Some(current);
                    return frame;
                }
                Err(e) => {
                    let fallback = self.working.take().filter(|w| !Rc::ptr_eq(w, &current));
                    let then = if fallback.is_some() {
                        "going back to the last version that worked"
                    } else {
                        "showing black until the file changes"
                    };
                    report(Report::Problem(format!("{e}; {then}")));
                    self.current.clone_from(&fallback);
                    self.working = fallback;
                }
            }
        }
        vec![0; leds.len().saturating_mul(3)]
    }

    fn reload_if_changed(&mut self, leds: &[EffectLed], report: &mut impl FnMut(Report)) {
        let modified = match &self.effect {
            // Editors that save by renaming leave the path missing for a moment.
            Effect::File(path) => match fs_err::metadata(path).and_then(|m| m.modified()) {
                Ok(modified) => Some(modified),
                Err(_) => return,
            },
            Effect::Builtin { .. } => None,
        };
        if self.loaded && self.modified == modified {
            return;
        }
        let first = !self.loaded;
        self.loaded = true;
        self.modified = modified;
        match Script::load(&self.effect, leds) {
            Ok(script) => {
                self.current = Some(Rc::new(script));
                if !first {
                    report(Report::Reloaded { file: self.effect.file_name() });
                }
            }
            Err(e) => {
                let keeping =
                    if self.current.is_some() { "; keeping the current version" } else { "" };
                report(Report::Problem(format!("{e}{keeping}")));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use camino::Utf8PathBuf;

    use super::*;
    use crate::effect::effect_leds;
    use crate::positions::Led;

    fn leds() -> Vec<EffectLed> {
        let led = |index| Led {
            index,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            views: 1,
            suspect: false,
            extrapolated: false,
        };
        effect_leds(&[led(0), led(1)], None)
    }

    /// An effect file whose saves each move its modified time a second on, so a save is always
    /// a change even on filesystems with coarse timestamps.
    struct EffectFile {
        dir: tempfile::TempDir,
        saves: u64,
    }

    impl EffectFile {
        fn new(source: &str) -> Self {
            let mut effect = Self { dir: tempfile::tempdir().unwrap(), saves: 0 };
            effect.save(source);
            effect
        }

        fn path(&self) -> Utf8PathBuf {
            Utf8PathBuf::from_path_buf(self.dir.path().join("e.fnl")).unwrap()
        }

        fn save(&mut self, source: &str) {
            self.saves += 1;
            fs_err::write(self.path(), source).unwrap();
            let file = fs_err::File::options().write(true).open(self.path()).unwrap();
            file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(self.saves)).unwrap();
        }

        fn live(&self) -> LiveEffect {
            LiveEffect::open(Effect::File(self.path())).unwrap()
        }
    }

    fn frame(live: &mut LiveEffect) -> (Vec<u8>, Vec<Report>) {
        let mut reports = Vec::new();
        let frame = live.frame(&leds(), 0.0, &mut |r| reports.push(r));
        (frame, reports)
    }

    fn problems(reports: &[Report]) -> Vec<&str> {
        reports.iter().filter_map(problem).collect()
    }

    fn problem(report: &Report) -> Option<&str> {
        match report {
            Report::Problem(message) => Some(message),
            Report::Reloaded { .. } => None,
        }
    }

    const WHITE: &str = "(fn [] (values 255 255 255))";
    const RED: &str = "(fn [] (values 255 0 0))";
    const BROKEN: &str = "(fn [] (values 1 2)";
    const FAILS: &str = "(fn [] (error \"nope\"))";

    #[test]
    fn needs_the_file_to_exist() {
        let error = LiveEffect::open(Effect::File("no/such.fnl".into())).err().unwrap();
        assert!(matches!(&error, Error::NoEffectFile { path } if path == "no/such.fnl"), "{error}");
    }

    #[test]
    fn reloads_when_the_file_changes() {
        let mut effect = EffectFile::new(WHITE);
        let mut live = effect.live();
        assert_eq!(live.effect(), &Effect::File(effect.path()));
        assert_eq!(frame(&mut live), (vec![255; 6], vec![]));
        assert_eq!(frame(&mut live), (vec![255; 6], vec![]));

        effect.save(RED);
        let reloaded = vec![Report::Reloaded { file: "e.fnl".to_owned() }];
        assert_eq!(frame(&mut live), (vec![255, 0, 0, 255, 0, 0], reloaded));
    }

    #[test]
    fn keeps_playing_when_a_save_doesnt_load() {
        let mut effect = EffectFile::new(WHITE);
        let mut live = effect.live();
        frame(&mut live);

        effect.save(BROKEN);
        let (frame, reports) = frame(&mut live);
        assert_eq!(frame, [255; 6]);
        assert_eq!(reports.len(), 1);
        assert!(problems(&reports)[0].ends_with("; keeping the current version"), "{reports:?}");
    }

    #[test]
    fn goes_back_to_the_last_working_version_when_a_save_fails_to_render() {
        let mut effect = EffectFile::new(WHITE);
        let mut live = effect.live();
        frame(&mut live);

        effect.save(FAILS);
        let (first, reports) = frame(&mut live);
        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0], Report::Reloaded { file: "e.fnl".to_owned() });
        let message = problems(&reports)[0];
        assert!(message.ends_with("; going back to the last version that worked"), "{message}");
        assert!(message.contains("nope"), "{message}");
        assert_eq!(first, [255; 6]);
        assert_eq!(frame(&mut live), (vec![255; 6], vec![]));
    }

    #[test]
    fn shows_black_until_the_file_changes_when_nothing_works() {
        let mut effect = EffectFile::new(FAILS);
        let mut live = effect.live();
        let (black, reports) = frame(&mut live);
        assert_eq!(black, [0; 6]);
        assert_eq!(reports.len(), 1);
        assert!(problems(&reports)[0].ends_with("; showing black until the file changes"));
        assert_eq!(frame(&mut live), (vec![0; 6], vec![]));

        effect.save(WHITE);
        let reloaded = vec![Report::Reloaded { file: "e.fnl".to_owned() }];
        assert_eq!(frame(&mut live), (vec![255; 6], reloaded));
    }

    #[test]
    fn starts_black_when_the_first_load_fails() {
        let effect = EffectFile::new(BROKEN);
        let mut live = effect.live();
        let (black, reports) = frame(&mut live);
        assert_eq!(black, [0; 6]);
        assert_eq!(reports.len(), 1);
        assert!(!problems(&reports)[0].contains("keeping"), "{reports:?}");
    }

    #[test]
    fn loads_a_builtin_effect_once() {
        let mut live = LiveEffect::open(Effect::Builtin { name: "w", source: WHITE }).unwrap();
        assert_eq!(frame(&mut live), (vec![255; 6], vec![]));
        assert_eq!(frame(&mut live), (vec![255; 6], vec![]));

        let mut live = LiveEffect::open(Effect::Builtin { name: "b", source: BROKEN }).unwrap();
        let (black, reports) = frame(&mut live);
        assert_eq!((black, reports.len()), (vec![0; 6], 1));
        assert_eq!(frame(&mut live), (vec![0; 6], vec![]));
    }

    #[test]
    fn keeps_playing_while_the_file_is_missing() {
        let effect = EffectFile::new(WHITE);
        let mut live = effect.live();
        frame(&mut live);
        fs_err::remove_file(effect.path()).unwrap();
        assert_eq!(frame(&mut live), (vec![255; 6], vec![]));
    }
}

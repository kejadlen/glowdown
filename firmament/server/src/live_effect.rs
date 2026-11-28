use std::rc::Rc;
use std::time::SystemTime;

use camino::Utf8Path;
use camino::Utf8PathBuf;

use crate::effect::EffectLed;
use crate::effect::render;
use crate::error::Error;
use crate::script::Script;

/// An effect file that reloads when it changes, and falls back to the last version that worked.
pub struct LiveEffect {
    path: Utf8PathBuf,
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
    /// The effect file at `path`, loaded on the first frame.
    pub fn open(path: Utf8PathBuf) -> Result<Self, Error> {
        if !path.is_file() {
            return Err(Error::NoEffectFile { path });
        }
        Ok(Self { path, modified: None, current: None, working: None })
    }

    pub fn path(&self) -> &Utf8Path {
        &self.path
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
        // Editors that save by renaming leave the path missing for a moment.
        let Ok(modified) = fs_err::metadata(&self.path).and_then(|m| m.modified()) else {
            return;
        };
        if self.modified == Some(modified) {
            return;
        }
        let first = self.modified.is_none();
        self.modified = Some(modified);
        match Script::load(&self.path, leds) {
            Ok(script) => {
                self.current = Some(Rc::new(script));
                if !first {
                    let file = self.path.file_name().unwrap_or(self.path.as_str()).to_owned();
                    report(Report::Reloaded { file });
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
    struct Effect {
        dir: tempfile::TempDir,
        saves: u64,
    }

    impl Effect {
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
            LiveEffect::open(self.path()).unwrap()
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
        let error = LiveEffect::open(Utf8PathBuf::from("no/such.fnl")).err().unwrap();
        assert!(matches!(&error, Error::NoEffectFile { path } if path == "no/such.fnl"), "{error}");
    }

    #[test]
    fn reloads_when_the_file_changes() {
        let mut effect = Effect::new(WHITE);
        let mut live = effect.live();
        assert_eq!(live.path(), effect.path());
        assert_eq!(frame(&mut live), (vec![255; 6], vec![]));
        assert_eq!(frame(&mut live), (vec![255; 6], vec![]));

        effect.save(RED);
        let reloaded = vec![Report::Reloaded { file: "e.fnl".to_owned() }];
        assert_eq!(frame(&mut live), (vec![255, 0, 0, 255, 0, 0], reloaded));
    }

    #[test]
    fn keeps_playing_when_a_save_doesnt_load() {
        let mut effect = Effect::new(WHITE);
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
        let mut effect = Effect::new(WHITE);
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
        let mut effect = Effect::new(FAILS);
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
        let effect = Effect::new(BROKEN);
        let mut live = effect.live();
        let (black, reports) = frame(&mut live);
        assert_eq!(black, [0; 6]);
        assert_eq!(reports.len(), 1);
        assert!(!problems(&reports)[0].contains("keeping"), "{reports:?}");
    }

    #[test]
    fn keeps_playing_while_the_file_is_missing() {
        let effect = Effect::new(WHITE);
        let mut live = effect.live();
        frame(&mut live);
        fs_err::remove_file(effect.path()).unwrap();
        assert_eq!(frame(&mut live), (vec![255; 6], vec![]));
    }
}

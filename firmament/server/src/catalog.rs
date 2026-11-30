//! The effects there are to play, by name: the built-in ones, and a folder's, which replace
//! built-in effects of the same name.

use std::collections::BTreeMap;

use camino::Utf8Path;
use camino::Utf8PathBuf;

use crate::error::Error;

/// Every file under `effects/`, by its path there, such as `lib/noise.fnl`.
static BUILTIN: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/builtin.rs"));

/// An effect's source: a file on disk, or one compiled into the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    File(Utf8PathBuf),
    Builtin { name: &'static str, source: &'static str },
}

impl Effect {
    /// The built-in effect called `name`, as in `rainbow`.
    pub fn builtin(name: &str) -> Option<Self> {
        BUILTIN.iter().find_map(|&(file, source)| {
            let stem = file.strip_suffix(".fnl")?;
            (stem == name && !stem.contains('/')).then_some(Self::Builtin { name: stem, source })
        })
    }

    /// The file name, for messages: `rainbow.fnl` for both kinds.
    pub fn file_name(&self) -> String {
        match self {
            Self::File(path) => path.file_name().unwrap_or(path.as_str()).to_owned(),
            Self::Builtin { name, .. } => format!("{name}.fnl"),
        }
    }
}

/// The built-in module at `relative`, as in `lib/noise.fnl`.
pub fn builtin_module(relative: &str) -> Option<&'static str> {
    BUILTIN.iter().find(|(file, _)| *file == relative).map(|(_, source)| *source)
}

/// Every effect by name, sorted. `lib/` holds modules effects share, not effects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalog {
    effects: BTreeMap<String, Effect>,
}

impl Catalog {
    /// Just the built-in effects.
    pub fn builtin() -> Self {
        let effects = BUILTIN
            .iter()
            .filter_map(|(file, _)| {
                let name = file.strip_suffix(".fnl")?;
                Some((name.to_owned(), Effect::builtin(name)?))
            })
            .collect();
        Self { effects }
    }

    /// The built-in effects, and the `.fnl` files directly in `dir`, if given.
    pub fn scan(dir: Option<&Utf8Path>) -> Result<Self, Error> {
        let Self { mut effects } = Self::builtin();
        if let Some(dir) = dir {
            for entry in fs_err::read_dir(dir)? {
                // A name that isn't UTF-8 can't be an effect's name in Home Assistant.
                let Ok(path) = Utf8PathBuf::from_path_buf(entry?.path()) else { continue };
                if let Some(name) = path.file_stem()
                    && path.extension() == Some("fnl")
                    && path.is_file()
                {
                    effects.insert(name.to_owned(), Effect::File(path.clone()));
                }
            }
        }
        Ok(Self { effects })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.effects.keys().map(String::as_str)
    }

    pub fn get(&self, name: &str) -> Option<&Effect> {
        self.effects.get(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILTINS: [&str; 16] = [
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
        "snowbank",
        "sun",
        "sweep",
        "waterfall",
    ];

    fn dir() -> (tempfile::TempDir, Utf8PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = Utf8PathBuf::from_path_buf(dir.path().to_owned()).unwrap();
        (dir, path)
    }

    #[test]
    fn has_the_builtin_effects_but_not_their_modules() {
        let catalog = Catalog::builtin();
        assert_eq!(catalog.names().collect::<Vec<_>>(), BUILTINS);
        assert_eq!(Catalog::scan(None).unwrap(), catalog);
        let rainbow = catalog.get("rainbow").unwrap();
        assert!(
            matches!(rainbow, Effect::Builtin { name: "rainbow", source } if source.contains("hsv"))
        );
        assert_eq!(rainbow.file_name(), "rainbow.fnl");
        assert_eq!(catalog.get("lib/noise"), None);
        assert!(builtin_module("lib/noise.fnl").unwrap().contains("(fn noise"));
        assert_eq!(builtin_module("noise.fnl"), None);
        assert_eq!(Effect::builtin("lib/noise"), None);
        assert_eq!(Effect::builtin("nope"), None);
    }

    #[test]
    fn adds_a_folders_effects_and_lets_them_replace_builtins() {
        let (_dir, path) = dir();
        for file in ["rainbow.fnl", "mine.fnl", "notes.txt"] {
            fs_err::write(path.join(file), "").unwrap();
        }
        fs_err::create_dir(path.join("lib")).unwrap();
        fs_err::create_dir(path.join("folder.fnl")).unwrap();
        fs_err::write(path.join("lib/helper.fnl"), "").unwrap();

        let catalog = Catalog::scan(Some(&path)).unwrap();
        let mut expected: Vec<&str> = BUILTINS.into();
        expected.insert(expected.iter().position(|&n| n > "mine").unwrap(), "mine");
        assert_eq!(catalog.names().collect::<Vec<_>>(), expected);
        assert_eq!(catalog.get("rainbow"), Some(&Effect::File(path.join("rainbow.fnl"))));
        assert_eq!(catalog.get("mine").unwrap().file_name(), "mine.fnl");
        assert!(matches!(catalog.get("sun"), Some(Effect::Builtin { .. })));
    }

    #[test]
    fn notices_a_folders_changes_on_rescan() {
        let (_dir, path) = dir();
        let before = Catalog::scan(Some(&path)).unwrap();
        assert_eq!(before, Catalog::builtin());
        fs_err::write(path.join("mine.fnl"), "").unwrap();
        assert_ne!(Catalog::scan(Some(&path)).unwrap(), before);
    }

    #[test]
    fn reports_a_folder_it_cant_read() {
        let error = Catalog::scan(Some(Utf8Path::new("no/such/dir"))).unwrap_err();
        assert!(error.to_string().contains("no/such/dir"), "{error}");
    }
}

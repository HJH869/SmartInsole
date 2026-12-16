use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    appearance: Appearance,
}

const FILE: &str = "preferences.json";

impl Preferences {
    pub fn read(root: &Path) -> io::Result<Self> {
        let path = root.join(FILE);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Ok(meta) if !meta.is_file() || meta.len() > 65536 => {
                return Err(io::Error::from(io::ErrorKind::InvalidData));
            }
            Err(error) => return Err(error),
            Ok(_) => {}
        }
        Ok(serde_json::from_reader(fs::File::open(path)?)?)
    }

    pub fn write(&self, root: &Path) -> io::Result<()> {
        let mut draft = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer(&mut draft, self)?;
        draft.as_file().sync_all()?;
        draft.persist(root.join(FILE))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_saves_write_and_replace_preferences() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        assert_eq!(Preferences::read(path).unwrap(), Preferences::default());
        assert!(!path.join(FILE).exists());
        for appearance in [Appearance::Light, Appearance::System, Appearance::Dark] {
            let settings = Preferences { appearance };
            settings.write(path).unwrap();
            assert_eq!(Preferences::read(path).unwrap(), settings);
        }
        assert_eq!(path.read_dir().unwrap().count(), 1);
    }

    #[test]
    fn invalid_settings_are_not_silently_rewritten() {
        let dir = tempfile::tempdir().unwrap();
        for bad in [
            r#"{"appearance":"invalid"}"#,
            r#"{"appearance":"dark","path":"x"}"#,
            "{",
        ] {
            fs::write(dir.path().join(FILE), bad).unwrap();
            assert!(Preferences::read(dir.path()).is_err());
            assert_eq!(fs::read_to_string(dir.path().join(FILE)).unwrap(), bad);
        }
    }

    #[test]
    fn failed_save_keeps_destination_and_removes_draft() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(FILE)).unwrap();
        assert!(Preferences::default().write(dir.path()).is_err());
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
        assert!(dir.path().join(FILE).is_dir());
    }
}

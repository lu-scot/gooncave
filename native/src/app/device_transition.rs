use gooncave_core::device_preferences::Transition;
use serde::Serialize;
use std::{io, path::Path};

/// An existing native choice wins. An interruption between the two files can safely retry.
pub(super) fn inherit(data: &Path, snapshot: &Transition) -> io::Result<()> {
    let appearance = snapshot.appearance.as_ref().map_or(Ok(()), |value| {
        write_missing(data, crate::appearance::SETTINGS_FILE, value)
    });
    let setup = snapshot.setup.as_ref().map_or(Ok(()), |value| {
        write_missing(
            data,
            super::setup_hint::FILE,
            &serde_json::json!({
                "firstLaunch": value.first_launch.map_or(0, |millis| (millis / 1000).max(1)),
                "closed": value.closed,
            }),
        )
    });
    appearance.and(setup)
}

fn write_missing(data: &Path, file: &str, value: &impl Serialize) -> io::Result<()> {
    let path = data.join(file);
    if path.try_exists()? {
        return Ok(());
    }
    std::fs::create_dir_all(data)?;
    let mut temporary = tempfile::NamedTempFile::new_in(data)?;
    serde_json::to_writer(&mut temporary, value)?;
    temporary.as_file().sync_all()?;
    match temporary.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error.error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance::{Appearance, Mode, Page, Quick, Section};
    use serde_json::json;

    #[test]
    fn imports_browser_choices_once_without_overwriting_native_changes() {
        let path = tempfile::tempdir().unwrap();
        let data = path.path().join("data");
        let data = data.as_path();
        let snapshot = serde_json::from_value(json!({
            "appearance": {
                "mode": "light",
                "accent": "blue",
                "quickActions": {"gallery": "sync", "explore": "unread", "file": "keep", "post": "share"},
                "hiddenSections": ["tags"]
            },
            "setup": {"firstLaunch": 42001, "closed": ["extra", "matching"]}
        })).unwrap();

        inherit(data, &snapshot).unwrap();
        let mut saved = Appearance::load(data).unwrap();
        assert_eq!(saved.mode, Mode::Light);
        assert_eq!(saved.accent.id(), "blue");
        assert_eq!(saved.action(Page::Gallery), Quick::Sync);
        assert!(!saved.shows(Section::Tags));

        let setup_path = data.join(super::super::setup_hint::FILE);
        let setup = std::fs::read(&setup_path).unwrap();
        let imported: serde_json::Value = serde_json::from_slice(&setup).unwrap();
        assert_eq!(imported["firstLaunch"], 42);
        assert_eq!(imported["closed"], json!(["matching", "extra"]));

        saved.mode = Mode::Dark;
        saved.save(data).unwrap();
        std::fs::remove_file(&setup_path).unwrap();
        inherit(data, &snapshot).unwrap();
        assert_eq!(Appearance::load(data).unwrap().mode, Mode::Dark);
        assert_eq!(std::fs::read(&setup_path).unwrap(), setup);

        std::fs::write(&setup_path, br#"{"firstLaunch":1234,"closed":["backup"]}"#).unwrap();
        inherit(data, &snapshot).unwrap();
        assert_eq!(Appearance::load(data).unwrap().mode, Mode::Dark);
        assert_eq!(
            std::fs::read(setup_path).unwrap(),
            br#"{"firstLaunch":1234,"closed":["backup"]}"#
        );
    }
}

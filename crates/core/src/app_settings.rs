//! Options of the settings app itself (UI-016). Kept outside Umbriel's folder.

use std::fs;
use std::path::PathBuf;

use toml::{Table, Value};

use crate::store::write_atomic;
use crate::{Error, Result};

const LANGUAGE: &str = "language";
const LIVE_PREVIEW: &str = "live_preview";
const BACKUPS: &str = "backups_to_keep";
const UPDATES: &str = "check_for_updates";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSettings {
    file: PathBuf,
    /// `None` follows the session.
    pub language: Option<String>,
    pub live_preview: bool,
    /// How many backups to keep besides the first one. At least 1. `None` keeps all.
    pub backups_to_keep: Option<u32>,
    /// Whether to ask GitHub for newer versions of this app.
    pub check_for_updates: bool,
}

impl AppSettings {
    /// What cannot be read has its default, so a damaged file never keeps the app from opening.
    pub fn load(file: PathBuf) -> Self {
        let stored = fs::read_to_string(&file)
            .ok()
            .and_then(|text| text.parse::<Table>().ok())
            .unwrap_or_default();
        let number = stored.get(BACKUPS).and_then(Value::as_integer);
        Self {
            language: stored
                .get(LANGUAGE)
                .and_then(Value::as_str)
                .map(str::to_owned),
            live_preview: stored
                .get(LIVE_PREVIEW)
                .and_then(Value::as_bool)
                .unwrap_or(true),
            backups_to_keep: number
                .and_then(|number| u32::try_from(number).ok())
                .filter(|number| *number > 0),
            check_for_updates: stored.get(UPDATES).and_then(Value::as_bool).unwrap_or(true),
            file,
        }
    }

    /// Writes the options that differ from their default.
    pub fn save(&self) -> Result<()> {
        let mut table = Table::new();
        if let Some(language) = &self.language {
            table.insert(LANGUAGE.into(), language.clone().into());
        }
        if !self.live_preview {
            table.insert(LIVE_PREVIEW.into(), false.into());
        }
        if let Some(number) = self.backups_to_keep {
            table.insert(BACKUPS.into(), i64::from(number).into());
        }
        if !self.check_for_updates {
            table.insert(UPDATES.into(), false.into());
        }
        let text = toml::to_string(&table).map_err(|e| Error::Internal(e.to_string()))?;
        write_atomic(&self.file, &text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> AppSettings {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("settings.toml");
        fs::write(&file, text).unwrap();
        AppSettings::load(file)
    }

    #[test]
    fn lang02_options_are_remembered_and_defaults_are_not_written() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("umbriel-config/settings.toml");
        let mut settings = AppSettings::load(file.clone());
        assert_eq!(settings.language, None);
        assert!(settings.live_preview);
        assert_eq!(settings.backups_to_keep, None);

        settings.backups_to_keep = Some(3);
        settings.save().unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "backups_to_keep = 3\n");
        settings.language = Some("pt-BR".into());
        settings.live_preview = false;
        settings.save().unwrap();
        assert_eq!(AppSettings::load(file.clone()), settings);

        settings.language = None;
        settings.live_preview = true;
        settings.backups_to_keep = None;
        settings.save().unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "");
    }

    #[test]
    fn rel06_checking_for_updates_is_on_until_turned_off() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("settings.toml");
        let mut settings = AppSettings::load(file.clone());
        assert!(settings.check_for_updates);
        settings.check_for_updates = false;
        settings.save().unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "check_for_updates = false\n"
        );
        assert!(!AppSettings::load(file).check_for_updates);
        assert!(read("check_for_updates = \"no\"\n").check_for_updates);
    }

    #[test]
    fn lang02_unreadable_options_have_their_default() {
        for text in ["not toml", "live_preview = 0\nbackups_to_keep = 0\n"] {
            let settings = read(text);
            assert!(settings.live_preview, "{text}");
            assert_eq!(settings.backups_to_keep, None, "{text}");
        }
        // One bad value does not spoil the others.
        let settings = read("language = 5\nlive_preview = false\nbackups_to_keep = -2\n");
        assert_eq!(settings.language, None);
        assert!(!settings.live_preview);
        assert_eq!(settings.backups_to_keep, None);
    }
}

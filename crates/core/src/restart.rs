//! Settings Umbriel reads only when it starts.

use toml::{Table, Value};

use crate::schema::{Opt, Schema};
use crate::value;

/// The only list of them. A section stands for everything in it. The schema does not tell, so this
/// follows Umbriel's documentation, which a test below compares it with.
const SETTINGS: &[&str] = &[
    "drm",
    "environment",
    "general.autostart",
    "general.xwayland",
    "general.xwayland_native_resolution",
    "general.xwayland_xsettings",
];

/// Whether a change of this setting waits for a restart of Umbriel.
pub fn needed(path: &str) -> bool {
    SETTINGS.iter().any(|setting| {
        path.strip_prefix(setting)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    })
}

/// Settings that wait for a restart, given all values Umbriel started with and those of now. In
/// the order of the schema.
pub fn waiting<'a>(schema: &'a Schema, started: &Table, now: &Table) -> Vec<&'a Opt> {
    schema
        .editable()
        .filter(|opt| needed(&opt.path) && in_use(opt, started) != in_use(opt, now))
        .collect()
}

/// Leaving a setting out, setting its default and setting an empty list are the same to Umbriel.
fn in_use(opt: &Opt, values: &Table) -> Option<Value> {
    value::get(values, &opt.segments())
        .cloned()
        .or_else(|| Value::try_from(opt.default.as_ref()?).ok())
        .filter(|value| match value {
            Value::Array(items) => !items.is_empty(),
            Value::Table(items) => !items.is_empty(),
            _ => true,
        })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    const DOCS: &str = include_str!("../tests/data/umbriel-1.1.0-restart.md");

    /// The settings and sections the documentation says need a restart.
    fn documented() -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        for chapter in DOCS.split("\n## ").skip(1) {
            let section = chapter
                .lines()
                .find_map(|line| line.strip_prefix('[')?.strip_suffix(']'))
                .expect("a chapter names its section");
            for line in chapter.lines() {
                if !line.contains("require a restart") && !line.contains("require an Umbriel") {
                    continue;
                }
                found.insert(match line.strip_prefix("| `") {
                    Some(row) => format!("{section}.{}", row.split('`').next().unwrap()),
                    None => section.to_owned(),
                });
            }
        }
        found
    }

    #[test]
    fn look04_the_list_matches_the_documentation() {
        let listed: BTreeSet<_> = SETTINGS.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(listed, documented());
        assert!(!needed("general.xwayland_primary_output"));
        assert!(needed("drm.ignored_devices"));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look04_every_listed_setting_exists() {
        let schema = crate::umbriel::Umbriel::default().schema().unwrap();
        for setting in SETTINGS {
            assert!(schema.option(setting).is_some(), "{setting}");
        }
    }

    fn waiting_paths(started: &str, now: &str) -> Vec<String> {
        let schema = Schema::parse(
            r#"{"version": "1.1.0", "options": [
                {"path": "general", "type": "table"},
                {"path": "general.xwayland", "type": "bool", "default": true},
                {"path": "general.autostart", "type": "string_array", "default": []},
                {"path": "general.show_cheatsheet", "type": "bool", "default": true},
                {"path": "environment", "type": "table"},
                {"path": "environment.<name>", "type": "string"},
                {"path": "drm", "type": "table"},
                {"path": "drm.ignored_devices", "type": "string_array"}
            ]}"#,
        )
        .unwrap();
        waiting(&schema, &started.parse().unwrap(), &now.parse().unwrap())
            .into_iter()
            .map(|opt| opt.path.clone())
            .collect()
    }

    #[test]
    fn look04_only_changed_settings_that_need_a_restart_wait() {
        let now = "[general]\nxwayland = false\nshow_cheatsheet = false\n\
                   [environment]\nA = \"1\"\n[drm]\nignored_devices = [\"/dev/dri/card1\"]\n";
        let all = ["general.xwayland", "environment", "drm.ignored_devices"];
        assert_eq!(waiting_paths("", now), all);
        // Removing them again is a change too.
        assert_eq!(waiting_paths(now, ""), all);
        assert!(waiting_paths(now, now).is_empty());
    }

    #[test]
    fn look04_writing_a_default_is_no_change() {
        let defaults = "[general]\nxwayland = true\nautostart = []\n\
                        [environment]\n[drm]\nignored_devices = []\n";
        assert!(waiting_paths("", defaults).is_empty());
        assert!(waiting_paths(defaults, "").is_empty());
    }
}

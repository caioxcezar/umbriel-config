//! Global application shortcuts reported by `umbriel global-shortcuts --json` and overrides in
//! `[global_shortcuts.<application>]` (UI-010).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize};
use toml::{Table, Value};

fn null_as_empty<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

/// An application reported by `umbriel global-shortcuts --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportedApp {
    #[serde(default, deserialize_with = "null_as_empty")]
    pub application: String,
    #[serde(default)]
    pub live: bool,
    #[serde(default)]
    pub shortcuts: Vec<ReportedShortcut>,
}

/// A shortcut reported for an application by `umbriel global-shortcuts --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportedShortcut {
    #[serde(default, deserialize_with = "null_as_empty")]
    pub id: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    pub description: String,
    #[serde(default)]
    pub chord: Option<String>,
    #[serde(default)]
    pub candidate: Option<String>,
    #[serde(default)]
    pub pending: bool,
    #[serde(default)]
    pub conflict: Option<String>,
}

impl ReportedShortcut {
    /// Non-empty assigned chord reported by Umbriel, if any.
    pub fn assigned_chord(&self) -> Option<&str> {
        self.chord
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// Non-empty candidate chord reported by Umbriel, if any.
    pub fn candidate_chord(&self) -> Option<&str> {
        self.candidate
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    /// Non-empty conflict code reported by Umbriel, if any.
    pub fn conflict_kind(&self) -> Option<&str> {
        self.conflict
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
}

/// Where an application in the merged list comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppSource {
    /// Currently connected to Umbriel's global shortcuts portal.
    Live,
    /// Remembered by Umbriel from an earlier session.
    Remembered,
    /// Present only in the configuration file (not reported by Umbriel).
    Configured,
}

/// One application and its merged shortcuts for display and editing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppEntry {
    pub application: String,
    pub source: AppSource,
    pub shortcuts: Vec<ShortcutEntry>,
}

/// One shortcut inside an [`AppEntry`], combining Umbriel's live/remembered state with any
/// override in the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutEntry {
    pub id: String,
    pub reported: Option<ReportedShortcut>,
    /// Value in `owned["global_shortcuts"][app][id]`. `Some("")` means turned off.
    pub configured: Option<String>,
    /// Value from an external included file when not overridden in `owned`.
    pub external: Option<String>,
}

impl ShortcutEntry {
    /// The override value currently in effect (owned configuration first, then external file).
    pub fn effective_override(&self) -> Option<&str> {
        self.configured.as_deref().or(self.external.as_deref())
    }

    /// Whether this shortcut is explicitly turned off (`""`) in the effective configuration
    /// (owned override, or an included file when not overridden in owned).
    pub fn is_disabled(&self) -> bool {
        self.effective_override() == Some("")
    }

    /// The chord to show in the editor field (empty when turned off or unassigned).
    pub fn displayed_chord(&self) -> &str {
        if let Some(override_chord) = self.effective_override() {
            return override_chord;
        }
        self.reported
            .as_ref()
            .and_then(ReportedShortcut::assigned_chord)
            .unwrap_or_default()
    }
}

/// Reads `[global_shortcuts]` as `application -> (shortcut_id -> chord)`.
fn read_table(root: &Table) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut apps = BTreeMap::new();
    let Some(table) = root.get("global_shortcuts").and_then(Value::as_table) else {
        return apps;
    };
    for (app, value) in table {
        let Some(shortcuts_table) = value.as_table() else {
            continue;
        };
        let mut shortcuts = BTreeMap::new();
        for (id, chord) in shortcuts_table {
            if let Some(chord) = chord.as_str() {
                shortcuts.insert(id.clone(), chord.to_owned());
            }
        }
        apps.insert(app.clone(), shortcuts);
    }
    apps
}

/// Merges applications and shortcuts reported by Umbriel with overrides in the configuration.
///
/// Reported applications and shortcuts keep the order Umbriel returned; config-only shortcuts and
/// applications are appended in deterministic sorted order.
pub fn merge(
    reported: &[ReportedApp],
    owned: &Table,
    saved: &Table,
    effective: &Table,
) -> Vec<AppEntry> {
    let mut owned_map = read_table(owned);
    let saved_map = read_table(saved);
    let mut effective_map = read_table(effective);

    let mut external_map: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for (app, shortcuts) in effective_map.iter_mut() {
        let saved_app = saved_map.get(app);
        for (id, chord) in shortcuts {
            if saved_app.is_none_or(|s| !s.contains_key(id)) {
                external_map
                    .entry(app.clone())
                    .or_default()
                    .insert(id.clone(), chord.clone());
            }
        }
    }

    let mut entries = Vec::new();
    let mut seen_apps = std::collections::BTreeSet::new();

    for app in reported {
        let app_id = app.application.trim();
        if app_id.is_empty() || !seen_apps.insert(app_id.to_owned()) {
            continue;
        }
        let mut owned_shortcuts = owned_map.remove(app_id).unwrap_or_default();
        let mut external_shortcuts = external_map.remove(app_id).unwrap_or_default();
        let mut shortcuts = Vec::new();
        let mut seen_ids = std::collections::BTreeSet::new();

        for shortcut in &app.shortcuts {
            let id = shortcut.id.trim();
            if id.is_empty() || !seen_ids.insert(id.to_owned()) {
                continue;
            }
            let configured = owned_shortcuts.remove(id);
            let external = external_shortcuts.remove(id);
            shortcuts.push(ShortcutEntry {
                id: id.to_owned(),
                reported: Some(shortcut.clone()),
                configured,
                external,
            });
        }

        // Append any config-only or external-only shortcuts for this reported app.
        let mut extra_ids = std::collections::BTreeSet::new();
        extra_ids.extend(owned_shortcuts.keys().cloned());
        extra_ids.extend(external_shortcuts.keys().cloned());
        for id in extra_ids {
            shortcuts.push(ShortcutEntry {
                configured: owned_shortcuts.remove(&id),
                external: external_shortcuts.remove(&id),
                id,
                reported: None,
            });
        }

        entries.push(AppEntry {
            application: app_id.to_owned(),
            source: if app.live {
                AppSource::Live
            } else {
                AppSource::Remembered
            },
            shortcuts,
        });
    }

    // Append config-only and external-only applications.
    let mut remaining_apps = std::collections::BTreeSet::new();
    remaining_apps.extend(owned_map.keys().cloned());
    remaining_apps.extend(external_map.keys().cloned());
    for app_id in remaining_apps {
        let mut owned_shortcuts = owned_map.remove(&app_id).unwrap_or_default();
        let mut external_shortcuts = external_map.remove(&app_id).unwrap_or_default();
        let mut ids = std::collections::BTreeSet::new();
        ids.extend(owned_shortcuts.keys().cloned());
        ids.extend(external_shortcuts.keys().cloned());
        let shortcuts = ids
            .into_iter()
            .map(|id| ShortcutEntry {
                configured: owned_shortcuts.remove(&id),
                external: external_shortcuts.remove(&id),
                id,
                reported: None,
            })
            .collect();
        entries.push(AppEntry {
            application: app_id,
            source: AppSource::Configured,
            shortcuts,
        });
    }

    entries
}

/// Returns `(application, shortcut_id)` pairs whose `[global_shortcuts]` value differs between
/// `before` and `after` (added, removed, or changed).
pub fn changed_keys(before: &Table, after: &Table) -> BTreeSet<(String, String)> {
    let before_map = read_table(before);
    let after_map = read_table(after);
    let mut apps = BTreeSet::new();
    apps.extend(before_map.keys().cloned());
    apps.extend(after_map.keys().cloned());

    let mut changed = BTreeSet::new();
    for app in apps {
        let before_shortcuts = before_map.get(&app);
        let after_shortcuts = after_map.get(&app);
        let mut ids = BTreeSet::new();
        if let Some(map) = before_shortcuts {
            ids.extend(map.keys().cloned());
        }
        if let Some(map) = after_shortcuts {
            ids.extend(map.keys().cloned());
        }
        for id in ids {
            let old = before_shortcuts.and_then(|m| m.get(&id));
            let new = after_shortcuts.and_then(|m| m.get(&id));
            if old != new {
                changed.insert((app.clone(), id));
            }
        }
    }
    changed
}

/// Sets or updates a shortcut override in `owned["global_shortcuts"][app][id]`.
/// Passing an empty `chord` disables the shortcut (`""`).
pub fn set(owned: &mut Table, app: &str, id: &str, chord: &str) {
    let app = app.trim();
    let id = id.trim();
    if app.is_empty() || id.is_empty() {
        return;
    }
    let root = owned
        .entry("global_shortcuts".to_owned())
        .or_insert_with(|| Value::Table(Table::new()));
    if !root.is_table() {
        *root = Value::Table(Table::new());
    }
    let root_table = root.as_table_mut().expect("just ensured a table");
    let app_entry = root_table
        .entry(app.to_owned())
        .or_insert_with(|| Value::Table(Table::new()));
    if !app_entry.is_table() {
        *app_entry = Value::Table(Table::new());
    }
    let app_table = app_entry.as_table_mut().expect("just ensured a table");
    app_table.insert(id.to_owned(), Value::String(chord.trim().to_owned()));
}

/// Turns a shortcut off in the owned configuration by storing an empty string (`""`).
pub fn disable(owned: &mut Table, app: &str, id: &str) {
    set(owned, app, id, "");
}

/// Removes a shortcut override from `owned["global_shortcuts"][app][id]`, pruning empty tables.
pub fn remove(owned: &mut Table, app: &str, id: &str) {
    let Some(root) = owned
        .get_mut("global_shortcuts")
        .and_then(Value::as_table_mut)
    else {
        return;
    };
    if let Some(app_table) = root.get_mut(app).and_then(Value::as_table_mut) {
        app_table.remove(id);
        if app_table.is_empty() {
            root.remove(app);
        }
    }
    if root.is_empty() {
        owned.remove("global_shortcuts");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list07_merge_preserves_reported_order_and_combines_overrides() {
        let reported = vec![
            ReportedApp {
                application: "com.github.wwmm.easyeffects".into(),
                live: true,
                shortcuts: vec![],
            },
            ReportedApp {
                application: "org.example.App".into(),
                live: false,
                shortcuts: vec![
                    ReportedShortcut {
                        id: "push-to-talk".into(),
                        description: "Push to talk".into(),
                        chord: Some("Mod+P".into()),
                        candidate: Some("Mod+P".into()),
                        pending: false,
                        conflict: None,
                    },
                    ReportedShortcut {
                        id: "toggle-overlay".into(),
                        description: "Toggle overlay".into(),
                        chord: None,
                        candidate: None,
                        pending: false,
                        conflict: Some("unassigned".into()),
                    },
                ],
            },
        ];

        let mut owned = Table::new();
        set(&mut owned, "org.example.App", "push-to-talk", "Mod+Shift+M");
        disable(&mut owned, "org.example.App", "toggle-overlay");
        set(&mut owned, "org.offline.App", "mute", "Ctrl+Alt+M");

        let empty = Table::new();
        let merged = merge(&reported, &owned, &empty, &owned);

        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].application, "com.github.wwmm.easyeffects");
        assert_eq!(merged[0].source, AppSource::Live);
        assert!(merged[0].shortcuts.is_empty());

        assert_eq!(merged[1].application, "org.example.App");
        assert_eq!(merged[1].source, AppSource::Remembered);
        assert_eq!(merged[1].shortcuts.len(), 2);
        assert_eq!(merged[1].shortcuts[0].id, "push-to-talk");
        assert_eq!(
            merged[1].shortcuts[0].configured.as_deref(),
            Some("Mod+Shift+M")
        );
        assert!(!merged[1].shortcuts[0].is_disabled());
        assert_eq!(merged[1].shortcuts[0].displayed_chord(), "Mod+Shift+M");
        assert_eq!(merged[1].shortcuts[1].id, "toggle-overlay");
        assert!(merged[1].shortcuts[1].is_disabled());
        assert_eq!(merged[1].shortcuts[1].displayed_chord(), "");

        assert_eq!(merged[2].application, "org.offline.App");
        assert_eq!(merged[2].source, AppSource::Configured);
        assert_eq!(merged[2].shortcuts.len(), 1);
        assert_eq!(merged[2].shortcuts[0].id, "mute");
        assert_eq!(
            merged[2].shortcuts[0].configured.as_deref(),
            Some("Ctrl+Alt+M")
        );
    }

    #[test]
    fn list07_set_disable_and_remove_prune_empty_tables() {
        let mut owned = Table::new();
        set(&mut owned, "org.example.App", "push-to-talk", "Mod+Shift+M");
        disable(&mut owned, "org.example.App", "toggle-overlay");

        let table = owned["global_shortcuts"]["org.example.App"]
            .as_table()
            .unwrap();
        assert_eq!(table["push-to-talk"], Value::String("Mod+Shift+M".into()));
        assert_eq!(table["toggle-overlay"], Value::String(String::new()));

        remove(&mut owned, "org.example.App", "push-to-talk");
        assert!(
            owned["global_shortcuts"]["org.example.App"]
                .as_table()
                .unwrap()
                .contains_key("toggle-overlay")
        );

        remove(&mut owned, "org.example.App", "toggle-overlay");
        assert!(!owned.contains_key("global_shortcuts"));
    }

    #[test]
    fn list07_deserializes_null_and_missing_fields_from_umbriel_json() {
        let json = r#"[
            {"application": "com.github.wwmm.easyeffects", "live": true, "shortcuts": []},
            {"application": "org.example.App", "live": false, "shortcuts": [
                {"id": "ptt", "description": null, "chord": null, "candidate": "Mod+P", "pending": true, "conflict": "reserved"}
            ]}
        ]"#;
        let parsed: Vec<ReportedApp> = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.len(), 2);
        assert!(parsed[0].live);
        assert!(parsed[0].shortcuts.is_empty());
        assert_eq!(parsed[1].shortcuts[0].id, "ptt");
        assert_eq!(parsed[1].shortcuts[0].description, "");
        assert_eq!(parsed[1].shortcuts[0].assigned_chord(), None);
        assert!(parsed[1].shortcuts[0].pending);
        assert_eq!(parsed[1].shortcuts[0].conflict_kind(), Some("reserved"));
    }

    #[test]
    fn list07_external_disabled_is_disabled_until_overridden_in_owned() {
        let reported = vec![ReportedApp {
            application: "org.example.App".into(),
            live: true,
            shortcuts: vec![ReportedShortcut {
                id: "push-to-talk".into(),
                description: "Push to talk".into(),
                chord: None,
                candidate: None,
                pending: false,
                conflict: None,
            }],
        }];

        let mut owned = Table::new();
        let saved = Table::new();
        let mut effective = Table::new();
        disable(&mut effective, "org.example.App", "push-to-talk");

        let merged = merge(&reported, &owned, &saved, &effective);
        let entry = &merged[0].shortcuts[0];
        assert_eq!(entry.configured, None);
        assert_eq!(entry.external.as_deref(), Some(""));
        assert!(entry.is_disabled());
        assert_eq!(entry.displayed_chord(), "");

        // Setting a non-empty owned override re-enables it.
        set(&mut owned, "org.example.App", "push-to-talk", "Mod+K");
        let merged = merge(&reported, &owned, &saved, &effective);
        let entry = &merged[0].shortcuts[0];
        assert_eq!(entry.configured.as_deref(), Some("Mod+K"));
        assert_eq!(entry.external.as_deref(), Some(""));
        assert!(!entry.is_disabled());
        assert_eq!(entry.displayed_chord(), "Mod+K");
    }

    #[test]
    fn list07_changed_keys_detects_added_removed_and_updated_entries() {
        let mut before = Table::new();
        set(&mut before, "org.example.App", "push-to-talk", "Mod+Q");
        set(&mut before, "org.example.App", "unchanged", "Mod+O");
        set(&mut before, "org.removed.App", "old", "Mod+R");

        let mut after = Table::new();
        set(&mut after, "org.example.App", "push-to-talk", "Alt+P");
        set(&mut after, "org.example.App", "unchanged", "Mod+O");
        set(&mut after, "org.added.App", "new", "Ctrl+N");

        let changed = changed_keys(&before, &after);
        assert_eq!(
            changed,
            BTreeSet::from([
                ("org.example.App".to_owned(), "push-to-talk".to_owned()),
                ("org.removed.App".to_owned(), "old".to_owned()),
                ("org.added.App".to_owned(), "new".to_owned()),
            ])
        );
    }
}

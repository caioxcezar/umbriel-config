//! Global application shortcuts reported by `umbriel global-shortcuts --json` and overrides in
//! `[global_shortcuts.<application>]` (UI-010).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize};
use toml::{Table, Value};

use crate::keybinds::{self, Modifier};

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

/// One registration of a shortcut reported by `umbriel global-shortcuts --json`. Several live
/// sessions or remembered grants of an application can contain the same shortcut ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportedShortcut {
    #[serde(default, deserialize_with = "null_as_empty")]
    pub id: String,
    #[serde(default, deserialize_with = "null_as_empty")]
    pub description: String,
    /// Assigned chord. Always missing for remembered registrations, which only have a candidate.
    #[serde(default)]
    pub trigger: Option<String>,
    /// The chord Umbriel would assign, before conflicts.
    #[serde(default)]
    pub candidate: Option<String>,
    /// `config`, `stored`, `preferred` or `none`.
    #[serde(default, deserialize_with = "null_as_empty")]
    pub source: String,
    /// `none`, `unassigned`, `disabled`, `reserved` or `in_use`.
    #[serde(default, deserialize_with = "null_as_empty")]
    pub conflict: String,
    /// Live session number, or `None` for a remembered registration.
    #[serde(default)]
    pub session: Option<u64>,
    #[serde(default)]
    pub pending: bool,
}

impl ReportedShortcut {
    /// Non-empty assigned chord reported by Umbriel, if any.
    pub fn assigned_chord(&self) -> Option<&str> {
        non_empty(self.trigger.as_deref())
    }

    /// Non-empty candidate chord reported by Umbriel, if any.
    pub fn candidate_chord(&self) -> Option<&str> {
        non_empty(self.candidate.as_deref())
    }

    /// Conflict code reported by Umbriel, unless it is `none`.
    pub fn conflict_kind(&self) -> Option<&str> {
        non_empty(Some(&self.conflict)).filter(|kind| *kind != "none")
    }

    /// Whether the chord or its absence comes from an override in the configuration.
    fn is_overridden(&self) -> bool {
        self.source == "config"
    }

    /// Whether this registration was reported with `override_chord` in effect: `None` for no
    /// override and `""` for turned off. Until Umbriel reloads, it reports the earlier override.
    pub fn reflects(&self, override_chord: Option<&str>, mod_key: Modifier) -> bool {
        match override_chord.map(str::trim) {
            None => !self.is_overridden(),
            Some("") => self.is_overridden() && self.candidate_chord().is_none(),
            Some(chord) => {
                self.is_overridden()
                    && self
                        .candidate_chord()
                        .is_some_and(|candidate| chords_match(candidate, chord, mod_key))
            }
        }
    }
}

fn non_empty(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|s| !s.is_empty())
}

fn chords_match(a: &str, b: &str, mod_key: Modifier) -> bool {
    match (
        keybinds::canonical(a, mod_key),
        keybinds::canonical(b, mod_key),
    ) {
        (Some(a), Some(b)) => a == b,
        _ => a.eq_ignore_ascii_case(b),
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
    /// Every registration of this ID, in the order Umbriel reported them. Empty when Umbriel does
    /// not know the shortcut.
    pub reported: Vec<ReportedShortcut>,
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
        self.reported_chords().first().copied().unwrap_or_default()
    }

    /// The first non-empty description given by the application.
    pub fn description(&self) -> Option<&str> {
        self.reported
            .iter()
            .find_map(|r| non_empty(Some(&r.description)))
    }

    /// Distinct chords Umbriel uses without an override, assigned ones first. A chord that comes
    /// from an override is left out, because it is gone once the override is removed.
    pub fn reported_chords(&self) -> Vec<&str> {
        let own = || self.reported.iter().filter(|r| !r.is_overridden());
        let mut chords = Vec::new();
        for chord in own()
            .filter_map(ReportedShortcut::assigned_chord)
            .chain(own().filter_map(ReportedShortcut::candidate_chord))
        {
            if !chords.contains(&chord) {
                chords.push(chord);
            }
        }
        chords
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
        let mut shortcuts: Vec<ShortcutEntry> = Vec::new();

        for shortcut in &app.shortcuts {
            let id = shortcut.id.trim();
            if id.is_empty() {
                continue;
            }
            // An override applies to every registration of the ID, so they share one entry.
            if let Some(entry) = shortcuts.iter_mut().find(|entry| entry.id == id) {
                entry.reported.push(shortcut.clone());
                continue;
            }
            let configured = owned_shortcuts.remove(id);
            let external = external_shortcuts.remove(id);
            shortcuts.push(ShortcutEntry {
                id: id.to_owned(),
                reported: vec![shortcut.clone()],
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
                reported: Vec::new(),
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
                reported: Vec::new(),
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

    fn reported(json: &str) -> Vec<ReportedApp> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn list07_merge_preserves_reported_order_and_combines_overrides() {
        let reported = reported(
            r#"[
            {"application": "com.github.wwmm.easyeffects", "live": true, "shortcuts": []},
            {"application": "org.example.App", "live": false, "shortcuts": [
                {"id": "push-to-talk", "description": "Push to talk", "trigger": null,
                 "candidate": "Super+P", "source": "stored", "conflict": "none",
                 "session": null, "pending": false},
                {"id": "toggle-overlay", "description": "Toggle overlay", "trigger": null,
                 "candidate": null, "source": "none", "conflict": "unassigned",
                 "session": null, "pending": false}
            ]}
        ]"#,
        );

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
    fn list07_reads_live_and_remembered_shortcuts_in_umbriel_format() {
        let reported = reported(
            r#"[{"application": "org.example.App", "live": true, "shortcuts": [
                {"candidate": "Ctrl+M", "conflict": "none", "description": "Push to talk",
                 "id": "live", "pending": false, "session": 1, "source": "stored",
                 "trigger": "Ctrl+M"},
                {"candidate": "Ctrl+K", "conflict": "none", "description": "",
                 "id": "remembered", "pending": false, "session": null, "source": "stored",
                 "trigger": null},
                {"candidate": "Super+Q", "conflict": "reserved", "description": "Quit",
                 "id": "reserved", "pending": false, "session": 1, "source": "preferred",
                 "trigger": null},
                {"id": "sparse", "description": null}
            ]}]"#,
        );
        let empty = Table::new();
        let merged = merge(&reported, &empty, &empty, &empty);
        let rows = &merged[0].shortcuts;

        assert_eq!(rows[0].displayed_chord(), "Ctrl+M");
        assert_eq!(rows[0].description(), Some("Push to talk"));
        assert_eq!(rows[0].reported[0].conflict_kind(), None);
        assert_eq!(rows[1].displayed_chord(), "Ctrl+K");
        assert_eq!(rows[1].description(), None);
        assert_eq!(rows[1].reported[0].conflict_kind(), None);
        assert_eq!(rows[2].displayed_chord(), "Super+Q");
        assert_eq!(rows[2].reported[0].conflict_kind(), Some("reserved"));
        assert_eq!(rows[3].displayed_chord(), "");
        assert_eq!(rows[3].reported[0].conflict_kind(), None);
    }

    #[test]
    fn list07_repeated_ids_share_one_entry_with_every_registration() {
        let reported = reported(
            r#"[{"application": "org.example.App", "live": true, "shortcuts": [
                {"id": "talk", "description": "", "trigger": null, "candidate": "F20",
                 "source": "preferred", "conflict": "none", "session": 1, "pending": true},
                {"id": "other", "description": "Other", "trigger": "F18", "candidate": "F18",
                 "source": "stored", "conflict": "none", "session": 2, "pending": false},
                {"id": "talk", "description": "Talk", "trigger": "F16", "candidate": "F16",
                 "source": "stored", "conflict": "none", "session": 2, "pending": false}
            ]}]"#,
        );
        let empty = Table::new();
        let mut owned = Table::new();
        let merged = merge(&reported, &owned, &empty, &empty);
        let rows = &merged[0].shortcuts;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "talk");
        assert_eq!(rows[0].description(), Some("Talk"));
        assert_eq!(rows[0].reported.len(), 2);
        assert!(rows[0].reported[0].pending);
        assert_eq!(rows[0].displayed_chord(), "F16");
        assert_eq!(rows[0].reported_chords(), ["F16", "F20"]);

        // One override covers both registrations.
        set(&mut owned, "org.example.App", "talk", "Alt+K");
        let merged = merge(&reported, &owned, &empty, &empty);
        assert_eq!(merged[0].shortcuts.len(), 2);
        assert_eq!(merged[0].shortcuts[0].displayed_chord(), "Alt+K");
    }

    #[test]
    fn list07_reports_of_another_override_are_recognized() {
        let shortcut = |candidate: Option<&str>, source: &str, conflict: &str| ReportedShortcut {
            id: "talk".into(),
            description: String::new(),
            trigger: candidate.map(str::to_owned),
            candidate: candidate.map(str::to_owned),
            source: source.into(),
            conflict: conflict.into(),
            session: Some(1),
            pending: false,
        };
        let stored = shortcut(Some("Super+P"), "stored", "none");
        let overridden = shortcut(Some("Super+P"), "config", "none");
        let off = shortcut(None, "config", "disabled");
        let key = Modifier::Super;

        assert!(stored.reflects(None, key));
        assert!(!stored.reflects(Some("Mod+P"), key));
        assert!(!stored.reflects(Some(""), key));
        assert!(overridden.reflects(Some("Mod+P"), key));
        assert!(!overridden.reflects(Some("Mod+Q"), key));
        assert!(!overridden.reflects(None, key));
        assert!(off.reflects(Some(""), key));
        assert!(!off.reflects(None, key));
        assert!(!off.reflects(Some("Mod+P"), key));

        // After a reset, the chord of the removed override is not shown as Umbriel's own.
        let entry = ShortcutEntry {
            id: "talk".into(),
            reported: vec![overridden],
            configured: None,
            external: None,
        };
        assert_eq!(entry.displayed_chord(), "");
    }

    #[test]
    fn list07_external_disabled_is_disabled_until_overridden_in_owned() {
        let reported = reported(
            r#"[{"application": "org.example.App", "live": true, "shortcuts": [
                {"id": "push-to-talk", "description": "Push to talk", "trigger": null,
                 "candidate": null, "source": "config", "conflict": "disabled",
                 "session": 1, "pending": false}
            ]}]"#,
        );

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

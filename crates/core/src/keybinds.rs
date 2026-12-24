//! Keyboard and pointer shortcuts: parsing, canonical conflict detection and TOML serialization.

use std::collections::{BTreeMap, BTreeSet};

use toml::{Table, Value};

use crate::schema::Schema;

/// Modifier keys recognized by Umbriel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Modifier {
    Mod,
    Super,
    Ctrl,
    Alt,
    Shift,
}

impl Modifier {
    pub const ALL: [Self; 5] = [Self::Mod, Self::Super, Self::Ctrl, Self::Alt, Self::Shift];

    pub fn parse(token: &str) -> Option<Self> {
        match token.to_ascii_lowercase().as_str() {
            "mod" => Some(Self::Mod),
            "super" | "logo" | "win" => Some(Self::Super),
            "ctrl" | "control" => Some(Self::Ctrl),
            "alt" => Some(Self::Alt),
            "shift" => Some(Self::Shift),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Mod => "Mod",
            Self::Super => "Super",
            Self::Ctrl => "Ctrl",
            Self::Alt => "Alt",
            Self::Shift => "Shift",
        }
    }

    fn canonical_key(self) -> &'static str {
        match self {
            Self::Mod => "mod",
            Self::Super => "super",
            Self::Ctrl => "ctrl",
            Self::Alt => "alt",
            Self::Shift => "shift",
        }
    }
}

/// Option defaults and limits read from `umbriel config schema --json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Defaults {
    pub repeat: bool,
    pub allow_when_locked: bool,
    pub allow_when_inhibited: bool,
    pub cooldown_ms: i64,
    pub cooldown_min: i64,
    pub cooldown_max: i64,
    pub submap: String,
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            repeat: true,
            allow_when_locked: false,
            allow_when_inhibited: false,
            cooldown_ms: 0,
            cooldown_min: 0,
            cooldown_max: 3_600_000,
            submap: String::new(),
        }
    }
}

impl Defaults {
    pub fn from_schema(schema: &Schema) -> Self {
        let mut defaults = Self::default();
        if let Some(opt) = schema.option("keybinds.<name>.repeat")
            && let Some(v) = opt.default.as_ref().and_then(serde_json::Value::as_bool)
        {
            defaults.repeat = v;
        }
        if let Some(opt) = schema.option("keybinds.<name>.allow_when_locked")
            && let Some(v) = opt.default.as_ref().and_then(serde_json::Value::as_bool)
        {
            defaults.allow_when_locked = v;
        }
        if let Some(opt) = schema.option("keybinds.<name>.allow_when_inhibited")
            && let Some(v) = opt.default.as_ref().and_then(serde_json::Value::as_bool)
        {
            defaults.allow_when_inhibited = v;
        }
        if let Some(opt) = schema.option("keybinds.<name>.cooldown_ms") {
            if let Some(v) = opt.default.as_ref().and_then(serde_json::Value::as_i64) {
                defaults.cooldown_ms = v;
            }
            if let Some(min) = opt.min {
                defaults.cooldown_min = min as i64;
            }
            if let Some(max) = opt.max {
                defaults.cooldown_max = max as i64;
            }
        }
        if let Some(opt) = schema.option("keybinds.<name>.submap")
            && let Some(v) = opt.default.as_ref().and_then(serde_json::Value::as_str)
        {
            defaults.submap = v.to_owned();
        }
        defaults
    }
}

/// One shortcut's action and options (the value side of a `[keybinds]` entry).
#[derive(Debug, Clone, PartialEq)]
pub struct Bind {
    pub action: Option<String>,
    pub release: Option<String>,
    pub repeat: bool,
    pub allow_when_locked: bool,
    pub allow_when_inhibited: bool,
    pub cooldown_ms: i64,
    pub submap: String,
    /// Fields from a newer Umbriel version, kept untouched on round-trip.
    pub extra: Table,
}

impl Bind {
    pub fn new(action: impl Into<String>, defaults: &Defaults) -> Self {
        Self {
            action: Some(action.into()),
            release: None,
            repeat: defaults.repeat,
            allow_when_locked: defaults.allow_when_locked,
            allow_when_inhibited: defaults.allow_when_inhibited,
            cooldown_ms: defaults.cooldown_ms,
            submap: defaults.submap.clone(),
            extra: Table::new(),
        }
    }

    pub fn from_value(value: &Value, defaults: &Defaults) -> Self {
        let mut bind = Self {
            action: None,
            release: None,
            repeat: defaults.repeat,
            allow_when_locked: defaults.allow_when_locked,
            allow_when_inhibited: defaults.allow_when_inhibited,
            cooldown_ms: defaults.cooldown_ms,
            submap: defaults.submap.clone(),
            extra: Table::new(),
        };
        match value {
            Value::String(action) => {
                if !action.is_empty() {
                    bind.action = Some(action.clone());
                }
            }
            Value::Table(table) => {
                for (key, value) in table {
                    match key.as_str() {
                        "action" => {
                            bind.action =
                                value.as_str().filter(|s| !s.is_empty()).map(str::to_owned);
                        }
                        "release" => {
                            bind.release =
                                value.as_str().filter(|s| !s.is_empty()).map(str::to_owned);
                        }
                        "repeat" => {
                            if let Some(v) = value.as_bool() {
                                bind.repeat = v;
                            }
                        }
                        "allow_when_locked" => {
                            if let Some(v) = value.as_bool() {
                                bind.allow_when_locked = v;
                            }
                        }
                        "allow_when_inhibited" => {
                            if let Some(v) = value.as_bool() {
                                bind.allow_when_inhibited = v;
                            }
                        }
                        "cooldown_ms" => {
                            if let Some(v) = value.as_integer() {
                                bind.cooldown_ms = v;
                            }
                        }
                        "submap" => {
                            if let Some(v) = value.as_str() {
                                bind.submap = v.to_owned();
                            }
                        }
                        _ => {
                            bind.extra.insert(key.clone(), value.clone());
                        }
                    }
                }
            }
            _ => {}
        }
        bind
    }

    pub fn to_value(&self, defaults: &Defaults) -> Value {
        let plain_options = self.release.is_none()
            && self.repeat == defaults.repeat
            && self.allow_when_locked == defaults.allow_when_locked
            && self.allow_when_inhibited == defaults.allow_when_inhibited
            && self.cooldown_ms == defaults.cooldown_ms
            && self.submap == defaults.submap
            && self.extra.is_empty();
        if plain_options
            && let Some(action) = &self.action
            && !action.is_empty()
        {
            return Value::String(action.clone());
        }
        let mut table = self.extra.clone();
        if let Some(action) = &self.action
            && !action.is_empty()
        {
            table.insert("action".into(), Value::String(action.clone()));
        }
        if let Some(release) = &self.release
            && !release.is_empty()
        {
            table.insert("release".into(), Value::String(release.clone()));
        }
        if self.repeat != defaults.repeat {
            table.insert("repeat".into(), Value::Boolean(self.repeat));
        }
        if self.allow_when_locked != defaults.allow_when_locked {
            table.insert(
                "allow_when_locked".into(),
                Value::Boolean(self.allow_when_locked),
            );
        }
        if self.allow_when_inhibited != defaults.allow_when_inhibited {
            table.insert(
                "allow_when_inhibited".into(),
                Value::Boolean(self.allow_when_inhibited),
            );
        }
        if self.cooldown_ms != defaults.cooldown_ms {
            table.insert("cooldown_ms".into(), Value::Integer(self.cooldown_ms));
        }
        if self.submap != defaults.submap {
            table.insert("submap".into(), Value::String(self.submap.clone()));
        }
        Value::Table(table)
    }

    pub fn has_non_default_options(&self, defaults: &Defaults) -> bool {
        self.release.is_some()
            || self.repeat != defaults.repeat
            || self.allow_when_locked != defaults.allow_when_locked
            || self.allow_when_inhibited != defaults.allow_when_inhibited
            || self.cooldown_ms != defaults.cooldown_ms
            || self.submap != defaults.submap
    }
}

/// Canonical representation of a chord for detecting duplicates the way Umbriel does.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Canonical {
    /// Case-sensitive submap name when the chord has a `submap[name],` prefix.
    pub submap: Option<String>,
    pub modifiers: BTreeSet<Modifier>,
    /// Lowercased key, mouse button, wheel direction, or canonical bare modifier name.
    pub key: String,
}

/// Splits `submap[name],keys` into `(Some(name), keys)`, or `(None, chord)`.
pub fn split_submap(chord: &str) -> (Option<&str>, &str) {
    if let Some(rest) = chord.strip_prefix("submap[")
        && let Some((name, keys)) = rest.split_once("],")
        && !name.is_empty()
    {
        return (Some(name), keys);
    }
    (None, chord)
}

/// Joins an optional submap name and key chord into Umbriel's key format.
pub fn with_submap(submap: Option<&str>, keys: &str) -> String {
    let keys = keys.trim();
    match submap.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => format!("submap[{name}],{keys}"),
        None => keys.to_owned(),
    }
}

/// Builds a chord string such as `Mod+Shift+Return` from modifiers and a key/button name.
pub fn format_chord(modifiers: &[Modifier], key: &str) -> String {
    let mut ordered = BTreeSet::new();
    for modifier in modifiers {
        ordered.insert(*modifier);
    }
    let mut parts: Vec<&str> = ordered.into_iter().map(Modifier::name).collect();
    let key = key.trim();
    if !key.is_empty() {
        parts.push(key);
    }
    parts.join("+")
}

/// Resolves `general.mod_key` from the current `owned`, on-disk `saved`, and merged `effective`
/// tables, defaulting to `Super` when unset.
pub fn mod_key(owned: &Table, saved: &Table, effective: &Table) -> Modifier {
    fn get(table: &Table) -> Option<&Value> {
        table
            .get("general")
            .and_then(Value::as_table)
            .and_then(|general| general.get("mod_key"))
    }
    let raw = get(owned)
        .or_else(|| get(saved).is_none().then(|| get(effective)).flatten())
        .and_then(Value::as_str);
    raw.and_then(Modifier::parse)
        .filter(|m| *m != Modifier::Mod)
        .unwrap_or(Modifier::Super)
}

/// Canonicalizes a chord for conflict comparison, resolving `Mod` through `mod_key`.
/// Returns `None` if the chord is malformed.
pub fn canonical(chord: &str, mod_key: Modifier) -> Option<Canonical> {
    let chord = chord.trim();
    if chord.is_empty() {
        return None;
    }
    let (submap, keys) = split_submap(chord);
    if keys.is_empty() || keys.starts_with(char::is_whitespace) {
        return None;
    }
    let tokens: Vec<&str> = keys.split('+').collect();
    if tokens.iter().any(|token| token.is_empty()) {
        return None;
    }
    let (last, rest) = tokens.split_last()?;
    let resolved_mod = match mod_key {
        Modifier::Mod => Modifier::Super,
        other => other,
    };
    let resolve = |m: Modifier| if m == Modifier::Mod { resolved_mod } else { m };
    let mut modifiers = BTreeSet::new();
    for token in rest {
        modifiers.insert(resolve(Modifier::parse(token)?));
    }
    let key = Modifier::parse(last)
        .map(|m| resolve(m).canonical_key().to_owned())
        .unwrap_or_else(|| {
            let lower = last.to_ascii_lowercase();
            let base = if modifiers.contains(&Modifier::Shift) {
                unshifted_keysym(&lower).unwrap_or(&lower)
            } else {
                &lower
            };
            canonical_keysym(base).to_owned()
        });
    Some(Canonical {
        submap: submap.map(str::to_owned),
        modifiers,
        key,
    })
}

/// Maps XKB keysym aliases that share the same keysym value to one canonical name.
fn canonical_keysym(lower: &str) -> &str {
    match lower {
        "prior" | "sunpageup" => "page_up",
        "next" | "sunpagedown" => "page_down",
        "kp_prior" => "kp_page_up",
        "kp_next" => "kp_page_down",
        "quoteleft" => "grave",
        "quoteright" => "apostrophe",
        "sunprint_screen" => "print",
        "henkan" => "henkan_mode",
        "l1" => "f11",
        "l2" => "f12",
        "l3" => "f13",
        "l4" => "f14",
        "l5" => "f15",
        "l6" => "f16",
        "l7" => "f17",
        "l8" => "f18",
        "l9" => "f19",
        "l10" => "f20",
        "r1" => "f21",
        "r2" => "f22",
        "r3" => "f23",
        "r4" => "f24",
        "r5" => "f25",
        "r6" => "f26",
        "r7" => "f27",
        "r8" => "f28",
        "r9" => "f29",
        "r10" => "f30",
        "r11" => "f31",
        "r12" => "f32",
        "r13" => "f33",
        "r14" => "f34",
        "r15" => "f35",
        other => other,
    }
}

/// Maps US-layout shifted XKB keysym names to their unshifted base keysym, matching Umbriel's
/// `matchesShortcutKeysym` which matches a shifted press against both the produced symbol and the
/// unshifted key.
fn unshifted_keysym(lower: &str) -> Option<&'static str> {
    Some(match lower {
        "exclam" => "1",
        "at" => "2",
        "numbersign" => "3",
        "dollar" => "4",
        "percent" => "5",
        "asciicircum" => "6",
        "ampersand" => "7",
        "asterisk" => "8",
        "parenleft" => "9",
        "parenright" => "0",
        "underscore" => "minus",
        "plus" => "equal",
        "braceleft" => "bracketleft",
        "braceright" => "bracketright",
        "bar" => "backslash",
        "colon" => "semicolon",
        "quotedbl" => "apostrophe",
        "less" => "comma",
        "greater" => "period",
        "question" => "slash",
        "asciitilde" => "grave",
        _ => return None,
    })
}

/// Returns the first existing chord (other than `exclude`) that conflicts with `chord`.
pub fn conflicts_with<'a>(
    chord: &str,
    existing: impl IntoIterator<Item = &'a str>,
    exclude: Option<&str>,
    mod_key: Modifier,
) -> Option<&'a str> {
    let trimmed = chord.trim();
    let target = canonical(trimmed, mod_key);
    existing.into_iter().find(|&other| {
        if exclude == Some(other) {
            return false;
        }
        if other.trim() == trimmed {
            return true;
        }
        target.is_some() && target == canonical(other, mod_key)
    })
}

/// Finds all chords in `chords` that conflict with at least one other chord in `chords`.
pub fn all_conflicts(chords: &[String], mod_key: Modifier) -> BTreeMap<String, Vec<String>> {
    let mut by_canonical: BTreeMap<Canonical, Vec<String>> = BTreeMap::new();
    for chord in chords {
        if let Some(canon) = canonical(chord, mod_key) {
            by_canonical.entry(canon).or_default().push(chord.clone());
        }
    }
    let mut conflicts = BTreeMap::new();
    for group in by_canonical.into_values() {
        if group.len() > 1 {
            for chord in &group {
                let others: Vec<String> = group.iter().filter(|c| *c != chord).cloned().collect();
                conflicts.insert(chord.clone(), others);
            }
        }
    }
    conflicts
}

/// Ensures `owned["keybinds"]` exists as a table and returns a mutable reference to it.
pub fn ensure_table(owned: &mut Table) -> &mut Table {
    let entry = owned
        .entry("keybinds".to_owned())
        .or_insert_with(|| Value::Table(Table::new()));
    if !entry.is_table() {
        *entry = Value::Table(Table::new());
    }
    entry.as_table_mut().expect("just ensured a table")
}

/// Sets or updates a shortcut in `owned["keybinds"]`.
pub fn set(owned: &mut Table, chord: &str, bind: &Bind, defaults: &Defaults) {
    ensure_table(owned).insert(chord.to_owned(), bind.to_value(defaults));
}

/// Removes a shortcut from `owned["keybinds"]`, always keeping the `[keybinds]` table itself
/// so Umbriel does not bring back its built-in shortcuts when the last one is removed.
pub fn remove(owned: &mut Table, chord: &str) {
    ensure_table(owned).remove(chord);
}

/// Renames `old` to `new` in `owned["keybinds"]`. Returns `false` without changing anything if
/// `new` is empty or conflicts with another existing shortcut.
pub fn rename(owned: &mut Table, old: &str, new: &str, mod_key: Modifier) -> bool {
    let new = new.trim();
    if new.is_empty() || old == new {
        return false;
    }
    let Some(table) = owned.get("keybinds").and_then(Value::as_table) else {
        return false;
    };
    if !table.contains_key(old) {
        return false;
    }
    if conflicts_with(new, table.keys().map(String::as_str), Some(old), mod_key).is_some() {
        return false;
    }
    let table = ensure_table(owned);
    if let Some(value) = table.remove(old) {
        table.insert(new.to_owned(), value);
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key02_canonical_detects_modifier_order_aliases_and_case() {
        let m = Modifier::Super;
        assert_eq!(
            canonical("Mod+Shift+Return", m),
            canonical("Shift+Mod+Return", m)
        );
        assert_eq!(canonical("Mod+a", m), canonical("Mod+A", m));
        assert_eq!(canonical("Ctrl+B", m), canonical("Control+b", m));
        assert_eq!(canonical("Super+A", m), canonical("Logo+a", m));
        assert_eq!(canonical("Super+A", m), canonical("Win+a", m));
        assert_eq!(canonical("Mod+MouseLeft", m), canonical("Mod+mouseleft", m));
        assert_eq!(canonical("Mod+WheelUp", m), canonical("Mod+wheelup", m));
        assert_eq!(canonical("Super", m), canonical("Logo", m));
        assert_eq!(canonical("Super", m), canonical("Win", m));
    }

    #[test]
    fn key02_canonical_resolves_mod_key_and_keysym_aliases() {
        // Default Mod = Super.
        assert_eq!(
            canonical("Mod+Q", Modifier::Super),
            canonical("Super+Q", Modifier::Super)
        );
        assert_eq!(
            canonical("Mod+Super+Q", Modifier::Super),
            canonical("Mod+Q", Modifier::Super)
        );
        assert_eq!(
            canonical("Mod", Modifier::Super),
            canonical("Super", Modifier::Super)
        );
        assert_ne!(
            canonical("Mod+Q", Modifier::Super),
            canonical("Alt+Q", Modifier::Super)
        );

        // Changed general.mod_key = "Alt".
        assert_eq!(
            canonical("Mod+Q", Modifier::Alt),
            canonical("Alt+Q", Modifier::Alt)
        );
        assert_eq!(
            canonical("Mod", Modifier::Alt),
            canonical("Alt", Modifier::Alt)
        );
        assert_ne!(
            canonical("Mod+Q", Modifier::Alt),
            canonical("Super+Q", Modifier::Alt)
        );

        // XKB keysym aliases.
        assert_eq!(
            canonical("Mod+Prior", Modifier::Super),
            canonical("Mod+Page_Up", Modifier::Super)
        );
        assert_eq!(
            canonical("Mod+Next", Modifier::Super),
            canonical("Mod+Page_Down", Modifier::Super)
        );
        assert_eq!(
            canonical("Mod+KP_Prior", Modifier::Super),
            canonical("Mod+KP_Page_Up", Modifier::Super)
        );
        assert_eq!(
            canonical("Mod+QuoteLeft", Modifier::Super),
            canonical("Mod+Grave", Modifier::Super)
        );
        assert_eq!(
            canonical("Mod+L1", Modifier::Super),
            canonical("Mod+F11", Modifier::Super)
        );

        // mod_key resolution across owned, saved, and effective tables.
        let empty = Table::new();
        assert_eq!(mod_key(&empty, &empty, &empty), Modifier::Super);

        let mut alt_table = Table::new();
        let mut general = Table::new();
        general.insert("mod_key".into(), Value::String("Alt".into()));
        alt_table.insert("general".into(), Value::Table(general));

        assert_eq!(mod_key(&alt_table, &empty, &empty), Modifier::Alt);
        // External include (present in effective, absent in saved and owned).
        assert_eq!(mod_key(&empty, &empty, &alt_table), Modifier::Alt);
        // Reset in owned (present in saved and effective, removed from owned) falls back to Super.
        assert_eq!(mod_key(&empty, &alt_table, &alt_table), Modifier::Super);
    }

    #[test]
    fn key02_canonical_matches_shifted_symbols_with_unshifted_keys() {
        let m = Modifier::Super;
        assert_eq!(
            canonical("Mod+Shift+1", m),
            canonical("Mod+Shift+Exclam", m)
        );
        assert_eq!(
            canonical("Mod+Shift+Slash", m),
            canonical("Mod+Shift+Question", m)
        );
        assert_eq!(
            canonical("Mod+Shift+Semicolon", m),
            canonical("Mod+Shift+Colon", m)
        );
        assert_eq!(
            canonical("Mod+Shift+Equal", m),
            canonical("Mod+Shift+Plus", m)
        );
        assert_eq!(
            canonical("Mod+Shift+Backslash", m),
            canonical("Mod+Shift+Bar", m)
        );
        assert_eq!(
            canonical("Mod+Shift+BracketLeft", m),
            canonical("Mod+Shift+BraceLeft", m)
        );
        assert_eq!(
            canonical("Mod+Shift+BracketRight", m),
            canonical("Mod+Shift+BraceRight", m)
        );
        // Without Shift, symbols stay distinct from unshifted base keys.
        assert_ne!(canonical("Mod+Equal", m), canonical("Mod+Plus", m));
    }

    #[test]
    fn key02_submaps_are_scoped_and_case_sensitive() {
        let m = Modifier::Super;
        assert_ne!(canonical("Mod+A", m), canonical("submap[resize],Mod+A", m));
        assert_ne!(
            canonical("submap[resize],Mod+A", m),
            canonical("submap[RESIZE],Mod+A", m)
        );
        assert_eq!(
            canonical("submap[resize],Shift+Mod+A", m),
            canonical("submap[resize],Mod+Shift+a", m)
        );
        assert_eq!(
            split_submap("submap[resize],Mod+H"),
            (Some("resize"), "Mod+H")
        );
        assert_eq!(split_submap("Mod+H"), (None, "Mod+H"));
        assert_eq!(with_submap(Some("resize"), "Mod+H"), "submap[resize],Mod+H");
        assert_eq!(with_submap(None, "Mod+H"), "Mod+H");
    }

    #[test]
    fn key02_all_conflicts_finds_canonical_duplicates() {
        let chords = vec![
            "Mod+Return".into(),
            "Shift+Mod+Q".into(),
            "Mod+Shift+q".into(),
            "submap[resize],Mod+Return".into(),
        ];
        let found = all_conflicts(&chords, Modifier::Super);
        assert_eq!(found.len(), 2);
        assert_eq!(found["Shift+Mod+Q"], vec!["Mod+Shift+q"]);
        assert_eq!(found["Mod+Shift+q"], vec!["Shift+Mod+Q"]);
    }

    #[test]
    fn key02_bind_round_trips_options_and_extra_fields() {
        let defaults = Defaults::default();
        let plain = Bind::new("window-close", &defaults);
        assert_eq!(
            plain.to_value(&defaults),
            Value::String("window-close".into())
        );

        let mut rich = Bind::new("window-focus-left", &defaults);
        rich.release = Some("submap reset".into());
        rich.repeat = false;
        rich.allow_when_locked = true;
        rich.allow_when_inhibited = true;
        rich.cooldown_ms = 250;
        rich.submap = "resize".into();
        rich.extra
            .insert("future_flag".into(), Value::Boolean(true));

        let serialized = rich.to_value(&defaults);
        let parsed = Bind::from_value(&serialized, &defaults);
        assert_eq!(parsed, rich);
    }

    #[test]
    fn key02_removing_last_shortcut_keeps_empty_keybinds_table() {
        let defaults = Defaults::default();
        let mut owned = Table::new();
        set(
            &mut owned,
            "Mod+Q",
            &Bind::new("window-close", &defaults),
            &defaults,
        );
        remove(&mut owned, "Mod+Q");
        assert_eq!(owned.get("keybinds"), Some(&Value::Table(Table::new())));
    }
}

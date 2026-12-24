//! Reading, validating, and editing `[environment]` variables (UI-011).

use toml::{Table, Value};

use crate::value;

/// Environment variable names reserved by Umbriel 1.1.0 (`umbriel config validate` rejects them).
pub const RESERVED: &[&str] = &[
    "DISPLAY",
    "LIBEI_SOCKET",
    "UMBRIEL_DINIT_READY_FD",
    "UMBRIEL_SOCKET",
    "WAYLAND_DISPLAY",
    "WAYLAND_SOCKET",
    "XDG_CURRENT_DESKTOP",
    "XDG_SESSION_DESKTOP",
    "XDG_SESSION_TYPE",
];

/// Why a variable name is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    Empty,
    InvalidSyntax,
    Reserved,
    Duplicate,
}

/// Why a variable value is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueError {
    ContainsNul,
}

/// Why setting or adding a variable failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditError {
    Name(NameError),
    Value(ValueError),
}

impl From<NameError> for EditError {
    fn from(error: NameError) -> Self {
        Self::Name(error)
    }
}

impl From<ValueError> for EditError {
    fn from(error: ValueError) -> Self {
        Self::Value(error)
    }
}

/// True when `name` is reserved by Umbriel (exact ASCII match).
pub fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&name)
}

/// Checks whether `name` is accepted by Umbriel (`[A-Za-z_][A-Za-z0-9_]*` and not reserved).
pub fn validate_name(name: &str) -> Result<(), NameError> {
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return Err(NameError::Empty);
    };
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return Err(NameError::InvalidSyntax);
    }
    if !bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(NameError::InvalidSyntax);
    }
    if is_reserved(name) {
        return Err(NameError::Reserved);
    }
    Ok(())
}

/// Checks whether `name` can be added or renamed to in `table`'s `[environment]`, ignoring
/// `ignore` (the variable's current key when renaming).
pub fn validate_new_name(table: &Table, name: &str, ignore: Option<&str>) -> Result<(), NameError> {
    validate_name(name)?;
    let exists = table
        .get("environment")
        .and_then(Value::as_table)
        .is_some_and(|env| env.contains_key(name) && ignore != Some(name));
    if exists {
        return Err(NameError::Duplicate);
    }
    Ok(())
}

/// Checks whether `value` is accepted by Umbriel (no NUL bytes).
pub fn validate_value(value: &str) -> Result<(), ValueError> {
    if value.contains('\0') {
        return Err(ValueError::ContainsNul);
    }
    Ok(())
}

/// Returns all configured `[environment]` entries in alphabetical order.
pub fn entries(table: &Table) -> Vec<(String, String)> {
    let Some(env) = table.get("environment").and_then(Value::as_table) else {
        return Vec::new();
    };
    let mut items: Vec<(String, String)> = env
        .iter()
        .map(|(k, v)| {
            let text = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            (k.clone(), text)
        })
        .collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    items
}

/// Returns `[environment]` entries that come only from external included files, in alphabetical
/// order. Keys present in `owned` are overridden by the app; keys present in `saved` are excluded
/// because removed owned values still remain in `effective` until the next save.
pub fn external_entries(owned: &Table, saved: &Table, effective: &Table) -> Vec<(String, String)> {
    let owned_env = owned.get("environment").and_then(Value::as_table);
    let saved_env = saved.get("environment").and_then(Value::as_table);
    entries(effective)
        .into_iter()
        .filter(|(name, _)| {
            owned_env.is_none_or(|env| !env.contains_key(name))
                && saved_env.is_none_or(|env| !env.contains_key(name))
        })
        .collect()
}

/// Adds a new environment variable. Fails if the name is invalid, reserved, or already present,
/// or if the value contains a NUL byte.
pub fn add(table: &mut Table, name: &str, val: &str) -> Result<(), EditError> {
    validate_new_name(table, name, None)?;
    validate_value(val)?;
    value::set(
        table,
        &["environment".to_owned(), name.to_owned()],
        Value::String(val.to_owned()),
    );
    Ok(())
}

/// Updates the value of an existing environment variable (or inserts it if absent).
/// Validates the value for NUL bytes.
pub fn set_value(table: &mut Table, name: &str, val: &str) -> Result<(), ValueError> {
    validate_value(val)?;
    value::set(
        table,
        &["environment".to_owned(), name.to_owned()],
        Value::String(val.to_owned()),
    );
    Ok(())
}

/// Renames an environment variable in `table`, validating the new name against Umbriel's rules
/// and existing keys.
pub fn rename(table: &mut Table, old_name: &str, new_name: &str) -> Result<(), NameError> {
    validate_new_name(table, new_name, Some(old_name))?;
    if old_name == new_name {
        return Ok(());
    }
    let Some(env) = table.get_mut("environment").and_then(Value::as_table_mut) else {
        return Ok(());
    };
    if let Some(val) = env.remove(old_name) {
        env.insert(new_name.to_owned(), val);
    }
    Ok(())
}

/// Removes an environment variable and cleans up the `[environment]` table when it becomes empty.
pub fn remove(table: &mut Table, name: &str) {
    value::unset(table, &["environment".to_owned(), name.to_owned()]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::umbriel::Validator;

    #[test]
    fn list08_validate_name_accepts_valid_identifiers() {
        for name in [
            "MOZ_ENABLE_WAYLAND",
            "QT_QPA_PLATFORM",
            "_PRIVATE_VAR",
            "a",
            "A1_b2",
            "wayland_display",
            "Display",
            "XCURSOR_THEME",
        ] {
            assert_eq!(validate_name(name), Ok(()), "{name} should be valid");
        }
    }

    #[test]
    fn list08_validate_name_refuses_invalid_syntax_and_empty() {
        assert_eq!(validate_name(""), Err(NameError::Empty));
        for bad in [
            " ", "1ABC", "FOO-BAR", "FOO.BAR", "FOO=BAR", "FOO BAR", " FOO", "FOO ", "CAFÉ",
            "FOO\nBAR", "FOO\0BAR",
        ] {
            assert_eq!(
                validate_name(bad),
                Err(NameError::InvalidSyntax),
                "{bad:?} should be invalid syntax"
            );
        }
    }

    #[test]
    fn list08_validate_name_refuses_reserved_names() {
        for name in RESERVED {
            assert_eq!(
                validate_name(name),
                Err(NameError::Reserved),
                "{name} should be reserved"
            );
        }
    }

    #[test]
    fn list08_validate_value_refuses_nul_and_allows_empty() {
        assert_eq!(validate_value(""), Ok(()));
        assert_eq!(validate_value("wayland;xcb"), Ok(()));
        assert_eq!(validate_value("line1\nline2"), Ok(()));
        assert_eq!(validate_value("a\0b"), Err(ValueError::ContainsNul));
    }

    #[test]
    fn list08_add_change_rename_and_remove_variables() {
        let mut root = Table::new();
        assert!(entries(&root).is_empty());

        add(&mut root, "MOZ_ENABLE_WAYLAND", "1").unwrap();
        add(&mut root, "EDITOR", "hx").unwrap();
        assert_eq!(
            entries(&root),
            vec![
                ("EDITOR".into(), "hx".into()),
                ("MOZ_ENABLE_WAYLAND".into(), "1".into()),
            ]
        );

        // Duplicate is refused.
        assert_eq!(
            add(&mut root, "EDITOR", "vim"),
            Err(EditError::Name(NameError::Duplicate))
        );

        // Update value.
        set_value(&mut root, "EDITOR", "nvim").unwrap();
        assert_eq!(
            entries(&root),
            vec![
                ("EDITOR".into(), "nvim".into()),
                ("MOZ_ENABLE_WAYLAND".into(), "1".into()),
            ]
        );

        // Rename to duplicate or reserved is refused without mutating.
        assert_eq!(
            rename(&mut root, "EDITOR", "MOZ_ENABLE_WAYLAND"),
            Err(NameError::Duplicate)
        );
        assert_eq!(
            rename(&mut root, "EDITOR", "WAYLAND_DISPLAY"),
            Err(NameError::Reserved)
        );
        assert_eq!(
            rename(&mut root, "EDITOR", "1BAD"),
            Err(NameError::InvalidSyntax)
        );

        // Valid rename preserves value.
        rename(&mut root, "EDITOR", "VISUAL").unwrap();
        assert_eq!(
            entries(&root),
            vec![
                ("MOZ_ENABLE_WAYLAND".into(), "1".into()),
                ("VISUAL".into(), "nvim".into()),
            ]
        );

        // Removing all variables removes `[environment]`.
        remove(&mut root, "VISUAL");
        assert!(root.contains_key("environment"));
        remove(&mut root, "MOZ_ENABLE_WAYLAND");
        assert!(!root.contains_key("environment"));
    }

    #[test]
    fn list08_external_entries_excludes_owned_and_saved() {
        let mut owned = Table::new();
        let mut saved = Table::new();
        let mut effective = Table::new();

        // Effective has EXTERNAL_ONLY, OVERRIDDEN, and REMOVED_OWNED.
        add(&mut effective, "EXTERNAL_ONLY", "ext").unwrap();
        add(&mut effective, "OVERRIDDEN", "new").unwrap();
        add(&mut effective, "REMOVED_OWNED", "old").unwrap();

        // Owned currently has OVERRIDDEN; REMOVED_OWNED was removed since last save.
        add(&mut owned, "OVERRIDDEN", "new").unwrap();
        add(&mut saved, "REMOVED_OWNED", "old").unwrap();

        assert_eq!(
            external_entries(&owned, &saved, &effective),
            vec![("EXTERNAL_ONLY".into(), "ext".into())]
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list08_validation_matches_umbriel_validate() {
        let umbriel = crate::umbriel::Umbriel::default();
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("config.toml");

        for name in RESERVED {
            std::fs::write(&path, format!("[environment]\n{name} = \"1\"\n")).unwrap();
            let diagnostics = umbriel.validate(&path).unwrap();
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.message.contains("reserved by Umbriel")),
                "expected Umbriel to warn on reserved {name}, got {diagnostics:?}"
            );
        }

        for bad in ["1ABC", "FOO-BAR", "FOO BAR", ""] {
            let mut env = Table::new();
            env.insert(bad.into(), Value::String("1".into()));
            let mut root = Table::new();
            root.insert("environment".into(), Value::Table(env));
            std::fs::write(&path, toml::to_string(&root).unwrap()).unwrap();
            let diagnostics = umbriel.validate(&path).unwrap();
            assert!(
                diagnostics
                    .iter()
                    .any(|d| d.message.contains("expected [A-Za-z_][A-Za-z0-9_]*")),
                "expected Umbriel to warn on invalid key {bad:?}, got {diagnostics:?}"
            );
        }

        // Valid variable with empty and non-empty values produces no diagnostics.
        std::fs::write(
            &path,
            "[environment]\nMOZ_ENABLE_WAYLAND = \"1\"\nEMPTY_VAR = \"\"\n",
        )
        .unwrap();
        assert!(umbriel.validate(&path).unwrap().is_empty());
    }
}

//! Helpers and known Wayland permissions for sandboxed app rules
//! (`security_context_rule`, UI-012).

use crate::{Table, Value, value};

/// Wayland global that Umbriel always keeps blocked in `security_context_rule.allow_globals`
/// so sandboxed apps cannot create nested security contexts.
pub const BLOCKED_GLOBAL: &str = "wp_security_context_manager_v1";

/// Privileged Wayland globals registered by Umbriel 1.1.0 that a sandboxed app rule may grant.
///
/// Excludes [`BLOCKED_GLOBAL`] (always blocked by Umbriel) and `xwayland_shell_v1` (used only by
/// the Xwayland server, though still enterable as a custom global if needed).
///
/// Each entry has a plain name and a one-sentence description of what an app gains from it in
/// `crates/app/locales/*/settings.ftl` (`sandbox-permission-<global>`).
pub const KNOWN_PERMISSIONS: &[&str] = &[
    // Overlays and panels
    "zwlr_layer_shell_v1",
    // Clipboard
    "ext_data_control_manager_v1",
    "zwlr_data_control_manager_v1",
    // Screen and window capture
    "ext_image_copy_capture_manager_v1",
    "ext_output_image_capture_source_manager_v1",
    "ext_foreign_toplevel_image_capture_source_manager_v1",
    "zwlr_screencopy_manager_v1",
    "umbriel_capture_scale_manager_v1",
    "umbriel_output_region_capture_manager_v1",
    // Windows and workspaces
    "zwlr_foreign_toplevel_manager_v1",
    "ext_foreign_toplevel_list_v1",
    "ext_workspace_manager_v1",
    "umbriel_toplevel_icon_manager_v1",
    "xdg_toplevel_icon_manager_v1",
    "zxdg_importer_v2",
    // Input simulation, input methods and global shortcuts
    "zwp_virtual_keyboard_manager_v1",
    "zwlr_virtual_pointer_manager_v1",
    "zwp_input_method_manager_v2",
    "umbriel_input_capture_manager_v1",
    "umbriel_global_shortcuts_manager_v1",
    // Monitors and display control
    "zxdg_output_manager_v1",
    "zwlr_output_manager_v1",
    "zwlr_gamma_control_manager_v1",
    "wp_drm_lease_device_v1",
    // Session lock and idle
    "ext_session_lock_manager_v1",
    "ext_idle_notifier_v1",
];

/// Why a Wayland global cannot be added to `allow_globals`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddPermissionError {
    /// The input was empty or whitespace-only.
    Empty,
    /// Umbriel always keeps nested security contexts blocked.
    Blocked,
    /// The global is already present in `allow_globals`.
    Duplicate,
}

/// Creates a new blank sandboxed app rule with `allow_globals = []` ready to fill in.
pub fn blank_entry() -> Table {
    let mut entry = Table::new();
    value::set(
        &mut entry,
        &["allow_globals".into()],
        Value::Array(Vec::new()),
    );
    entry
}

/// Whether `global` is always blocked by Umbriel even if listed in `allow_globals`.
pub fn is_blocked_global(global: &str) -> bool {
    global.trim() == BLOCKED_GLOBAL
}

/// Whether `global` is in [`KNOWN_PERMISSIONS`].
pub fn is_known_permission(global: &str) -> bool {
    KNOWN_PERMISSIONS.contains(&global)
}

/// Reads the string entries of `allow_globals` on a `security_context_rule` entry.
pub fn allowed_globals(entry: &Table) -> Vec<String> {
    entry
        .get("allow_globals")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Whether the rule has at least one effective (non-empty, non-blocked) permission.
pub fn has_effective_permissions(entry: &Table) -> bool {
    allowed_globals(entry)
        .iter()
        .any(|g| !g.trim().is_empty() && !is_blocked_global(g))
}

/// Whether the rule's `allow_globals` contains [`BLOCKED_GLOBAL`].
pub fn has_blocked_global(entry: &Table) -> bool {
    allowed_globals(entry).iter().any(|g| is_blocked_global(g))
}

/// Whether a rule has neither `match.app_id` nor `match.sandbox_engine` set to a non-empty value,
/// meaning it applies to every sandboxed app.
pub fn is_broad_rule(entry: &Table) -> bool {
    !has_non_empty_match(entry, "app_id") && !has_non_empty_match(entry, "sandbox_engine")
}

fn has_non_empty_match(entry: &Table, key: &str) -> bool {
    let Some(val) = value::get(entry, &["match".into(), key.into()]) else {
        return false;
    };
    match val {
        Value::String(s) => !s.trim().is_empty(),
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .any(|s| !s.trim().is_empty()),
        _ => false,
    }
}

/// Known permissions not yet present in `current`.
pub fn available_permissions(current: &[String]) -> Vec<&'static str> {
    KNOWN_PERMISSIONS
        .iter()
        .copied()
        .filter(|global| !current.iter().any(|existing| existing == global))
        .collect()
}

/// Adds `global` (trimmed) to `current`, rejecting empty, blocked, or duplicate values.
pub fn add_permission(current: &[String], global: &str) -> Result<Vec<String>, AddPermissionError> {
    let trimmed = global.trim();
    if trimmed.is_empty() {
        return Err(AddPermissionError::Empty);
    }
    if is_blocked_global(trimmed) {
        return Err(AddPermissionError::Blocked);
    }
    if current.iter().any(|existing| existing == trimmed) {
        return Err(AddPermissionError::Duplicate);
    }
    let mut updated = current.to_vec();
    updated.push(trimmed.to_owned());
    Ok(updated)
}

/// Removes the permission at `index` from `current`.
pub fn remove_permission(current: &[String], index: usize) -> Option<Vec<String>> {
    if index >= current.len() {
        return None;
    }
    let mut updated = current.to_vec();
    updated.remove(index);
    Some(updated)
}

/// Converts a list of permission global names to a TOML array value.
pub fn to_value(globals: Vec<String>) -> Value {
    Value::Array(globals.into_iter().map(Value::String).collect())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn list09_known_permissions_are_unique_and_exclude_blocked() {
        let mut seen = HashSet::new();
        for &global in KNOWN_PERMISSIONS {
            assert!(!global.is_empty());
            assert!(!is_blocked_global(global), "{global} must not be offered");
            assert!(seen.insert(global), "{global} listed twice");
        }
        assert!(is_known_permission("zwlr_layer_shell_v1"));
        assert!(is_known_permission("xdg_toplevel_icon_manager_v1"));
        assert!(is_known_permission("zxdg_importer_v2"));
        assert!(!is_known_permission(BLOCKED_GLOBAL));
        assert!(!is_known_permission("xwayland_shell_v1"));
    }

    #[test]
    fn list09_blank_entry_and_rule_checks() {
        let mut entry = blank_entry();
        assert_eq!(allowed_globals(&entry), Vec::<String>::new());
        assert!(!has_effective_permissions(&entry));
        assert!(!has_blocked_global(&entry));
        assert!(is_broad_rule(&entry));

        value::set(
            &mut entry,
            &["match".into(), "app_id".into()],
            "^menu\\.kando\\.Kando$".into(),
        );
        assert!(!is_broad_rule(&entry));

        value::set(
            &mut entry,
            &["allow_globals".into()],
            to_value(vec![BLOCKED_GLOBAL.into()]),
        );
        assert!(has_blocked_global(&entry));
        assert!(!has_effective_permissions(&entry));

        value::set(
            &mut entry,
            &["allow_globals".into()],
            to_value(vec!["zwlr_layer_shell_v1".into()]),
        );
        assert!(!has_blocked_global(&entry));
        assert!(has_effective_permissions(&entry));
    }

    #[test]
    fn list09_add_remove_and_available_permissions() {
        let current = vec!["zwlr_layer_shell_v1".to_owned()];

        assert_eq!(
            add_permission(&current, "   "),
            Err(AddPermissionError::Empty)
        );
        assert_eq!(
            add_permission(&current, BLOCKED_GLOBAL),
            Err(AddPermissionError::Blocked)
        );
        assert_eq!(
            add_permission(&current, "zwlr_layer_shell_v1"),
            Err(AddPermissionError::Duplicate)
        );

        let updated = add_permission(&current, " ext_data_control_manager_v1 ").unwrap();
        assert_eq!(
            updated,
            vec![
                "zwlr_layer_shell_v1".to_owned(),
                "ext_data_control_manager_v1".to_owned()
            ]
        );

        let available = available_permissions(&updated);
        assert!(!available.contains(&"zwlr_layer_shell_v1"));
        assert!(!available.contains(&"ext_data_control_manager_v1"));
        assert!(available.contains(&"zxdg_output_manager_v1"));

        let removed = remove_permission(&updated, 0).unwrap();
        assert_eq!(removed, vec!["ext_data_control_manager_v1".to_owned()]);
        assert_eq!(remove_permission(&removed, 5), None);
    }
}

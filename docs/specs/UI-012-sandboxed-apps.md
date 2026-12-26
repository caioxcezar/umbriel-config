# UI-012: Rules for sandboxed apps

## 1. Purpose
Grant extra Wayland permissions (`security_context_rule`) to sandboxed applications such as
Flatpaks, explaining in plain language what an app gains from each permission so people do not have
to guess Wayland protocol names or write TOML by hand.

## 2. Priority
could, milestone M2.

## 3. Layout and controls
- Shown in the "Sandboxed apps" (`security_context_rule`) section, built on the shared list editor
  (UI-001).
- Top of the section:
  - A note explaining that rules add extra permissions to sandboxed apps, and that changes apply
    when saved and take effect when an app restarts.
  - "Add entry" button to add a new rule (with `allow_globals` ready to fill in) and expand it.
- Each rule row shows:
  - The readable summary (UI-001, using `match.app_id` and `match.sandbox_engine`
    patterns as the subject and plain permission names for `allow_globals` as details).
  - When a rule has no permissions selected yet, a warning badge appears on the row even when
    collapsed.
- Inside an expanded rule:
  - "Move up", "Move down", "Copy" and "Remove" come first (UI-001).
  - Every `security_context_rule[]` setting present on the rule is shown with its plain name,
    one-sentence description, relative config key, control, and "Remove" button.
  - **App (`match.app_id`)** uses the standard text / list-of-texts control alongside a
    "Choose from open windows…" menu so people can pick a running app without writing a pattern, or
    edit existing patterns as text.
  - **Sandbox engine (`match.sandbox_engine`)** uses the standard text / list-of-texts control (for
    example, `^org\.flatpak$`).
  - **Allowed permissions (`allow_globals`)** shows:
    - Each granted permission as a row with its plain name in bold, a one-sentence description of
      what an app gains from it, the Wayland protocol name in small weak monospace, and a "Remove"
      button. Unrecognized or custom protocol names show the protocol name and a note that it is a
      custom permission, keeping existing values untouched.
    - A searchable "Add permission…" menu listing the privileged Wayland permissions supported by
      Umbriel 1.1.0 that are not yet on the rule, showing each permission's plain name, description
      of what the app gains, and protocol name. `wp_security_context_manager_v1` (always blocked by
      Umbriel) and `xwayland_shell_v1` (meant for the Xwayland server rather than sandboxed apps)
      are omitted from this menu.
    - A "Custom…" option inside the menu (or custom text input) to add any other Wayland global
      name (such as one from a newer Umbriel).
    - Inline warnings when `allow_globals` is empty (Umbriel rejects rules with no permissions), or
      when `wp_security_context_manager_v1` is entered or present (Umbriel always keeps nested
      security contexts blocked).
  - When neither `match.app_id` nor `match.sandbox_engine` is set on a rule, an inline note warns
    that the rule applies to every sandboxed app.
  - The searchable "Add setting…" menu offers any remaining `security_context_rule[]` settings from
    the schema, including unknown settings from a newer Umbriel.
- Every control has an accessible name, and every user-visible text comes from the language files
  (I18N-001).

## 4. Behavior
- Until the configuration is Managed (CFG-001), all controls are disabled.
- Changes apply when saved; sandboxed app rules are not live-previewed while being edited, and
  Umbriel applies them to newly connected sandboxed apps.
- **Adding a rule.** Clicking "Add entry" appends a new rule with `allow_globals = []` present so
  the permission picker is immediately visible, and expands the rule for editing.
- **Adding and removing permissions.**
  - Selecting a permission from "Add permission…" appends its Wayland protocol name to
    `allow_globals` without duplicates.
  - Adding a custom protocol name trims surrounding whitespace, ignores empty input, avoids
    duplicates, and warns instead of adding if the user enters `wp_security_context_manager_v1`.
  - Clicking "Remove" on a permission removes it from `allow_globals`.
- **Open windows.** Switching to the Sandboxed apps section or clicking "Refresh" in the open-app
  picker refreshes open windows in the background via `umbriel windows --json`, matching UI-005.
- **Existing configurations.** Existing regex patterns in `match.app_id` and
  `match.sandbox_engine`, custom or unknown protocol names in `allow_globals`, and unknown keys
  from a newer Umbriel are preserved untouched when opening, viewing, reordering, copying, or
  editing other settings.

## 5. Data and external calls
- Reads `security_context_rule[]` option types and defaults from `umbriel config schema --json`.
- Reads open windows from `umbriel windows --json` for the optional `match.app_id` picker.
- Validated on save through `umbriel config validate` (CFG-001).

## 6. Acceptance criteria
- [ ] Rules can be added, changed and removed.
- [ ] The description says what an app gains from each permission.

## 7. Dependencies
CFG-001, I18N-001, UI-001.

## 8. Sources
[Security context rules](https://docs.noctalia.dev/umbriel/configuration/),
`umbriel config schema --json`, `umbriel config validate`, and the Wayland globals registered by
Umbriel 1.1.0.

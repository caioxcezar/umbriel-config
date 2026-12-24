# UI-011: Environment variables

## 1. Purpose
Add, edit and remove environment variables passed to every application started by Umbriel
(`[environment]`) without editing TOML by hand.

## 2. Priority
should, milestone M2.

## 3. Layout and controls
- Shown in the "Environment" (`environment`) section (UI-001), and when searching for environment
  variables in the top search bar.
- Top of the section:
  - A notice explaining that values are passed to every app, changes apply when saved, and a
    restart of Umbriel is needed for changes to take effect.
  - An "Add variable" button.
  - A "Filter variables" search field that matches variable names and values.
- "New variable" form (shown when "Add variable" is clicked):
  - Monospace "Name" text field and "Value" text field.
  - Inline refusal reason whenever the entered name is invalid, reserved by Umbriel, or already
    present, or when the value contains a NUL character.
  - "Add" (enabled only when the name and value are valid) and "Cancel" buttons.
- Variable list:
  - Sorted alphabetically by name, combining variables set by the app with variables set only by
    external included files (CFG-001, UI-001). When neither sets any, shows "No environment
    variables set."
  - Each row owned by the app has:
    - Monospace "Name" text field (accessible name identifies the variable).
    - Monospace "Value" text field (accessible name identifies the variable).
    - "Remove" button (accessible name identifies the variable).
    - Inline refusal reason if a pending rename or existing persisted name is invalid, reserved, or
      duplicate, or if a pending value contains a NUL character.
  - Each row set only by an external file has:
    - Monospace variable name.
    - Editable monospace "Value" text field (accessible name identifies the variable) to override
      it in the app's configuration.
    - "Set by another file" mark (UI-001).
    - Inline refusal reason if the external name is invalid or reserved (in which case the value
      field is disabled so it is not copied into the owned configuration), or if a pending value
      contains a NUL character.
- Every control has an accessible name, and every user-visible text comes from the language files
  (I18N-001).

## 4. Behavior
- Until the configuration is Managed (CFG-001), or while saving, all editing controls are disabled.
- Changes apply when saved and are not live-previewed. When a save changes `[environment]`, the
  save status message reminds the user to restart Umbriel for the changes to take effect.
- **Name rules (matching Umbriel 1.1.0):**
  - Must match `[A-Za-z_][A-Za-z0-9_]*` (ASCII letters, digits and underscores, not starting with a
    digit, and non-empty).
  - Must not be one of the names Umbriel reserves for itself (exact match): `DISPLAY`,
    `LIBEI_SOCKET`, `UMBRIEL_DINIT_READY_FD`, `UMBRIEL_SOCKET`, `WAYLAND_DISPLAY`,
    `WAYLAND_SOCKET`, `XDG_CURRENT_DESKTOP`, `XDG_SESSION_DESKTOP`, `XDG_SESSION_TYPE`.
  - Must not duplicate another variable already in `[environment]`.
- **Value rules:**
  - Any UTF-8 string (including empty) is accepted except strings containing a NUL character
    (`\0`).
- **Editing and renaming:**
  - Valid value edits and valid renames update the in-memory owned `[environment]` table.
  - Invalid, reserved, empty or duplicate renames are refused with a reason and kept as pending
    drafts without overwriting the existing entry in the owned configuration.
  - Unfinished valid edits are committed on section switch or window close (UI-001). Unfinished
    "New variable" forms and refused pending drafts are cleared on "Discard", section switch, or
    closing.
- **Removing:**
  - Removing a variable deletes its key from `[environment]`. Removing the last variable removes
    the empty `[environment]` table from the owned configuration.
- **External files:**
  - Variables present in the effective configuration only through external included files (not in
    the owned or last-saved configuration) are listed with their value and marked "Set by another
    file". Names present in the last-saved owned configuration are excluded so removing an owned
    variable does not show its stale effective value as external before saving.
  - Editing an external variable's value (or adding or renaming an owned variable to the same name)
    creates an owned entry in `sections/environment.toml` that overrides the external file and
    clears the "Set by another file" mark.
  - Removing an owned override deletes it from `sections/environment.toml`; once saved, the
    external file's value takes effect again and reappears marked "Set by another file".

## 5. Data and external calls
Reads and writes `[environment]` string entries in `sections/environment.toml`, validated on save
through `umbriel config validate` (CFG-001).

## 6. Acceptance criteria
- [ ] Variables can be added, changed and removed.
- [ ] Names Umbriel does not accept or reserves for itself are refused with a reason.
- [ ] The app says that a restart of Umbriel is needed.

## 7. Dependencies
CFG-001, I18N-001, UI-001.

## 8. Sources
`umbriel config schema --json` and `umbriel config validate` of Umbriel 1.1.0.

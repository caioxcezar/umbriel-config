# UI-008: Named workspaces

## 1. Purpose
Configure named workspaces (`workspace`) with their own name, home monitor, persistence, order,
and window arrangement overrides, while pointing out duplicate workspace names before saving.

## 2. Priority
should, milestone M2.

## 3. Layout and controls
- Shown on the "Workspaces" page, below the settings of `workspaces` and the heading "Named workspaces"
  (UI-001, "Joined sections"). Built on the shared list editor (UI-001).
- Top of the editor:
  - "Add entry" button to add a new named workspace entry (with `name` ready to edit) and expand it.
- Each workspace row shows:
  - The readable summary (UI-001, using the workspace's `name` or `index` as the
    subject and its configured settings as details).
  - If the workspace's `name` duplicates another workspace in the list or in an external include, a
    warning is shown on the row even when the entry is collapsed.
- Inside an expanded workspace entry:
  - "Move up", "Move down", "Copy" and "Remove" come first (UI-001).
  - Every `workspace[]` setting present on the entry is shown with its plain name, one-sentence
    description, relative config key, standard schema-driven control (UI-001), and "Remove" button.
  - "Workspace name" (`name`) is a text field. When its value duplicates another workspace in the
    list or in an external include, an inline warning appears below it explaining that the name is
    already used.
  - "Home monitor" (`home_output`) and "Monitor" (`output`, for numbered workspace entries) use the
    monitor menu (UI-001 / UI-002): "None", every connected monitor shown by make, model, and
    connector, any existing unknown monitor name, and "Custom…" for typing another monitor name.
  - Arrangement overrides (`layout.*`, including `layout.mode`, `layout.gap`,
    `layout.extent_presets`, `layout.scrolling.*`, `layout.dwindle.*`, `layout.master.*`,
    `layout.stacking.*`, `layout.tabs.*`, and `layout.struts.*`) use the standard controls for
    their schema types (UI-001).
  - The searchable "Add setting…" menu offers the remaining `workspace[]` settings from the schema
    that are valid for the entry's kind:
    - **Named workspace** (`name` is set): omits `index` and `output`, which Umbriel rejects on
      named workspaces.
    - **Numbered workspace** (`index` is set and `name` is not): omits `name`, `home_output`,
      `persistent`, and `order`, which Umbriel rejects on numbered workspaces.
    - **Neither `name` nor `index` set:** offers all `workspace[]` settings from the schema.
    - Any unknown setting from a newer Umbriel is always offered.
    - Settings already present on an entry are always shown and editable, never silently dropped.
- Every control has an accessible name, and every user-visible text comes from the language files
  (I18N-001).

## 4. Behavior
- Until the configuration is Managed (CFG-001), all controls are disabled.
- Changes apply when saved; workspace entries are not live-previewed while being edited.
- **Adding settings.** When a `workspace[].layout.*` setting is added, it starts from the schema
  default of the corresponding global `layout.*` setting where one exists, otherwise from a valid
  value in the option's range. When `home_output` or `output` is added and connected monitors are
  known, it starts with the first connected monitor so the value is immediately valid; choosing
  "None" unsets the field instead of writing an empty string, which Umbriel rejects.
- **Copying entries.** "Copy" on a named workspace duplicates all of its settings (home monitor,
  arrangement, persistence, order) and clears `name` to empty on the copy so copying does not
  immediately create a duplicate name. "Copy" on a numbered workspace duplicates it as-is.
- **Duplicate names.** Umbriel rejects duplicate `workspace[].name` values (exact case-sensitive
  match, including across external includes).
  - Whenever two or more entries share the same non-empty `name`, or an entry's `name` matches a
    workspace defined in an external include, every conflicting entry shows an inline warning before
    saving (both on the row header and under the name field when expanded).
  - Renaming or removing one of the conflicting entries clears the warning immediately.
- **Existing configurations.** Existing named and numbered workspace entries, disconnected monitor
  names, and unknown keys from a newer Umbriel are preserved when viewing, reordering, or editing
  other settings.

## 5. Data and external calls
- Reads `workspace[]` and `layout.*` option types, limits, choices, and defaults from
  `umbriel config schema --json`.
- Uses the monitor list from `umbriel outputs --json` (UI-002) for `home_output` and `output`.
- Validated on save through `umbriel config validate` (CFG-001).

## 6. Acceptance criteria
- [ ] A workspace can be given a name, a home monitor and its own arrangement.
- [ ] Duplicate names are pointed out before saving.

## 7. Dependencies
CFG-001, I18N-001, UI-001, UI-002.

## 8. Sources
[Workspaces](https://docs.noctalia.dev/umbriel/configuration/#workspaces),
`umbriel config schema --json` and `umbriel config validate` of 1.1.0.

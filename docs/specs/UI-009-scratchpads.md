# UI-009: Scratchpads

## 1. Purpose
Configure named scratchpads (`scratchpad`) — hidden places for windows that can be called up
quickly — with their name, the app to start when empty, behavior flags, and window arrangement
overrides, while explaining that defining a first named scratchpad replaces the built-in one.

## 2. Priority
should, milestone M2.

## 3. Layout and controls
- Shown in the "Scratchpads" (`scratchpad`) section, built on the shared list editor (UI-001).
- Top of the editor:
  - A clear note explaining that adding a first named scratchpad replaces the built-in scratchpad,
    and that scratchpad shortcuts should name the scratchpad they target.
  - "Add entry" button to add a new scratchpad entry (with `name` and `spawn_when_empty` ready to
    edit) and expand it.
- Each scratchpad row shows:
  - The readable summary (UI-001, using the scratchpad's `name` as the subject
    and its configured non-empty settings as details).
  - If the scratchpad's `name` duplicates another scratchpad in the list or in an external include,
    a warning is shown on the row even when the entry is collapsed.
- Inside an expanded scratchpad entry:
  - "Move up", "Move down", "Copy" and "Remove" come first (UI-001).
  - Every `scratchpad[]` setting present on the entry is shown with its plain name, one-sentence
    description, relative config key, standard schema-driven control (UI-001), and "Remove" button.
  - "Scratchpad name" (`name`) is a text field. When its value duplicates another scratchpad in
    the list or in an external include, an inline warning appears below it explaining that the name
    is already used.
  - "App to start when empty" (`spawn_when_empty`) is a text field for the command to run when the
    scratchpad is shown while it has no windows.
  - Behavior toggles (`modal`, `sticky`, `hide_when_empty`, `capture_launches`,
    `proportional_size`) and arrangement overrides (`layout.*`, including `layout.mode`,
    `layout.gap`, `layout.extent_presets`, `layout.scrolling.*`, `layout.dwindle.*`,
    `layout.master.*`, `layout.stacking.*`, `layout.tabs.*`, and `layout.struts.*`) use the
    standard controls for their schema types (UI-001).
  - The searchable "Add setting…" menu offers all remaining `scratchpad[]` settings from the
    schema, including any unknown settings from a newer Umbriel.
- Every control has an accessible name, and every user-visible text comes from the language files
  (I18N-001).

## 4. Behavior
- Until the configuration is Managed (CFG-001), all controls are disabled.
- Changes apply when saved; scratchpad entries are not live-previewed while being edited.
- **Built-in scratchpad notice.** The Scratchpads section always shows the explanation that a
  first named scratchpad replaces the built-in one, so people see it both before adding their first
  scratchpad and while managing existing ones.
- **Adding entries.** Clicking "Add entry" creates a new scratchpad with `name` and
  `spawn_when_empty` present and ready to edit, and expands it immediately.
- **Adding settings.** When a `scratchpad[].layout.*` setting is added, it starts from the schema
  default of the corresponding global `layout.*` setting where one exists, otherwise from a valid
  value in the option's range.
- **Copying entries.** "Copy" on a scratchpad duplicates all of its settings (app to start,
  behavior flags, arrangement overrides) and clears `name` to empty on the copy so copying does not
  immediately create a duplicate name.
- **Duplicate names.** Umbriel rejects duplicate `scratchpad[].name` values (exact case-sensitive
  match, including across external includes) and rejects missing or empty names.
  - Whenever two or more entries share the same non-empty `name`, or an entry's `name` matches a
    scratchpad defined in an external include, every conflicting entry shows an inline warning
    before saving (both on the row header and under the name field when expanded).
  - Renaming or removing one of the conflicting entries clears the warning immediately.
- **Existing configurations.** Existing scratchpads and unknown keys from a newer Umbriel are
  preserved when viewing, reordering, or editing other settings.

## 5. Data and external calls
- Reads `scratchpad[]` and `layout.*` option types, limits, choices, and defaults from
  `umbriel config schema --json`.
- Validated on save through `umbriel config validate` (CFG-001).

## 6. Acceptance criteria
- [ ] A scratchpad can be added with a name and the app it starts.
- [ ] The app explains that a first named scratchpad replaces the built-in one.

## 7. Dependencies
CFG-001, I18N-001, UI-001.

## 8. Sources
[Scratchpads](https://docs.noctalia.dev/umbriel/configuration/#scratchpads),
`umbriel config schema --json` and `umbriel config validate` of 1.1.0.

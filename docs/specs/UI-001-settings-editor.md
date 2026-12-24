# UI-001: Generic settings editor

## 1. Purpose
Edit every setting that has one fixed location, using controls built from the schema.

## 2. Priority
must, first milestone.

## 3. Layout and controls
- Top bar: "Search all settings", "Save", "Discard", and "Unsaved changes" when there are any.
- Left: one entry per section, with an icon, its plain name, and a short description in small type below
  it. "Windows" (`appearance`) is open at start.
- Section icons come from Phosphor and are chosen in `crates/app/src/sidebar.rs`. A section from a
  newer Umbriel gets a neutral icon.
- Right: one row per setting. Name in bold, short description below it, then the config path in small
  weak type. The control sits beside them, with "Reset" when the app sets a value.
- Names, descriptions and order come from `crates/app/locales/en-US/settings.ftl` (I18N-001). The config path is never the main
  way to identify a setting, in rows or messages.
- A setting without text there, from a newer Umbriel, gets a name made from its path and comes last.
- Menu choices are shown as words: `on_overflow` is "On overflow".
- Search matches names, descriptions and paths.
- Each kind of value has its own control:

| Value | Control |
| --- | --- |
| On or off | Checkbox |
| Number with limits | Slider and a box for an exact number. Wide ranges use a logarithmic slider |
| Number where -1 means automatic | "Automatic" checkbox; the slider appears when it is off |
| Number with very wide limits on both sides of 0 | Number box |
| Color | Color picker and a hex field |
| One of a fixed set | Menu |
| Several of a fixed set | Checkboxes, with "Move up" when the order matters |
| Curve, effect, monitor, acceleration, resolution, color profile | Menu of what exists, and "Custom…" for typing |
| List of texts or numbers | One row each, with "Add" and "Remove" |
| Action of a screen corner | Action picker (UI-004) |
| Keyboard shortcuts | Shortcuts editor (UI-003) |
| Monitor position | Draggable rectangles (UI-002) |
| Other text | Text field |

- Rules, devices, named workspaces, scratchpads, app shortcuts, effects, custom curves and
  environment variables show "Needs its own editor, not built yet".

## 4. Behavior
- Until the configuration is Managed (CFG-001), controls are disabled and a banner offers setup.
- A setting without a value or default shows "Not set" and a "Set" button.
- A value from an external file is marked "Set by another file".
- **Preview.** A finished change is applied with `umbriel config set`. Dragging and typing apply at the
  end. If Umbriel refuses it, the change is undone and the reason shown.
- Choosing another section or monitor finishes an edit that is still open.
- A dragged or typed value is saved with at most three decimals.
- "Set" starts from the value in use where it is known, and always from one Umbriel accepts.
- Preview is off for monitors (UI-002), when the user turned it off (UI-016), and when `--config-dir` is given.
- **Save** writes the files, then ends previews, which would otherwise hide later file changes.
- **Discard** and closing the app end previews. Active previews are recorded in the state folder, so
  on start the app ends any left by a crash without touching other overrides.
- **Closing** with unsaved changes asks: "Save and close", "Discard and close" or "Stay". Escape or a
  click outside the question means "Stay". An edit still being typed or dragged is finished first and
  counts as a change. If the save fails, or Umbriel refuses that last edit, the window stays open and
  shows the reason. Closing without changes does not ask.
- "Reset" removes the value, so the default applies. The default is previewed where it is known;
  otherwise the setting's preview ends.

## 5. Data and external calls
`umbriel config set` and `umbriel config unset`.

## 6. Acceptance criteria
- [ ] Setup, reset and save work from the window, and the file reflects them.
- [ ] Cancelling setup changes nothing.
- [ ] Every setting of the supported Umbriel version has a unique name and a description.
- [ ] Every section has its own icon, a name and a description.
- [ ] Every control has an accessible name.
- [ ] Closing with unsaved changes asks whether to save, discard or stay; without changes it does not.
- [ ] A failed save on closing keeps the window open and shows the reason.
- [ ] After Save or Discard, no preview started by the app remains active.

## 7. Dependencies
CFG-001, I18N-001.

## 8. Sources
[Runtime overrides](https://docs.noctalia.dev/umbriel/configuration/#runtime-overrides).

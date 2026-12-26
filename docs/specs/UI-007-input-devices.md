# UI-007: Settings per input device

## 1. Purpose
Configure per-device input settings (`input.device`) for individual keyboards, mice, and touchpads
by choosing connected devices by name, showing only the settings that fit each device's kind, and
preventing duplicate device entries that Umbriel rejects.

## 2. Priority
should, milestone M2.

## 3. Layout and controls
- Shown in the "Mouse and keyboard" (`input`) section, in a group of its own below the general settings:
  "Settings per device" (`input.device`). The group is closed at first (UI-001). Built on the shared list
  editor (UI-001), whose title is the heading of the group. A search shows the title above the list.
- Top of the editor:
  - "Add entry" button to add a blank device entry (with `name` ready to edit) and "Add connected
    device…" menu next to it.
  - Opening "Add connected device…" shows a "Refresh" button and the connected keyboards, mice, and
    touchpads not yet in the list, each shown with its name and kind (for example,
    `AT Translated Set 2 keyboard — Keyboard`, `PNP0C50:0b 093A:0255 Touchpad — Touchpad`).
  - When no connected input devices are found, shows "No connected input devices found."
  - When all connected input devices are already configured, shows "All connected devices are
    already added."
- Each device row shows:
  - The readable summary (UI-001).
- Inside an expanded device entry:
  - "Move up", "Move down", "Copy" and "Remove" come first (UI-001).
  - Every `input.device[]` setting present on the entry is shown with its plain name, one-sentence
    description, relative config key, standard schema-driven control (UI-001), and "Remove" button.
  - "Pointer acceleration" (`accel_profile`) has the same graph as for all mice and touchpads (UI-001).
  - The "Device name" (`name`) setting shows its text field alongside a "Choose connected device…"
    menu (listing connected devices not already used by another entry, with a "Refresh" button).
  - If the user attempts to assign a name already used by another entry (including an external
    include), or if an existing configuration already contains duplicate device names, an inline
    warning explains that the device is already in the list.
  - The searchable "Add setting…" menu offers only the remaining `input.device[]` settings from the
    schema that fit the device's kind:
    - **Keyboard:** `enabled`, `layout`, `variant`, `model`, `options`, `repeat_delay`,
      `repeat_rate`.
    - **Mouse:** `enabled`, `sensitivity`, `accel_profile`, `natural_scroll`, `left_handed`,
      `scroll_button`, `scroll_button_lock`.
    - **Touchpad:** `enabled`, `sensitivity`, `accel_profile`, `natural_scroll`, `left_handed`,
      `scroll_method`, `tap`, `tap_and_drag`, `drag_lock`, `tap_button_map`, `click_method`,
      `disable_while_typing`.
    - **Combined device** (for example, keyboard and touchpad): the union of the matching kinds'
      settings.
    - **Unknown or disconnected device** (name not found among connected devices, or empty): all
      `input.device[]` settings from the schema.
    - Any unknown setting from a newer Umbriel is offered for all device kinds.
    - Settings already present on an entry are always shown and editable, never silently dropped.
- Every control has an accessible name, and every user-visible text comes from the language files
  (I18N-001).

## 4. Behavior
- Until the configuration is Managed (CFG-001), all controls are disabled.
- Changes apply when saved; per-device settings are not live-previewed while being edited.
- **Connected devices.** Connected input devices are read from `/sys/class/input` (`input*` entries
  with `name` and `capabilities/*`) on startup and refreshed in the background when switching to the
  Input section or clicking "Refresh". If `/sys/class/input` is missing or unreadable, the picker
  stays usable and shows "No connected input devices found." without blocking the window or showing
  a startup error.
- **Device classification.** Devices are classified from Linux evdev capabilities into keyboard,
  mouse, and/or touchpad. Non-input devices (such as power buttons, lid switches, PC speakers, and
  audio jacks) are excluded, and direct touchscreens or drawing tablets are not classified as
  touchpads. Multiple kernel nodes sharing the exact same device name are merged into one entry
  with combined kinds, sorted case-insensitively by name.
- **Layout and variant.** Umbriel takes each of them from `[input.keyboard]` when the device lacks it,
  which could combine a layout with a variant it does not have. So changing or adding one writes both,
  starting from what the device uses, and "Remove" removes both.
- **Preventing duplicates.** Umbriel rejects duplicate `input.device[].name` entries (case-sensitive
  exact match, including across external includes).
  - "Add connected device…" omits devices whose exact name is already in the list or in an external
    include.
  - "Choose connected device…" on an entry omits devices whose exact name is already used by another
    entry or an external include.
  - "Copy" duplicates an entry's settings without copying its `name` (leaving `name` empty on the
    copy) so copying never creates a duplicate device entry.
  - Typing a name already used by another entry is refused without overwriting the entry, and an
    inline warning explains that the device is already in the list.
  - If an existing configuration loaded from disk already contains duplicate device names, the
    duplicate entries are flagged with the inline warning so the user can fix them before saving.
- **Existing configurations.** Entries for disconnected devices and any existing settings (including
  unknown keys from a newer Umbriel) are kept untouched when viewing, reordering, or editing other
  settings.

## 5. Data and external calls
- Reads `input.device[]` option types, limits, and choices from `umbriel config schema --json`.
- Reads connected input devices and their capabilities from `/sys/class/input`.
- Validated on save through `umbriel config validate` (CFG-001).

## 6. Acceptance criteria
- [ ] Connected devices can be chosen by name.
- [ ] Only settings that fit the kind of device are offered.
- [ ] A device cannot be added twice, which Umbriel rejects.

## 7. Dependencies
CFG-001, I18N-001, UI-001.

## 8. Sources
[Input devices](https://docs.noctalia.dev/umbriel/configuration/#input),
`umbriel config schema --json` and `umbriel config validate` of 1.1.0,
and Linux `/sys/class/input` evdev capabilities.

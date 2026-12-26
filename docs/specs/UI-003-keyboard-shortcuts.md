# UI-003: Keyboard shortcuts

## 1. Purpose
List, add, change and remove keyboard and pointer shortcuts without editing TOML by hand.

## 2. Priority
must, milestone M1.

## 3. Layout and controls
- Shown in the "Keyboard shortcuts" (`keybinds`) section (UI-001).
- Top of the section: a note that shortcut changes apply when saved, an "Add shortcut" button, and a
  "Filter shortcuts" search field.
- Shortcuts stand under the names of the action picker's groups (UI-004), in its order. Those whose
  action the app cannot read come last, under "Other".
- Each shortcut is one line with its keys, the name of its action with the arguments, and a compact
  summary of non-default options. A shortcut without an action on press shows the one on release. A
  conflict warning stands below the line.
- Clicking the line opens the editor of that shortcut below it, and clicking it again closes it. No
  editor is open at first, and at most one is open at a time. An unfinished edit is used first. An
  open shortcut stays in its group until it is closed, even when its action changes. "Remove" and
  "Discard" close the editor, and so does loading other shortcuts, such as from a backup. A shortcut
  that gets the same keys afterwards starts closed, in the group of its own action.
- The filter finds keys, the visible names of actions, arguments and groups, the summary of
  non-default options, and the text in the configuration.
- The editor has:
  - Its chord in a text field, so it can always be typed directly.
  - A "Record" button that captures keys, mouse buttons (`MouseLeft`, `MouseRight`, `MouseMiddle`,
    `MouseBack`, `MouseForward`) and scroll wheel directions (`WheelUp`, `WheelDown`, `WheelLeft`,
    `WheelRight`). Because the compositor may hold the main key and egui does not report `Super` on
    Linux, the recorder offers modifier checkboxes (`Mod`, `Super`, `Ctrl`, `Alt`, `Shift`) alongside
    live key, button and wheel capture, plus "Cancel".
  - A conflict warning whenever the chord matches another shortcut.
  - The action picker (UI-004) for what happens on press.
  - A "More options" toggle with:
    - "In set" (submap prefix `submap[<name>],` on the chord): menu of known submaps, "None", and
      "Custom…".
    - "On release" (`release`): optional action picker (UI-004), with "Set" and "Reset".
    - "Repeat while held" (`repeat`): checkbox, default from the schema.
    - "Allow while locked" (`allow_when_locked`): checkbox, default from the schema.
    - "Allow while inhibited" (`allow_when_inhibited`): checkbox, default from the schema.
    - "Cooldown" (`cooldown_ms`): slider and number box in milliseconds, limits and default from the
      schema.
    - "Switch to set" (`submap`): menu of known submaps, "None", "Back to the previous set" (`reset`),
      and "Custom…".
  - A "Remove" button.
- Every control has an accessible name, and every user-visible text comes from the language files
  (I18N-001).

## 4. Behavior
- Until the configuration is Managed (CFG-001), all controls are disabled.
- Changes apply when saved; shortcuts are not live-previewed while being edited.
- **Recording.** Pressing a key records it with held modifiers plus any modifier checked in the
  recorder. Pressing bare `Escape` (with no modifiers) cancels recording; `Escape` with modifiers is
  recorded. Clicking a mouse button or scrolling inside the capture area records that mouse button or
  wheel direction with the active modifiers.
- **Typing.** Any chord (including bare modifiers such as `Mod` or media keys such as
  `XF86AudioRaiseVolume`) can be typed in the chord field.
- **Conflicts.** Two shortcuts conflict when they are in the same submap (case-sensitive) and have
  the same canonical modifiers (`Mod` resolved through `general.mod_key`, defaulting to `Super`;
  `Ctrl` = `Control`, `Super` = `Logo` = `Win`, order-independent) and case-insensitive key,
  mouse button or wheel name (including XKB keysym aliases such as `Prior` = `Page_Up` and shifted
  symbols such as `Shift+Exclam` matching `Shift+1`). Shortcuts from external included files are
  included in conflict checks.
  - Existing conflicts in the configuration are pointed out on both rows before saving.
  - Typing or recording a chord that conflicts with another shortcut points out the conflict without
    overwriting the other shortcut.
- **Adding.** "Add shortcut" opens a new-shortcut form with chord input, recorder, submap, and action
  picker. A new shortcut cannot be added while its chord is empty or conflicts with an existing
  shortcut. Unfinished new-shortcut forms are discarded on "Cancel", "Discard", switching sections,
  or closing.
- **Serialization.** A shortcut with only a press action and default options is written as a plain
  string; otherwise as a table containing only set or non-default fields, preserving any unknown
  fields from newer Umbriel versions. At least one of `action` or `release` is kept when editing.
- **Empty list.** Removing the last shortcut keeps an empty `[keybinds]` table in the configuration
  so `sections/keybinds.toml` retains `[keybinds]` and Umbriel does not restore its built-in
  shortcuts.

## 5. Data and external calls
Reads option types, limits and defaults for `keybinds.<name>.*` from `umbriel config schema --json`.
Validated on save through `umbriel config validate` (CFG-001).

## 6. Acceptance criteria
- [ ] Pressing keys records a shortcut. It can also be typed.
- [ ] A shortcut that is already used is pointed out before saving.
- [ ] Repeat, use while locked, cooldown, on release and submaps can be set.
- [ ] Mouse buttons and the wheel can be used.
- [ ] Removing the last shortcut does not bring Umbriel's built-in ones back.
- [ ] The list shows one line per shortcut, in groups, and at most one editor.
- [ ] The filter finds the words on screen.

## 7. Dependencies
CFG-001, I18N-001, UI-001, UI-004.

## 8. Sources
[Keybinds](https://docs.noctalia.dev/umbriel/keybinds/),
`/usr/share/umbriel/config.toml` and `umbriel config validate` of 1.1.0.

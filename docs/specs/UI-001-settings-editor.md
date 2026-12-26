# UI-001: Generic settings editor

## 1. Purpose
Edit every setting that has one fixed location, using controls built from the schema.

## 2. Priority
must, first milestone.

## 3. Layout and controls
- Top bar: "Search all settings", "Save", "Discard", and "Unsaved changes" when there are any.
- Left: one entry per page, with an icon, its plain name, and a short description in small type below
  it. "Windows" (`appearance`) is open at start. A page shows one section, or a few. See "Joined
  sections" below.
- Section icons come from Phosphor and are chosen in `crates/app/src/sidebar.rs`. A section from a
  newer Umbriel gets a neutral icon.
- Right: one row per setting. Name in bold, short description below it. The control sits beside them,
  with "Reset" when the app sets a value.
- The config path is shown only on request, on every page: next to the name of a setting while the
  pointer or the keyboard focus is on it. So Tab also stops at names. Screen readers get the path as the
  description of the name. Settings of list entries show the path from the schema, such as
  `window_rule[].blur`. The editors of shortcuts and environment variables name no settings.
- Names, descriptions and order come from `crates/app/locales/en-US/settings.ftl` (I18N-001). The config path is never the main
  way to identify a setting, in rows or messages.
- A setting without text there, from a newer Umbriel, gets a name made from its path and comes last.
  Its path is always shown below, also in "Add setting…" of lists, because such names can be alike.
- "Mouse and keyboard" (`input`) has two groups that open and close, each below a heading with a name and
  a description: "General settings", then "Settings per device" (UI-007). Everything but `input.device`
  is in the general group, also settings of a newer Umbriel.
- "Animations" (`animation`) shows `enabled`, `duration_ms` and `curve` at the top, and below them three
  groups with headings: "Windows", "Desktop" and "Curves and springs" (UI-014). See "Animations" below.
- "Windows" (`appearance`), "Colors" (`colors`) and "Arrangement" (`layout`) show the settings directly in
  their section at the top, and below them one group per table. See "Groups by table" below.
- "Monitors" (`output`) has groups for the settings of the chosen monitor (UI-002).
- "Screen corners" (`hot_corners`) has one row per corner. See "Screen corners" below.
- Other pages have no groups that open and close.
- Menu choices are shown as words: `on_overflow` is "On overflow".
- Search matches names, descriptions and paths.
- Each kind of value has its own control:

| Value | Control |
| --- | --- |
| On or off | Checkbox |
| Number with limits | Slider and a box for an exact number. Wide ranges use a logarithmic slider |
| Number where -1 means automatic | "Automatic" checkbox; the slider appears when it is off |
| Number with very wide limits on both sides of 0 | Number box |
| Color | Button in that color, which opens the color picker, and a hex field |
| One of a fixed set | Menu |
| Several of a fixed set | Checkboxes, with "Move up" when the order matters |
| Curve | Graph preview with a menu of built-in curves, custom curves and custom springs, which can also create one (UI-014) |
| Pointer acceleration | Menu of "Steady", "Speeds up" and "Custom…", which opens a graph (below) |
| Effect, monitor, resolution, color profile | Menu of what exists, and "Custom…" for typing |
| Font | Menu of the installed fonts and "Custom…", with a box for the size |
| Keyboard layout | One menu of layout names per row, with "Add", "Move up" and "Remove", and "Custom…" for typing |
| Keyboard layout variant | One menu per chosen layout, offering only the variants of that layout, and "Custom…" |
| Pointer theme | Menu of "System default" and the installed themes, and "Custom…" |
| Graphics cards to ignore | One menu of the cards found per row, with "Add" and "Remove", and "Custom…" for typing |
| List of texts or numbers | One row each, with "Add" and "Remove" |
| One text or list of texts | Text field, with "Add" to add more values and "Remove" when more than one is set |
| Number or text | Text field (saved as a number when it is a whole number, otherwise as text) |
| List of entries with settings | Shared list editor (below) |
| Action of a screen corner | Action picker (UI-004) |
| Keyboard shortcuts | Shortcuts editor (UI-003) |
| App shortcuts | App shortcuts editor (UI-010) |
| Environment variables | Environment variables editor (UI-011) |
| Effects and effect groups | Effects editor (UI-013) |
| Custom curves and springs | Curves and springs editors (UI-014) |
| Monitor position | Draggable rectangles (UI-002) |
| Other text | Text field |

### Pointer acceleration
Every setting with `format = "accel_profile"` (mouse, touchpad and per device) has the same editor. A
custom value is `custom <step> <points...>`: point number *i*, counted from 0, is the speed of the
pointer while the hand moves at *i* × step. libinput joins the points by straight lines and continues
the last one. Speeds are in units of the device per millisecond, without correction for its resolution.
- The graph shows pointer speed against hand speed, and a dashed line where both are the same.
- Points are dragged up and down only, never below zero. The scale stays fixed during a drag;
  dragging again or typing reaches further. The graph is for the pointer only.
- Number boxes for the step and each point do the same with the keyboard.
- "Add point" continues the last line, which leaves the movement as it was. "Remove last point" takes
  away the end, because removing another point would shift all those after it.
- The editor keeps to what libinput accepts: 2 to 64 points, and numbers up to 10000. The step is at
  least 0.001. Umbriel accepts more, but then the curve has no effect. Such numbers stay until edited.
- "Custom…" opens the editor with a steady curve and changes nothing yet. An edit or "Use this curve"
  puts it in use. A custom value in the configuration always shows its editor.
- A value the editor cannot read is kept, is shown in the menu, and "Custom…" opens it as text.
- Unfinished edits follow the rules of UI-014.

### Joined sections
| Page | Sections, in this order |
| --- | --- |
| Workspaces | `workspaces`, then "Named workspaces" (`workspace`, UI-008) |
| General | `general`, then "Laptop lid" (`events`) and "Screen sharing" (`screencast`) |

- The page has the name of its first section, whose settings come first and have no heading. Each other
  section follows below a heading with its name and description, which is always open.
- Settings of a newer Umbriel are shown with their section.
- Any other section has its own entry, also one from a newer Umbriel. So does a joined section when the
  installed Umbriel lacks the section it would join.
- Joining changes only what is shown. Each section is still saved in its own file (CFG-001).
- A search shows what it finds without these headings.

### Groups by table
| Page | Groups, by their table in the section |
| --- | --- |
| Windows | "Blur" (`blur`), "Shadows" (`shadow`), "Tab bar" (`tab_bar`), "Title bar" (`title_bar`) |
| Colors | "Borders" (`border`), "Tab bar" (`tab_bar`), "Title bar" (`title_bar`), "Overview" (`overview`) |
| Arrangement | "Scrolling" (`scrolling`), "Splits" (`dwindle`), "Main window" (`master`), "Stacking" (`stacking`), "Tabs" (`tabs`), "Reserved space" (`struts`) |

- A group holds everything in its table, also settings of a newer Umbriel. Those outside these tables are
  shown at the top, with the general settings.
- No group is ever hidden, because a monitor or workspace can use another arrangement.

### Animations
| Group | Animations, by their key in `animation` |
| --- | --- |
| Windows | `windows_in`, `windows_out`, `windows_move`, `windows_resize`, `windows_minimize`, `windows_opacity`, `windows_drag`, `border`, `dim_unfocused`, `dialogs` |
| Desktop | `workspaces`, `overview`, `scratchpad`, `layers` |

- Each animation has one row: the name, description and checkbox of its on/off setting, with "Reset",
  a summary, and "Edit" / "Hide", which shows or hides all its other settings below the row. The on/off
  setting is `enabled`, or `physics` for `windows_drag`.
- The summary has the duration and curve that apply: those of the animation, or else the general ones if
  they are set, or else Umbriel's own. Springs set their own duration, so none is shown for them. The
  schema does not name the default curves, so these are called "Umbriel’s own curve". `windows_drag` has
  neither, and shows its first two numbers.
- A setting of a newer Umbriel is shown with its animation. If the app does not know the animation, the
  setting is shown above the groups. An on/off setting of an unknown type is shown with the others.

### Screen corners
- Each of the four corners has one row: its name and description, which are those of `enabled`, the
  checkbox, and the action and the delay with short names. Each of the three has its own "Reset" or
  "Set by another file".
- The action and the delay are side by side where there is room, and otherwise below each other. In a
  narrow window they are all below the name of the corner.
- Screen readers get the full names, such as "Top left corner delay". Every other button and field of
  these settings says the setting too, as in "Top left corner action: Reset", also in a search.
- A setting of a newer Umbriel is shown below the row of its corner. One of no known corner comes last.
- A search shows what it finds as plain settings.

### Shared editor for lists of entries
Window rules, panel rules, input devices, named workspaces, scratchpads and sandboxed app rules
(`array_of_tables` collections) share one list and entry editor:
- **List view:** shows an "Add entry" button and one row per entry. When there are none, it shows
  "No entries yet."
- **Readable summary:** each row shows a one-line summary built from the entry's subject (its `name`
  or `match` criteria, with outer `^…$` regex anchors stripped for display) and its configured
  settings (for example, `Firefox: Default floating`, or `Empty entry` when nothing is set yet).
  Extra settings beyond the first three are summarized as a count.
- **Rows:** each entry is one line, with its subject on the left and its settings beside it, in the
  same column for all entries. Without a subject, the settings stand on the left. Clicking the line
  opens the entry below it, and clicking it again closes it. An unfinished edit is used first.
  Warnings stand below the line, also while the entry is closed.
- **Entry actions:** an open entry starts with "Move up" and "Move down" to reorder it, "Copy" to
  duplicate it right after itself, and "Remove" to delete it. A moved entry stays open. A copy opens in
  place of its original. The line and every button have an accessible name that includes the entry's
  summary, and the line says whether it is open.
- **Entry view:** an expanded entry shows only the settings currently set on it, each using the
  standard control for its schema type and a "Remove" button to unset it. Unknown keys from a newer
  Umbriel are preserved.
- **Adding settings:** a searchable "Add setting…" menu offers the remaining settings from the
  schema for that collection (`<collection>[].*`), excluding those already present on the entry.
- **Saving:** changes to list entries apply when the user saves (no live preview). Removing all
  entries removes the collection key from the owned configuration. Unfinished edits inside an entry
  are committed on section switch or window close.

### Other versions of Umbriel
The versions the app was tested with are listed in `crates/core/src/schema.rs`. A version is added
once the whole merge gate passed with it installed.
- The menu ends with "Tested with Umbriel …". When the installed version is not one of them, it adds
  which one that is, and that some settings may lack a description or cannot be changed.
- A setting whose type the app does not know is shown with "This app cannot change this setting yet"
  instead of a control. Its value is kept. In entries, monitors and effects it is shown the same way,
  but "Add setting…" does not offer it.
- Limits, choices, formats and defaults written in an unknown form are left out. They never hide the
  setting itself, or other settings.
- A value outside the limits, such as narrower ones of a newer version, stays until the user changes it.
  Moving the focus through its number box is not a change, and does not round the value either.
- Shortcuts, effect groups and springs have editors with fixed fields. New settings inside them are
  kept, but not shown.

## 4. Behavior
- Until the configuration is Managed (CFG-001), controls are disabled and a banner offers setup.
- A setting without a value or default shows "Not set" and a "Set" button.
- A value from an external file is marked "Set by another file".
- **Preview.** A finished change is applied with `umbriel config set`. Dragging and typing apply at the
  end. If Umbriel refuses it, the change is undone and the reason shown.
- Choosing another section or monitor finishes an edit that is still open. So do Save, which then saves
  it too, and Discard, which then drops it.
- **Groups.** A click on the heading, or Enter or Space while it has the focus, opens or closes a group.
  Screen readers are told whether it is open. Closing one first finishes an edit that is still open.
  The same holds for the rows of animations. Later choices are kept until the app closes. A search shows
  what it finds in all of them as plain settings, without headings and rows of animations.
  - "Mouse and keyboard": at first the general settings are open and those per device closed
    `UNSPECIFIED (OQ-011)`.
  - "Animations": at first "Windows" is open, the other groups and every animation are closed
    `UNSPECIFIED (OQ-012)`.
  - "Windows" and "Colors": at first all groups are closed `UNSPECIFIED (OQ-013)`.
  - "Monitors": at first all groups are closed (UI-002).
  - "Arrangement": the first time the page is shown, the group of the `layout.mode` in use is open and the
    others are closed. Choosing another mode later opens and closes nothing.
- A dragged or typed value is saved with at most three decimals.
- "Set" starts from the value in use where it is known, and always from one Umbriel accepts.
- Preview is off for monitors (UI-002), when the user turned it off (UI-016), and when `--config-dir` is given.
- **Save** writes the files, then ends previews, which would otherwise hide later file changes.
- **Restart.** Umbriel reads some settings only when it starts. Their descriptions say so. After Save,
  the message names every setting that waits for a restart: those whose value in use differs from the
  one when the app opened, so they are named again on later saves until they are put back. Writing the
  default is no difference. Setup, restoring a backup and undoing monitor changes do the same. The
  question on closing names those that will wait, because "Save and close" leaves no window to say it.
  Changes made before the app opened, and restarts while it is open, are not noticed.
- **Discard** and closing the app end previews. Active previews are recorded in the state folder, so
  on start the app ends any left by a crash without touching other overrides.
- **Closing** with unsaved changes asks: "Save and close", "Discard and close" or "Stay". Escape or a
  click outside the question means "Stay". An edit still being typed or dragged is finished first and
  counts as a change. If the save fails, or Umbriel refuses that last edit, the window stays open and
  shows the reason. Closing without changes does not ask.
- **Installed things.** Fonts, keyboard layouts, pointer themes and graphics cards are read at start and again when a
  section that uses them is opened. What cannot be found is not offered, but can still be typed.
  Menus of these with more than 12 entries have a field to narrow them down.
- **The color picker** has an area for saturation and brightness, and a slider with a number box each
  for hue, saturation, brightness and opacity. The area is for the pointer only; the sliders do the
  same with the keyboard. Escape or a click outside closes it. A change applies when the pointer is let
  go. One made with the keyboard applies when the picker closes or the focus leaves it. Colors are saved as `#RRGGBBAA`. Opening the
  picker changes nothing, and a gray or see-through color keeps its hue while the app is open.
- **Fonts** are saved as Pango font descriptions. Another font keeps the style and size, and another
  size keeps the rest.
- **Keyboard layouts and variants** belong together by position, and Umbriel refuses a variant its
  layout lacks, or more variants than layouts. So a variant moves and goes with its layout, a replaced
  layout starts without one, and both settings are previewed in one step. Choosing the same layout
  again is not a replacement. Resetting the layouts also resets the variants. Resetting the variants
  saves them as empty when an external file has variants for other layouts than the chosen ones. No
  more than four layouts can be added, because XKB drops the others. Of several typed at once, those
  beyond the fourth are left out.
- **Graphics cards** are shown by maker and product, with the address, which tells equal cards apart.
  - By path, the link in `/dev/dri/by-path` is saved where there is one, because `/dev/dri/card1` can
    be another card after a restart. Cards without a display driver have no path and are only offered
    by address.
  - A card that a list already names, by any of its paths, is not offered in the other rows of that
    list. A row with a path that may change offers its own card, to replace it with the lasting one.
  - Values that match no card are kept and shown as they are. A value the list already has is not
    added twice.
  - When both lists together ignore every card with video outputs, a warning says that Umbriel will
    not start. Cards count as ignored by the rules of Umbriel: any path of a card, or its address.
- "Reset" removes the value, so the default applies. The default is previewed where it is known;
  otherwise the setting's preview ends.

## 5. Data and external calls
- `umbriel config set` and `umbriel config unset`.
- Fonts: `fc-list`, which reads the same fontconfig as Umbriel.
- Keyboard layouts and variants: `rules/evdev.lst`, or else `rules/base.lst`, in `XKB_CONFIG_ROOT`,
  `/usr/share/X11/xkb` or `/usr/share/xkeyboard-config-2`.
- Pointer themes: folders with `cursors` in `XCURSOR_PATH`, or else in `icons` of the user's data
  folder, `~/.icons`, `/usr/share/icons` and `/usr/share/pixmaps`.
- Graphics cards: `/sys/bus/pci/devices` (class `0x03…`), `/sys/class/drm` and links in `/dev`. Their
  names: `pci.ids` in `/usr/share/hwdata` or `/usr/share/misc`. Without it, only addresses are shown.

### Settings that need a restart
The schema does not tell. The one list is in `crates/core/src/restart.rs`. A test compares it with
quotes from the documentation of 1.1.0, in `crates/core/tests/data/umbriel-1.1.0-restart.md`.

## 6. Acceptance criteria
- [ ] Setup, reset and save work from the window, and the file reflects them.
- [ ] Cancelling setup changes nothing.
- [ ] Every setting of the supported Umbriel version has a unique name and a description.
- [ ] Every section has its own icon, a name and a description.
- [ ] The window states which versions of Umbriel the app was tested with.
- [ ] With a changed schema, unknown settings are shown and unknown types do not break the window.
- [ ] Every control has an accessible name.
- [ ] Closing with unsaved changes asks whether to save, discard or stay; without changes it does not.
- [ ] A failed save on closing keeps the window open and shows the reason.
- [ ] After Save or Discard, no preview started by the app remains active.
- [ ] In the shared list editor, entries can be added, copied, removed and reordered.
- [ ] An expanded entry shows only the settings it has, and offers the others from the schema.
- [ ] Pointer acceleration is drawn, and edited by dragging or typing, always to a valid value.
- [ ] Fonts, keyboard layouts and pointer themes are chosen from what is installed, or typed.
- [ ] Save includes an edit that is still open, and Discard drops it.
- [ ] The color picker works with the keyboard alone, and all of its controls have accessible names.
- [ ] Graphics cards to ignore are chosen from those found, or typed, and saved by a path that lasts.
- [ ] A warning appears when every card that could show a picture is ignored.
- [ ] Reordering, replacing or removing a keyboard layout never gives its variant to another.
- [ ] Saving a setting that needs a restart names it, and the list of these matches the documentation.
- [ ] The groups of "Mouse and keyboard" open and close with pointer and keyboard, and lose no edit.
- [ ] A search finds settings in closed groups.
- [ ] No row shows the config path of a setting that has a name. Pointer, keyboard and screen readers reach it.
- [ ] Searching for a config path finds its setting.
- [ ] A setting without a name of its own shows its config path.
- [ ] "Animations" has one row per animation, in groups, and no setting is lost.
- [ ] The groups and rows of "Animations" open and close with pointer and keyboard, and lose no edit.
- [ ] "Windows", "Colors" and "Arrangement" show their general settings and groups, and no setting is lost.
- [ ] The groups of these three pages open and close with pointer and keyboard, and lose no edit.
- [ ] "Arrangement" opens the group of the chosen mode at first, and hides none.
- [ ] "Screen corners" has one row per corner, whose three settings are reset and marked on their own.
- [ ] The rows of the corners wrap in a narrow window, and every control in them names its corner.
- [ ] Joined sections have no entry in the menu, and all their settings are on the page they join, below a heading.
- [ ] Settings of joined sections are saved under the same paths as before.
- [ ] Each list entry shows a readable summary of its subject and configured settings.

## 7. Dependencies
CFG-001, I18N-001.

## 8. Sources
[Configuration of 1.1.0](https://github.com/noctalia-dev/umbriel/blob/v1.1.0/docs/user/configuration.md),
[Runtime overrides](https://docs.noctalia.dev/umbriel/configuration/#runtime-overrides),
[keyboard](https://docs.noctalia.dev/umbriel/input/#keyboard),
[title bars](https://docs.noctalia.dev/umbriel/title-bars/),
[custom acceleration](https://wayland.freedesktop.org/libinput/doc/latest/pointer-acceleration.html)
(its limits were found by calling libinput 1.33.1),
[pointer](https://docs.noctalia.dev/umbriel/pointer-and-focus/#cursor), [graphics cards](https://github.com/noctalia-dev/umbriel/blob/v1.1.0/docs/design/drm-device-policy.md),
and `umbriel config validate`
and `umbriel config set` of 1.1.0.

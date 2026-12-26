# UI-004: Action picker

## 1. Purpose
Choose what a shortcut or a screen corner does from a searchable list with plain names, instead of
typing a command.

## 2. Priority
must, milestone M1.

## 3. Layout and controls
- The picker is the control for every setting whose schema format is `action` (UI-001). Today these are
  the four screen corners, each in the row of its corner (UI-001). The shortcuts editor (UI-003) uses
  it too.
- The picker gets narrower where there is less room.
- A menu shows the name of the current action. It opens a list with "Search actions" on top, which has
  the focus, and "Write it as text…" below.
- The list is grouped and ordered like Umbriel's own help. Each entry has a name and a short description.
- Names, descriptions, groups and arguments are in `crates/app/locales/en-US/actions.ftl` (I18N-001).
- Below the menu, each argument has its name and a control:

| Argument | Control |
| --- | --- |
| Command | Text field |
| Monitor, workspace, scratchpad, effect, group of effects, set of shortcuts | Menu of what exists, and "Custom…" for typing. A text field if nothing exists |
| One of a fixed set, place on the screen | Menu |
| Change of size, part of the screen | Slider and box, in percent |
| Brightness, position | Slider and box |
| Distance, position of a tab | Number box |
| Arrangements that take turns | Checkboxes with "Move up" |
| Something that is on or off | Checkbox |
| Window | Text field for its number |

- The sets of shortcuts that exist are those with a shortcut in them, written `submap[name],` before its
  keys. `reset` is not one of them. It is offered once, as "Back to the previous set".
- "Which one" comes first when there are several ways to say what is meant, such as a workspace
  "By name" or "By position".

## 4. Behavior
- Search matches names, descriptions and Umbriel's own names. All words must match.
- "Run a program" is an action of its own. Its command is saved exactly as typed, without spaces around it.
- A new action starts with fitting values where there are any. What only the user can know stays empty.
- Until every needed argument is there and valid, the setting keeps its old action. The picker says
  "Not used yet, because something is missing." and offers "Cancel".
- Unfinished choices are forgotten on "Cancel", "Discard", when another section is chosen, and when the
  app closes. They do not count as unsaved changes. Text that is still being typed does (UI-001).
- An argument that may be left out says what Umbriel then uses, such as "The one in use".
- Once scratchpads are defined, a scratchpad must be chosen, because Umbriel ignores the action otherwise.
- An action or argument the app does not know shows "Written as text" and a field with the unchanged
  text. It is only changed when the user edits it. Empty text is not saved.
- An action is only rewritten when one of its arguments is changed. Then it gets single spaces, and
  quotes where they are needed. Picking the action that is already chosen changes nothing, and picking
  the one in use again drops an unfinished choice.
- An action of a newer Umbriel is in the list with a name made from Umbriel's, and Umbriel's English
  description.
- If the list cannot be read, every action is edited as text.

## 5. Data and external calls
- `umbriel msg --help` lists the actions, their arguments and groups. It needs no running compositor
  and sends nothing.
- The help does not tell the limits of some numbers or the places of `window-move-to`. They come from
  Umbriel's documentation and are in one function, `placeholder` in `crates/core/src/action.rs`.
- Texts are split at spaces, except in quotes or after a backslash. What follows `spawn` is not split.

## 6. Acceptance criteria
- [ ] Every action of the supported Umbriel version has a unique name and a description.
- [ ] Umbriel accepts every action the picker can write, with and without optional arguments.
- [ ] An action with a missing argument is not saved.
- [ ] A program is run with the command exactly as typed.
- [ ] Screen corners use the picker.
- [ ] An unknown action is kept unchanged and can be edited as text.
- [ ] Every control has an accessible name.

## 7. Dependencies
UI-001, I18N-001.

## 8. Sources
[Actions](https://docs.noctalia.dev/umbriel/actions/),
[Keybinds](https://docs.noctalia.dev/umbriel/keybinds/), and `umbriel msg --help` of 1.1.0.

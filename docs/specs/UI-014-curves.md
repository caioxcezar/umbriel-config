# UI-014: Custom curves and springs

## 1. Purpose
Show animation curves as a graph instead of only a name, and let people create, edit, and remove
custom cubic Bézier curves (`animation.beziers`) and custom springs (`animation.springs`) without
editing TOML files by hand.

## 2. Priority
should, third milestone.

## 3. Layout and controls
- **Curve picker (`format = "curve"`):**
  - Every curve setting (`animation.curve`, `animation.windows_in.curve`, and all other
    `format = "curve"` options) shows a compact graph of the currently chosen curve next to the
    curve menu.
  - The graph draws the `[0, 1]` baseline and target lines, the curve path, and start/end points,
    expanding vertically when a curve overshoots below `0` or above `1`.
  - Built-in curves have the shapes of Umbriel 1.1.0. Springs are drawn until they settle, for at
    most ten seconds, as Umbriel plays them.
  - The menu has headed groups: "Built-in curves" (a selection), "Custom curves" and "Custom springs".
    The last two hold all active ones, also unsaved ones and those of other files. A group without
    entries is not shown. A name that a custom curve took is only listed there.
  - A value from the configuration that is in no group, such as another built-in name,
    `x1,y1,x2,y2` or `spring:damping,stiffness`, comes first in the menu, as the current choice. Such
    values cannot be typed. A name in another spelling shows the entry it means, and is kept. If it
    means a built-in curve whose name a custom one took (`ease-out` beside a custom `easeout`), it
    is in no group.
  - "Create curve…" and "Create spring…" end the menu. They open a dialog with a name field, "Add" and
    "Cancel".

- **Custom curves (`animation.beziers`):**
  - Inside the group "Curves and springs" of "Animations" (UI-001), shows the setting name,
    description, config path on request (UI-001), and an
    "Add curve" button. When there are none (owned or external), shows "No custom curves yet."
  - Clicking "Add curve" opens an inline form with a name field, "Add", and "Cancel".
  - Each custom curve row shows a compact graph preview, its name, a coordinate summary
    (`x1, y1, x2, y2`), "Edit" / "Hide", and "Remove".
  - Expanding a custom curve shows:
    - An interactive Bézier graph canvas with two draggable handles (`P1` and `P2`), tangent lines
      from `(0, 0)` and `(1, 1)`, and vertical headroom for overshoot.
    - Four numeric fields (`X1`, `Y1`, `X2`, `Y2`) below the canvas for keyboard and exact input.
  - External custom curves (from external includes) are shown with their graph preview and
    "Set by another file".

- **Custom springs (`animation.springs`):**
  - Inside the group "Curves and springs" of "Animations" (UI-001), shows the setting name,
    description, config path on request (UI-001), and an
    "Add spring" button. When there are none (owned or external), shows "No custom springs yet."
  - Clicking "Add spring" opens an inline form with a name field, "Add", and "Cancel".
  - Each custom spring row shows a compact graph preview, its name, a parameter summary
    (stiffness and damping), "Edit" / "Hide", and "Remove".
  - Expanding a custom spring shows:
    - A live spring response graph showing how the motion settles to `1`, including overshoot when
      damping is below `1`.
    - Two sliders with exact number boxes for Stiffness and Damping, using the limits from the
      schema (`animation.springs.<name>.stiffness` and `animation.springs.<name>.damping`).
  - External custom springs (from external includes) are shown with their graph preview and
    "Set by another file".

- **In-use removal warning:**
  - A modal dialog asking for confirmation before removing a custom curve or spring that is
    currently referenced by one or more curve settings, naming the settings by their plain names,
    with "Remove anyway" and "Cancel".

## 4. Behavior
- **Name validation:** Curve and spring names must be non-empty and must not collide with any
  existing custom curve or custom spring name (owned or external).
- **Matching names:** As in Umbriel, a setting refers to a custom curve or spring whatever the case
  of its ASCII letters: `Silk` means `silk`, but `si-lk` does not. This holds for the graph, the
  in-use check, name collisions and live preview. Built-in names also ignore `-`, `_` and spaces.
- **Creating from a menu:** "Add" creates the curve or spring, chooses it for the setting, and opens
  its editor in "Animations", scrolled into view and with the focus on "Hide". This ends a search and
  opens the group "Curves and springs".
  "Cancel", Escape or a click outside creates nothing, keeps the choice and returns to the menu.
- **Defaults for new entries:** A new custom curve starts at `[0.25, 0.1, 0.25, 1.0]` and expands
  for editing. A new custom spring starts at `stiffness = 300.0`, `damping = 0.8` (clamped to the
  schema limits) and expands for editing.
- **Handle dragging and rounding:** Dragging a Bézier handle clamps `x` to `[0.0, 1.0]` (which
  Umbriel requires) while allowing `y` to overshoot outside `[0.0, 1.0]`. Values are rounded to at
  most three decimals. The scale of the graph stays fixed during a drag and the handle stays inside
  the graph; dragging again or typing reaches further. Dragging marks an unfinished edit and commits
  on release, section switch, or window close.
- **Spring edits** stay unfinished while a slider or number box is in use, and commit as soon as it
  is not, whatever ended the edit: also when the same click moves or hides the editor.
- **Leaving an editor:** "Hide" commits an unfinished edit. Discard and reloading drop it, so it does
  not return when the editor is opened again.
- **Opening an editor** changes nothing, also when a value is outside what the controls offer. The
  number boxes for `y` have no limit, as in Umbriel.
- **In-use check:** Removing a custom curve or spring checks every `format = "curve"` setting in
  the schema (both owned and external). If none reference it, it is removed immediately. If any
  reference it, the warning dialog appears; cancelling or pressing Escape leaves everything
  unchanged, while confirming removes the curve and resets any owned settings that referenced it so
  the configuration stays valid on Save.
- **Saving and live preview:** Changes to `animation.beziers` and `animation.springs` apply on Save
  and participate in "Unsaved changes", Discard, and closing prompts. Selecting a custom curve or
  spring that is not yet saved on disk skips live preview so Umbriel does not refuse and revert the
  choice before Save.
- **Accessibility:** Every graph, draggable handle, slider, number box, text field, and action
  button has an accessible name.

## 5. Data and external calls
Reads `animation.springs.<name>.stiffness` and `animation.springs.<name>.damping` limits from
`umbriel config schema --json`. Saves are validated by `umbriel config validate --json` as in
CFG-001.

## 6. Acceptance criteria
- [ ] The chosen curve is drawn.
- [ ] Custom curves are made by dragging two handles, and springs with two sliders.
- [ ] The curve menu is grouped, and creates curves and springs that the setting then uses.
- [ ] A value written directly in the configuration is kept, drawn and shown as the current choice.
- [ ] A curve that is in use cannot be removed without a warning.

## 7. Dependencies
CFG-001, UI-001, I18N-001.

## 8. Sources
`umbriel config schema --json` and `umbriel config validate --json` in Umbriel 1.1.0. Shapes of the
built-in curves, and how names are matched:
https://github.com/noctalia-dev/umbriel/blob/v1.1.0/src/core/animation.cpp and
https://github.com/noctalia-dev/umbriel/blob/v1.1.0/src/config/fields_animation.cpp

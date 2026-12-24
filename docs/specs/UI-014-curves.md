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
  - The menu lists the built-in curves, all active custom curves and custom springs (including
    unsaved ones), and "Custom…" for typing any other Umbriel curve name or inline syntax
    (`x1,y1,x2,y2` or `spring:damping,stiffness`).

- **Custom curves (`animation.beziers`):**
  - Inside the "Animations" section, shows the setting name, description, config path, and an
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
  - Inside the "Animations" section, shows the setting name, description, config path, and an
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
    with "Remove" and "Cancel".

## 4. Behavior
- **Name validation:** Curve and spring names must be non-empty and must not collide with any
  existing custom curve or custom spring name (owned or external).
- **Defaults for new entries:** A new custom curve starts at `[0.25, 0.1, 0.25, 1.0]` and expands
  for editing. A new custom spring starts at `stiffness = 300.0`, `damping = 0.8` (clamped to the
  schema limits) and expands for editing.
- **Handle dragging and rounding:** Dragging a Bézier handle clamps `x` to `[0.0, 1.0]` (which
  Umbriel requires) while allowing `y` to overshoot outside `[0.0, 1.0]`. Values are rounded to at
  most three decimals. Dragging marks an unfinished edit and commits on release, section switch, or
  window close.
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
- [ ] A curve that is in use cannot be removed without a warning.

## 7. Dependencies
CFG-001, UI-001, I18N-001.

## 8. Sources
`umbriel config schema --json` and `umbriel config validate --json` in Umbriel 1.1.0.

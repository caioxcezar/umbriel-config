# UI-013: Effects and effect groups

## 1. Purpose
Let people turn on Umbriel's bundled visual effects, adjust their settings, manage custom presets,
and build groups of effects (`effects.pool`) without editing TOML files by hand.

## 2. Priority
should, third milestone.

## 3. Layout and controls
Inside the "Effects" section, after the top-level effect settings (`effects.border`,
`effects.window`, `effects.screen`, `effects.screen_cast`, `effects.cursor`, etc.):

- **Available effects (`effects.preset`):**
  - Lists every bundled effect discovered from `/usr/share/umbriel/effects/*/*/effect.toml`, grouped
    or labeled by its kind (Animation, Border, Window, Backdrop, Screen, Pointer).
  - Each bundled effect row shows its name, kind, whether it is active (and whether its settings
    were customized), a checkbox or toggle to turn it on or off, and an "Edit" / "Hide" button when
    active to adjust its settings.
  - Expanding an active effect shows its schema-defined settings (`effects.preset.<name>.*`, such as
    `shader`, `speed`, `padding`, `radius`, `palette`, `animated`, `overlay`, `light.intensity`,
    `light.spread`, `light.threshold`), using the standard control for each type, plus "Add
    setting…" for optional settings not currently set that Umbriel accepts for that effect's kind,
    and "Remove" to unset an optional setting.
  - A customized bundled effect also offers "Reset to defaults" to discard its overrides and return
    to including the bundled `effect.toml`.
  - Custom presets defined by the user (`[effects.preset.<name>]` not matching a bundled effect) are
    listed alongside an "Add custom effect" form (name, kind, shader path) with "Edit" / "Hide" and
    "Remove". External presets (from external includes, including bundled names provided by an
    optional include or another external file) are shown as "Set by another file".

- **Effect groups (`effects.pool`):**
  - Shows an "Add group" button and one row per group, or "No effect groups yet." when empty.
  - The "Add group" form takes a group name and kind (`border`, `window`, `screen`, `cursor`).
  - Each group row shows its name, kind, member summary, "Edit" / "Hide" and "Remove".
  - Expanding a group shows:
    - Kind (`border`, `window`, `screen`, `cursor`)
    - Selection mode (`unused_first`, `round_robin`, `random`)
    - Members (`choose`): list of preset names with "Remove" on each, and an "Add effect…" menu
      offering presets of the matching kind (both active and bundled, excluding presets already in
      the group and excluding other pools).
    - A warning when a group has no members, because Umbriel warns that an empty pool is inert.

- **Effect menus across the app:**
  - Every `format = "effect"` menu (in Effects, Animations, Monitors, Window rules, and the Action
    picker) offers matching bundled effects in addition to active presets and pools.

## 4. Behavior
- **Including bundled effects:** Turning on a bundled effect—or choosing it from any effect menu in
  the app or adding it to an effect group—adds its `effect.toml` path to the bundled effect includes
  in `sections/effects.toml` (CFG-001), unless that effect is already provided by an external
  include (such as `[include.optional]` or another external file defining `[effects.preset.<name>]`).
- **Changing a bundled effect's settings:** Umbriel 1.1.0 rejects defining the same preset in two
  files. When the user edits any setting of an included bundled effect, the app copies its bundled
  defaults (with an absolute `shader` path) into `[effects.preset.<name>]` in `sections/effects.toml`,
  applies the edit, and removes its `effect.toml` from `[include]` (and from `sections/external.toml`
  if it had been included externally). Resetting a bundled effect to defaults removes
  `[effects.preset.<name>]` and restores the `effect.toml` include.
- **Per-kind settings:** "Add setting…" only offers optional settings accepted by the installed
  Umbriel for the effect's kind. Changing a custom effect's kind removes any optional settings that
  the new kind does not accept.
- **Turning off a bundled effect:** Removes its `effect.toml` include and any `[effects.preset.<name>]`
  override from owned configuration.
- **Name validation:** Preset and group names must be non-empty and must not collide with any
  existing preset or group name (Umbriel ignores a pool that shares a name with a preset).
- **Saving and live preview:** Changes to effect includes, presets, and groups apply on Save and
  participate in "Unsaved changes", Discard, and closing prompts. Picking an effect that is not yet
  saved on disk skips live preview so Umbriel does not refuse and revert the selection before Save.
- **Missing bundled directory:** If `/usr/share/umbriel/effects` is absent or empty, no bundled
  effects are listed; custom presets, external presets, and effect groups still work normally.
- **Accessibility:** Every toggle, menu, text field, and action button has an accessible name.

## 5. Data and external calls
Reads `/usr/share/umbriel/effects/*/*/effect.toml` directly (no external command). Because
`umbriel config schema --json` does not state which preset settings apply to each effect kind, the
app runs `umbriel config validate --json` once at startup against a temporary configuration covering
every schema kind to learn which keys each kind refuses. Saves are validated by
`umbriel config validate --json` as in CFG-001.

## 6. Acceptance criteria
- [ ] Effects that come with Umbriel are offered without editing files.
- [ ] Choosing one includes it, and its own settings can be changed.
- [ ] Groups of effects can be made.
- [ ] CFG-001 says how the includes are stored.

## 7. Dependencies
CFG-001, UI-001, I18N-001.

## 8. Sources
`umbriel config schema --json`, `/usr/share/umbriel/effects/*/*/effect.toml`, and `umbriel config
validate --json` in Umbriel 1.1.0.

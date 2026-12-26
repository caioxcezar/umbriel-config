# UI-005: Window rules

## 1. Purpose
Configure per-window behavior and appearance rules without writing regular expressions or TOML by
hand, while keeping full support for existing patterns and rule ordering.

## 2. Priority
must, milestone M2.

## 3. Layout and controls
- Shown in the "Window rules" (`window_rule`) section, built on the shared list editor (UI-001).
- Top of the section:
  - A note explaining that rules are checked from top to bottom so later rules win, and that changes
    apply when saved.
  - "Add from open window…" menu next to "Add entry". Opening it shows a "Refresh" button and the
    distinct open apps reported by Umbriel (with their window title when available), or "No open
    windows found." when none are available.
- Each rule row shows:
  - Its 1-based position (`#1`, `#2`, …) so the evaluation order is visible at a glance.
  - The readable summary (UI-001).
- Inside an expanded rule:
  - "Move up", "Move down", "Copy" and "Remove" come first (UI-001).
  - Every `window_rule[]` setting present on the rule is shown with its plain name, one-sentence
    description, relative config key, standard schema-driven control (UI-001), and "Remove" button.
  - The "App" (`match.app_id`) setting shows its standard text / list-of-texts control alongside a
    "Choose from open windows…" menu so the user can pick an open app or edit the pattern as text.
  - Monitor (`default_output`) and effect (`window_effect`, `border_effect`, `backdrop_effect`)
    settings offer menus of existing monitors or effects plus "Custom…".
  - The searchable "Add setting…" menu offers all remaining `window_rule[]` settings from the
    schema.
- Every control has an accessible name, and every user-visible text comes from the language files
  (I18N-001).

## 4. Behavior
- Until the configuration is Managed (CFG-001), all controls are disabled.
- Changes apply when saved; window rules are not live-previewed while being edited.
- **Open windows.** Open windows are read from `umbriel windows --json` on startup and refreshed in
  the background when switching to the Window rules section or clicking "Refresh". If no compositor
  is running or the command fails, the picker stays usable and shows "No open windows found."
  without blocking the window or showing a startup error.
- **Choosing an open app.**
  - Distinct apps are deduplicated by `app_id` (ignoring windows with an empty `app_id`), keeping
    the first non-empty window title for context.
  - Selecting an app writes an exact-match regular expression (`^…$`) with regex metacharacters
    escaped (for example, `app.zen_browser.zen` becomes `^app\.zen_browser\.zen$`).
  - "Add from open window…" appends a new rule with `match.app_id` set to that exact pattern and
    expands it for editing.
  - "Choose from open windows…" on an existing rule's `match.app_id` sets the exact pattern when
    empty or a single string, or appends it without duplicates when `match.app_id` is already a
    list of patterns.
- **Existing patterns.** Any existing `match.app_id` (and other regex match fields such as
  `match.title`, `match.output`, `match.xdg_tag`), whether a single pattern or a list of patterns,
  is kept untouched when opening, viewing, reordering, copying, or editing other settings, and can
  be edited directly as text. In the one-line summary, outer `^…$` anchors and exact-match escapes
  are cleaned for display without altering the stored value.
- **Order.** Moving a rule up or down immediately updates its position in `window_rule` and its
  visible `#N` number.

## 5. Data and external calls
- Reads `window_rule[]` option types, limits, and choices from `umbriel config schema --json`.
- Reads currently open windows from `umbriel windows --json`.
- Validated on save through `umbriel config validate` (CFG-001).

## 6. Acceptance criteria
- [ ] An app can be chosen from the open windows, without writing a pattern.
- [ ] Existing patterns are kept and can be edited as text.
- [ ] The order of rules is visible and can be changed, because later rules win.
- [ ] Every setting of a window rule has a plain name and description.

## 7. Dependencies
CFG-001, I18N-001, UI-001.

## 8. Sources
[Window rules](https://docs.noctalia.dev/umbriel/configuration/#window-rules),
`umbriel config schema --json` and `umbriel windows --json` of 1.1.0.

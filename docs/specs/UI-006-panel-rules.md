# UI-006: Panel rules

## 1. Purpose
Configure per-panel appearance and capture rules for bars, docks, wallpapers, and notifications
without writing regular expressions or TOML by hand, while keeping full support for existing
patterns and rule ordering.

## 2. Priority
should, milestone M2.

## 3. Layout and controls
- Shown in the "Panel rules" (`layer_rule`) section, built on the shared list editor (UI-001).
- Top of the section:
  - A note explaining that rules are checked from top to bottom so later rules win, and that changes
    apply when saved.
  - "Add from open panel…" menu next to "Add entry". Opening it shows a "Refresh" button and the
    distinct open panels reported by Umbriel (with their stacking layer when available, such as
    `noctalia-bar-default — Top`), or "No open panels found." when none are available.
- Each rule row shows:
  - Its 1-based position (`#1`, `#2`, …) so the evaluation order is visible at a glance.
  - The readable summary (UI-001).
- Inside an expanded rule:
  - "Move up", "Move down", "Copy" and "Remove" come first (UI-001).
  - Every `layer_rule[]` setting present on the rule is shown with its plain name, one-sentence
    description, relative config key, standard schema-driven control (UI-001), and "Remove" button.
  - The "Panel" (`match.namespace`) setting shows its standard text / list-of-texts control
    alongside a "Choose from open panels…" menu so the user can pick an open panel or edit the
    pattern as text.
  - The searchable "Add setting…" menu offers all remaining `layer_rule[]` settings from the schema.
- Every control has an accessible name, and every user-visible text comes from the language files
  (I18N-001).

## 4. Behavior
- Until the configuration is Managed (CFG-001), all controls are disabled.
- Changes apply when saved; panel rules are not live-previewed while being edited.
- **Open panels.** Open panels are read from `umbriel layers --json` on startup and refreshed in the
  background when switching to the Panel rules section or clicking "Refresh". If no compositor is
  running or the command fails, the picker stays usable and shows "No open panels found." without
  blocking the window or showing a startup error.
- **Choosing an open panel.**
  - Distinct panels are deduplicated by `namespace` (ignoring surfaces with an empty `namespace`),
    keeping the first non-empty stacking `layer` for context, and sorted case-insensitively by
    `namespace`.
  - Selecting a panel writes an exact-match regular expression (`^…$`) with regex metacharacters
    escaped (for example, `org.kde.plasma:panel` or `waybar.top` becomes `^waybar\.top$`).
  - "Add from open panel…" appends a new rule with `match.namespace` set to that exact pattern and
    expands it for editing.
  - "Choose from open panels…" on an existing rule's `match.namespace` sets the exact pattern when
    empty or a single string, or appends it without duplicates when `match.namespace` is already a
    list of patterns.
- **Existing patterns.** Any existing `match.namespace`, whether a single pattern or a list of
  patterns, is kept untouched when opening, viewing, reordering, copying, or editing other settings,
  and can be edited directly as text. In the one-line summary, outer `^…$` anchors and exact-match
  escapes are cleaned for display without altering the stored value.
- **Order.** Moving a rule up or down immediately updates its position in `layer_rule` and its
  visible `#N` number.

## 5. Data and external calls
- Reads `layer_rule[]` option types, limits, and choices from `umbriel config schema --json`.
- Reads currently open layer-shell surfaces from `umbriel layers --json`.
- Validated on save through `umbriel config validate` (CFG-001).

## 6. Acceptance criteria
- [ ] A panel can be chosen from the ones that are open.
- [ ] Every setting of a panel rule has a plain name and description.

## 7. Dependencies
CFG-001, I18N-001, UI-001.

## 8. Sources
[Layer rules](https://docs.noctalia.dev/umbriel/configuration/#layer-rules),
`umbriel config schema --json` and `umbriel layers --json` of 1.1.0.

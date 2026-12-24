# UI-010: App shortcuts

## 1. Purpose
Inspect global shortcuts registered by applications and override or disable their key chords without
editing TOML by hand.

## 2. Priority
should, milestone M2.

## 3. Layout and controls
- Shown in the "App shortcuts" (`global_shortcuts`) section (UI-001).
- Top of the section:
  - A note that app shortcut changes apply when saved and that new shortcut IDs still require
    physical approval in Umbriel.
  - A "Refresh" button to re-query Umbriel for registered apps and shortcuts.
  - An "Add override" button to add a configured override by application ID and shortcut ID (for
    apps that have not registered shortcuts yet or when editing offline).
  - A "Filter apps and shortcuts" search field.
- Apps are grouped in one card/section per application ID:
  - Heading with the application ID and its source status ("Running" when `live` is true,
    "Remembered" when reported by Umbriel without a live session, or "From configuration" when
    present only in the configuration file).
  - If Umbriel reports an app with no registered shortcuts and no configured overrides exist for it,
    a note says "No shortcuts registered for this app yet."
  - Each shortcut is one row with:
    - Its description in bold when Umbriel provides one (with the shortcut ID in small weak
      monospace below it), or the shortcut ID in bold when no description is known.
    - Status details when reported by Umbriel (unassigned, pending review or conflict status).
      A conflict of `none` shows nothing.
    - One row stands for every session and remembered approval that reports the same shortcut ID,
      because an override applies to all of them. The row shows the distinct statuses of all of
      them, and says so when the keys are held by another session of the same app.
    - An "Enabled" checkbox (checked unless overridden to `""`), with an accessible name naming the
      shortcut. Unchecking it turns the shortcut off by storing `""`.
    - A monospace chord text field (disabled while turned off) for typing a keyboard chord directly.
      Without an override it shows the chord Umbriel assigned (`trigger`), or else the one it would
      assign (`candidate`), which is all that Umbriel reports for remembered shortcuts. If sessions
      use different chords, the others are listed as a status.
    - A "Record" button (disabled while turned off) that opens the shared keyboard recorder (UI-003)
      with modifier checkboxes (`Mod`, `Super`, `Ctrl`, `Alt`, `Shift`) and live key capture, plus
      "Cancel". Because Umbriel's `global_shortcuts` only accepts keyboard chords, mouse buttons and
      scroll wheel events are not captured.
    - A "Reset" button when a reported shortcut has a configured override (removes the override so
      Umbriel's remembered shortcut applies again), or a "Remove" button when a shortcut exists only
      in the configuration.
- Every control has an accessible name, and every user-visible text comes from the language files
  (I18N-001).

## 4. Behavior
- Until the configuration is Managed (CFG-001), all editing controls are disabled.
- Changes apply when saved; app shortcuts are not live-previewed while being edited.
- **Listing.** On start, when opening the section, when clicking "Refresh", and after saving (or
  restoring or undoing) changes to `[global_shortcuts]`, the app runs
  `umbriel global-shortcuts --json` off the UI thread. Apps and shortcuts reported by Umbriel are
  merged with any overrides already in `[global_shortcuts]` (preserving config-only entries when
  Umbriel is not running or has not seen the app). Reported status details (pending approval,
  conflicts, unassigned) are hidden for shortcuts with unsaved edits or saved changes that Umbriel
  has not reflected yet; when an early post-save reply still reflects the previous configuration
  while Umbriel reloads asynchronously, the stale status stays hidden and the app retries a few
  times. A reply counts as current when its `source` and `candidate` match the override in effect,
  and a chord with the source `config` is never shown as Umbriel's own. If `umbriel global-shortcuts --json` fails, configured overrides remain editable and a
  note explains that Umbriel could not be queried when nothing is listed.
- **Recording.** Works identically to the keyboard shortcuts editor (UI-003), except only keyboard
  keys are captured (no mouse buttons or wheel). Bare `Escape` cancels recording; `Escape` with
  modifiers is recorded; `Ctrl+C`, `Ctrl+X`, and `Ctrl+V` are captured rather than forwarded as
  clipboard shortcuts while recording. Switching sections, filtering away the active row,
  discarding, or closing cancels recording.
- **Turning off and back on.** Unchecking "Enabled" writes `""` to
  `global_shortcuts.<app>.<id>`. Re-enabling restores the last non-empty chord set in the session if
  one exists; otherwise, for a reported shortcut it removes the `""` override so Umbriel's
  remembered chord applies again, and for a config-only shortcut it opens the chord field for input.
- **Adding an override.** "Add override" opens a form with application ID, shortcut ID, chord field
  with "Record", and a "Turn off this shortcut" checkbox. The form cannot be submitted with an empty
  application ID or shortcut ID, or with an empty chord unless "Turn off this shortcut" is checked.
  Unfinished forms are discarded on "Cancel", "Discard", switching sections, or closing.
- **Empty tables.** Removing the last override for an application removes that application's empty
  table; removing the last application removes `[global_shortcuts]` from the owned configuration.

## 5. Data and external calls
Reads live and remembered app shortcuts from `umbriel global-shortcuts --json`.
Writes `[global_shortcuts."<application>"]` entries to `sections/global_shortcuts.toml`, validated
on save through `umbriel config validate` (CFG-001).

## 6. Acceptance criteria
- [ ] Apps and their shortcuts are listed as Umbriel reports them.
- [ ] Keys are recorded as in the keyboard shortcuts editor.
- [ ] A shortcut can be turned off.

## 7. Dependencies
CFG-001, I18N-001, UI-001, UI-003.

## 8. Sources
`/usr/share/umbriel/config.toml`, `umbriel global-shortcuts --json`, and `umbriel config validate`
of 1.1.0. The reply format is described in `docs/user/ipc.md` of the Umbriel v1.1.0 source.

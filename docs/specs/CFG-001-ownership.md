# CFG-001: Configuration ownership

## 1. Purpose
The app replaces the user's TOML files with a fixed set it generates, after a full backup.

## 2. Priority
must, first milestone.

## 3. Layout and controls
| File | Contents |
| --- | --- |
| `config.toml` | The include list, plus `[drm]` when used, as Umbriel recommends |
| `sections/external.toml` | Includes that belong to other programs. Loaded first |
| `sections/<key>.toml` | One per top-level schema key. Always present, even when empty. `sections/effects.toml` also holds `[include] files = [...]` for bundled Umbriel effects turned on from the app (UI-013) |
| `sections/unrecognized.toml` | Keys the installed Umbriel does not list, so nothing is lost |

App data lives in `$XDG_STATE_HOME/umbriel-config`: `backups/<date>_<time>/`, `last-written.json`
(a copy of every generated file), `first-backup` (the name of the first backup), and
`previews.json` while live previews are active.

## 4. Behavior
**States.** Missing: no `config.toml`; setup starts from the packaged one. Foreign: not written by the
app. Managed: every generated file matches `last-written.json`. Drifted: at least one does not.

**Import.** Includes are merged as Umbriel does: files in order, then optional files, then the including
file. Tables merge, arrays of tables accumulate, other values are replaced. Relative shader and
colour-profile paths become absolute.

**External files.** Optional includes and files outside the configuration folder are not absorbed. The
app's values win over theirs. If that changes a value, the plan names the affected top-level keys.
UNSPECIFIED (OQ-002)

**Bundled effects.** Bundled effects turned on from the app (UI-013) are stored as
`[include] files = [...]` inside `sections/effects.toml`, rather than `sections/external.toml`, so
they stay separate from third-party includes. Because Umbriel rejects redefining a preset in two
files, editing a bundled effect's own settings replaces its `effect.toml` include with an owned
`[effects.preset.<name>]` table in `sections/effects.toml` (with an absolute `shader` path).

**Setup.** Plan and validate without changing anything, ask, copy the whole folder to a backup, write
`sections/`, write `config.toml`, then delete the absorbed TOML files. Other files stay. If a source
changed after planning, stop. Linked files are replaced; their targets are not touched.

**Save.** Only when Managed. Generate, validate in a staging folder, then write changed files
atomically. An error, or a warning the current configuration does not have, blocks the save, because
Umbriel ignores such values. If writing fails, the previous contents are put back.

**Undoing a save.** Used for monitor changes (UI-002). Only when Managed. Puts back exactly the files
the save replaced. They are not validated again: Umbriel was using them before, and undoing must work
even if it does not respond.

**Drift.** Outside changes to generated files are noticed while the app is open, showing the banner
without losing unsaved changes. Saving is refused. Setting up again makes a new backup and reads the
edited files.

**Restore.** Back up the current state, put the chosen backup back and remove generated files that are
not part of it. Files the app did not generate stay, except a `config.toml` that the backup does not
have. The state becomes Foreign, or Missing if the backup has no `config.toml`. All backups are kept,
unless the user chose a number to keep (UI-016). The window for this is UI-015.

**First backup.** It has the user's original files and is never deleted. Its name is recorded, because
names are in local time: after a change of the clock or time zone, a later backup can have an earlier
name. If the record is missing, the one with the earliest name counts as the first.

A backup holds linked files by content, but linked folders only as links. Restoring therefore never
writes or deletes through a linked folder. It replaces the link itself, by the folder or link in the
backup. A real folder is also replaced if the backup has a link there. If `sections` is a link to
generated files and not part of the backup, only the link is removed.

If restoring fails, everything it added, replaced or removed is undone, so the folder is exactly as it
was before. A file in the backup does not replace a folder with the same name; restoring then fails.

The default location is always used. UNSPECIFIED (OQ-004)

## 5. Data and external calls
`umbriel config schema --json` and `umbriel config validate --json -c <staged file>`.

## 6. Acceptance criteria
- [ ] After setup, effective values equal those before, and the backup matches the original folder.
- [ ] After setup, the folder has only `config.toml`, `sections/` and files that were not absorbed.
- [ ] A rejected or cancelled setup changes nothing.
- [ ] A save with an error or a new warning changes nothing.
- [ ] A save never overwrites an edit made outside the app.
- [ ] Undoing a save brings back the files from before it, and never overwrites an outside edit.
- [ ] Restoring brings back every original file and linked folder, and changes nothing outside the folder.
- [ ] A failed restore leaves the folder exactly as it was.

## 7. Dependencies
None.

## 8. Sources
[Configuration docs](https://docs.noctalia.dev/umbriel/configuration/) and
`src/config/config_merge.cpp` in [Umbriel v1.1.0](https://github.com/noctalia-dev/umbriel/tree/v1.1.0).

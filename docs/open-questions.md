# Open questions

Each entry states the best guess the specs use. When one is settled, update the spec, remove its
marker and move the entry to Resolved with the date. Never reuse an ID.

| ID | Spec | Question | Best guess in the spec | Why still open |
| --- | --- | --- | --- | --- |
| OQ-002 | CFG-001 | Should a file the user calls external be adoptable? | No. Optional includes and files outside the folder stay external | No real case seen yet |
| OQ-003 | UI-001 | What happens to previews if the app crashes? | They last until the compositor exits | Needs a record of active previews |
| OQ-004 | CFG-001 | What if Umbriel runs with `-c` on another file? | The app edits the default location | Detection is not known to be possible |
| OQ-005 | I18N-001 | egui's color picker has English tooltips that cannot be replaced | Accept them until languages are added, then write our own picker or change egui | Not needed while the app is only in English |
| OQ-009 | UI-015 | Should restoring a backup with other monitor settings also ask "Keep these changes?" | No. They were in use before, and the replaced files are backed up | Undoing a restore without a picture needs more than undoing a save |

## Resolved

| ID | Answer | Date |
| --- | --- | --- |
| OQ-007 | Yes. Ask "Keep these changes?" and undo them after 15 seconds without an answer | 2026-12-23 |
| OQ-006 | Yes. The app has its own settings page with a language menu (UI-016) | 2026-12-23 |
| OQ-001 | All, unless the user sets a number in the app settings (UI-016). The first backup is always kept | 2026-12-23 |
| OQ-008 | Live preview on or off, and how many backups to keep | 2026-12-23 |

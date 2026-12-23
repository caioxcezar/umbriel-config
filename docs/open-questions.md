# Open questions

Each entry states the best guess the specs use. When one is settled, update the spec, remove its
marker and move the entry to Resolved with the date. Never reuse an ID.

| ID | Spec | Question | Best guess in the spec | Why still open |
| --- | --- | --- | --- | --- |
| OQ-001 | CFG-001 | How many backups should be kept? | All of them | Needs an owner decision |
| OQ-002 | CFG-001 | Should a file the user calls external be adoptable? | No. Optional includes and files outside the folder stay external | No real case seen yet |
| OQ-003 | UI-001 | What happens to previews if the app crashes? | They last until the compositor exits | Needs a record of active previews |
| OQ-004 | CFG-001 | What if Umbriel runs with `-c` on another file? | The app edits the default location | Detection is not known to be possible |
| OQ-005 | I18N-001 | egui's color picker has English tooltips that cannot be replaced | Accept them until languages are added, then write our own picker or change egui | Not needed while the app is only in English |
| OQ-006 | I18N-001 | Should there be a language menu in the app? | No. Follow the session's language | Needs an owner decision once there are translations |

## Resolved

| ID | Answer | Date |
| --- | --- | --- |
| OQ-007 | Yes. Ask "Keep these changes?" and undo them after 15 seconds without an answer | 2026-12-23 |

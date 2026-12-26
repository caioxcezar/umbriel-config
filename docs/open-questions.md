# Open questions

Each entry states the best guess the specs use. When one is settled, update the spec, remove its
marker and move the entry to Resolved with the date. Never reuse an ID.

| ID | Spec | Question | Best guess in the spec | Why still open |
| --- | --- | --- | --- | --- |
| OQ-002 | CFG-001 | Should a file the user calls external be adoptable? | No. Optional includes and files outside the folder stay external | No real case seen yet |
| OQ-004 | CFG-001 | What if Umbriel runs with `-c` on another file? | The app edits the default location | Detection is not known to be possible |
| OQ-009 | UI-015 | Should restoring a backup with other monitor settings also ask "Keep these changes?" | No. They were in use before, and the replaced files are backed up | Undoing a restore without a picture needs more than undoing a save |
| OQ-010 | REL-001 | Should there be a package in the AUR? | No. The package in this repository builds the main branch, and tagged releases have an AppImage | Publishing is the owner's choice |
| OQ-011 | UI-001 | Which groups of "Mouse and keyboard" are open at first? | General settings open, settings per device closed, and choices kept until the app closes | The issue only suggests it |
| OQ-012 | UI-001 | Which groups of "Animations" are open at first? | "Windows" open, the others and every animation closed | The issue only suggests it |
| OQ-013 | UI-001 | Which groups of "Windows" and "Colors" are open at first? | None | The issue only suggests it |
| OQ-014 | UI-002 | Which groups of "Monitors" are open at first? | None, and choices kept until the app closes | The issue only suggests it |

## Resolved

| ID | Answer | Date |
| --- | --- | --- |
| OQ-007 | Yes. Ask "Keep these changes?" and undo them after 15 seconds without an answer | 2026-12-23 |
| OQ-006 | Yes. The app has its own settings page with a language menu (UI-016) | 2026-12-23 |
| OQ-001 | All, unless the user sets a number in the app settings (UI-016). The first backup is always kept | 2026-12-23 |
| OQ-008 | Live preview on or off, and how many backups to keep | 2026-12-23 |
| OQ-003 | Active previews are recorded in the state folder and ended the next time the app starts | 2026-12-24 |
| OQ-005 | The app has its own color picker (UI-001), so all of its texts can be translated | 2026-12-25 |

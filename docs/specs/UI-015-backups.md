# UI-015: Backups and restoring

## 1. Purpose
See the backups the app made and put one of them back.

## 2. Priority
must, milestone M1.

## 3. Layout and controls
- "Backups" comes after Umbriel's sections in the menu, set apart from them by a line, with an icon, a
  name and a short description. The entries of UI-016 and UI-017 follow it.
- The page explains in two sentences what backups are, then lists them, newest first. Each row shows the
  date and time in bold, the backup's folder in small weak type, and a "Restore…" button. For screen
  readers the button's name includes the date.
- "Restore…" opens the dialog "Restore this backup?". It names the date and the configuration folder,
  says that the current files are backed up first and that the app must be set up again afterwards, and
  warns when unsaved changes will be lost. Its buttons are "Back up and restore" and "Cancel".

## 4. Behavior
- The page works in every state of CFG-001, also before setup and after outside changes.
- Without backups it says so.
- Dates are local time, read from the folder's name. Anything in the backups folder that does not have
  such a name is not listed.
- Escape and clicks beside the dialog mean "Cancel". Cancelling changes nothing.
- Restoring ends previews, restores as described in CFG-001 and drops unsaved changes. A message names
  the backup of the replaced files, and the banner offers setup.
- If restoring fails, the reason is shown and unsaved changes stay. It can be tried again.
- If the restored configuration cannot be read, it stays restored and the reason is shown.
- The questions about closing (UI-001) and about saved monitor changes (UI-002) come first. The restore
  dialog waits for them.
- Restoring does not ask "Keep these changes?", even if monitor settings differ. UNSPECIFIED (OQ-009)
- Search does not find this page or backups.

## 5. Data and external calls
`backups/` in the app's state folder (CFG-001).

## 6. Acceptance criteria
- [ ] Backups are listed by date, newest first.
- [ ] Restoring asks first. Cancelling changes nothing.
- [ ] Restoring backs up the current state and brings back every original file.
- [ ] Afterwards the app offers setup again, and setup works.
- [ ] A failed restore shows the reason and keeps the current configuration.

## 7. Dependencies
CFG-001, UI-001, I18N-001.

## 8. Sources
Issue #4.

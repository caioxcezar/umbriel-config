# UI-016: App settings

## 1. Purpose
Options of this app itself, apart from Umbriel's configuration.

## 2. Priority
should, milestone M4. Comes before the first translation.

## 3. Layout and controls
- "App settings" comes after "Backups" (UI-015) in the menu, below the line that ends Umbriel's sections. It has an
  icon, a name and a short description like the others.
- Options are rows as in UI-001, but never with a config path, because they are not Umbriel settings.

| Option | Control | Default |
| --- | --- | --- |
| Language | Menu: "System default", then every language the app has | System default |
| Live preview | Checkbox | On |
| Backups to keep | "Keep all" checkbox; a number when it is off, starting at 10 | Keep all |
| Check for updates | Checkbox, whose description says that the app contacts GitHub | On |

- The language menu reads "System default / English / Português (Brasil)".
  Each language is written in its own language, so that people can find theirs. Only "System default" is
  translated.

## 4. Behavior
- Changes apply and are stored at once. They are not part of Save, Discard or "Unsaved changes".
- Choosing a language changes all text at once, also the title of the window, without a restart and
  without losing unsaved changes. As with every change, the last message goes away.
- "System default" follows the session as described in I18N-001.
- With live preview off, changes reach Umbriel only on Save. Turning it off ends active previews.
  Turning it on shows changes made from then on. Previews left by a crash are ended either way.
- With a number of backups to keep, at least 1, the oldest ones are deleted after a new backup was made,
  never before. The very first backup, with the user's original files, is always kept and not counted.
  Lowering the number deletes nothing until then. Deleting waits until the setup or restore that made the
  backup has worked, because a failed one may be tried again with an older backup. If deleting fails, the
  message says so.
- With "Check for updates" off, the app never contacts GitHub. Turning it off also stops a check that is under
  way and removes the notice (REL-001). Turning it on checks at once if the last check is a day old.
- The page works before the app manages the configuration, unlike Umbriel's settings.
- A missing or unreadable file means defaults, and so does a single value that makes no sense. If the file
  cannot be written, the option applies until the app closes and a message says so. A stored language
  the app does not have means System default.
- Search finds these options too.

## 5. Data and external calls
`$XDG_CONFIG_HOME/umbriel-config/settings.toml`. Never in Umbriel's folder, whose contents are fixed by
CFG-001. Only options that differ from the default are written: `language` (such as `"pt-BR"`),
`live_preview`, `backups_to_keep` and `check_for_updates`. The place is the same with `--config-dir`.

## 6. Acceptance criteria
- [ ] The language menu offers "System default" and every language in `LOCALES`, each by its own name.
- [ ] Choosing a language changes the window at once and is remembered after a restart.
- [ ] Unsaved changes survive a change of language.
- [ ] The page can be used before the configuration is set up.
- [ ] With live preview off, no change reaches Umbriel before Save.
- [ ] Old backups are deleted down to the chosen number, and the first one never is.
- [ ] "Check for updates" is on by default and remembered. Off, there is no request and no notice.
- [ ] No file in Umbriel's folder changes.

## 7. Dependencies
CFG-001, UI-001, I18N-001, REL-001.

## 8. Sources
Owner's decision of 2026-12-23. Checking for updates: issue #71.

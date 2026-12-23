# UI-016: App settings

## 1. Purpose
Options of this app itself, apart from Umbriel's configuration.

## 2. Priority
should, milestone M4. Comes before the first translation.

## 3. Layout and controls
- "App settings" is the last entry of the menu, set apart from Umbriel's sections by a line. It has an
  icon, a name and a short description like the others.
- Options are rows as in UI-001, without a config path, because they are not Umbriel settings.

| Option | Control | Default |
| --- | --- | --- |
| Language | Menu: "System default", then every language the app has | System default |
| Live preview | Checkbox | On |
| Backups to keep | "Keep all" checkbox; a number when it is off | Keep all |

- The language menu reads "System default / English / Português (Brasil)" once `pt-BR` exists (issue #27).
  Each language is written in its own language, so that people can find theirs. Only "System default" is
  translated.
- Options besides the language are a proposal. UNSPECIFIED (OQ-008)

## 4. Behavior
- Changes apply and are stored at once. They are not part of Save, Discard or "Unsaved changes".
- Choosing a language changes all text at once, without a restart and without losing unsaved changes.
- "System default" follows the session as described in I18N-001.
- The page works before the app manages the configuration, unlike Umbriel's settings.
- A missing or unreadable file means defaults. A stored language the app does not have means System
  default.
- Search finds these options too.

## 5. Data and external calls
`$XDG_CONFIG_HOME/umbriel-config/settings.toml`. Never in Umbriel's folder, whose contents are fixed by
CFG-001. Only options that differ from the default are written.

## 6. Acceptance criteria
- [ ] The language menu offers "System default" and every language in `LOCALES`, each by its own name.
- [ ] Choosing a language changes the window at once and is remembered after a restart.
- [ ] Unsaved changes survive a change of language.
- [ ] The page can be used before the configuration is set up.
- [ ] No file in Umbriel's folder changes.

## 7. Dependencies
UI-001, I18N-001.

## 8. Sources
Owner's decision of 2026-12-23.

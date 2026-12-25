# I18N-001: Translation

## 1. Purpose
Every text people see can be translated without changing code. The app is written in US English (`en-US`).
Brazilian Portuguese (`pt-BR`) is the first translation.

## 2. Priority
must, first milestone. Translations themselves came after the interface was finished.

## 3. Layout and controls
| File in `crates/app/locales/<language>/` | Contents |
| --- | --- |
| `ui.ftl` | Buttons, messages, errors |
| `settings.ftl` | Name and description of each section and setting |
| `choices.ftl` | Menu choices |
| `actions.ftl` | Names and descriptions of actions, and their arguments |

The files use [Fluent](https://projectfluent.org/fluent/guide/). The order of the English
`settings.ftl` is the order on screen.

**Adding a language:** copy `en-US` to a folder such as `de`, translate it, with the language's
own name as `language-name`, and add
`locale!("de")` to `LOCALES` in `crates/app/src/text.rs`. Then add its lines to
`packaging/umbriel-config.desktop` (REL-001); a failing test prints them.

## 4. Behavior
- The language chosen in the app settings (UI-016) is used. With "System default", it comes from `LC_ALL`, `LC_MESSAGES` or `LANG`, with `LANGUAGE` as a list of preferences.
  An exact match wins, then the same language from another region, then English.
- A text missing from a translation is shown in English. A failing test names it.
- Longer texts of a language are neither cut off nor painted over others at the width the window opens with.
- A setting may word a shared menu choice in its own way, for grammar or clarity.
- Counts use the plural forms of the language.
- Characters missing from egui's fonts come from the system's fonts.
- Not translated: config paths, file names, names of fonts, keyboard layouts, pointer themes and graphics cards, values the user typed, generated files, logs, and messages
  from Umbriel, which are only in English.
- egui's own color picker is not used, because its texts are fixed in English. UI-001 describes ours.
- egui does not lay out right-to-left text correctly, so Arabic and Hebrew are not supported.

## 5. Data and external calls
None. Language files are built into the program.

## 6. Acceptance criteria
- [ ] No text in the window is written in code. A marked test language proves it.
- [ ] Every setting, section and choice of the supported Umbriel version has text.
- [ ] Every translation uses only ids and variables that exist in English.
- [ ] In every language the texts fit, and the app can be set up, changed and restored.
- [ ] The language follows the app setting, or else the session, and gaps fall back to English.

## 7. Dependencies
None.

## 8. Sources
[Fluent syntax guide](https://projectfluent.org/fluent/guide/).

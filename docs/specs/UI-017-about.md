# UI-017: About

## 1. Purpose
Say what the app is, who makes it and under which license.

## 2. Priority
should, milestone M4.

## 3. Layout and controls
"About" is the last entry of the menu, below "App settings" (UI-016), with an icon, a name and a short
description. The page shows, from top to bottom:

| Part | Content |
| --- | --- |
| Name | The app's icon and "Umbriel settings" |
| Version | The app's version, the version of the installed Umbriel, and those the app was tested with (UI-001) |
| Description | One or two sentences about what the app does |
| Developer | "Caio Rezende", with a link to the GitHub profile |
| Source code | Link to the repository |
| License | "Apache License 2.0", as a link that opens the license dialog |

The license dialog has the title "License", the full text of `LICENSE` followed by `NOTICE` in a
scrolling area, and a "Close" button.

## 4. Behavior
- The license opens inside the app and works without a network.
- Escape and "Close" close the dialog. "Close" has the keyboard focus when it opens.
- The arrow keys, Page Up, Page Down, Home and End scroll the text.
- The dialog waits while the user is asked about closing the window or about saved monitor changes.
- The other links show their address and open in the browser, through `xdg-open`.
- Labels and the description are translated. Names, the license and the notice are not: only the
  original license text is binding.
- No email address is shown.
- The page works before the app manages the configuration.
- The icon is the one of the package, `packaging/umbriel-config.svg` (REL-001).

## 5. Data and external calls
`LICENSE` and `NOTICE` are built into the program, so the dialog cannot differ from the repository. The
version comes from `Cargo.toml`, and Umbriel's from its schema.

## 6. Acceptance criteria
- [ ] The page shows the name, version, description, developer, source code and license.
- [ ] Clicking the license opens a dialog with the full `LICENSE` and `NOTICE`.
- [ ] The dialog can be read to the end and closed with the keyboard.
- [ ] Links have accessible names and open the right address.

## 7. Dependencies
UI-016, I18N-001.

## 8. Sources
Owner's decision of 2026-12-23.

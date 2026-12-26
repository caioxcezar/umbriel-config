# Decisions

| Date | Decision | Reason |
| --- | --- | --- |
| 2026-12-23 | Back up the user's files and generate our own, instead of editing theirs in place | Owner's decision. The app always knows the state and structure of the folder |
| 2026-12-23 | egui through `eframe` | Owner's decision |
| 2026-12-23 | Build controls from `umbriel config schema --json` | New Umbriel options appear without a code change |
| 2026-12-23 | Do not use `--overrides` or `config-overrides` | On the docs site, but not in the 1.1.0 documentation |
| 2026-12-23 | Live preview plus an explicit Save | Proposed to the owner; `umbriel config set` supports it |
| 2026-12-23 | The glow renderer instead of wgpu | Fewer dependencies for a simple interface |
| 2026-12-23 | Identify settings by a plain name and short description, with the config path in small type (since 2026-12-26 only on request) | Owner's decision. The app exists to make configuration simpler |
| 2026-12-23 | Build for translation from the start; add languages once the interface is finished | Owner's decision |
| 2026-12-23 | Fluent files, one folder per language | Handles plurals and word order per language, and translation tools support it |
| 2026-12-23 | Every kind of value gets a control made for it | Owner's decision |
| 2026-12-23 | Monitor changes have no live preview | A wrong mode could leave the user without a picture before saving |
| 2026-12-23 | The menu shows an icon, a name and a short description per section | Owner's decision |
| 2026-12-23 | Phosphor icons through `egui-phosphor` | Works with egui 0.38, one consistent style, free license |
| 2026-12-23 | Saved monitor changes are undone unless the user keeps them within 15 seconds | Owner's decision. It is the way back from a black screen |
| 2026-12-23 | Apache License 2.0 | Owner's decision. All dependencies are compatible with it |
| 2026-12-23 | Write the app in `en-US`; translate it to `pt-BR` first | Owner's decision |
| 2026-12-23 | The app has its own settings page, with a menu for its language | Owner's decision |
| 2026-12-23 | The app settings also have live preview and the number of backups to keep | Owner's decision |
| 2026-12-23 | An About page shows the app, its developer and the license, which opens in a dialog | Owner's decision |
| 2026-12-23 | Read the list of actions from `umbriel msg --help` | The schema only says that a value is an action. This way new actions appear without a code change |
| 2026-12-25 | Draw the app's icon with `egui_extras` and `resvg` | The About page shows the package's own SVG file, sharp at any scale, instead of a copy as pixels |
| 2026-12-25 | Keep our own list of settings that need a restart, checked against the documentation | The schema does not tell, and the documentation of 1.1.0 is the only source |
| 2026-12-26 | Show config paths only while pointing at or focusing a name | Owner's decision (#66). Most people never need them, and they added a technical line to every row |
| 2026-12-26 | Look for new versions with the installed `curl` instead of an HTTP crate | One small request a day does not justify a TLS library in the program. `curl` uses the system's certificates and proxies, and can be stopped at any time. Without it, there is only no notice |

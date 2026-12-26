# umbriel-config

A settings app for the [Umbriel](https://docs.noctalia.dev/umbriel/) Wayland compositor, built with
[egui](https://github.com/emilk/egui).

![The Windows page, with sliders and checkboxes for borders, corners and blur](docs/images/windows.png)

Search, change and reset Umbriel's settings, and see most changes before you save them. Drag monitors into
place, record keyboard shortcuts, and edit window rules, workspaces, effects and animation curves without
writing TOML. The app is available in English and Brazilian Portuguese.

| Monitors | Keyboard shortcuts |
| --- | --- |
| ![The Monitors page, with two monitors that can be dragged into place](docs/images/monitors.png) | ![The Keyboard shortcuts page, with a list of keys and their actions](docs/images/keyboard-shortcuts.png) |

Tested with Umbriel 1.1.0. With other versions, new settings appear by themselves, but may lack a
description or an editor.

## What it does to your files
Nothing until you press **Back up and set up**. The app then copies the whole `~/.config/umbriel`
folder to `~/.local/state/umbriel-config/backups/` and replaces your TOML files with its own:

```text
~/.config/umbriel/
├── config.toml       includes the files below
└── sections/         one file per top-level key, such as layout.toml
```

Your values carry over. Comments stay only in the backup. Optional includes and files outside the
folder are left alone, because other programs may write them.

To go back, open **Backups** in the app and restore one. If the app does not start, copy a backup's
contents over `~/.config/umbriel`.

## Install
Umbriel must be installed, with `umbriel` on `PATH`.

### AppImage
Runs on x86_64 systems with glibc 2.36 or newer, without being installed. Download the `.AppImage` file from
the [releases page](https://github.com/caioxcezar/umbriel-config/releases), then make it executable and run
it:

```bash
chmod +x umbriel-config-*-x86_64.AppImage
./umbriel-config-*-x86_64.AppImage
```

The app tells you when there is a newer version. For this, it uses `curl` to contact GitHub at most once a day.
You can turn this off in **App settings**. To update, download the file of the newer version.

### Arch package
On Arch-based systems, build and install the package. It adds "Umbriel settings" to your menu of apps.

```bash
git clone https://github.com/caioxcezar/umbriel-config.git
cd umbriel-config/packaging/arch
makepkg -si
```

Building needs Rust, which `makepkg` offers to install. The installed app does not. To update, run
`makepkg -si` again: it fetches the newest version.

## Run from source
Needs Rust 1.95 or newer and `umbriel` on `PATH`.

```bash
cargo run -p umbriel-config
```

To try it without touching your configuration, work on a copy. Live preview and the check for new versions are off in this mode. The
options of the app itself are still stored in `~/.config/umbriel-config`, unless you set
`XDG_CONFIG_HOME`.

```bash
cp -r ~/.config/umbriel /tmp/umbriel-copy
cargo run -p umbriel-config -- --config-dir /tmp/umbriel-copy --state-dir /tmp/umbriel-state
```

## Contribute
Start with [AGENTS.md](AGENTS.md), the [specs](docs/README.md) and the [agent loop](docs/agent-loop.md).

## License
[Apache License 2.0](LICENSE). See [NOTICE](NOTICE) for work this app builds on.

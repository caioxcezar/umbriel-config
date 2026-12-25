# REL-001: Packaging

## 1. Purpose
Install the app like any other: from a package, with an entry in the menu of installed apps.

## 2. Priority
must, milestone M4.

## 3. Layout and controls
| File in `packaging/` | Contents |
| --- | --- |
| `umbriel-config.desktop` | The desktop entry |
| `umbriel-config.svg` | The app's icon, which scales to any size |
| `arch/PKGBUILD` | The package for Arch-based systems |

The desktop entry shows, in the language of the session:

| Key | Text in `ui.ftl` | English |
| --- | --- | --- |
| Name | `app-title` | Umbriel settings |
| Comment | `desktop-comment` | Change how Umbriel looks and works |
| Keywords | `desktop-keywords` | Words people may search for |

The entry is in the categories Settings and DesktopSettings.

The package `umbriel-config-git` installs:

| File | Folder |
| --- | --- |
| `umbriel-config` | `/usr/bin` |
| `umbriel-config.desktop` | `/usr/share/applications` |
| `umbriel-config.svg` | `/usr/share/icons/hicolor/scalable/apps` |
| `LICENSE`, `NOTICE` | `/usr/share/licenses/umbriel-config-git` |

## 4. Behavior
- The entry is named after the window's app id, `umbriel-config`, so panels show the right icon and name for
  the open window.
- The entry has one line per language and text, as in `Name[pt_BR]=`. Without a line for the session's
  language, the English text is shown. A test compares the entry with the language files and prints the
  expected contents.
- The package builds the newest commit of the main branch. Its version has the form
  `0.1.0.r<commits>.g<commit>`, so a newer commit is an update. **UNSPECIFIED (OQ-010)**: the
  package is not published anywhere else.
- A fixed version is a tag `v<version>`, equal to the version in `Cargo.toml`, with a GitHub release that has
  an AppImage and its SHA-256 sum. The `release` skill describes the steps. The owner approves each version.
- The AppImage is for x86_64 and runs without being installed. It holds the program, the entry, the icon, the
  license and the notice. `umbriel` and the libraries listed below come from the system. It is built on
  Debian 12, so it needs glibc 2.36 or newer.
- Building needs Rust and runs the tests that do not need `umbriel`. Running does not need Rust.
- Texts and icons of the window are part of the program, so it needs no data files of its own.
- The package depends on `umbriel`, on `fontconfig` for the list of fonts, on `xdg-utils` for links
  (UI-017), and on the libraries for Wayland and OpenGL that the app opens while it runs. `ldd` does not
  show those.
- Installing changes nothing in the user's configuration. Removing the package leaves the configuration and
  its backups.

## 5. Data and external calls
Building downloads the source code and the crates pinned in `Cargo.lock`.

`bash scripts/ci/package.sh` checks the package. It builds the current commit, installs it with its
dependencies in an empty temporary system without Rust, and starts it there. It is not part of the merge
gate, because it downloads a system and needs `pacman`.

`bash scripts/release/appimage.sh` builds the AppImage in a container, checks its contents and starts it. It
downloads the container by its version, and the AppImage tools by version and checksum.

## 6. Acceptance criteria
- [ ] The desktop entry has a name, a comment and keywords for every language of the app, equal to its texts.
- [ ] The entry's icon exists, and its name matches the window's app id.
- [ ] The package installs the program, the entry, the icon, the license and the notice.
- [ ] The packaged app starts on a system that has only the package's dependencies and no Rust.
- [ ] The AppImage holds the program, the entry, the icon, the license and the notice, and starts.

## 7. Dependencies
I18N-001.

## 8. Sources
[AppDir specification](https://docs.appimage.org/reference/appdir.html),
[Desktop Entry Specification](https://specifications.freedesktop.org/desktop-entry-spec/latest/),
[Icon Theme Specification](https://specifications.freedesktop.org/icon-theme-spec/latest/),
[Arch VCS package guidelines](https://wiki.archlinux.org/title/VCS_package_guidelines),
[Arch Rust package guidelines](https://wiki.archlinux.org/title/Rust_package_guidelines).

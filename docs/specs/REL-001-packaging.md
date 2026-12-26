# REL-001: Packaging

## 1. Purpose
Install the app like any other: from a package, with an entry in the menu of installed apps. Tell people when
there is a newer version.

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
- The package depends on `umbriel`, on `curl` for the check below, on `fontconfig` for the list of fonts, on `xdg-utils` for links
  (UI-017), and on the libraries for Wayland and OpenGL that the app opens while it runs. `ldd` does not
  show those.
- Installing changes nothing in the user's configuration. Removing the package leaves the configuration and
  its backups.

### Telling people about new versions
- The app asks GitHub for the newest release of this repository, unless that is turned off in the app settings
  (UI-016). It downloads and installs nothing.
- If the release is newer, a row at the bottom of the window names its version, with a link to its page and
  "Dismiss". It covers nothing, moves nothing above it and does not take the keyboard focus.
- Versions are compared by their three numbers. Drafts, pre-releases and tags other than `v<version>` do not
  count.
- The notice comes back at each start, without a new request, until the person dismisses it or runs that version.
  Once dismissed, it stays away until there is a newer version than that one.
- The app checks at most once a day, also across restarts and while it stays open. A check is recorded before
  it is made, so failed ones count too. If it cannot be recorded, there is no check.
- The check runs in the background. Nothing waits for it, and closing the window stops it.
- Without a network, `curl`, a release or a usable reply, nothing is shown.
- The link is built from this repository's address and the version. Addresses in the reply are not used.
- With `--config-dir` the app never checks, so trials and the checks of this repository stay offline.

## 5. Data and external calls
The check is `GET https://api.github.com/repos/caioxcezar/umbriel-config/releases/latest`, made with the
installed `curl`. It sends the app's name as `User-Agent` and nothing about the person, their configuration or
the running version. The user's own `curl` options are left out, but proxies set in the environment apply. It takes
at most 20 seconds, follows no redirects, and replies above 1 MiB are ignored.

`updates.toml` in the app's state folder has the time of the last check, the newest version found and the
dismissed one. A damaged file counts as empty.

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
- [ ] A newer release shows a notice with its version and a link to its page. Others show none.
- [ ] A dismissed notice stays away until there is a newer version.
- [ ] There is at most one check a day, and the window never waits for it.
- [ ] A failed check changes nothing in the window.

## 7. Dependencies
I18N-001, UI-016.

## 8. Sources
[AppDir specification](https://docs.appimage.org/reference/appdir.html),
[Desktop Entry Specification](https://specifications.freedesktop.org/desktop-entry-spec/latest/),
[Icon Theme Specification](https://specifications.freedesktop.org/icon-theme-spec/latest/),
[Arch VCS package guidelines](https://wiki.archlinux.org/title/VCS_package_guidelines),
[Arch Rust package guidelines](https://wiki.archlinux.org/title/Rust_package_guidelines),
[GitHub's latest release](https://docs.github.com/en/rest/releases/releases#get-the-latest-release),
[curl](https://curl.se/docs/manpage.html).

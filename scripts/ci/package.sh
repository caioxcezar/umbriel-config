#!/usr/bin/env bash
# Builds the Arch package from the current commit, installs it with its dependencies in an empty
# temporary system without Rust, and starts it there. Nothing is installed on this system.
#
# Needs an Arch-based system, bubblewrap, desktop-file-utils, a network and a Wayland session.
# The full gate does not run it, because it downloads a system.
set -euo pipefail
exec </dev/null

repo=$(git -C "$(dirname "${BASH_SOURCE[0]}")" rev-parse --show-toplevel)
commit=$(git -C "$repo" rev-parse HEAD)
# Under the home folder's cache, because /tmp is often too small for a build.
mkdir -p "${XDG_CACHE_HOME:-$HOME/.cache}"
work=$(mktemp -d "${XDG_CACHE_HOME:-$HOME/.cache}/umbriel-config-package.XXXXXX")
# Files in the temporary system belong to mapped users, so only the same mapping can delete them.
trap 'unshare --map-auto --map-root-user rm -rf -- "$work"' EXIT

echo "== Build $commit"
mkdir "$work/build" "$work/out"
sed "s|^source=.*|source=(\"umbriel-config::git+file://$repo#commit=$commit\")|" \
  "$repo/packaging/arch/PKGBUILD" >"$work/build/PKGBUILD"
(cd "$work/build" && PKGDEST="$work/out" SRCDEST="$work/build" BUILDDIR="$work/build" \
  makepkg --noconfirm --nodeps)
packages=("$work"/out/umbriel-config-git-[0-9]*.pkg.tar*)

echo "== Install in an empty system"
root=$work/root
mkdir -p "$root/var/lib/pacman" "$root/var/cache/pacman/pkg" "$root/etc"
unshare --map-auto --map-root-user --mount bash -euo pipefail -c '
  root=$1; shift
  pacman_in_root() {
    pacman --root "$root" --cachedir "$root/var/cache/pacman/pkg" --cachedir /var/cache/pacman/pkg \
      --logfile /dev/null --hookdir "$root/none" --disable-sandbox --noconfirm --noscriptlet "$@"
  }
  pacman_in_root -Sy
  pacman_in_root -U "$@"
' _ "$root" "${packages[@]}"
desktop-file-validate "$root/usr/share/applications/umbriel-config.desktop"
test -s "$root/usr/share/icons/hicolor/scalable/apps/umbriel-config.svg"
test -s "$root/usr/share/licenses/umbriel-config-git/NOTICE"
for tool in cargo rustc rustup; do
  if [[ -e $root/usr/bin/$tool ]]; then
    echo "$tool is in the test system" >&2
    exit 1
  fi
done

echo "== Start it"
mkdir -p "$root/tmp/run"
status=0
# Only the graphics card and the Wayland socket come from this system. No X11, no D-Bus, no home.
timeout 6 bwrap --unshare-pid --die-with-parent --clearenv \
  --ro-bind "$root" / --proc /proc --dev /dev --dev-bind /dev/dri /dev/dri --ro-bind /sys /sys \
  --tmpfs /tmp --dir /tmp/run \
  --ro-bind "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" "/tmp/run/$WAYLAND_DISPLAY" \
  --setenv PATH /usr/bin --setenv HOME /tmp --setenv XDG_RUNTIME_DIR /tmp/run \
  --setenv WAYLAND_DISPLAY "$WAYLAND_DISPLAY" \
  umbriel-config --config-dir /tmp/config --state-dir /tmp/state || status=$?
# 124 means it was still running when the time ran out.
if [[ $status -ne 124 ]]; then
  echo "The app stopped with status $status" >&2
  exit 1
fi
echo "The package works without Rust."

#!/usr/bin/env bash
# Builds an AppImage of the current commit in target/appimage/ and checks it. Publishes nothing.
#
#   bash scripts/release/appimage.sh          in a container with an older C library, for releases
#   bash scripts/release/appimage.sh --host   with this computer's Rust, for trials
#
# Needs curl, binutils, a network and a Wayland or X11 session, and Docker unless --host is given.
# Uncommitted changes are not included. The app opens for a few seconds on a temporary folder.
set -euo pipefail
exec </dev/null

# The oldest Rust the workspace allows, on Debian 12.
IMAGE=rust:1.95-bookworm
MAX_GLIBC=2.36
TOOL_URL=https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage
TOOL_SHA=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SHA=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

fail() {
  echo "$*" >&2
  exit 1
}

case "${1:-}" in
  '') mode=container ;;
  --host) mode=host ;;
  *) echo "Usage: bash scripts/release/appimage.sh [--host]" >&2; exit 2 ;;
esac
[[ $(uname -m) == x86_64 ]] || fail "Only x86_64 is supported."
if [[ $mode == container ]] && ! docker info >/dev/null 2>&1; then
  fail "Docker is not running or not allowed for this user. Start it, or use --host for a trial."
fi

repo=$(git -C "$(dirname "${BASH_SOURCE[0]}")" rev-parse --show-toplevel)
commit=$(git -C "$repo" rev-parse HEAD)
if [[ -n $(git -C "$repo" status --porcelain) ]]; then
  echo "Warning: uncommitted changes are not in the AppImage." >&2
fi

# Kept between runs, so that the next build is faster.
cache=${XDG_CACHE_HOME:-$HOME/.cache}/umbriel-config-release
mkdir -p "$cache/$mode/target" "$cache/$mode/cargo" "$cache/tools"
work=$(mktemp -d "$cache/work.XXXXXX")
trap 'rm -rf -- "$work"' EXIT

mkdir "$work/source"
git -C "$repo" archive "$commit" | tar -x -C "$work/source"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$work/source/Cargo.toml")
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]] || fail "No version in Cargo.toml"

download() {
  local url=$1 sha=$2 file=$3
  if ! echo "$sha  $file" | sha256sum --check --status 2>/dev/null; then
    curl --fail --silent --show-error --location --output "$file.part" "$url"
    echo "$sha  $file.part" | sha256sum --check --quiet
    mv -- "$file.part" "$file"
  fi
  chmod +x "$file"
}

build() {
  local args=(build --locked --release --package umbriel-config)
  if [[ $mode == host ]]; then
    cd "$work/source"
    CARGO_TARGET_DIR="$cache/host/target" cargo "${args[@]}"
  else
    docker run --rm --user "$(id -u):$(id -g)" \
      --volume "$work/source:/source:ro" --volume "$cache/container/target:/build" \
      --volume "$cache/container/cargo:/cargo" --workdir /source \
      --env CARGO_HOME=/cargo --env CARGO_TARGET_DIR=/build --env HOME=/tmp \
      "$IMAGE" cargo "${args[@]}"
  fi
}

echo "== Build $version from $commit ($mode)"
tool=$cache/tools/appimagetool-${TOOL_SHA:0:12}
runtime=$cache/tools/runtime-${RUNTIME_SHA:0:12}
download "$TOOL_URL" "$TOOL_SHA" "$tool" &
tool_job=$!
download "$RUNTIME_URL" "$RUNTIME_SHA" "$runtime" &
runtime_job=$!
build
wait "$tool_job"
wait "$runtime_job"

binary=$cache/$mode/target/release/umbriel-config
glibc=$(objdump -T "$binary" | grep -oE 'GLIBC_[0-9.]+' | sed 's/GLIBC_//' | sort -V | tail -n 1)
[[ -n $glibc ]] || fail "Could not read which C library the program needs."
if [[ $mode == container && $(printf '%s\n' "$glibc" "$MAX_GLIBC" | sort -V | tail -n 1) != "$MAX_GLIBC" ]]; then
  fail "The program needs glibc $glibc, newer than $MAX_GLIBC."
fi

echo "== Pack"
app=$work/AppDir
packaging=$work/source/packaging
install -Dm755 "$binary" -t "$app/usr/bin"
install -Dm644 "$packaging/umbriel-config.desktop" -t "$app/usr/share/applications"
install -Dm644 "$packaging/umbriel-config.svg" -t "$app/usr/share/icons/hicolor/scalable/apps"
install -Dm644 "$work/source/LICENSE" "$work/source/NOTICE" -t "$app/usr/share/licenses/umbriel-config"
# Links, not copies. Wayland and OpenGL libraries must be those of the system, so none are bundled.
ln -s usr/bin/umbriel-config "$app/AppRun"
ln -s usr/share/applications/umbriel-config.desktop "$app/umbriel-config.desktop"
ln -s usr/share/icons/hicolor/scalable/apps/umbriel-config.svg "$app/umbriel-config.svg"
ln -s umbriel-config.svg "$app/.DirIcon"
name=umbriel-config-$version-x86_64.AppImage
if [[ $mode == host ]]; then
  name=umbriel-config-$version-trial-x86_64.AppImage
fi
ARCH=x86_64 VERSION=$version "$tool" --appimage-extract-and-run --no-appstream \
  --runtime-file "$runtime" "$app" "$work/$name"

echo "== Check"
(cd "$work" && "./$name" --appimage-extract >/dev/null)
for file in usr/bin/umbriel-config usr/share/licenses/umbriel-config/{LICENSE,NOTICE} umbriel-config.svg; do
  cmp "$app/$file" "$work/squashfs-root/$file"
done
status=0
XDG_CONFIG_HOME="$work/own" APPIMAGE_EXTRACT_AND_RUN=1 timeout 5 "$work/$name" \
  --config-dir "$work/config" --state-dir "$work/state" || status=$?
# 124 means it was still running when the time ran out.
[[ $status -eq 124 ]] || fail "The app stopped with status $status"

out=$repo/target/appimage
mkdir -p "$out"
mv -- "$work/$name" "$out/$name"
(cd "$out" && sha256sum "$name" | tee "$name.sha256")
echo "Needs glibc $glibc or newer: $out/$name"
if [[ $mode == host ]]; then
  echo "This is a trial. Do not publish it."
fi

#!/bin/sh
# Makes dist/Feuillet-VERSION-x86_64.AppImage from the release binaries. Usage: packaging/appimage/build.sh VERSION
# Nothing is bundled with them: they link to the C library only, and load the window, OpenGL and keyboard
# libraries of the desktop they run on, as the Debian package does.
set -eu

version=${1:?usage: build.sh VERSION}
cd "$(dirname "$0")/../.."

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# fetch NAME URL SHA256
fetch() {
    curl --fail --silent --show-error --location --retry 3 --output "$work/$1" "$2"
    echo "$3  $work/$1" | sha256sum --check --quiet
}
github=https://github.com/AppImage
fetch appimagetool "$github/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage" \
    ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
# The program at the start of the AppImage, which mounts the rest.
fetch runtime "$github/type2-runtime/releases/download/20251108/runtime-x86_64" \
    2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x "$work/appimagetool"

app=$work/Feuillet.AppDir
assets=crates/gui/assets
install -Dm755 target/release/feuillet target/release/feuillet-tui target/release/feuillet-cli -t "$app/usr/bin"
install -Dm644 "$assets/feuillet.desktop" -t "$app/usr/share/applications"
for size in 64 128 256 512; do
    install -Dm644 "$assets/icon-$size.png" "$app/usr/share/icons/hicolor/${size}x$size/apps/feuillet.png"
done
install -Dm644 LICENSE -t "$app/usr/share/licenses/feuillet"
# What the format looks for at the top.
install -Dm755 packaging/appimage/AppRun -t "$app"
ln -s usr/share/applications/feuillet.desktop "$app/feuillet.desktop"
ln -s usr/share/icons/hicolor/256x256/apps/feuillet.png "$app/feuillet.png"
ln -s feuillet.png "$app/.DirIcon"

mkdir -p dist
# Build machines have no FUSE to mount the tool with.
ARCH=x86_64 VERSION=$version APPIMAGE_EXTRACT_AND_RUN=1 "$work/appimagetool" --no-appstream \
    --runtime-file "$work/runtime" "$app" "dist/Feuillet-$version-x86_64.AppImage"

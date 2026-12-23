#!/bin/bash
# Makes dist/Feuillet-VERSION-universal.dmg from release binaries already built for both Apple targets.
# Usage: packaging/macos/bundle.sh VERSION   (macOS only)
set -euo pipefail
version=${1:?usage: bundle.sh VERSION}
cd "$(dirname "$0")/../.."

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/dmg/Feuillet.app/Contents"
iconset="$work/Feuillet.iconset"
mkdir -p "$app/MacOS" "$app/Resources" "$iconset" dist

for name in feuillet feuillet-tui feuillet-cli; do
  lipo -create -output "$app/MacOS/$name" \
    target/{aarch64,x86_64}-apple-darwin/release/$name
done
# The build files are large, and a CI runner's disk is small: only the binaries above are still needed.
if [ "${GITHUB_ACTIONS:-}" = true ]; then
  rm -rf target/{aarch64,x86_64}-apple-darwin
fi
sed "s/@VERSION@/$version/" packaging/macos/Info.plist > "$app/Info.plist"
plutil -lint "$app/Info.plist"
cp LICENSE "$app/Resources/"

icon() { sips -z "$1" "$1" crates/gui/assets/icon-512.png --out "$iconset/$2.png" > /dev/null; }
for size in 16 32 128 256; do
  icon $size "icon_${size}x${size}"
  icon $((size * 2)) "icon_${size}x${size}@2x"
done
icon 512 icon_512x512
iconutil -c icns -o "$app/Resources/Feuillet.icns" "$iconset"

# Ad-hoc signature: Apple silicon refuses unsigned code. It is not a Developer ID, so Gatekeeper still warns.
# The other programs first: the app's signature needs what is inside to be signed.
codesign --force --sign - "$app/MacOS/feuillet-tui" "$app/MacOS/feuillet-cli"
codesign --force --sign - "$work/dmg/Feuillet.app"

ln -s /Applications "$work/dmg/Applications"
# hdiutil's own estimate of the size can be too small ("No space left on device"). The spare room is compressed away.
content=$(du -sm "$work/dmg" | cut -f1)
size=$((content + content / 4 + 50))
echo "Content: $content MB, image before compression: $size MB. Free disk space:"
df -h "$work" dist
hdiutil create -volname Feuillet -srcfolder "$work/dmg" -size "${size}m" -format UDZO -ov \
  "dist/Feuillet-$version-universal.dmg"

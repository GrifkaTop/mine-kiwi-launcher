#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."

app_name='Mine Kiwi Launcher'
app_id='io.github.grifkatop.mine-kiwi'
version="${VERSION#v}"
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  version='0.0.0'
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
app="$work/dmg/$app_name.app"
contents="$app/Contents"
binary="$contents/MacOS/launcher"
mkdir -p "$contents/MacOS" "$contents/Resources" dist

lipo -create \
  macos-binaries/mine-kiwi-aarch64-apple-darwin/launcher \
  macos-binaries/mine-kiwi-x86_64-apple-darwin/launcher -output "$binary"
chmod 755 "$binary"
lipo -verify_arch arm64 x86_64 "$binary"

iconset="$work/AppIcon.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" packaging/mine-kiwi-icon.png \
    --out "$iconset/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" packaging/mine-kiwi-icon.png \
    --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$contents/Resources/AppIcon.icns"
cp LICENSE "$contents/Resources/LICENSE.txt"

cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>$app_name</string>
  <key>CFBundleDisplayName</key><string>$app_name</string>
  <key>CFBundleIdentifier</key><string>$app_id</string>
  <key>CFBundleExecutable</key><string>launcher</string>
  <key>CFBundleIconFile</key><string>AppIcon.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
$(cat packaging/macos/Info.plist.fragment)
</dict>
</plist>
PLIST
plutil -lint "$contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --deep --strict --verbose=2 "$app"

dmg='dist/Mine-Kiwi-Launcher-macOS.dmg'
ln -s /Applications "$work/dmg/Applications"
for attempt in 1 2 3; do
  if hdiutil create -ov -format UDZO -volname "$app_name" -srcfolder "$work/dmg" "$dmg"; then
    break
  fi
  [[ "$attempt" != 3 ]] || exit 1
  sleep 5
done
hdiutil verify "$dmg"

# The updater expects a signed app under update.app in the release archive.
mv "$app" "$work/update.app"
tar -czf dist/mine_kiwi_launcher_macos.tar.gz -C "$work" update.app
(
  cd dist
  shasum -a 256 Mine-Kiwi-Launcher-macOS.dmg mine_kiwi_launcher_macos.tar.gz \
    > Mine-Kiwi-Launcher-macOS.sha256
)

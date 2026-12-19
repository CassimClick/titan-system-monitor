#!/bin/sh
# Builds Titan.app into build/. Add --install to copy it to /Applications, or --dmg to make the
# disk image to share.
set -e
cd "$(dirname "$0")/.."
. "$HOME/.cargo/env"
[ -f icons/Titan.icns ] || { swift scripts/make-icons.swift; iconutil -c icns build/Titan.iconset -o icons/Titan.icns; }
# Keeps this Mac's folder names out of the app.
export RUSTFLAGS="--remap-path-prefix=$HOME=/build"
cargo build --release
APP=build/Titan.app
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
VERSION=${VERSION%.0} # 1.0.0 is shown as 1.0
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/titan "$APP/Contents/MacOS/Titan"
cp icons/Titan.icns "$APP/Contents/Resources/"
python3 scripts/licenses.py "$APP/Contents/Resources/Licenses.txt"
cat > "$APP/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Titan</string>
<key>CFBundleDisplayName</key><string>Titan</string>
<key>CFBundleIdentifier</key><string>com.titan.systemmonitor</string>
<key>CFBundleExecutable</key><string>Titan</string>
<key>CFBundleIconFile</key><string>Titan</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$VERSION</string>
<key>CFBundleVersion</key><string>$VERSION</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
<key>NSHumanReadableCopyright</key><string>© 2026 Cassim Mushi</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSAppleEventsUsageDescription</key><string>Titan asks Finder to move apps that need your password to the Trash.</string>
</dict></plist>
P
codesign --force --sign - "$APP"
du -sh "$APP"
if [ "$1" = "--dmg" ]; then ./scripts/dmg.sh; fi
if [ "$1" = "--install" ]; then ditto "$APP" /Applications/Titan.app && echo "Installed in /Applications"; fi

#!/bin/sh
# Packs build/Titan.app into release/Titan-<version>.dmg, with Titan's icon on the file and on the
# disk that appears when it is opened.
set -e
cd "$(dirname "$0")/.."
APP=build/Titan.app
VERSION=$(/usr/libexec/PlistBuddy -c "Print CFBundleShortVersionString" "$APP/Contents/Info.plist")
OUT="release/Titan-$VERSION.dmg"
WORK=$(mktemp -d)
DISK="$WORK/disk"
trap 'hdiutil detach -quiet "$WORK/mount" 2>/dev/null || true; rm -rf "$WORK"' EXIT
mkdir -p release "$DISK" "$WORK/mount"
chmod 755 "$DISK"
ditto "$APP" "$DISK/Titan.app"
ln -s /Applications "$DISK/Applications"
sed "s/@VERSION@/$VERSION/" scripts/how-to-install.txt > "$DISK/How to install.txt"
cp icons/Titan.icns "$DISK/.VolumeIcon.icns"
hdiutil create -quiet -volname "Titan $VERSION" -srcfolder "$DISK" -fs HFS+ -format UDRW "$WORK/rw.dmg"
# The "has a custom icon" mark can only be set on the mounted disk.
hdiutil attach -quiet -nobrowse -noautoopen -mountpoint "$WORK/mount" "$WORK/rw.dmg"
xattr -wx com.apple.FinderInfo 0000000000000000040000000000000000000000000000000000000000000000 "$WORK/mount"
hdiutil detach -quiet "$WORK/mount"
hdiutil convert -quiet -ov "$WORK/rw.dmg" -format ULFO -o "$OUT"
osascript -l JavaScript - "$PWD/icons/Titan.icns" "$PWD/$OUT" <<'JS'
ObjC.import('AppKit');
function run([icon, file]) {
  const ok = $.NSWorkspace.sharedWorkspace.setIconForFileOptions($.NSImage.alloc.initWithContentsOfFile(icon), file, 0);
  if (!ok) throw new Error('could not set the icon');
}
JS
du -h "$OUT"

#!/bin/sh
# Builds dist/AudioSlim.app for the host architecture with ffmpeg bundled at
# Contents/Resources/bin/ffmpeg, where the app looks first.
#
# ffmpeg source: $AUDIOSLIM_FFMPEG_PATH, else the ffmpeg on $PATH.
set -eu
cd "$(dirname "$0")/.."

ffmpeg_src=${AUDIOSLIM_FFMPEG_PATH:-$(command -v ffmpeg || true)}
if [ -z "$ffmpeg_src" ] || [ ! -f "$ffmpeg_src" ]; then
    echo "error: ffmpeg not found; install it (brew install ffmpeg) or set AUDIOSLIM_FFMPEG_PATH" >&2
    exit 1
fi

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
app=dist/AudioSlim.app

cargo build --release

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/bin"
cp target/release/audioslim "$app/Contents/MacOS/audioslim"
cp -L "$ffmpeg_src" "$app/Contents/Resources/bin/ffmpeg"
chmod 755 "$app/Contents/Resources/bin/ffmpeg"
iconutil -c icns ../icon.iconset -o "$app/Contents/Resources/AppIcon.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>AudioSlim</string>
    <key>CFBundleDisplayName</key><string>AudioSlim</string>
    <key>CFBundleIdentifier</key><string>it.gianpaolo.audioslim.gpui</string>
    <key>CFBundleExecutable</key><string>audioslim</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST

# Ad-hoc signature so the bundle is internally consistent; not notarized.
codesign --force --sign - "$app"

echo "Built $app (ffmpeg from $ffmpeg_src)"

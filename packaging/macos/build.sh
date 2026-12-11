#!/bin/bash
# Build a local macOS app. Uses system GTK4 or the runtime in target/gtk-runtime.
set -euo pipefail
cd "$(dirname "$0")/../.."

if [[ "$(uname -s)" != Darwin ]]; then
    echo "This script requires macOS." >&2
    exit 1
fi

if [[ -f target/gtk-runtime/env.sh ]]; then
    source target/gtk-runtime/env.sh
    # Bottles extracted locally have not run Homebrew's schema postinstall.
    target/gtk-runtime/opt/glib/bin/glib-compile-schemas \
        target/gtk-runtime/opt/gtk4/share/glib-2.0/schemas
fi
if ! pkg-config --atleast-version=4.14 gtk4; then
    echo "GTK4 is required. Install it with: brew install gtk4 pkgconf" >&2
    exit 1
fi

cargo build --locked
app="$PWD/target/QuickShot.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" target/swift-module-cache
cp target/debug/quickshot "$app/Contents/MacOS/quickshot-core"
swiftc -swift-version 5 -parse-as-library -module-cache-path "$PWD/target/swift-module-cache" \
    packaging/macos/MenuBar.swift -o "$app/Contents/MacOS/QuickShot"
python3 - "$app/Contents/Resources/runtime-env.plist" <<'PY'
import os, plistlib, sys
keys = ('XDG_DATA_DIRS', 'FONTCONFIG_FILE', 'GDK_PIXBUF_MODULE_FILE')
with open(sys.argv[1], 'wb') as output:
    plistlib.dump({key: os.environ[key] for key in keys if key in os.environ}, output)
PY
cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <key>CFBundleName</key><string>QuickShot</string>
    <key>CFBundleDisplayName</key><string>QuickShot</string>
    <key>CFBundleIdentifier</key><string>dev.quickshot.QuickShot.macos</string>
    <key>CFBundleExecutable</key><string>QuickShot</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>1.0.0</string>
    <key>CFBundleVersion</key><string>1</string>
    <key>LSMinimumSystemVersion</key><string>14.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>LSUIElement</key><true/>
</dict></plist>
PLIST
codesign --force --deep --sign "${QUICKSHOT_SIGN_IDENTITY:--}" "$app"
if [[ "${QUICKSHOT_SIGN_IDENTITY:--}" == - ]]; then
    # Local development builds need a stable requirement for TCC to identify
    # the app across rebuilds. The first grant still comes from the user.
    codesign --force --sign - \
        --requirements '=designated => identifier "dev.quickshot.QuickShot.macos"' "$app"
fi
codesign --verify --deep --strict "$app"
"$app/Contents/MacOS/quickshot-core" --version
echo "Built: $app"
echo "Open: open \"$app\""

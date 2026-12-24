#!/bin/sh
# Builds the WidgetKit extension that puts GitVerse in the macOS widget gallery.
# Needs only the Xcode Command Line Tools and the app's node_modules. Tauri runs
# this before bundling (see tauri.macos.conf.json) and copies the result into the
# app's Contents/PlugIns.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
appex="$here/build/GitVerseWidget.appex"
# Set by the Tauri CLI, so cross-compiled releases get a matching extension.
arch=${TAURI_ENV_ARCH:-$(uname -m)}
[ "$arch" = aarch64 ] && arch=arm64
version=$(sed -n 's/^ *"version": *"\([^"]*\)".*/\1/p' "$here/../tauri.conf.json" | head -1)

rm -rf "$here/build"
mkdir -p "$appex/Contents/MacOS" "$appex/Contents/Resources"
cp "$here/Info.plist" "$appex/Contents/Info.plist"
plutil -insert CFBundleShortVersionString -string "$version" "$appex/Contents/Info.plist"
# WidgetKit caches an extension by version, so give every build its own number.
plutil -insert CFBundleVersion -string "$(date +%s)" "$appex/Contents/Info.plist"

cp -R "$here/Metadata.appintents" "$appex/Contents/Resources/"
node "$here/icons.mjs" "$appex/Contents/Resources/Icons"

# Does the switching, outside the widget's sandbox (see Switcher/main.swift).
xpc="$appex/Contents/XPCServices/Switcher.xpc"
mkdir -p "$xpc/Contents/MacOS"
cp "$here/Switcher/Info.plist" "$xpc/Contents/Info.plist"
xcrun swiftc -O -module-name Switcher \
  -target "$arch-apple-macos14.0" \
  -o "$xpc/Contents/MacOS/Switcher" \
  "$here/SwitcherProtocol.swift" "$here/Switcher/main.swift"
codesign --force --options runtime --sign "${APPLE_SIGNING_IDENTITY:--}" "$xpc"

# App extensions start in NSExtensionMain rather than main.
xcrun swiftc -O -parse-as-library -application-extension \
  -module-name GitVerseWidget \
  -target "$arch-apple-macos14.0" \
  -Xlinker -e -Xlinker _NSExtensionMain \
  -o "$appex/Contents/MacOS/GitVerseWidget" \
  "$here/SwitcherProtocol.swift" "$here"/Sources/*.swift

codesign --force --options runtime --sign "${APPLE_SIGNING_IDENTITY:--}" \
  --entitlements "$here/Widget.entitlements" "$appex"

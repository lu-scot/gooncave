#!/usr/bin/env bash
set -euo pipefail

app="${1:?usage: build-share-extension.sh <app directory>}"
source_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# The share extension is built here, not through Tauri's generated project, whose layout
# belongs to Tauri. It is unsigned like the app and signed with it when the IPA is re-signed.
APPEX="$app/PlugIns/ShareExtension.appex"
mkdir -p "$APPEX"
xcrun --sdk iphoneos swiftc -O -target arm64-apple-ios16.0 -module-name ShareExtension \
  -parse-as-library -application-extension \
  -Xlinker -e -Xlinker _NSExtensionMain \
  -o "$APPEX/ShareExtension" "$source_dir/ShareExtension/ShareViewController.swift"
cp "$source_dir/ShareExtension/Info.plist" "$APPEX/Info.plist"
app_plist_value() { /usr/libexec/PlistBuddy -c "Print :$1" "$app/Info.plist"; }
# An extension must carry its app's versions and an identifier inside the app's.
/usr/libexec/PlistBuddy \
  -c "Set :CFBundleIdentifier $(app_plist_value CFBundleIdentifier).share" \
  -c "Set :CFBundleShortVersionString $(app_plist_value CFBundleShortVersionString)" \
  -c "Set :CFBundleVersion $(app_plist_value CFBundleVersion)" \
  "$APPEX/Info.plist"

xcrun lipo "$APPEX/ShareExtension" -verify_arch arm64
if codesign -dv "$APPEX/ShareExtension" >/dev/null 2>&1; then
  codesign --remove-signature "$APPEX/ShareExtension"
fi
plutil -lint "$APPEX/Info.plist"

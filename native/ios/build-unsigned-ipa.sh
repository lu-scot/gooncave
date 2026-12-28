#!/usr/bin/env bash
set -euo pipefail

output="${1:?usage: build-unsigned-ipa.sh <output.ipa> [version]}"
version="${2:-0.0.0}"
if [[ "$(uname -s)" != Darwin ]]; then
    echo "Build the native iPhone IPA on macOS with the Xcode iPhone SDK." >&2
    exit 1
fi
if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ || "$output" != *.ipa ]]; then
    echo "Use an .ipa output path and a version like 0.1.0." >&2
    exit 1
fi
output="$(cd "$(dirname "$output")" && pwd)/$(basename "$output")"
if [[ -e "$output" || -L "$output" ]]; then
    echo "Choose a new IPA output path. The destination exists." >&2
    exit 1
fi

cd "$(dirname "${BASH_SOURCE[0]}")/../.."
target=aarch64-apple-ios
sdk="$(xcrun --sdk iphoneos --show-sdk-path)"
stage="$(mktemp -d)"
trap 'rm -rf -- "$stage"' EXIT
app="$stage/Payload/GoonCave.app"
mkdir -p "$app"
cargo metadata --locked --format-version 1 --filter-platform "$target" > "$stage/metadata.json"
build_dir="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["target_directory"])' "$stage/metadata.json")"
SDKROOT="$sdk" IPHONEOS_DEPLOYMENT_TARGET=16.0 AWS_LC_SYS_CMAKE_BUILDER=1 \
    cargo build --locked --release --target "$target" -p gooncave-native --bin gooncave-native
cp "$build_dir/$target/release/gooncave-native" "$app/gooncave-native"
bash ios/scripts/build-photo-library.sh "$app/Frameworks/libGoonCavePhotos.dylib"

icon=desktop/icons/app-icon-512.png
sips --resampleHeightWidth 120 120 "$icon" --out "$app/AppIcon60@2x.png" >/dev/null
sips --resampleHeightWidth 180 180 "$icon" --out "$app/AppIcon60@3x.png" >/dev/null
sips --resampleHeightWidth 152 152 "$icon" --out "$app/AppIcon76@2x.png" >/dev/null
sips --resampleHeightWidth 167 167 "$icon" --out "$app/AppIcon83.5@2x.png" >/dev/null

python3 - "$stage/metadata.json" "$app" "$version" <<'PY'
import json
import plistlib
import shutil
import sys
from pathlib import Path

metadata, app, version = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3]
packages = {p["name"]: Path(p["manifest_path"]).parent
            for p in json.loads(metadata.read_text())["packages"]}
for package in ("gooncave-native", "makepad-widgets", "makepad-script"):
    resources = packages[package] / "resources"
    destination = app / "makepad" / package.replace("-", "_") / "resources"
    shutil.copytree(resources, destination, ignore=shutil.ignore_patterns("android"))

bundle_id = "app.gooncave.nativepreview"
with (app / "Info.plist").open("wb") as file:
    plistlib.dump({
        "CFBundleIdentifier": bundle_id,
        "CFBundleDisplayName": "GoonCave Preview",
        "CFBundleName": "GoonCave Preview",
        "CFBundleExecutable": "gooncave-native",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "CFBundleSupportedPlatforms": ["iPhoneOS"],
        "BGTaskSchedulerPermittedIdentifiers": [
            "app.gooncave.ios.refresh",
            "app.gooncave.ios.processing",
            f"{bundle_id}.continued.*",
        ],
        "UIBackgroundModes": ["fetch", "processing"],
        "CFBundleIcons": {"CFBundlePrimaryIcon": {"CFBundleIconFiles": ["AppIcon60"]}},
        "CFBundleIcons~ipad": {"CFBundlePrimaryIcon": {
            "CFBundleIconFiles": ["AppIcon60", "AppIcon76", "AppIcon83.5"]
        }},
        "MinimumOSVersion": "16.0",
        "LSRequiresIPhoneOS": True,
        "UIDeviceFamily": [1, 2],
        "UIRequiredDeviceCapabilities": ["arm64", "metal"],
        "UILaunchScreen": {},
        "NSPhotoLibraryUsageDescription": "Add the photos you select to GoonCave.",
        "NSPhotoLibraryAddUsageDescription": "Save images to your photo library.",
        "UISupportedInterfaceOrientations": [
            "UIInterfaceOrientationPortrait", "UIInterfaceOrientationLandscapeLeft",
            "UIInterfaceOrientationLandscapeRight",
        ],
        "UISupportedInterfaceOrientations~ipad": [
            "UIInterfaceOrientationPortrait", "UIInterfaceOrientationPortraitUpsideDown",
            "UIInterfaceOrientationLandscapeLeft", "UIInterfaceOrientationLandscapeRight",
        ],
    }, file)
PY

bash ios/scripts/build-share-extension.sh "$app"

for binary in "$app/gooncave-native" "$app/Frameworks/libGoonCavePhotos.dylib"; do
    xcrun lipo "$binary" -verify_arch arm64
    if codesign -dv "$binary" >/dev/null 2>&1; then
        codesign --remove-signature "$binary"
    fi
done
symbols="$(xcrun nm -gU "$app/Frameworks/libGoonCavePhotos.dylib")"
for symbol in share pick_photos delete_photos background_register transfers_register tagger_load tagger_run tagger_unload; do
    if ! grep -q " _gooncave_${symbol}$" <<< "$symbols"; then
        echo "The iPhone bridge is missing gooncave_${symbol}." >&2
        exit 1
    fi
done
plutil -lint "$app/Info.plist"
(cd "$stage" && zip -qry result.ipa Payload)
unzip -tq "$stage/result.ipa"
(set -o noclobber; cat "$stage/result.ipa" > "$output")
echo "$output"

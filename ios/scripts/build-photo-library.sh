#!/usr/bin/env bash
set -euo pipefail

output="${1:?usage: build-photo-library.sh <output.dylib>}"
sources="$(cd "$(dirname "${BASH_SOURCE[0]}")/../PhotoLibrary" && pwd)"
mkdir -p "$(dirname "$output")"
xcrun --sdk iphoneos swiftc -O -target arm64-apple-ios16.0 -module-name GoonCavePhotos \
  -parse-as-library -emit-library \
  -Xlinker -install_name -Xlinker @rpath/libGoonCavePhotos.dylib \
  -o "$output" "$sources"/{PhotoLibrary,Background,Tagger,Downloads,AppLock,GoogleSignIn}.swift

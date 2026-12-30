#!/usr/bin/env bash
# Builds target/windows-installer/GoonCave-windows-x64.exe from the release core and
# target/windows-runtime. Usage: package.sh [version, like 1.3.0]
set -euo pipefail
cd "$(dirname "$0")/../electron"

# A pull request build has no version of its own, and the installer needs a number.
version="${1:-}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || version=0.0.0
npx --no-install electron-builder --win --publish never -c.extraMetadata.version="$version"

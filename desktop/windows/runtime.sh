#!/usr/bin/env bash
# Puts in target/windows-runtime what the Windows core needs beside it: FFmpeg, and the Visual C++
# runtime that the core and ONNX Runtime load, which a new Windows does not have. Runs in Git Bash, on a computer with the Visual Studio build tools.
set -euo pipefail
cd "$(dirname "$0")/../.."

url=https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip
hash=b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl --fail --silent --show-error --location --retry 3 --output "$work/ffmpeg.zip" "$url"
echo "$hash  $work/ffmpeg.zip" | sha256sum --check --quiet
# Windows's own tar reads zip files. Git Bash has no unzip on every computer, and its tar cannot.
/c/Windows/System32/tar.exe -xf "$work/ffmpeg.zip" -C "$work"

runtime=target/windows-runtime
rm -rf "$runtime"
mkdir -p "$runtime"
cp "$work"/ffmpeg-*/bin/{ffmpeg,ffprobe}.exe "$runtime/"
cp "$work"/ffmpeg-*/LICENSE "$runtime/ffmpeg-LICENSE.txt"
# Names the source code each part was built from.
cp "$work"/ffmpeg-*/README.txt "$runtime/ffmpeg-README.txt"

if [[ -z "${VC_RUNTIME_DIR:-}" ]]; then
  studio=$("/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe" -latest -products '*' -property installationPath)
  VC_RUNTIME_DIR=$(printf '%s\n' "$(cygpath "$studio")"/VC/Redist/MSVC/*/x64/Microsoft.VC*.CRT | sort -V | tail -n1)
fi
cp "$VC_RUNTIME_DIR"/{msvcp140,msvcp140_1,vcruntime140,vcruntime140_1}.dll "$runtime/"

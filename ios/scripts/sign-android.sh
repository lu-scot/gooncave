#!/usr/bin/env bash
# Run only after building the APK. Keep signing credentials out of build scripts.
set -euo pipefail
umask 077
: "${ANDROID_HOME:?}" "${APP_STORE_B64:?}" "${APP_PASSWORD:?}"
apk=${1:?unsigned APK}
out=${2:?output directory}
tools="$ANDROID_HOME/build-tools/37.0.0"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"
printf %s "$APP_STORE_B64" | base64 -d > "$work/app.p12"
"$tools/zipalign" -P 16 -f 4 "$apk" "$work/aligned.apk"
"$tools/apksigner" sign --ks "$work/app.p12" --ks-key-alias app --ks-pass env:APP_PASSWORD \
  --out "$work/signed.apk" "$work/aligned.apk"
"$tools/apksigner" verify --print-certs "$work/signed.apk"
"$tools/zipalign" -c -P 16 4 "$work/signed.apk"
mv "$work/signed.apk" "$out/GoonCave-android.apk"

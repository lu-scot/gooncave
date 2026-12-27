#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
: "${ANDROID_HOME:?Set ANDROID_HOME to the Android SDK directory}"
: "${NDK_HOME:?Set NDK_HOME to the installed Android NDK directory}"
npm run tauri -- android init --ci --skip-targets-install
npm run tauri -- icon ../desktop/icons/app-icon.png

app=src-tauri/gen/android/app
cp -R android/res "$app/src/main/"
cp android/*.kt android/CredentialVault.java "$app/src/main/java/app/gooncave/android/"
cp android/verifier.pro "$app/"
node scripts/configure-android.mjs

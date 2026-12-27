#!/usr/bin/env bash
set -euo pipefail

export JAVA_HOME="$JAVA_HOME_21_X64"
echo "JAVA_HOME=$JAVA_HOME" >> "$GITHUB_ENV"
"$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" "platforms;android-37.0" "build-tools;37.0.0" "ndk;28.2.13676358"
echo "NDK_HOME=$ANDROID_HOME/ndk/28.2.13676358" >> "$GITHUB_ENV"
rustup target add aarch64-linux-android x86_64-linux-android
npm ci

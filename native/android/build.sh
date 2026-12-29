#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${ANDROID_HOME:?Set ANDROID_HOME to the Android SDK directory}"
: "${NDK_HOME:?Set NDK_HOME to the installed Android NDK directory}"
: "${JAVA_HOME:?Set JAVA_HOME to JDK 21}"
case "${1:-}" in
    x86_64) abi=x86_64 ;;
    aarch64) abi=arm64-v8a ;;
    *) echo "Usage: bash native/android/build.sh x86_64|aarch64" >&2; exit 2 ;;
esac
target="$1-linux-android"
sdk="$ANDROID_HOME/platforms/android-37.0/android.jar"
bin="$NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
export PATH="$JAVA_HOME/bin:$ANDROID_HOME/build-tools/37.0.0:$bin:$PATH"
test -f "$sdk" && test -x "$bin/${target}28-clang" || {
    echo 'Install Android platform 37.0 and the Linux NDK r28c. See docs/development.md.' >&2
    exit 1
}
metadata=$(cargo metadata --locked --format-version 1 --filter-platform "$target" | python3 -c '
import json,sys,pathlib
data=json.load(sys.stdin)
print(data["target_directory"])
print(next(p["version"] for p in data["packages"] if p["name"]=="rustls-platform-verifier-android"))
print(next(pathlib.Path(p["manifest_path"]).parents[1] for p in data["packages"] if p["name"]=="makepad-widgets"))
')
out=${metadata%%$'\n'*}
verifier=$(sed -n '2p' <<< "$metadata")
mp=${metadata##*$'\n'}
tool="$mp/tools/cargo_makepad"
android="$tool/src/android"
key="${target^^}"
env "CARGO_TARGET_${key//-/_}_LINKER=$bin/${target}28-clang" \
    "CC_$target=$bin/${target}28-clang" "CXX_$target=$bin/${target}28-clang++" \
    "AR_$target=$bin/llvm-ar" ANDROID_NDK_ROOT="$NDK_HOME" \
    RUSTFLAGS="${RUSTFLAGS:-} --cfg android_target=\"$1\"" \
    cargo rustc --locked -p gooncave-native --profile mobile --lib --crate-type=cdylib --target "$target"

tmp=$(mktemp -d "$out/gooncave-apk.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
mkdir -p "$tmp"/{classes,gen,lib/"$abi",res/mipmap-nodpi}
llvm-strip --strip-debug "$out/$target/mobile/libgooncave_native.so" -o "$tmp/lib/$abi/libmakepad.so"
fetch_verified() {
    local file="$out/${1##*/}"
    if ! echo "$2  $file" | sha256sum --check --status 2>/dev/null; then
        curl --fail --location --silent --show-error "$1" -o "$tmp/download"
        echo "$2  $tmp/download" | sha256sum --check
        mv "$tmp/download" "$file"
    fi
}
fetch_verified "https://raw.githubusercontent.com/rustls/rustls-platform-verifier/maven-archive/android-release-support/maven/org/rustls/rustls-platform-verifier/$verifier/rustls-platform-verifier-$verifier.aar" aa021794230fbc2f0be355999e2cf67398dd563de066a2e17001ffbd0b69101b
fetch_verified "https://repo.maven.apache.org/maven2/org/jetbrains/kotlin/kotlin-stdlib/2.3.21/kotlin-stdlib-2.3.21.jar" 6f64eac736db9434dd6925b4a518b9d1d17177652320c37916cf9ba3ce7d7d7a
# WD14 loads the C runtime by name. Match the Android app's ONNX Runtime version.
onnx_version=1.30.0
onnx_archive="onnxruntime-android-$onnx_version.aar"
fetch_verified "https://repo.maven.apache.org/maven2/com/microsoft/onnxruntime/onnxruntime-android/$onnx_version/$onnx_archive" e7fb945e402205f6db858d65bb78d2bdb0812317b383976c9e3bceb4862c73f1
unzip -p "$out/$onnx_archive" "jni/$abi/libonnxruntime.so" > "$tmp/lib/$abi/libonnxruntime.so"
unzip -q "$out/rustls-platform-verifier-$verifier.aar" classes.jar res/xml/network_security_config.xml -d "$tmp/verifier"
cp -R "$tmp/verifier/res/." "$tmp/res/"
cp -R "$android/res/." "$tmp/res/"
cp ios/android/res/values/ic_launcher_background.xml "$tmp/res/values/"
cp -R ios/android/res/mipmap-anydpi-v26 "$tmp/res/"
cp desktop/icons/app-icon-512.png "$tmp/res/mipmap-nodpi/ic_launcher_foreground.png"
aapt2 compile --dir "$tmp/res" -o "$tmp/res.zip"
aapt2 link -I "$sdk" --manifest native/android/AndroidManifest.xml --java "$tmp/gen" \
    --custom-package dev.makepad.android -o "$tmp/base.apk" "$tmp/res.zip"
javac --release 17 -classpath "$sdk" -d "$tmp/classes" \
    "$android"/java/dev/makepad/android/*.java "$tmp/gen/dev/makepad/android/R.java" \
    native/android/*.java ios/android/AudioSamples.java ios/android/CredentialVault.java
jar cf "$tmp/classes.jar" -C "$tmp/classes" .
d8 --min-api 28 --lib "$sdk" --output "$tmp" "$tmp/classes.jar" "$tmp/verifier/classes.jar" "$out/kotlin-stdlib-2.3.21.jar"
assets="$tmp/assets/makepad"
mkdir -p "$assets"/{makepad_widgets,makepad_script,gooncave_native/resources}
cp -R "$mp/widgets/resources" "$assets/makepad_widgets/"
cp -R "$mp/platform/script/resources" "$assets/makepad_script/"
cp -R native/resources/gallery "$assets/gooncave_native/resources/"
(cd "$tmp" && zip -q -r base.apk classes.dex lib assets)
zipalign -P 16 4 "$tmp/base.apk" "$tmp/aligned.apk"
apk="$out/gooncave-native-$abi.apk"
apksigner sign --ks "$tool/debug.keystore" --ks-key-alias androiddebugkey \
    --ks-pass pass:android --out "$apk" "$tmp/aligned.apk"
apksigner verify "$apk"
unzip -tqq "$apk" "lib/$abi/libonnxruntime.so"
echo "$apk"

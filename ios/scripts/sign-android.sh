#!/usr/bin/env bash
# Run only after building both packages. Keep signing credentials out of build scripts.
set -euo pipefail
umask 077
: "${ANDROID_HOME:?}" "${JAVA_HOME:?}" "${APP_STORE_B64:?}" "${UPLOAD_STORE_B64:?}"
: "${APP_PASSWORD:?}" "${UPLOAD_PASSWORD:?}" "${BUNDLE_PASSWORD:?}"
apk=${1:?unsigned APK}
bundle=${2:?unsigned AAB}
out=${3:?output directory}
tools="$ANDROID_HOME/build-tools/37.0.0"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"
printf %s "$APP_STORE_B64" | base64 -d > "$work/app.p12"
printf %s "$UPLOAD_STORE_B64" | base64 -d > "$work/upload.p12"
"$JAVA_HOME/bin/keytool" -exportcert -keystore "$work/app.p12" -storepass:env APP_PASSWORD -alias app > "$work/app.der"
"$JAVA_HOME/bin/keytool" -exportcert -keystore "$work/upload.p12" -storepass:env UPLOAD_PASSWORD -alias upload > "$work/upload.der"
for alias in app upload; do
  openssl x509 -in "$work/$alias.der" -inform DER -pubkey -noout > "$work/$alias.pub"
done
if cmp -s "$work/app.pub" "$work/upload.pub"; then
  echo "Use a separate Play upload key." >&2
  exit 1
fi
"$tools/zipalign" -P 16 -f 4 "$apk" "$work/aligned.apk"
"$tools/apksigner" sign --ks "$work/app.p12" --ks-key-alias app --ks-pass env:APP_PASSWORD \
  --out "$work/signed.apk" "$work/aligned.apk"
"$tools/apksigner" verify --print-certs "$work/signed.apk"
"$tools/zipalign" -c -P 16 4 "$work/signed.apk"
"$JAVA_HOME/bin/jarsigner" -keystore "$work/upload.p12" -storepass:env UPLOAD_PASSWORD \
  -signedjar "$work/signed.aab" "$bundle" upload
"$JAVA_HOME/bin/jarsigner" -verify -strict -keystore "$work/upload.p12" -storepass:env UPLOAD_PASSWORD "$work/signed.aab" upload
export GNUPGHOME="$work/gnupg"
mkdir -m 700 "$GNUPGHOME"
printf '%s\n' "$BUNDLE_PASSWORD" | gpg --batch --pinentry-mode loopback --passphrase-fd 0 \
  --symmetric --cipher-algo AES256 --output "$out/GoonCave-android.aab.gpg" "$work/signed.aab"
mv "$work/signed.apk" "$out/GoonCave-android.apk"

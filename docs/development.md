# Development

You need [Node.js](https://nodejs.org/) 24, [Rust](https://www.rust-lang.org/tools/install)
(the repository picks its toolchain) and [FFmpeg](https://ffmpeg.org/download.html),
with `ffmpeg` and `ffprobe` on your `PATH`.

**In the browser**

```bash
npm ci
npm ci --prefix frontend
npm run dev
```

Open `http://127.0.0.1:4100`. Put pictures and videos in `storage/library/`;
the database is in `storage/core/`. Restart the command after frontend changes.

**In the desktop window**

```bash
npm ci --prefix desktop/electron
npm run desktop
```

The window keeps its own database and library in the app's data folder. For the
Windows package see [Windows installer](core.md#windows-installer).

Settings offers only WebDAV until [#813](https://github.com/lu-scot/gooncave/issues/813)
is done. After that, to connect Google Drive a local build needs the secret of
GoonCave's Google client, which only the owner has.
Git ignores this file:

```toml
# .cargo/config.toml
[env]
GOONCAVE_GOOGLE_CLIENT_SECRET = "…"
```

The first Linux or Windows x86-64 build downloads Microsoft's ONNX Runtime (157.2 MB),
used for WD14 tagging, and checks its SHA-256.

## Updating Lu's Design

The [shared interface](styles.md#shared-components) builds from a public
GitHub archive. A fresh install needs access to codeload.github.com.
No sibling checkout or GitHub credentials are required.

After reviewing the library changes, set `revision` to the full commit ID
of the reviewed release and run these commands from the root.

```bash
npm --prefix frontend install --save-exact "https://codeload.github.com/lu-scot/lus-design/tar.gz/${revision:?set revision first}"
npm ci --prefix frontend
npm --prefix frontend run typecheck
npm --prefix frontend test
npm --prefix frontend run build
```

Commit both frontend manifests together. Check the same sample library before
and after on desktop and phone, in both modes. Compare search, selection,
media playback, shortcuts, dialogs, Back, lock and update prompts. Check
loading, empty and error states and reduced motion. The frontend unit job
checks for local copies at imported module paths. The owner requested coverage
of indirect dependencies too. The agent chose to keep the original paths in
`frontend/src/moduleNames.test.ts` so deleting an import cannot hide a copy.
Include new migrations there, including shared styles. Restore the previous pair
of manifests and reinstall to roll back. See [ADR 0020](../adr/0020-shared-interface.md).

## Android debug APK

The mobile shell lives in `ios/src-tauri`. Android reuses the React build,
the Rust library server and the bundled startup and recovery screens. Keep
Android resources in `ios/android`. Tauri regenerates `ios/src-tauri/gen`.
Gradle adds the two local WebView hosts to the network policy from the
verifier version in `Cargo.lock`. An app-only XML override would block
signed revocation lists and can cause [false certificate failures](https://github.com/rustls/rustls-platform-verifier/issues/221).
The APK check verifies both local hosts and a revocation host in the packaged policy.
Gradle packages ONNX Runtime 1.30 for each `--target` of the build: ARM64 for phones,
x86-64 for Intel and AMD Chromebooks and emulators. Native libraries are compressed, so Android extracts them at install. The APK check takes the
expected ABIs and requires `libonnxruntime.so` and compression for each one. The model downloads separately when you enable automatic tagging in Settings → Extra.

After icon generation, the preparation script applies the launcher resources
from `ios/android/res`. The 14% inset on each side keeps the face inside
Android's 66 dp safe area on a 108 dp canvas. Check both circular and
rounded-square masks when changing the shared desktop artwork.

Install Node 24, Rust via rustup, a full JDK 21 (including `javac`) and
Android SDK command-line tools. Set `JAVA_HOME` and `ANDROID_HOME` to the JDK
and SDK roots. From the repository root on Linux:

```bash
"$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" "platforms;android-37.0" "build-tools;37.0.0" "ndk;28.2.13676358"
export NDK_HOME="$ANDROID_HOME/ndk/28.2.13676358"
rustup target add aarch64-linux-android x86_64-linux-android
cd ios
npm ci
bash scripts/prepare-android.sh
npm run tauri -- android build --ci --debug --apk --target aarch64 --target x86_64
```

Find the APK under `src-tauri/gen/android/app/build/outputs/apk/`. Use an
Android 10 or later test device. A debug key cannot update a production
install signed with a different key. Use a separate test profile or emulator
with no production install. The [launch checklist](release-3.0.md) tracks
production signing and device checks. Android excludes the desktop OAuth
client even when configured locally. Drive uses Google Play services. Register an
Android OAuth client for `app.gooncave.android` and the SHA-1 of the installed
signing certificate in the Drive project. Debug builds need a separate
registration for their debug certificate. To update between trusted PR
builds, configure `ANDROID_DEBUG_STORE_B64` with a dedicated base64 Android
debug keystore (alias `androiddebugkey`, standard debug password `android`).
Keep it separate from production and personal keys. Fork builds and jobs
without the secret use a fresh runner key. Use disposable profiles for them. Check the installed certificate with
`apksigner verify --print-certs path/to/app.apk`. Test sign-in, cancellation,
loss of consent and reconnection with a dedicated Google account. WebDAV
works without Google registration.

On Android the bundled opening page waits for the native WebView to finish
loading it. During parsing, the native bridge can still identify the page as
`about:blank` and reject the first request. The page consumes the ready signal
once and requests navigation. If WebView drops the signal, the page tries
once after five seconds, the shell's usual response window. It ignores late
signals. A failed request still allows manual retry. The fallback interval
is an agent choice pending owner confirmation.
This keeps WebView's queued initial load from replacing a fast library load.
The opening page has another origin, so WebView marks this load `cross-site`.
The local server accepts it only for `GET /` as a whole document and refuses
every other cross-site request. A refusal leaves the library blank at startup.
Test a cold launch with no sites configured and check for Library and Add
files. The activity start time alone does not measure when the library appears.

## Checks

```bash
cargo test --locked -p gooncave-core
cargo clippy --locked -p gooncave-core -p gooncave-desktop --all-targets -- -D warnings
npm --prefix frontend test
npm run test:e2e
npm run test:speed # screens against their standards, see docs/speed-standards.md
npm run test:speed-tools
npm run speed:compare -- origin/main # this checkout against another commit
npm run test:desktop # needs the desktop window installed
```

[What the tests cover](testing.md) lists each suite and the checks to make
by hand. Enable the pre-commit hook with `npm run prepare`. New features go into
`core/`: see [core architecture, API and verification](core.md).

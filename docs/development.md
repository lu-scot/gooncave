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

The window keeps its own database and library in the app's data folder.

A local build syncs through WebDAV only, and Settings says so. To connect Google
Drive it needs the secret of GoonCave's Google client, which only the owner has.
Git ignores this file:

```toml
# .cargo/config.toml
[env]
GOONCAVE_GOOGLE_CLIENT_SECRET = "…"
```

The first Linux x86-64 build downloads Microsoft's ONNX Runtime (157.2 MB),
used for WD14 tagging, and checks its SHA-256.

## Android debug APK

The mobile shell lives in `ios/src-tauri`. Android reuses the React build,
the Rust library server and the bundled startup and recovery screens. Keep
Android resources in `ios/android`. Tauri regenerates `ios/src-tauri/gen`.
Gradle adds the two local WebView hosts to the network policy from the
verifier version in `Cargo.lock`. An app-only XML override would block
signed revocation lists and can cause [false certificate failures](https://github.com/rustls/rustls-platform-verifier/issues/221).
The APK check verifies both local hosts and a revocation host in the packaged policy.
Gradle packages ONNX Runtime 1.30 for both Android targets. The APK check also requires `libonnxruntime.so` for each one. The model downloads separately when you enable automatic tagging in Settings → Extra.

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
npm run tauri -- android build --ci --debug --apk --aab --target aarch64 --target x86_64
```

Find the APK under `src-tauri/gen/android/app/build/outputs/apk/` and the
debug app bundle under the sibling `bundle/` directory. Use an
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

On Android the opening page requests native navigation once its script runs.
This keeps WebView's queued initial load from replacing a fast library load.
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

**Native Rust interface on Linux**

The Makepad interface calls the Rust core directly for the Library, Explore,
account settings, and sync. The provider browser handles supported sign-in
and site requests that need a browser session.

Install the Makepad Linux build dependencies, including the development
packages for ALSA, PulseAudio, libdrm, X11, Xcursor, xkbcommon, Wayland,
OpenSSL, GTK 3 and WebKitGTK 4.1. Install the GStreamer playback,
VP9 and H.264 plugins for video. Check that `gst-inspect-1.0 h264parse`
and `gst-inspect-1.0 avdec_h264` find the H.264 parser and software decoder.
Install WebKitGTK 4.1 and GTK 3 development packages for the Linux provider
browser. The packaged executable also needs their runtime libraries and the
WebKit web and network processes. GNOME Platform 51 supplies them.
The first Cargo build downloads the pinned Makepad Git revision.
Put test images and videos in
`storage/native/library/` and run `cargo run -p gooncave-native`.
To isolate multiple test libraries, pass a dedicated directory after
`--`. The client scans its `library/` subdirectory and keeps its database
and thumbnails under `data/`. Use test directories only. The client
opens Welcome until a statistics choice is saved. A second preview using the
same library shows that it is already open. Reopening the Flatpak from the
desktop brings its existing window to the front.
In the Library grid, paste an image or media file from the clipboard with
Ctrl+V. Check that the library adds a copy and that pasting text into the
search field continues to edit that field.
The desktop shell also locks its library before opening the database. Close
earlier versions of GoonCave before testing a different build on the same data.
On Linux, point the native executable at a synthetic desktop profile to check
an upgrade and rollback. A profile containing `library.sqlite` at its root
reuses that database and its thumbnails. Native appearance files are kept in
the `data/` subdirectory. A profile containing databases in both locations
shows an error so the person can choose the intended library.

The worker scans, reads pages and decodes thumbnails outside the UI
thread. Pending decodes are limited by the number of visible tiles. The
window releases textures when tiles scroll out of view. If a scan repairs a
thumbnail, the grid updates its tile in place and reads the new thumbnail by
its cache path.
The native client uses the same folder watcher and rescan schedule as the
desktop shell. On Linux, changes to library files are picked up while the
window is open. The periodic scan also catches missed change notifications.

**Native Flatpak preview**

With `flatpak-builder`, GNOME SDK and Platform 51, and the Rust SDK extension
installed, run from the repository root:

```sh
flatpak-builder --user --install flatpak-build/native-preview \
  native/flatpak/app.gooncave.nativepreview.yml
flatpak run app.gooncave.nativepreview
```

The preview has its own app ID and stores the library under the sandbox's data
directory. Its main window uses Makepad. The Flatpak uses the GNOME runtime's
media tools and opens the desktop's file chooser portal for imports and saves. The preview
does not publish an update or migrate the installed GoonCave library.

**Native mobile development**

Pull requests changing the native client or its iPhone dependencies build an
unsigned `GoonCave-native-preview.ipa` artifact in the Native iPhone preview
job. Re-sign it before installing it on an iPhone. The preview uses
`app.gooncave.nativepreview` and keeps its data separate from GoonCave.
To build it locally on macOS with Xcode and the `aarch64-apple-ios` Rust
target installed, run `bash native/ios/build-unsigned-ipa.sh /path/to/preview.ipa`.
The legacy iPhone release build remains in the iPhone app job.
Both iPhone builds embed the same share extension. When re-signing the preview,
grant the app and its `app.gooncave.nativepreview.share` extension the same
app group. The extension saves incoming files in that group and the native
client imports completed batches when it opens or returns to the foreground.
Without a shared app group the extension reports that it cannot receive files.

The same Rust library exports the Android entry point and runs the desktop
binary. Use a separate package identifier (`app.gooncave.nativepreview`)
for Android test builds. On mobile the client uses the platform's private
data directory with a `native/` suffix and ignores command-line paths.
Site cache files go into the system cache directory under `sites/`. When the
system cache cannot be used, the app uses `data/cache/` in its private directory.
Missing private storage stops the scan. Use synthetic media only.
Under Settings → Extra → Privacy, the Android preview can protect the library
with a code, biometrics, or both. Use synthetic media on an emulator. Check
code confirmation, a wrong code, and retry after the five-attempt cooldown.
During the cooldown, the accessibility tree should report the digit count
and offer no digit actions. With the code enabled, check a cold launch, a short return from Home, and a
return after five minutes. Rotate the device with the keypad open. Check
biometric prompts with an enrolled sensor. The preview stores its own lock
state under its separate Android app ID.

To verify System appearance, keep the preview open on the Android emulator and
switch night mode with `adb shell cmd uimode night yes` and
`adb shell cmd uimode night no`. The open screen follows each change. Select
Light and switch Android back to night mode to check the explicit override.

To check the scheduled sync, connect a synthetic library to a local test
server. Open the preview once to register the job, then background the
preview and use `adb shell am kill app.gooncave.nativepreview`. Verify
that the process has stopped and run
`adb shell cmd jobscheduler run -f app.gooncave.nativepreview 1`.
Check that the job syncs without opening a window. Start the window
during a delayed response and check that it can read the same library.
Stop the scheduled pass, run it again and verify the completed changes.

Android Back closes the viewer after child controls have handled the event.
At the gallery root the system handles Back. Open a file and run
`adb shell input keyevent BACK`. Verify that the grid returns. Repeat with
the navigation drawer open and with multiple tiles selected. Each action
must leave the grid visible. Another Back at the root returns to Android.
Open a photo and a video from Explore. Back from either detail returns to
Explore, and Back from the Explore grid returns to the Library.

In a narrow portrait window, hold a tile for half a second and tap two
neighbors to form an L. Check the continuous border around the three tiles
and the gap around the unselected corner. Open Actions and press Back.
The menu should close with three tiles still selected. Scroll across the top
edge of the grid, reopen Actions and choose Select all. Verify the count
against the loaded files. Back should clear the checks and borders without
changing the scroll position.

Select two test files and add a new tag. Select both again, choose Remove tag
and type the prefix. Check that the suggestion leaves the title and close
button visible. Pick the suggestion and press Back. Verify that the keyboard
stays hidden and the dialog still contains the tag. Cancel should retain both
selected files. Repeat and confirm removal to check the tag disappears.

For the Android suggestion list, add ten tags with a shared prefix to
two test files. Choose Remove tag, type the prefix and drag the list up.
The last option should appear without moving the editor, closing the
keyboard or picking a tag. Tap the last row and check the full tag in the
field. Back should still hide the keyboard without clearing the field.

For the Android preview on Linux x86-64, use JDK 21, Python 3, curl, unzip, zip and
the SDK, NDK and Rust targets listed in the Android build instructions above.
Export `JAVA_HOME`, `ANDROID_HOME` and `NDK_HOME`. Run from the repository root.

```sh
bash native/android/build.sh x86_64
bash native/android/build.sh aarch64
```

The script finds the Makepad sources through locked Cargo metadata and builds
the Rust library for Android API 28. The `mobile` Cargo profile keeps
optimizations on: without them a phone decodes imported pictures about 15 times
slower. It compiles the preview Activity with
Makepad's Java sources because the standard APK command generates an Activity
without the combined file and folder chooser. The share receiver confirms
image and video imports and publishes complete batches in the private Inbox.
The app drains that Inbox on startup, resume, and the receiver's notification.
To check it, share one or
several media files to GoonCave, cancel once, then confirm and verify the
library updates with the app both closed and already open.
The manifest disables automatic backups. The preview reuses the app icon
and adaptive icon resources. Output is `gooncave-native-x86_64.apk` or
`gooncave-native-arm64-v8a.apk` in Cargo's target directory. Both use Makepad's
public debug key. Never distribute them or use them with personal data.

The default debug APK links a separate Rust standard library whose load
segments on the tested x86_64 toolchain have 4 KiB alignment. The mobile
profile links it into the app library instead. Check the ELF load segments
with `llvm-readelf -lW` and launch on a 16 KiB emulator. Verify that Android
shows no compatibility warning. The APK bundles the distributed Android
app's ONNX Runtime for WD14. The build verifies the downloaded AAR and checks
that the signed APK contains `lib/<abi>/libonnxruntime.so`.
Check permissions with `aapt dump permissions`
before installing. The preview requests INTERNET for manual tag refresh from saved sources.
Android previews use the Rust image reader for stills
because the system cannot execute the desktop FFmpeg tools. Android reads video
metadata and posters with MediaMetadataRetriever. Both Android clients use the
same MediaCodec audio reader when Keep the best quality compares two videos.
Check the APK with `unzip -l` for
`assets/makepad/gooncave_native/resources/gallery/bricolage.ttf`.
The script packages widget, script and gallery resources from the same source trees as the compiled code.
Verify both Library and GoonCave appear. With the emulator's on-screen
keyboard enabled, swipe up from the lens. Verify `mInputShown=false` in
`adb shell dumpsys input_method`, tap Search and type a term. The field
must remain visible above the keyboard. Press Back once and wait for
`ImeTracker` to report `onHidden`. The keyboard must remain hidden while
the filters stay open. Press Back again to return to the grid.

Test Add files with a multi-selection and a folder containing two media
files, a text file and a nested image. Only the two direct media files
should be copied. Confirm that the originals still match, then reopen the
picker. Cancel and select another folder. Check `adb shell dumpsys activity
permissions` for one persisted read grant on the last folder only.

Check MP4 and WebM files in the emulator. The video session sends decoded
frames to the widget without using an Android SurfaceTexture. Use a clip with a visible timestamp and an AAC track.
Check that a paused seek updates the picture, the clip loops, and Home
pauses the audio. On a headless emulator check the playback state with
`adb shell dumpsys audio`. This does not verify audible output.


### Native Library reference assets

The Explore welcome strip combines the three site logos from the frontend.
The font and icons under `native/resources/gallery` come from the frontend lockfile.
The SVGs are the corresponding lucide-react components rendered with
React's static markup renderer at 24 units with a white stroke for tinting.
The TTF is the Latin standard WOFF2 from @fontsource-variable/bricolage-grotesque
instantiated with fontTools at wght 800, wdth 85, opsz 28. Keep the two
license files with the assets. Compare the same indexed files in Electron
and Rust after scanning completes, using the same viewport and ordering.

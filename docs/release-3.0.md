# GoonCave 3.0 launch checklist

[Android #688](https://github.com/lu-scot/gooncave/issues/688) and
[Windows #683](https://github.com/lu-scot/gooncave/issues/683) target the
same 3.0.0 release as Linux and iPhone. The [current workflow](versioning.md)
adds Android and Windows from version 3.
Android ships as a signed GitHub APK. Google Play is not part of 3.0 and has its
own issue, [#811](https://github.com/lu-scot/gooncave/issues/811).

## 1. Android provider activation

Keep the existing Accounts flow. Do not preselect a provider or introduce a new
content switch.

- [ ] Verify on a clean install that no provider content appears before setup. Open Accounts → Add site → choose e621 or Rule34 → confirm Add. Check that backing out before confirmation leaves the site inactive.
- [ ] Repeat with a custom address and check Explore, suggestions, thumbnails, deep links and subscriptions before and after activation.
- [ ] Test an existing library on a second device. Sync transfers the enabled flag, so record what appears without local activation after sync, backup restore and offline restart.

## 2. Start signing work early

- [ ] Verify the [developer registration](https://developer.android.com/developer-verification) that Android requires for apps installed outside Play, and the countries it applies to.
- [ ] Create the owner-controlled app signing key and configure the [release secrets](versioning.md#android-signing). Keep this key for a later [Play App Signing](https://developer.android.com/studio/publish/app-signing) enrollment. A different one would force users to uninstall before moving to a Play build.
- [ ] Back up the key securely, document recovery access and restrict signing to protected release jobs. Register the shipping fingerprint for Android OAuth.
- [ ] Publish the [privacy policy](../website/privacy.html) and verify the Settings footer link.

## 3. Prove the Android app on devices

The [Android build](development.md#android-debug-apk) shares the Tauri
shell with iPhone so startup, library recovery and local navigation have
one implementation. Android WebView uses HTTP for the bundled Tauri page
and the local library. The network policy also permits HTTP to the Android
verifier's list of certificate revocation servers. These serve signed lists.
Provider requests still require HTTPS. See the [Android feature inventory](feature-inventory.md#android-development-build) for native integrations.

- [ ] Test Android 10 and a current Android release on ARM64 and x86-64. Verify [16 KB page support](https://developer.android.com/guide/practices/page-sizes) for every native library.
- [ ] Build with a pinned JDK, Gradle wrapper, Android SDK, NDK and Rust targets on a clean runner. Produce a signed installable APK.
- [ ] Start with an empty library. Import an image, play a GIF before and after downloading it, try system Back and export a backup. Repeat offline.
- [ ] Validate private SQLite and library storage, system file pickers, multi-selection of images and videos, sharing, secure token storage, browser login return and revocation. Test denied permissions and full storage.
- [ ] Open Library in portrait on a phone with a camera cutout. Compare the top of the menu button and title with the bottom of the visible status bar. Rotate left, return to portrait, rotate right and return again. Verify both controls stay below the status bar in portrait and clear the camera in landscape. Confirm the background follows the active screen.
- [ ] Exercise gallery scrolling, back navigation, playback, thumbnails, tagging and search on a real phone. Interrupt imports and sync by locking the phone and killing the process. Verify restart offline without duplicates or lost favorites.
- [ ] Test Drive and WebDAV with an existing desktop library, including conflicts, deleted files and backup restore. Record exceptions against the [feature inventory](feature-inventory.md) before promising parity.

## 4. Prove the Windows installer

A per-user installer for Windows 11 x64 on GitHub, with the Electron window and Rust
process of Linux ([ADR 0019](../adr/0019-windows-installer.md)). It is not signed in 3.0.

- [x] Package the frontend, Electron, Rust executable, FFmpeg, ffprobe and required runtimes with their notices.
- [x] Add a CI job that builds the installer, installs it, opens the Library, installs over it and removes it.
- [ ] Record what Windows shows for the downloaded installer on a clean computer.
- [ ] On a clean Windows computer check provider login, playback, sync and a locked file.
- [ ] After 3.0.0 is out, check Update and Restart from it to the next release.

## 5. Rehearse one release

| Destination | Proposed new output | Acceptance check |
| --- | --- | --- |
| GitHub draft | `GoonCave-android.apk` | Verify signature and install directly on a clean phone |
| GitHub draft | `GoonCave-windows-x64.exe` | Install, and install over it, on a clean Windows profile |

- [ ] Verify release detection for Windows paths and run the Android-only release fixture. Require the existing [suites](testing.md) and platform-specific build, install and smoke checks.
- [ ] Extend `.github/workflows/weekly-release.yml` to build all four platforms from one commit. Use the explicit 3.0.0 override only for launch. Verify Settings → Report issue on every device. Keep database, backup and sync versions independent.
- [ ] Check that the version code increases, then install a newer APK over an older one without uninstalling. Check local files, logins and sync state after the upgrade.
- [ ] Keep GitHub APK and Windows downloads on GitHub. Verify Linux Flatpak updates and iPhone installation still work.
- [ ] Block the draft on any missing or invalid package. Attach only the existing IPA and Flatpak plus the APK and installer. Record the commit, version codes, signatures and test results.
- [ ] Keep the GitHub release in draft until the owner publishes it.
- [ ] Verify public downloads. If a defect ships, preserve user data and prepare a higher-version fix from a new shared commit.

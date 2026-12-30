# GoonCave 3.0 launch checklist

[Android #688](https://github.com/lu-scot/gooncave/issues/688) and
[Windows #683](https://github.com/lu-scot/gooncave/issues/683) target the
same 3.0.0 release as Linux and iPhone. The [current workflow](versioning.md)
adds Android from version 3. Windows packaging remains a launch dependency.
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
- [ ] Validate private SQLite and library storage, system file pickers, persisted folder access, sharing, secure token storage, browser login return and revocation. Test denied permissions and full storage.
- [ ] Exercise gallery scrolling, back navigation, playback, thumbnails, tagging and search on a real phone. Interrupt imports and sync by locking the phone and killing the process. Verify restart offline without duplicates or lost favorites.
- [ ] Test Drive and WebDAV with an existing desktop library, including conflicts, deleted files and backup restore. Record exceptions against the [feature inventory](feature-inventory.md) before promising parity.

## 4. Prove the Windows installer

Proposed first target: a per-user Windows 11 x64 installer on GitHub.
Reuse the current Electron window and Rust desktop process to limit changes.
The early Tauri proposal in ADR 0004 predates the [current desktop build](development.md).
Confirm the OS range, installer format and publisher before packaging.

- [ ] Build on a clean Windows runner. Package the frontend, Electron, Rust executable, FFmpeg and ffprobe with required runtimes and redistribution notices. Decide whether to ship tagging after validating a Windows runtime against [core support](core.md).
- [ ] Choose a [Windows signing service or certificate](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options). Sign and timestamp the executables and installer. Verify publisher and signature on a clean machine. Record SmartScreen behavior.
- [ ] Install as a standard user without developer tools. Check paths with spaces and Unicode, locked files, provider login, playback, sync, application exit and process cleanup.
- [ ] Route updates to the Windows installer. Test an upgrade over a signed candidate, a failed install and uninstall. Verify the library survives and document how to remove remaining data.

## 5. Rehearse one release

| Destination | Proposed new output | Acceptance check |
| --- | --- | --- |
| GitHub draft | `GoonCave-android.apk` | Verify signature and install directly on a clean phone |
| GitHub draft | `GoonCave-windows-x64.exe` | Verify signature and upgrade on a clean Windows profile |

- [ ] Verify release detection for Windows paths and run the Android-only release fixture. Require the existing [suites](testing.md) and platform-specific build, install and smoke checks.
- [ ] Extend `.github/workflows/weekly-release.yml` to build all four platforms from one commit. Use the explicit 3.0.0 override only for launch. Verify Settings → Report issue on every device. Keep database, backup and sync versions independent.
- [ ] Check that the version code increases, then install a newer APK over an older one without uninstalling. Check local files, logins and sync state after the upgrade.
- [ ] Keep GitHub APK and Windows downloads on GitHub. Verify Linux Flatpak updates and iPhone installation still work.
- [ ] Block the draft on any missing or invalid package. Attach only the existing IPA and Flatpak plus the APK and installer. Record the commit, version codes, signatures and test results.
- [ ] Keep the GitHub release in draft until the owner publishes it.
- [ ] Verify public downloads. If a defect ships, preserve user data and prepare a higher-version fix from a new shared commit.

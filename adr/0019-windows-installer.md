# ADR 0019: Windows Ships the Electron App in a Per-User Installer

## Status

Accepted on 2026-12-30. Replaces the Windows shell and installer of
[ADR 0004](0004-flatpak-desktop-and-device-sync.md).

## Date

2026-12-30

## Context

1. ADR 0004 planned Windows as a Tauri window on WebView2. The Linux window has
   moved to Electron since, with its own hidden browser for sites that need one,
   title bar, downloads and links.
2. A new Windows computer has no FFmpeg and no Visual C++ runtime, and no package system that updates the app.
3. A running program and its libraries cannot be replaced on Windows.
4. Releases attach no checksum or metadata files.

## Decision

- **The same Electron window and Rust process as on Linux.** The package holds
  Electron, `gooncave-desktop.exe`, FFmpeg and the Visual C++ runtime that
  the core and ONNX Runtime need.
- **One NSIS installer, `GoonCave-windows-x64.exe`, for the current user.** It
  asks for no administrator, neither to install nor to update. It is tested on
  Windows 11 x64. Windows 10 is not blocked, but not tested.
- **Everything the app keeps is in `%LOCALAPPDATA%\app.gooncave.desktop`**: the
  database, the library and Electron's own data. The uninstaller leaves it.
- **The core downloads updates**, through the `Updater` trait. It takes the
  installer from GitHub's latest release and keeps it only when its size and
  SHA-256 match what GitHub's API says. Restart ends the core first; then the
  window starts the installer, which opens the new version. Closing the app instead
  leaves the installer for the next start, which runs it before opening the library.
- **The installer is not signed in 3.0.** Windows shows "Windows protected your
  PC" after a download in the browser, and Smart App Control blocks the app where
  it is on. An update downloaded by the app shows no such warning.
- **CI runs on `windows-latest`.** Every other job follows the latest image too. A
  new image that breaks the build stops the draft, not a published release.

## Alternatives rejected

- **Tauri on WebView2** makes a smaller package, but needs a second window
  process with its own hidden browser, title bar and update handling.
- **`electron-updater`** needs `latest.yml` and a block map attached to every
  release.
- **Installing when the app closes**, as `electron-updater` does. A computer turned
  off right after stops the installer between removing the old version and writing
  the new one.
- **An MSI or an install for all users** asks for an administrator at each
  update.
- **The Microsoft Store** does not accept apps for adult content (policy 11.7).
- **Signing.** Azure Artifact Signing (about 10 dollars a month) accepts only
  organizations in the EU. Certum's open source certificate (about 49 euros a
  year) shows a person's legal name. An OV certificate costs 150 to 300 dollars a
  year. A new certificate starts without reputation, so the first warning would
  stay.

## Consequences

- An installer left for the next start runs once. If it fails, the version already
  installed opens at the start after, and the update has to be downloaded again.
- The hash protects from a damaged download, not from somebody who can publish
  releases on the GitHub account.
- `appId` in `desktop/electron/electron-builder.yml` identifies the installed app.
  Changing it would install a second copy beside the first.
- FFmpeg is the GPLv3 "essentials" build of gyan.dev. Its licence and the list of
  its sources are in the installed `resources\core` folder.
- Adding a signature later needs no change to the update path.

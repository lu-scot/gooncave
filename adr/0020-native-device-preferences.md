# ADR 0020: Carry device preferences out of the web shell

## Context

The Electron and mobile WebView shells store appearance, contextual setup
choices, the Library order, Explore's unread filter, the dismissed release
notice and video sound in browser storage. A native window that opens the same library can
already read its media and database settings. It cannot see that browser
storage. Browser engines also differ in how they store it on disk.

## Decision

An updated web shell sends these known preferences to the local core on
startup and after they change. The core stores them under a device-only key
outside sync and backup. Appearance and setup stay usable in the browser storage
during the transition.

On startup, the native client materializes the two native preference files
when they are missing and creates their directory on the first native launch.
It converts the original setup timestamp from
milliseconds to seconds. If one file already exists, that file wins. An
interruption between files can retry without replacing the first file. The
Library order, Explore filter and notice use their existing native database
settings. Android Play notices keep their build number label. The native
player shares one volume and mute preference across Library and Explore.
It applies the preference before opening a video. A recorded native value
wins, including an explicit default.

A device must open a web build with this bridge before switching that
installation to the native client if these browser choices are to carry
over. The bridge and native client must open the same database. A separate
preview installation uses its own files. Rolling back leaves the original
browser choices available.

## Alternatives considered

- Read browser profile files directly. Each engine has a different storage
  format and origin mapping, and opening a live profile can conflict with
  the web shell.
- Move the preferences into synced settings. Theme and hints describe
  this device and would change other devices on their next sync.
- Require an export and import for every device. The staged bridge can
  carry these values during normal use and preserves any existing native
  choices.

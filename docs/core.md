# Rust core development

The Cargo workspace contains `gooncave-core` in `core/` and
`gooncave-desktop` in `desktop/shell/`. The core owns SQLite and the
local HTTP API. The desktop window is Electron, in `desktop/electron/`
([ADR 0004](../adr/0004-flatpak-desktop-and-device-sync.md)). It starts
`gooncave-desktop`, the core process, which embeds the built React assets and
serves them on a loopback port. The two talk over the core's stdin and stdout;
`desktop/shell/src/main.rs` lists the messages.
Closing the window quits the app: the core stops after it uploads pending
changes to the sync folder. Quitting
waits for pending core requests to finish, with a 30-second limit. Startup failures display a native dialog
with storage and running-instance recovery guidance.

The HTTP server and native foreground worker share startup maintenance and
background services through `background::CommonWorkers`. They adopt foreign
site keys, sweep and trim the site cache, refresh tag vocabulary when due,
and check older favorite links. The owner cancels its tasks on drop and
waits for cancellation during an orderly shutdown before the final sync flush.
The existing service checks determine when downloads are needed.

On Linux, opening an existing desktop profile by path uses its root database,
originals and thumbnails. Builds of the Electron shell with library locking
check the same lock. Close older desktop builds before opening their library
in the native window.
Fresh preview profiles use the database below `data/`. Native display
preferences are stored below `data/` in both layouts. Opening a profile with
databases in both locations requires choosing a profile with one database.

The native Library uses `duplicate_scan_status` and `start_duplicate_scan`
to share the HTTP duplicate scan job in process. Status includes the previous
result while a scan runs and marks completed results stale when the library
changes. Starting a running job returns `busy` with its state. The Library can
keep its current tile positions until the next visit while the scan runs.

## Android device storage and sync

The activity and the scheduled job share the same process database. Android
requests a persisted job every 15 minutes when the network is available and
battery and storage permit. Android can delay it. The job skips a focused app.
The process tracks network changes and starts queued original downloads
only on an unmetered connection. A cold wake consumes the favorites queue
without waiting for a window. An interrupted sync compares local changes
again before uploading. Foreground
and background downloads share a guard against duplicate transfers.
The native Android window and the scheduled job use the same private
database and share its file lock. The job starts the core from the Android
application context. A window that opens during a cold pass waits for that
pass to hand over the favorites queue.
See [ADR 0019](../adr/0019-native-android-background-sync.md).

New site logins, cookies, SauceNAO keys and sync credentials use a device-only
Android Keystore key. Existing test builds can still read older unsealed rows.
Saving a login again seals it. Drive requests only `drive.file` for the chosen
Google account. Reconnect in Settings if authorization expires.
The app lock uses a separate Keystore key for PIN verification. Android
covers the library until it reads the native lock state, even on a fresh
WebView origin. A cold start or five minutes away requires unlocking when
the lock is enabled. The lock does not encrypt media files.
The native Android client reads the same PIN format through its Android
bridge. An opaque Android cover stays in place until the native client has
drawn its lock screen or the device has confirmed access. The code and
biometric switches can be enabled independently in Settings → Extra → Privacy.

When Android rotates the native window, the activity recreates its drawing
surface to allocate buffers for the new window size.
The open screen and fullscreen view stay in the same activity.

## Available behavior

The app opens the gallery without login. It shows the pictures and videos
in the library folder, with thumbnails, the file detail, stars and deletion.
You can add tags and categories to files, remove tags, and search with booru
syntax. Autocomplete uses the active library's canonical tags. Appearance
stays on the device. Electron and the mobile WebView save it in browser
storage. A transition build also records appearance, setup suggestions,
Library order, Explore's unread filter, the dismissed release notice and
video volume and mute in the local SQLite database. Makepad reads that record when it first opens
the same library. See [ADR 0020](../adr/0020-native-device-preferences.md).
Extra settings, keyboard shortcuts and the blacklist are saved in SQLite. Explore searches the nine booru engines;
Accounts configures their addresses and device-only credentials. Favorites import and remote add/remove work for e621/e926, Danbooru,
Gelbooru/Rule34, FurAffinity and Szurubooru. Remote votes work on e621/e926,
Danbooru and Szurubooru. e621-type sites are read in both post formats of
their API, the wrapped v1 and the bare v2 that e621 and e926 send since
November 2026, with `mode=extended` so tags keep their categories. Subscriptions save followed searches and
FurAffinity's watchlist in one feed, synced in the background. File source matching uses Fluffle
and SauceNAO and refreshes tags from configured booru sites. Optional WD14
tagging runs on Android, iPhone and Linux x86-64 computers with AVX2. The gallery stacks visual
copies into one tile, and a confirmed duplicate policy resolves them. Device
sync through Google Drive or a WebDAV folder shares tags, stars, favorites, read marks,
sources and settings; media files are not copied yet.

The browser suite is `tests/`: `core-foundations`, `core-library` and
`gallery-scroll-restore`.

## Storage and migrations

The desktop stores its data in `app.gooncave.desktop` inside the user data
directory (`$XDG_DATA_HOME`, which the Flatpak sandbox maps to
`~/.var/app/app.gooncave.desktop/data`). The development command uses `storage/core/`.
Each contains `library.sqlite`, the `thumbnails/` cache of library files and
the `cache/` folder described in [Cache of site answers](#cache-of-site-answers).

The core embeds the SQL files in `core/migrations/`
at compile time. It applies missing migrations before serving requests,
inside one transaction, and verifies SHA-256 checksums on later starts.
An interrupted or failed upgrade rolls back that transaction. Add new
SQL files for schema changes; never change existing migration files.

Two local preview builds shipped different versions of 0052. The core
recognizes the exact second checksum only with the original 0052 SQL.
Migration 0053 creates the replacement trigger if missing. Both histories
remain intact and any other change still prevents startup.

The reference schema still has `users`, `sessions` and `user_id` foreign
keys. One internal `device-owner` row satisfies those foreign keys.
There are no login, registration or session endpoints. This row is not a
booru account and is not a synchronization identity.

## Library folder

The library is one folder: `library` inside the desktop's data directory
(`~/.var/app/app.gooncave.desktop/data/app.gooncave.desktop/library` in the
Flatpak), `storage/library/` for the development command. The core creates it
when missing and stores its path as the owner's `libraryRoot` on every start.
Earlier desktop versions kept the library in `gooncave` inside the XDG Pictures
folder. On the first start of this version, `Database::open_moving` moves those
files into the new folder and rewrites the paths in `folders`, `files` and
`favorite_items`. A rename is used when both folders are on one file system;
otherwise every file is copied, checked by size, and the old folder is deleted
only after the records point to the copies. If a copy or the rewrite of the
records fails, the files go back and the library stays in Pictures until the
next start.
The folder itself is the "Main library" folder row; each direct subfolder is
another folder row. A subfolder removed or renamed on disk loses its row and
its file rows on the next scan. There is no endpoint to add or remove
folders: create or delete a subfolder in the file manager.

The gallery reads files added to the library folder on disk. Settings has
no folder-management page, and the gallery has no manual upload controls.
The interface checks completed scans every five seconds and appends newly
discovered files after the files already shown. If the core opens the same
database with another library root, the previous root's records remain
stored but cannot be browsed, opened, uploaded into or deleted through the API.

The core scans at startup and then every minute (`library::RESCAN_INTERVAL`).
A scan imports new files, re-reads files whose size or modification time
changed, and removes rows of files that are gone. Symbolic links are skipped. Files are matched by extension: images
`jpg jpeg png gif bmp webp tif tiff avif`, videos
`mp4 mov avi mkv webm wmv flv m4v`.

Media is read with `ffmpeg` and `ffprobe`, which must be on `PATH`. The GNOME
51 runtime of the Flatpak includes both. FFmpeg decodes with at most four threads
(`DECODE_THREADS`): its default is one per processor, and each holds its own
frames. On a 22-thread computer, four 4K clips sampled at once took 1784 MiB
with the default and 755 MiB with four threads, for identical frames and
4.2 seconds instead of 3.7. Two threads took 544 MiB and 5.6 seconds.
Thumbnails fit a 400-pixel box;
pictures narrower than 1:2 are cropped to 1:2 from the top. Local GIFs get
a JPEG poster and a silent preview of up to 120 frames. Desktop encodes
VP9 WebM and iPhone encodes H.264 MP4. Android streams decoded frames into
a smaller looping GIF using the existing image library. It keeps frame delays,
limits the preview to eight seconds of frame starts and uses the same top crop
for narrow strips. The app keeps the poster if conversion fails. A GIF whose original comes back to the
device gets only the poster, so opening it does not wait for the conversion;
its tile, or a later scan, makes the missing preview from the original.
An original that comes back keeps the size, image hash and thumbnail its file
already had, so opening it does not decode the picture again; a missing or
weaker thumbnail is made from the original.
Provider downloads for GIF previews, still thumbnails and picture comparisons
use the library's private temporary directory. Android denies the app write
access to the system default `/data/local/tmp`. The downloaded source is
removed after use and a preview alone leaves the original marked remote.
The native grids reuse these previews and the same provider cache as the web
grids. They use at most six animated tiles within 64 logical pixels of the
viewport and load at most two motion previews at a time. Reduced motion keeps
the poster. Scrolling past the margin or leaving the grid releases playback
and cancels pending loads. Offline Library tiles can play cached previews or
make them from a local original.
Library tiles request the original only when Play is pressed. The tile and
the detail viewer share the native original lookup. When both hold the
same file, the worker releases its on-demand download after the last view
closes. Each playing tile has its own muted playback session.
Library and Explore attach the preview
near the viewport. The poster stays available for reduced motion and when
the video cannot play. Video files get a still frame chosen near the middle.
Photos are rotated by their EXIF orientation. The image hash is an 8×8
average hash computed by FFmpeg. A file FFmpeg cannot read gets no thumbnail; it is tried
again after the app restarts or when the file changes. A favorite without a
thumbnail gets its site's preview. If its original is on the device, the site is
asked without waiting for the sync folder.

## Duplicates

A scan compares files of the same media type whose shapes are within 3%. Each file
gets a 96×96 grayscale signature made by FFmpeg; a video gets one from three
frames spread over its length. Signatures are cached in `file_signatures`
and recomputed when the file's SHA-256 changes. Two pictures of the same size
match when their mean pixel difference is at most 0.05% and no sample differs
by more than 10 of 255 levels. Copies at different resolutions, and videos of
the same size, can also match within the wider site-preview tolerance.

The scan reads each file from disk, so it leaves out files whose original is
not on the device. On a device that does not keep every file (the iPhone by
default) Settings → Matching images links to **Keep every file** in Backup &
sync; the chosen option still applies to the whole library, a device that keeps
every file finds the copies, and its result reaches the others by sync.

On that page, **Match by thumbnail** (`duplicates.thumbnails`, after a
warning) lets the scan read the thumbnail of a picture whose original
is not on the device. A device that keeps every file compares the originals,
so there the switch is greyed out with the reason and a link to Backup & sync. A thumbnail signature is cached apart from the
original's, and a pair with a thumbnail matches only within the site-preview
tolerance. Videos stay out: one frame cannot tell two clips apart. The library
stacks these copies, but the policy leaves their group unchanged and counts it
in the run's `needsAttention`, because a thumbnail is not sure enough to delete a
file or a favorite for.

A confirmed policy keeps the largest file of each group, points the kept
favorites at it, removes favorites on other sites with `preferred_only`, and
deletes the other copies for good on every device, without the trash. A
group whose file to keep is gone or in the trash when the run reaches it is
skipped. Only the background worker applies a policy. While the policy is on, a library
change, a finished favorites sync or a new source match queues another run.
A run interrupted by closing the app is marked failed and runs again on the
next start.

## Database connections

The core opens the library database with three connections (`core/src/db.rs`):

- `Database::call` is the only one that writes. Every screen waits on it, so
  each use must be short.
- `Database::read` is for screens' slow reads, such as the gallery list.
- `Database::background_read` is for the slow reads of sync and of every other
  background job. After a start these read most of the database from the disk.

When a job holds one of the first two for more than a second, the log says for
how long and names the code.

## Sync

Settings → Backup & sync connects Google Drive or a WebDAV folder, one at a
time. `remote_folder::Folder` is the folder either way; `drive.rs` and
`webdav.rs` are the two clients, and `google.rs` signs in. A WebDAV address must use
`https://`, except on this computer or a private network address, because the
password goes with every request. The core keeps
`GoonCave/library.json.gz` there: every shared record with the time of its
last change, as described in [sync.md](sync.md). A cycle exports the shared
tables, compares them with `sync_records` (the last known state) and stamps
what changed, so writers in the core need no sync code. An SQLite update hook
marks writes to shared tables, and temporary triggers on the main connection
name the file each write touched, so a cycle compares only the records of
those files plus the small kinds that changed. The first cycle, a new active
folder, a site change or a failed stamp compares everything. The upload starts
after 5 quiet seconds. The
core reads the folder on start, after connecting and on Sync now, uploads
when it closes (the desktop shell calls `Database::upload_before_close` when its
last window closes, before shutdown blocks the main loop), writes `GoonCave/backups/<date>.json.gz` once a day and keeps
14. A write uploads the whole file to a new name
(`GoonCave/upload-<date>-<id>.tmp`) and then moves it over the old one, so an
upload cut halfway leaves the old file whole
([ADR 0006](../adr/0006-sync-uploads-move-into-place.md)). The daily backup
deletes such uploads once they are more than a day old. The move uses the old
file's ETag, so two devices uploading at once merge again instead of
overwriting each other. A failed cycle retries after a minute;
changes made meanwhile wait for that retry. Changes travel in small files
beside the sync file, which is rewritten about once a day
([ADR 0014](../adr/0014-sync-changes-as-small-files.md)). A damaged sync file is rebuilt
from the newest readable backup and this device's records.
A remote record that cannot be applied is logged and waits; the others still
apply. A synced site that changes address or engine loses the credentials
saved on this device.

The same page downloads and imports a backup file in the snapshot format. An
import counts as changes made now: it adds and updates records and never
deletes. Records of files the device lacks wait in `sync_records` and apply
when the files reach the library, with or without a connected folder.
Records that need a site removed on this device wait too. The page tells how
an import is going, and never how many records wait: that count is in the log
on Settings → Report issue.
The native preview applies the imported Trash setting without a restart.
Backup files and the folder's snapshot are read one record at a time into a
temporary table, so an import of 760,000 records stays under 100 MB. Of the
snapshot, only the records newer than this device's are then held in memory
to be saved. Waiting
records are applied 5,000 at a time, and only after the waiting records, the
files or the sites changed since the last try.

## HTTP contract

The listener binds to `127.0.0.1`. The desktop chooses an available port on
first start and saves it in the device-only `meta` table. Later starts use
that port so the browser origin, appearance and saved browsing state stay
the same. Opening the desktop app again while it runs brings its window to
the front. If another application occupies the port, startup fails with
recovery guidance; it does not silently switch origins.
The frontend and API share that origin. Host, Origin and Fetch Metadata
checks reject requests from other websites. No remote listener or CORS
allowlist is enabled.

The native update dialog uses the same release check and installer state as
these routes. Closing the notice saves the release tag on this device only.
A later release shows the notice again. The release page remains available in
Settings after dismissal. The Flatpak portal installs only the calling app.
The desktop portal is registered only for `app.gooncave.desktop`; the native
preview has a separate app ID and cannot install the desktop release.
The native dialog uses the same Markdown flow as Explore descriptions for
emphasis and HTTP(S) links. Long notes scroll inside the dialog. Tab visits
each link and brings it into view, while the footer stays visible.

| Endpoint | Behavior |
| --- | --- |
| `GET /health` | `{ "status": "ok" }` |
| `GET /report` | `{ "version", "commit", "platform", "schema", "jobs", "log", "logging" }`: the app version, the commit it was built from, the operating system and architecture, the newest database migration, one line per background job with states and counts only, and the newest 200 lines of the app log. The core keeps two files of at most 128 KiB, `app.log` and `app.log.1`, in the data folder, and removes addresses, paths, file names, quoted text, secrets and hashes before writing. With logging enabled, each run starts with a line naming the version, and a panic adds a line with its source file and line. `logging` says whether logs are on |
| `POST /report/logging` | `{ "enabled" }` → `{ "logging" }`: Logging defaults to off. Enabling it creates `log-on` in this device’s data folder. Disabling it removes that marker. Older versions only recorded opt-outs, so upgrading requires a new opt-in. Off, the app writes no line to its log and prints none to stderr; lines already in the log stay. The core discards lines before it knows the data folder. The desktop window can still print errors while the core is unavailable. What Chromium and the system print themselves is not affected |
| `POST /report/window-error` | Adds `{ "message" }` to the app log, for errors of the web page |
| `GET /device` | `{ "user": profile }`; the profile has the existing owner fields and `capabilities.library`, `capabilities.boorus`, `capabilities.favorites`, `capabilities.favoritesAutoSync`, `capabilities.subscriptions`, `capabilities.duplicates`, `capabilities.autoFavorite`, `capabilities.tagRefresh`, `capabilities.sync`, `capabilities.browserSignIn`, true in the desktop and iPhone apps, where FurAffinity and Rule34 sign-in opens a window or a sheet |
| `GET/PUT /settings/extra` | Existing boolean settings and `maxGridColumns`, an integer from 0 through 12; PUT is a partial update |
| `GET/PUT /settings/shortcuts` | `{ "bindings": { "action": "key" } }`; at most 64 entries, names and keys from 1 through 32 characters |
| `GET/PUT /settings/blacklist` | `tags` (at most 500 strings, each from 1 through 100 characters), `applyToExplore`, `applyToGallery`, `applyToSubscriptions` (off by default, also for a setting saved without it); PUT is a partial update |
| `GET /files` | `{ files, total }` with `folderId`, `mediaType`, `location` (`LOCAL` for originals on this device, or `REMOTE`), `limit` (1–1000), `offset` and `sort` (`mtime_desc`, `mtime_asc`, `rated`, `random` with an optional `seed`; default newest import first). `mtime_*` and the ties of `rated` follow `gallery_at`, the date the content first entered the library or was first made a favorite, whichever is older, or the last time it was uploaded or shared again, which is the same on every device. Each duplicate scan gives the copies it finds the oldest date among them, except content uploaded or shared again, so a copy from another site is not shown as new. `tags` supports required terms, `~` alternatives, `-` exclusions, `score:` (or `stars:`) comparisons, `parent:any` and `pool:any`; at most 60 terms and 16 KiB |
| `DELETE /files/{id}` | Deletes the file from disk, its row, read marks and an unshared thumbnail |
| `POST /files/{id}/star` | `{ "value": 1 }` gives a star, `-1` takes one back; one change per file every 24 hours, never below 0. A refused change returns HTTP 409 with the current `stars` and `nextStarAt`. Stars are stored in `file_votes`, the name synced devices share |
| `GET /files/{id}/tags` | Stored tags minus removals, derived implied tags and favorite source links |
| `POST /files/{id}/tags/manual` | Add a tag or change its manual category; normalise names and resolve aliases |
| `POST /files/{id}/tags/suppress` | Remove 1–64 canonical tag names; delete manual rows and suppress provider rows |
| `DELETE /files/{id}/tags` | Clear the file's stored tags |
| `GET /files/{id}/relations` | The parent/child group of the first post the file was saved from (its favorites) on an enabled site that has one, looked up on the booru when the panel opens; the file's own post is marked `isCurrent` |
| `GET /files/{id}/pools` | The pools of the first post this file was saved from on an enabled site that is in one |
| `GET /files/{id}/source-text` | `{ sources: [{ siteName, sourceUrl, title, description }] }`: the text of the posts this file was saved as a favorite from, read live from enabled sites. Only e621-type sites, Philomena and FurAffinity have this text |
| `GET /files/{id}/comments` | Comments of every post the file was saved from on an enabled site that publishes them, as `sources` of `{siteName, sourceUrl, comments}` with comments in the shape of `/explore/post-comments`. Posts without comments are left out. An error only when a site failed and no source has comments; `supported` is false when no site applies |
| `GET /files/{id}/site-info` | The site's facts about the first post the file was saved from (`uploader`, `postedAt`, `rating`, `score`, `favorites`, `engine`), read from `favorite_items.site_info`. Favorites sync writes it on import and every full sync refreshes it from the pages it already reads, so files saved earlier fill in without extra requests; `info` is null when none is stored |
| `GET /files/{id}/providers`, `POST /files/{id}/providers/{provider}` | Saved Fluffle/SauceNAO matches, the next automatic search, and serialized, cancellable image searches |
| `POST /files/{id}/tags/refresh`, `/matches/remove` | Refresh tags from trusted sources or remove an incorrect match and refresh remaining sources |
| `GET /sources`, `PUT /sources/settings`, `POST /sources/cancel` | Preferred sites, automatic search, progress and cancellation |
| `GET /files/{id}/content` | Streams only a recorded file inside its selected local folder, with HTTP byte ranges, ETag validation and stale If-Range recovery. `download=1` adds an attachment `Content-Disposition` |
| `GET /thumbnails/{name}` | A cached thumbnail referenced by a file in the active library. For a GIF poster, `?motion=1` serves its platform animation with byte ranges when available. |
| `GET /folders` | The library folder and its direct subfolders, with `status` (`IDLE` or `SCANNING`) and `lastScanAt`. `POST /folders` and `DELETE /folders/{id}` return HTTP 400 with guidance |
| `GET /library/version` | `{ version }`: a number that changes on every write to what the gallery shows (files, tags, stars, favorites, relations, trash, folders), from any job, sync or screen. Only a change means something; the gallery polls it every 3 seconds and refetches its files when it moves |
| `GET /library/progress` | `{ scanning, files, found, waiting, waitingFor }`: whether a library scan runs, files in the library, media files the latest walk found on disk, and synced or imported records that still wait, in all and by cause (`missingFiles`, `missingSites`, `other`). Records of files deleted here or of sites removed here do not count |
| `POST /folders/{id}/uploads` | Multipart upload, at most 500 MiB. A taken name is saved as `name (2).ext`, `name (3).ext`…, and a name longer than 255 bytes is shortened to fit. Each file is refused when its type is unsupported or its bytes do not match its extension. Up to four files are processed at once; `rejected` is not in upload order |
| `POST /read-marks`, `DELETE /read-marks?scope=` | Scope `file`, `post` or `opened` (a file opened in the Library); 1–500 keys of 1–256 characters. For `post`, optional `posts` maps a key to the post Explore showed; the core keeps its own fields (no tags), and a copy that is not that post is left out of History |
| `GET /read-marks/history?sites=&cursor=&limit=` | Read posts that have a saved copy and files opened in the Library (`siteId` `library`), newest first: `{posts, nextCursor}`; `limit` 1–100, default 40; posts of deleted sites are skipped |
| `GET /tags/suggest` | `{ suggestions: [{ tag, files }] }`; normalised `q`, `limit` 1–50 (default 10), `scope=library` or `vocabulary`. Library suggestions count active files, exclude removed tags and rank prefix matches first |
| `GET/POST /booru-sites`, `PUT/DELETE /booru-sites/{id}` | Manage up to 32 public sites, listed by name (A to Z, case ignored; Explore and source matching use the same order). A new site has Automatic sync and Auto-favorite source matches on unless the request turns them off. Responses expose only whether API keys and sessions are saved, and `access`: what the site last answered, kept in `site_access` from Explore searches, favorite changes, refused favorites syncs and `/test`, over what the saved credentials show (a missing credential wins). Only answers about the account count: an outage, a lost connection, a post the site no longer has or a search it finds too long changes nothing, and an answer that arrives after the site's address or credentials changed is dropped. Saving the address, engine or credentials, here or through sync, forgets them (see `/test`). `DELETE` also removes the library posts linked to the site; `?downloaded=keep` (default) keeps files downloaded on this device, `?downloaded=delete` deletes them |
| `GET /booru-sites/{id}/removal` | `{onlineOnly, downloaded}`: posts removing the site deletes without asking, and posts downloaded on this device; HTTP 404 for an unknown site |
| `GET /booru-sites/engines`, `POST /booru-sites/detect` | Nine engines and suggested addresses; detect known addresses or probe public APIs |
| `POST /booru-sites/{id}/test` | Checks without changing remote data, and keeps the answer for `GET /booru-sites`: one search, then the account page when a sign-in is saved, checked even when the search fails (FurAffinity needs a post from the search, so its sign-in is then `unchecked`). Returns `read`, `favorites` and `login`, each `{state, message}` with `state` `ok`, `missing` (a credential is not saved; `message` names it), `refused` (the site said no) or `unchecked` (with the reason when the site could not be reached); `favorites` and `login` are `null` for an engine without them. Rule34 or Gelbooru answering "Missing authentication" reads as `missing` with "needs your User ID and API key", not as an unexpected answer. `booru_favorites::missing` decides which credential favorites lack, for this check and for every favorites request |
| `POST /booru-sites/{id}/sign-in` | FurAffinity and Rule34 only, desktop and iPhone apps only: opens a sign-in window and returns `sessionCookie` and `username` when the person signs in, or both `null` when the window is closed; nothing is saved until the frontend sends them to `PUT /booru-sites/{id}` |
| `POST /booru-sites/{id}/tags/refresh`, `GET /booru-sites/tags/refresh`, `POST /booru-sites/tags/refresh/cancel` | Start, read or stop a re-read of the site's posts whose stored tags have no categories; `started` or `busy` with `progress`, HTTP 404 for an unknown site |
| `GET /explore/posts` | Search selected enabled sites with `tags`, `sort` (`new`, `hot`, `popular`), `window`, UTC calendar `date`, `page` (1–1000), `limit` (1–100); errors are reported per site. FurAffinity answers with its own page size whatever `limit` asks, and every post of it is returned. Posts from e621-type sites and Philomena carry `description`, so opening one asks the site nothing for it; `/explore/post-text` remains for the others; e621 posts also carry `commentCount`, and a post with 0 asks nothing for its comments |
| `POST /explore/vote` | Set an up/down vote or remove the current account's vote; repeated identical requests preserve its score |
| `GET /explore/post`, `/post-tags`, `/post-text`, `/post-comments`, `/post-relations`, `/post-pools`, `/pool` | Single posts, categorized tags, descriptions, comments, related posts and pool pages in reading order. `/post-comments` lists a post's comments oldest first (`id`, `author`, `body` as the same Markdown subset, `score`, `createdAt`) for e621, Danbooru, Moebooru, Philomena and Gelbooru-type sites; `supported` is false for the others (FurAffinity, Sankaku, Shimmie, Szurubooru). `/post-text` returns the description as one Markdown subset (bold, italic, underline, strike, links, `\|\|spoiler\|\|`, nested `>` quotes); e621 DText is converted, Philomena Markdown is passed through |
| `GET /explore/media/{filename}` | Signed media links: pictures are answered whole and kept in the cache; video streams with byte ranges and is not kept. At most four FurAffinity transfers and sixteen for other sites at once, 25 MiB per image or 500 MiB per video. For a signed GIF, `motion=1` returns the platform video preview in one response, with two conversions at a time, and keeps it |
| `GET /cache` | `{ bytes }`: the size of the cache of site answers on this device |
| `GET /update` | `{ "current", "latest", "newer", "notes", "installs", "url" }`: the running version, the tag of the latest GitHub release or null when it is unknown, whether it is newer, its Markdown notes, whether this app installs updates itself, and the releases page. GitHub is asked at most once a day |
| `GET /update/install` | `{ "state": "idle" \| "installing" \| "ready" \| "notReadyYet" \| "failed" }`, with `percent` while installing. HTTP 501 where the app cannot install updates |
| `POST /update/install` | Starts the install unless one runs or has finished; answers like the GET |
| `POST /update/restart` | Closes the app and opens the installed version once, even on repeated requests; refused unless the state is `ready` |
| `PUT /device/preferences/transition` | Saves the legacy shell's device-only appearance, setup choices, Library order, Explore unread filter, dismissed release notice and video sound. Missing fields preserve their last exported values. The response is `{ "ok": true }`. |
| `GET/PUT /settings/explore` | `recentSearches`: up to 20 Explore searches, newest first, 1–2000 characters each; shared between devices |
| `POST /explore/gallery-matches` | `posts` (at most 100: `key`, signed `matchPreviewUrl`, `width`, `height`, `fileExt`) → `keys` of posts whose picture is a library favorite. Empty unless the duplicate policy is `favorite_all`; unsigned links, GIFs, videos and failed downloads are left out |
| `POST /explore/copies` | `posts` (at most 100) and `earlier` (at most 5000, the posts already in the grid), each `key`, signed `matchPreviewUrl`, `width`, `height`, `fileExt`, `uploader` → `copies`: pairs `[key, otherKey]` where a post of `posts` shows the picture of a post of `earlier` or of one before it in `posts`. Two posts of one uploader on one site are not compared. Each picture's samples are kept in the cache, so an earlier post is not downloaded again. The comparison stops after 2.5 seconds; pictures not read by then are in no pair, and the log says how many |
| `POST /explore/favorite`, `/explore/unfavorite` | Change the remote favorite and save/remove its managed local copy; body contains `siteId` and `remoteId`. Media URLs are resolved from the original post. The request is recorded in `pending_favorites` before the site is asked and cleared once the file is in the library; the core resumes rows for the same account on startup and drops one that can never be saved, such as a post the site deleted. Rows saved before the account was recorded stay in storage. Sign in to the original account and use Sync favorites to retrieve those files. Unsupported auto-voting returns `voteError` without undoing the favorite |
| `GET /favorites/sync/status`, `POST /favorites/sync`, `/favorites/sync/cancel` | Background import, bounded pagination, progress, per-site errors and cancellation; optional `providers` selects site IDs or preset keys. `deleteMissing=true` removes only managed copies after a complete, error-free remote listing, and only those a second listing, read without downloads, also lacks |
| `GET /credentials`, `PUT /credentials` | Device-only SauceNAO API key; reads return only whether a key is saved |
| `GET /settings/subscriptions`, `/settings/subscriptions/tags` | Saved searches; the full settings response also returns `artists` and first syncs each enabled FurAffinity watchlist with them (two ways), listing failed accounts in `artistErrors` (`siteId`, `siteName`, `error`) and, in `siteHits`, the ids of the enabled sites where each search and artist has results (from the newest 2000 saved posts of each site, no request; FurAffinity sites count an artist held at the last watchlist sync), and in `artistSearches` the saved searches that name one artist: a single plain tag that `tag_categories` or a library file calls an `artist`, or that neither knows. They stay searches, not followed on FurAffinity; a refresh running at that moment skips the sync |
| `PUT/POST /settings/subscriptions/tags` | Replace searches (`tags`) with PUT, or add one entry with POST: a normalized tag (`tag`) or a search kept as typed (`search`); up to 500 searches of 100 characters. POST answers `tags` and `artists`. A single plain name (no spaces, `~`, `-` or `:`) that is an artist is followed as an artist, as `POST /settings/subscriptions/artists` does: it is an `artist` in `tag_categories`, an `artist` tag of a library file, or sent with `artist: true`. Every other entry is a saved search. Tags are never watched on FurAffinity |
| `POST/DELETE /settings/subscriptions/artists` | Follow/unfollow an artist (`artist`) in GoonCave's list and return the full settings response at once, with an empty `artistErrors`; the sync to each enabled FurAffinity account (watch/unwatch, confirmed by rereading the artist page) starts after the answer, and several changes made while one sync waits share it. Artists also run as searches on the other sites. The sync runs on `GET /settings/subscriptions`, after these calls and in every refresh: a change on FurAffinity since the last sync is copied into the list, a change in GoonCave is copied to FurAffinity, and the first sync only imports. A failed account keeps the change and retries on the next sync. An artist FurAffinity does not know (HTTP 400, "This user cannot be found.") moves from the artists to the saved searches, so the boorus keep searching it; it is no sync error |
| `GET/POST/DELETE /settings/subscriptions/pools` | Followed pools of existing sites: `siteId`, `siteName`, `poolId`, `name`, `postCount`, `coverUrl`. POST/DELETE take `siteId` and `poolId`; POST reads the name, page count and first-page preview from the site (e621 and Danbooru only); up to 500 pools. Synced between devices |
| `GET /explore/subscriptions` | The saved feed, newest first: `sites`, opaque `cursor`, `limit` 1–100, `unread=1` to leave out read posts; returns `posts`, `hasMore`, `nextCursor`, `newestAt` (sort date of the first post, seconds) and `siteErrors`. Without a cursor it starts at the newest post and reads searches never read; when the saved posts do not fill the page, it syncs the searches not read in the last five minutes before reading older posts, and once the page is ready it starts that sync in the background |
| `GET /explore/subscriptions/new` | `after` (a feed's `newestAt`), `sites`, `unread=1`; returns `count`, the saved posts newer than `after` |
| `GET /explore/subscriptions/progress` | `read` and `total`: the searches the running feed sync has read and has to read, and `sites`: the names of the sites it reads; all null when no sync runs. `total` is 0 while a feed page reads older posts of `sites`. `slowSites`: the sites whose searches take more than twice their usual time on this device; `slowConnection`: every site measured, two at least, is that slow. The feed names the sites and shows the count as a progress bar while its first page waits, and names them under Show more while it reads older posts |
| `POST /duplicates/scan/start`, `GET /duplicates/scan/status`, `POST /duplicates/scan/cancel` | Background scan for visual copies. Files of one media type whose shapes are within 3% are compared; copies at different resolutions use the site-preview tolerance, and the duplicate policy keeps the largest. Optional `mediaType`, `pixelThreshold` (0–1, default 0.0005; mean difference, and no single sample may differ by more than 10 of 255 levels; two files of one size also match up to a mean of 0.01, the difference between two encodings of one picture), `sampleSize` (8–256), `videoFrames` (1–8), `maxComparisons` (1–100000). A running scan answers `busy` |
| `GET /duplicates/favorites/recheck` | `{running, percent}`: whether the one-time repair of favorite links is running and how many of the files it must settle are settled (0 to 100, kept in `favorite_link_checks`, so it survives a restart). The core starts it at launch until it has run to the end (recorded in `meta` as `favorite_links.checked`). For each library image linked from more than one post it downloads every post's preview and removes the links whose picture is not the file's (same test as `/explore/gallery-matches`). Only posts of the file's exact width and height are judged; others stay, and a file where no linked post matches keeps all its links. Posts a site would not show are tried again after 30 minutes; after 4 rounds the repair is recorded as done anyway. A stop part way resumes on the next launch, skipping settled files. It starts a file only after the app has made no request for 3 seconds, so screens the person opens are not queued behind its downloads. After each round a full favorites sync starts, so posts that lost their link are downloaded again. Posts of sites that are turned off or read through the browser engine (FurAffinity, Gelbooru) and GIF or video posts are left alone. A picture counts as the same when its sample matches the file with no sharp difference. Migrations `0029` and `0030` clear earlier checks so the repair runs again. |
| `GET/PUT /duplicates/settings` | Saved policy; PUT accepts only `{ "enabled": false }` |
| `GET/PUT /duplicates/thumbnails` | `{ "enabled": bool }`: whether scans read the thumbnail of a picture whose original is not on this device |
| `GET /sync/settings`, `PUT /sync/settings`, `DELETE /sync/settings` | Read the connected folder, connect a WebDAV folder or disconnect: `{ url, username, hasPassword, googleAccount, googleAvailable, onlyInFolder }`. `googleAccount` is set for Google Drive and `url` for WebDAV, never both. `onlyInFolder` counts the files that leave the Gallery with another folder, without those in the trash. `PUT` takes `{ url, username, password? }`, checks the folder before saving and, when `password` is left out, keeps the saved password if the address stays on the same server (scheme, host and port). The password is never returned |
| `POST /sync/google`, `GET /sync/google`, `DELETE /sync/google` | Start, follow or cancel a Google sign-in. `POST` returns `{ open }`, the page to open in the browser, or null when the iPhone shows it. The others return `{ waiting, error }`. The desktop core receives the answer on a random `127.0.0.1` port for at most 5 minutes. The folder connected before stays connected until the sign-in ends well |
| `GET /backup`, `POST /backup` | Download the backup file (`application/gzip`), or import one as the multipart field `file`: `{ applied, waiting }`, where `waiting` counts records whose file this device lacks. HTTP 400 for a damaged file or one from a newer GoonCave |
| `GET /sync/status`, `POST /sync/now` | `{ state: off\|idle\|syncing\|error, lastSyncAt, error }`; `POST /sync/now` reads the folder at once and returns HTTP 400 without a connected folder |
| `POST /duplicates/policy/preview`, `/confirm`, `/retry`, `GET /duplicates/policy/status` | Plan a policy (`favorite_all` or `preferred_only` with configured sites), confirm a preview within 15 minutes, and follow the background run. A stale preview returns HTTP 409 |
| `GET /tagging` | Device-only enable state, availability, model size, download/file progress and recovery error |
| `PUT /tagging` | `{ "enabled": true/false }`; enable the model download and backfill, or stop while keeping completed tags |
| `GET/PUT /originals` | This device's **Sync pictures and videos** choices: `{ "upload", "keepAll" }`, where PUT changes the ones it receives. GET adds `defaultKeepAll`, `folderConnected`, `localBytes` and the worker's `status` (`{}` until its first pass). A PUT also retries the originals that could not be fetched |
| `GET /originals/preview?keepAll=` | What that choice would change: `download`, `free` (at most) and `staying` (favorites whose post is gone), each `{ files, bytes }` |
| `GET/PUT /files/{id}/keep` | `{ kept, locationType }`; PUT `{ "kept": true/false }` keeps the original on this device, downloading it if missing, or lets the setting decide again |
| `POST /files/{id}/release` | The detail view closed: an original that opening it downloaded leaves this device again, unless it is kept or the device keeps every file. HTTP 204 |
| `GET /trash`, `POST /trash/{sha}/restore`, `POST /trash/empty` | `{ files, days }`, each file with `trashedAt` and `purgeAt`; restore one, or delete all for good. HTTP 400 when the file to restore is already gone |
| `GET/PUT /trash/settings` | `{ "enabled": true/false }`; GET adds `days` |

Invalid setting bodies and queries return HTTP 400. Storage failures return HTTP 500
with disk-space and permissions guidance. Features not yet implemented
return HTTP 501 instead of reporting success. Setting updates are atomic.
Saved settings are validated on read; corrupt values are reported rather
than replaced silently. Request bodies are limited to 64 KiB, except uploads and
`POST /explore/copies` (8 MiB: its 5,100 posts take about 2 MB).

## Issue reports

The native Settings screen reads the core report and changes the device-local
log setting directly. The shared logger removes addresses, file paths and
quoted text before writing to disk. When logging is off, the draft omits the
stored log. Copy report keeps the full draft. Open GitHub issue sends the draft
in the browser address so the user can review it in GitHub's form before
posting. The link leaves the oldest log lines out when they exceed GitHub's
address limit.

## Tag vocabulary and search

The first tag starts the public vocabulary import in the background. Later
imports run when the saved vocabulary is at least seven days old. The app shows
no vocabulary setting. After a failed import the next attempt waits 5 minutes,
then 15 minutes, 1 hour, 6 hours and then a day for each further failure in a
row; a successful import resets the count. Opening the app does not skip the
wait: iOS restarts the core each time the app opens. Each failure
writes a `[developer]` line with the count and the next wait to the log on
Settings → Report issue. Closing the app
cancels downloads; an interrupted import is retried on the next start.

The core streams the e621 gzip CSV exports to temporary files, builds a
separate SQLite vocabulary, and reads Danbooru aliases and implications with
cursor pagination. e621 alias names take precedence over conflicting Danbooru
rows; existing custom aliases survive. It computes all implication ancestors,
including chains across sites. Category data comes from e621, then from
Danbooru for uncategorised provider tags the export does not know. Danbooru
receives those tag names; no media is uploaded. Manual categories are preserved.

Only a complete, validated import replaces aliases, implications and categories
in one transaction, together with canonical file tags and the import timestamp.
Network or storage failures retain the previous vocabulary. Search works on
stored tag names before the first download and works offline after it.

A search term and a stored tag resolve through the same aliases. Required terms
and alternatives use indexed tag joins; exclusions also honour implications
and suppressed tags. The frontend adds the enabled gallery blacklist as
negative terms and leaves explicitly searched blacklist terms visible. Query
values are SQL parameters; malformed score terms are ignored. Imported vocabulary has a one-million-row limit per Danbooru relation
table, downloads a 256 MiB compressed limit per export, and decompressed CSV
a 1 GiB limit. An oversized or malformed source fails the refresh.

## Automatic tagging

Settings → Extra shows the download (388,733,784 bytes on Android and Linux, 388,966,594 on iPhone) before enabling WD14.
It is off by default. The model and vocabulary come from
`SmilingWolf/wd-v1-4-convnextv2-tagger-v2`, revision
`dbd4dbe553ee51feb3bc745b614fb762080e3912`; both sizes and SHA-256 hashes
are verified before loading. Downloads stream into temporary files and
replace cached files only after verification. Closing the app or stopping
tagging removes incomplete downloads. Finished downloads are reused.

Android packages Microsoft’s ONNX Runtime 1.30 for ARM64 and x86-64. The app loads it by library name and shares Linux’s CPU inference code. Only enabling tagging downloads the model.

The first Linux x86-64 build fetches Microsoft's ONNX Runtime 1.30 NuGet
package (`Microsoft.ML.OnnxRuntime`) from nuget.org, checks the package and
library hashes and embeds the Linux library and license notices. It unpacks
the bundled runtime when tagging is enabled. No Python service or separate runtime installation is needed.
The published Rust binding uses its API-30 feature with this runtime;
ONNX Runtime 1.31 changes scores on the reference images. Building needs the
157.2 MB package; a user consents to the separate 388.7 MB weights in Extra.

Files are prepared with EXIF rotation and fit within 2048 pixels. WD14 resizes
them to 448×448, with horizontal-first bicubic filtering and an 8-bit
intermediate matching Pillow, then reads BGR float32 pixels. General tags
use a 0.35 threshold; the other Python categories use 0.5. Tag sorting and
the Python service's category mapping are preserved. Video tagging uses a
frame at one second, separate from image-search previews.

One model and one file run at a time. Inference runs outside the HTTP worker.
The model loads when a file waits for tags and is released after a minute
with nothing to tag, so an idle app does not hold its memory.
Stop cancels downloads immediately; in-flight CPU work finishes without
saving its result. Completed tags and results remain. An unreadable file
shows an error and does not block the remaining files; turn tagging off and
on to retry. Videos of a format the device cannot open
(`media::unreadable_extensions`; WebM, MKV, AVI, WMV and FLV on iPhone) are not
failures: they are left out of the counts and wait until sync brings results
from a device that can open them. The same list tells the Library, as
`unreadable`, which videos get no preview from their own frames.
After 100 file failures the job stops. Restarting resumes an
enabled job and skips completed files. New files enter after the library scan.

`wd14_results` stores results, including empty results, by file SHA-256 and
model revision, with a change time. Copies reuse that result without another
inference. `wd14_applied` records which local file has received it and is not
portable. Manual tags, other source tags and suppressions are preserved.
The future sync protocol transfers `wd14_results`; it never transfers the
device-only `meta` enable flag, runtime, model cache or local applied rows.
Extra controls WD14. Only booru sites appear as preferred sites in File sources.
The native Settings screen reads the same status and changes the same local
flag as the HTTP interface. Its worker runs the shared WD14 watcher, so stopping
uses the existing cancellation path and never starts a second model. Status
refreshes every two seconds while Extra is visible and stops when the screen
closes or the app pauses.
The iPhone runs the same model through Core ML in 32-bit floats on the CPU, supplied by
the shell (`wd14_inference`) and downloaded as a 389.0 MB GitHub release asset.
Windows and other desktop targets do not have a supported tagging runtime yet.

## Verification

```sh
cargo test --locked -p gooncave-core
cargo test --locked -p gooncave-core wd14::tests::matches_python_reference_images -- --ignored
npm --prefix frontend test -- src/api.test.ts
npm run test:e2e
npm run test:desktop
```

Core integration tests use temporary SQLite databases and loopback ports.
They verify restart persistence, migrations, validation, origin checks,
media ranges, scans, thumbnails, stars, deletion, uploads, read marks, tags,
alias search, suggestions and atomic vocabulary replacement;
they need FFmpeg. Browser tests launch the Rust core with a temporary
database and a library folder holding a picture and a video. They verify
startup, saved settings, visible recovery, and opening, starring and deleting
library files.
The separate WD14 integration test explicitly downloads the pinned model
and compares three neutral images with the Python 1.30 reference: identical
tag names/categories and score differences at most 0.001. CI runs it as part
of the Rust core gate. Pixel fixtures test Pillow bicubic compatibility
without downloading model weights.

CI also builds the desktop shell with the React assets. A successful
compilation is not a substitute for testing the native window on Linux.

`tests/fixtures/core-search-reference.json` holds the expected search results
for a synthetic library. The core integration suite reads it.

## Flatpak

`desktop/flatpak/app.gooncave.desktop.yml` is the Flatpak manifest. It builds
the core inside the GNOME 51 SDK with the Rust SDK extension, adds the Electron
release and zypak, which runs Chromium's sandbox inside Flatpak's, and sets
the sandbox permissions. The
application has network access for public tag vocabulary downloads, booru
searches and media. The HTTP listener still binds only to loopback. Its
host-filesystem access is `xdg-pictures/gooncave:create`, the library folder
of earlier versions, which the first start moves into the data directory, and
`xdg-download`, where downloads such as backup exports are saved.

CI checks that the app builds on every pull request that touches the core or the
desktop shell. Only the `Weekly release` workflow makes the `.flatpak` file, which
it attaches to the release ([versioning](versioning.md)). To build and install it on this computer, install
Flatpak Builder once:

```sh
flatpak install --user flathub org.flatpak.Builder
```

Then, from the repository root, close GoonCave and run:

```sh
npm --prefix frontend run build
flatpak run org.flatpak.Builder --user --install --install-deps-from=flathub --force-clean flatpak-build desktop/flatpak/app.gooncave.desktop.yml
```

The first build downloads the GNOME 51 SDK and the Rust extension, about
3 GB. `flatpak-build/` and `.flatpak-builder/` hold the build and its cache.
`~/.cache/gooncave-flatpak-cargo/` keeps compiled Rust dependencies, so later builds
are faster. Delete it to free the space; the next build recreates it.

## Explore engines

The native search box matches pasted post links against enabled sites and
engine-specific post paths. It uses the configured site ID and post ID for
the lookup. Offline, the lookup reads saved post data. If the search text or
view changes while the lookup is in flight, its result is discarded.

When an Explore search is cancelled, the frontend stops the slow-site and
timeout timers for each request immediately. A provider that ignores the
abort signal cannot report a slow site to the next search.

FurAffinity provides New without tag search. Shimmie provides New; unsupported
Hot and Score options are excluded. Moebooru and Szurubooru approximate Hot with
score in the last day. Gelbooru approximates bounded score periods with an ID
range derived from measured upload times; a failed measurement produces a site
error instead of silently searching all time. Live provider checks, including
the accuracy of these approximations, remain in issue #288.

Philomena uses its Wilson score within the current and previous UTC day for
Hot, and score within the selected calendar period for Popular. Moebooru
requests tag categories together with posts in its version-2 API. Older
instances can still return their original post array with general tags.
Philomena's artist and character namespaces retain their groups; tags without
a recognized namespace remain general.

Votes need a username and API key in Accounts. A repeated up/down request sets
the same direction; the interface's second click deliberately removes that
vote. Danbooru removal looks up the authenticated account and deletes only its
vote record. e621 removal uses its explicit delete operation instead of
toggling a possibly stale vote. Szurubooru sets the desired score directly. Mutations
are never retried automatically after an interrupted response.

A Cloudflare browser check (`cf-mitigated: challenge`) or HTTP 429 means the
site did not run the request, and Cloudflare checks only some requests. Every
booru read and write that meets a check is sent again after 2, 5 and 12 seconds;
a 429 is not, because the site then pauses (below). A refusal that outlasts these
answers HTTP 502 with `code` `BOORU_CAPTCHA` or `BOORU_RATE_LIMITED` next to
`error`. Explore then sends a favorite again for about eight minutes after a
`BOORU_RATE_LIMITED`, and shows a `BOORU_CAPTCHA` at once: only a browser passes it.

The SQLite database is private to the device owner on Unix. API keys and session
cookies are never returned by the site endpoints or copied into media links.
The media signing key lives in device-only `meta`. Outbound reads validate and
pin public DNS addresses; redirects to another origin are refused. Previews and
samples of every site go through the core's signed `/explore/media` links, so
the cache keeps them; FurAffinity's files go through them too, because its
Cloudflare refuses a burst of requests. Other sites' files stream from their CDN. Explore also signs `colorSourceUrl`
(a page can read the pixels only of same-origin pictures) and `matchPreviewUrl`
(read by gallery matching and by the comparison of copies). Media requests through the core carry the
provider's referrer without account credentials. A site that answers 429 is
asked nothing for 5 seconds, doubled for each 429 in a row up to 5 minutes and
never shorter than its `Retry-After`: requests to it fail at once with
`BOORU_RATE_LIMITED` until then, and its next success ends the pause. A success
to a request sent before the 429 does not. Provider failures
include recovery guidance without echoing remote response bodies or secrets.

Engine tests use local HTTP fixtures with fake credentials; their loopback
exception is compiled only in unit tests. The browser tests reach a fake booru on
127.0.0.1 because `playwright.config.ts` starts the core with
`GOONCAVE_TEST_LOCAL_SITES=1`; without it, a site on this computer is refused. Run the focused checks with:

```sh
cargo test --locked -p gooncave-core --test boorus
cargo test --locked -p gooncave-core --lib booru
cargo test --locked -p gooncave-core --lib explore::tests
```

## Favorites

Accounts → Sync favorites imports files into the active library root. Gelbooru
and Rule34 need a numeric user ID and API key to import, plus a session cookie
to add or remove favorites. An add answered with a server error is sent again
after 0.5 and 1.5 seconds; the new favorite is then looked for on the first
page of the favorites list, which Rule34 can update a moment late. A removal
is confirmed by the favorites page the site answers with; the sign-in page
there means the session has ended. Neither reads the whole list. An e621 or
Danbooru add refused as a duplicate is checked with one `fav:` search.
FurAffinity needs a username and session cookie.
Szurubooru uses its token-authenticated favorites API. Other engines do not
advertise favorites support. Sites without saved account
credentials are skipped by the default import so they can still be used for browsing.

Downloads are streamed to temporary files and published only after their media
content is validated. A download stops when the site sends more than 10% over
the size it gives for the file, or when the library disk falls under 1 GiB free
(checked at the start and every 64 MiB); there is no fixed size limit. While it
downloads, the file is named `.favorite-…` with its extension, and the library
scan leaves it out; the scan removes one not written for an hour, which a stopped
download left behind. A download ends after 25
seconds without data, so a slow one goes on while data keeps coming, for up to
6 hours. API requests, writes and Explore's media still end after 25 seconds
in all. Other favorite changes do not wait for a download: when it ends, the
core takes the favorites lock and checks that the post still is a favorite
before it saves the file. Lists are read in
pages, with at most 1,000 pages per site. Repeated pages or cursors stop the
import with a recovery message. Already imported files are skipped when they
still exist; missing copies are downloaded again. FurAffinity page requests are
spaced at least one second apart. Its image hosts are not spaced: Explore loads
at most four previews at a time, retries one its CDN refuses, and lets the
webview keep every signed preview, so a grid seen before loads without asking
the booru again.

FurAffinity and Rule34 put a Cloudflare browser check in front of their pages,
which only a browser engine passes. The desktop and iPhone apps register their
browser engine with the core (Electron's on the desktop, WebKit on iPhone): requests to `www.furaffinity.net` and `rule34.xxx`
run as `fetch()` calls inside a hidden page of that site, with the saved
session cookies (`a` and `b`, or `user_id` and `pass_hash`) added to its cookie
store, and a window shows the check when Cloudflare asks the person to complete
one; on the iPhone the page's `cf-mitigated: challenge` header marks it in any language. FurAffinity's picture hosts (`t.`, `d.`, `a.furaffinity.net`) show the same check: the core downloads their files directly first and, when the host refuses with anything but a missing file or a fault of its own, fetches them the same way, from a hidden page of the file's own host, as base64. A fault (5xx) is asked again once after 2 seconds, and a host that does not answer in time is not asked again: a browser gets the same answers, and its requests run one at a time with the site's pages. When the iPhone's hidden page is refused too, other than by a fault, it opens the picture itself as a page and reads it from there. These pages are spaced at least one second apart. A load or `fetch()` of the hidden page that gets no answer in 25 seconds ends as unreachable and the hidden page starts over, so the requests queued behind it go on; the wait while the person completes a check has no limit. The hidden page loads no
pictures, fonts or other sites' scripts, except Cloudflare's check. The desktop
engine keeps its cookies in Electron's `persist:browser` session, and closes the
hidden page, with its page process, after a minute without requests or when it
moves to another site; the next request opens it again. `api.rule34.xxx`, images
and every other site still use the core's own client. Without the apps, those
pages use that client too and fail while the check is on. Accounts → Sign in to
FurAffinity or Sign in to Rule34 opens a sign-in window. It first drops the
session GoonCave's browser holds for that site, so only a new sign-in counts and
the window stays open until the person signs in. The Accounts check counts
Rule34's account page as signed in when it offers to log out, by a link or a form.
The session cookie is
the manual fallback, and line breaks pasted into it are removed.

Imported files retain the post tags and original source link. Explore uses the
remote favorite state when supplied by the site, and otherwise checks the local
favorites records. File deletion removes the remote favorite first when the
site's reverse-sync setting is enabled; a refused remote action preserves the
local file. Unfavoriting removes only the managed copy, retaining shared copies
and files moved elsewhere. The removed copy is deleted for good on every
device, without the trash.

Adding or removing a favorite during sync takes precedence over a previously
read remote page. Cancel sync keeps completed imports. Closing the app cancels the import and
cleans unfinished temporary downloads. Run Sync favorites again to continue;
existing copies are skipped. The Library's Sync favorites button starts the
same sync as Accounts.

Sites with Automatic sync on sync while the core runs: a full sync 30 seconds
after start and then every 24 hours, and a short sync every 15 minutes. A short
sync stops at the first favorites page whose posts are all in the library, so
it costs one request per site when nothing is new. Both times follow the wall
clock, so a device that slept runs the missed sync once on wake. A run is
skipped while another favorites sync is running. The setting is still stored
as `site_auto_sync_midnight` and synced as `siteAutoSyncMidnight`. Credentials stay in the device-only database
and are never sent to media hosts. Live account checks remain separate from the
fixture tests; they require the owner's account and permission for remote writes.

A full sync also notes the saved favorites the site no longer offers in
`missing_favorites`, and when it read the whole list in `favorite_listings`.
A device that does not keep every file keeps the files of those favorites
([ADR 0013](../adr/0013-keep-files-of-deleted-posts.md)). Gelbooru engines leave
deleted posts out of a page of favorites, so a page with fewer than 50 posts is
the last only when it has no link to a next one.

## File sources

Settings → File sources → Find sources automatically starts or pauses searches.
The retry schedule appears below Automatic search. In Preferred sites, tap one
or more site icons to choose what ends a search. Any site clears the selection
and dims the site buttons, which remain selectable. Any site accepts the first matching
post with tags and a source URL from an enabled site. Selecting sites keeps tags
from other matches but continues until one preferred site matches or retries run
out. If all preferred sites are unavailable, enable one in Accounts or choose Any
site. The Sources window shows qualifying matches from every site, even when
an earlier version hid them. The settings page lists enabled sites alphabetically
without counting tagged files per site.

The `automatic` flag is independent of `targets`, the list of preferred sites.
An absent flag preserves the old opt-in rule. Empty legacy targets leave search
off. Search sends a small PNG preview to Fluffle and,
when an API key is saved, SauceNAO. The key is never included in URLs or
diagnostics, and providers receive no local paths. Requests are serialized and
cancelled when the core closes.

Automatic search runs a round each second: one search with each provider that
is not paused, on the first file of its queue, and a check every 10 seconds
when nothing is due (ADR 0009). Each provider's queue holds files in their first
week, newest first, then files searched again. SauceNAO searches a file only
after Fluffle has, so its quota goes to files Fluffle could not match. Each
provider searches a file daily for a week, then 1, 2 and 4 weeks after its last
search and once more 90 days later ([ADR 0016](../adr/0016-file-source-retries.md)).
SauceNAO searches files again only while more than 20 searches of its day
are left. A file stops when all available providers have finished.
`POST /sources/search-again` requests one more round for just those stopped
files, even while automatic search is paused. It preserves the retry history
and leaves pending files on their original schedule. Manual searches remain
available. The first search of a video uses its first frame, later ones an
interior frame. SauceNAO answers say how many searches are left: with none left
in its 30-second window automatic SauceNAO searches wait 30 seconds, with none
left in the day an hour. A refusal for a request limit pauses the same way; a
provider that cannot be reached or is offline pauses for 30 seconds. Neither
search counts. A count of searches left older than a day is ignored. Pauses are saved and survive a restart. The
scheduler, the Sources window, the counts in Settings and the iPhone background
window share these rules (`source_jobs::schedule::queue`).
`GET /files/{id}/providers` also returns `nextSearch`: when the next automatic
search of the file is due, or why none is planned; with `?ahead=true`, a file
due now also gets how many files its provider searches first, which the detail
view asks for only with Debug info on. The `stopped` state means no attempts
remain. `GET /sources` counts local files with an accepted match (`matched`),
those that have stopped (`failed`), the rest (`pending`) and those due now
(`queued`). A paused file can be pending without being queued.
`PUT /sources/settings` answers with the saved settings only; the screen reads
the counts again afterwards.
SauceNAO matches require at least 90% similarity; Fluffle accepts exact matches
because its distance is relative to the other returned candidates. Before its
tags are copied, a still picture without see-through parts is compared with the
post's preview: a post of the file's shape that looks different shows another
picture, and its match is removed. A post of another shape is taken for another
crop or edit of the same picture, whose tags still apply. Each app run also copies tags once
from saved Fluffle matches that have given none yet. The most confident trusted
match per configured site supplies its tags. Failed searches
retain the last successful results. Removing a match removes its source tags
and refreshes remaining candidates. Manual tags and suppressed tags are preserved.

Refreshing tags keeps completed updates when another site fails and reports the
failure so it can be retried.

After a search, the best trusted match on a site with Auto-favorite source
matches on is favorited on that site. The favorite record points at the
library file, so the next favorites sync skips the download. A post already
recorded for that file is not favorited again.

A post the person unfavorited, directly or by deleting its file or through the
duplicate policy, is saved in `favorite_choices` as `removed`. Automatic
favoriting, Explore's "Favorite every matched copy" and the duplicate policy do
not favorite it again. Posts the policy removed with `preferred_only` are not
added back after switching to `favorite_all` either. A favorite made by the
person in GoonCave changes the row to `favorite`. One made on the site changes
it to `refavorited` once a favorites sync lists the post: the policy treats it
as a favorite, automatic favoriting still leaves it alone. The rows sync, and
the latest choice wins (see [sync.md](sync.md) and
[ADR 0007](../adr/0007-synced-favorite-choices.md)).

When the downloaded file of a removed favorite cannot be deleted, the link
between them stays, so removing the favorite again deletes the file. Until
then the post counts as removed, and the duplicate policy leaves that file out
of its groups: it neither keeps it in place of the copies nor deletes it.

Accounts → Re-fetch tags reads again, one post every 1.5 seconds, each file
tagged from that site whose tags have no categories. Nothing is removed first,
and an answer without categories keeps the stored tags. A post that fails is
counted and the run continues; Stop keeps completed updates. A disabled site is refused
with HTTP 400, so it receives no requests. Tests use neutral media, fake keys and loopback
provider fixtures; they do not verify live-provider accounts or quotas.

## Cache of site answers

The core keeps what it loaded from the sites in `<data>/cache`, or on the
iPhone in a folder of `Library/Caches`, which iOS may empty when space runs low and leaves
out of backups. One file per entry, listed in `cache_entries` with its size, type and the times it was
fetched and last used. `cache_usage` holds the total, kept by triggers.
Library thumbnails and originals are not part of it. An entry whose file is gone reads as nothing
kept.

| Data | Kept for | When the site is asked again |
| --- | --- | --- |
| Previews, samples and GIF previews (`/explore/media`) | Until evicted | Never: a signed link names one file |
| Single post (opened by link, pool pages, library detail) | Until evicted | Every time, because it says whether you favorited or voted it; the copy answers only when the site does not |
| Tags, description, related posts and pools (Explore and library detail) | Until evicted | In the background once the copy is a day old; the new answer is shown next time. A post the site removed is forgotten |
| Comments | Until evicted | In the background once the copy is an hour old |
| Explore search pages and pool pages | Until evicted | Always; the copy answers only when the site cannot be reached |

A post the site removed is not answered from the cache. Settings → Extra
limits the cache to 1, 3 (default), 5 or 10 GB, or leaves it unlimited
(`extra.cacheLimitGb`, 0 for unlimited; it stays on the device). After every
write, at start and when the limit changes, a cache over its limit removes
the entries used least recently until it holds 90% of the limit. An entry's
file is written before its row and removed before it, so a crash leaves at
most a row without a file, which the next read forgets.

Without a network the app still asks the core for Explore, Subscriptions and
Pools. The native client reads saved pool pages directly when offline. A page
with nothing kept asks to reconnect. If a pool page contains a post outside
its ordered list, the core returns an error for that page.

Opening a post in Explore also asks for the tags, description and related
posts of the previous and next post. Pictures from the core are sent without
a cache header, so the webview does not keep a second copy.

```sh
cargo test --locked -p gooncave-core --lib cache
```

## Subscriptions

Settings → Subscriptions stores searches on this device and mirrors each enabled
FurAffinity account's watchlist, read to its last page: an artist missing from
it counts as unwatched, so a page that cannot be read fails the sync. Follow
and Unfollow change that remote account;
they require a username and session cookie in Accounts. Other sites follow
artist tags through saved searches. Search operators and compound searches stay one query; simple
tags are batched with OR on e621 (up to 40), Rule34 (up to 20) and Danbooru (up to two).
Other sites, Gelbooru included, search one tag at a time. On Danbooru the feed
first asks which plain tags have posts or are aliases there (one lookup per 100
tags, kept a day) and skips the others, so artists followed
for other sites cost no Danbooru request; a tag that gets its first post joins
within a day.
A followed pool adds the search `pool:ID` on its own site only, sent alone.
Followed pools stay on this device: each device gives a synced site its own ID.

The feed is saved on this device, not synced and not in backups (ADR 0005). A
sync reads each search newest first until it reaches the newest post it saved
before, with no limit per search or per site, eight searches at a time: four at
once on Danbooru, two on every other site. It runs when the app starts, every
15 minutes, and in the background once the feed's first page is ready; a search
synced in the last five minutes is skipped. A first page the saved posts do not
fill waits for that sync before it reads older posts, so new posts come first.
Each run moves a site's usual search time, kept on this device, a fifth of the
way towards the middle time of its searches; the feed says a site, or the
connection when every site is, answers slower than usual. A run the iPhone froze
in the background measures the freeze, so it neither warns nor moves the usual
time. The first sync of a search, after installing or after
following it, reads one page. Adding a search keeps
the posts saved before; removing one, or changing the site's address or engine,
deletes the site's saved posts and reads it again from its newest posts, because
a saved post does not record which search found it. Posts older than 365 days
are deleted.

The feed lists the saved posts by date. A search that may have older posts sets
a limit: the list stops at its oldest saved post and the feed reads that
search's next page, for at most eight seconds per feed page, so a post read
later never lands among posts already shown. e621, Danbooru and Gelbooru page by
post ID (`page=b<id>`, `id:<N`), so posts added on top do not shift the pages
below; other sites page by number and skip the posts already read. Unread only
is a database filter. Posts a sync saves while the feed is open are counted
above it and shown on request. A site that fails is reported and leaves the
feed until it is reloaded. A sync first syncs the FurAffinity watchlists; the
one every 15 minutes leaves out sites only GoonCave's browser can load. Search
paging stops at 1,000 pages with recovery guidance. Rule34 and other Gelbooru
forks send no upload time in JSON, only the time of the last edit, and
FurAffinity's inbox only the time in each thumbnail's name, which changes when
the file is replaced. So a post never shows a date later than the post above it
from the same search; a post read again keeps the date it was saved with.

The Subscriptions page always opens at the newest posts. Show more reads up to
three feed pages; while it has found no post to show, as with Unread only past
posts already read, it reads on until it finds one, the feed ends or the page
is left. While it is open, the page asks every 30 seconds how many
newer posts were saved and offers to show them. List restoration within an open
app retains the existing scroll position and cards. Favoriting a post updates
its saved copy. Settings filters searches by the sites where the feed has saved
a match; this record stays on the device.

```sh
cargo test --locked -p gooncave-core --test subscriptions
cargo test --locked -p gooncave-core --lib subscription
```

These checks use fake credentials and loopback sites. They cover saved searches,
search batching, the date order across searches, paging past the first page,
new posts waiting above an open feed, Unread only, site errors and confirmed
FurAffinity follow/unfollow. Live account
verification remains separate; the tests do not change real remote watchlists.

## Optional daily statistics

See [ADR 0017](../adr/0017-daily-activity.md). GET `/device` returns the installation choice as `user.statistics` (null until answered). PUT `/activity` saves a boolean locally. Every window reads this choice on return. The core checks it again before sending. The foreground app waits for pending iPhone lock checks and posts JSON
`true` to the local `POST /activity` after consent. Debug builds, automated
browsers and builds without an endpoint do not send remote reports. The core
waits for the initial sync when connected, skips an unchanged successful
report and limits the outgoing request to eight seconds without redirects.
A pending report gets two retries a minute apart while visible to allow
initial sync to finish. Visible sessions start a new report at UTC midnight. A pending report during the first five minutes waits until at least 00:06 UTC for cleanup before retrying. Returning to the foreground or reconnecting tries
again. No backlog of offline days is sent. The Worker returns 503 while any earlier day awaits cleanup. Check scheduled job failures and D1 quotas if this persists beyond the hourly run.

### Operator setup

The dedicated gooncave-activity Worker uses the DB binding in
`activity/wrangler.jsonc`. From `activity/`, check the personal account
with `npx wrangler whoami` before using `npx wrangler deploy`. The deployed
endpoint is `https://gooncave-activity.imagesearch.workers.dev/activity`.
For another app reuse worker.mjs and schema.sql with a separate configuration,
Worker name, schedule and database. Never reuse GoonCave's database ID.
Verify scheduled cleanup and rate limits before enabling client reporting.

After privacy approval, set the repository variable
GOONCAVE_ACTIVITY_URL to the deployed HTTPS URL ending in /activity for future
Flatpak and iPhone builds. Leaving it unset disables delivery. Disable the route
to stop previously distributed clients. Review delivery and consent separately
for [Android and Windows 3.0](release-3.0.md).

In the private D1 console run:

```sql
SELECT * FROM daily ORDER BY day DESC LIMIT 30;
```

Each linked group and each unlinked installation counts once in estimated_users.
Installations counts distinct installation codes. Multiple_installations counts
groups with two or more codes. Unlinked counts reports without a group.
A missing day means no reports were recorded. Reinstalls and separate libraries
can inflate estimates. Shared libraries and opt-outs can lower them. Devices
may report different groups until sync converges. Test aggregation and cleanup
with `node --test activity/worker.test.mjs` on Node 24.

## Native Library development

Library and online Explore share six automatic thumbnail-motion slots.
The grid retains candidates within 64 logical pixels above and below the
viewport. Leaving that range, switching pages, pausing the app or enabling
reduced motion releases the player and cancels pending work. A poster remains
visible until the first video texture arrives. GIF frames are requested one
at a time using their decoded delays, and the worker stops when its sender
is dropped. Explicit video playback replaces motion on that tile.

The experimental Rust client calls `files::list_files` directly. The HTTP
handler delegates to the same function so both clients use the same search,
trash exclusions, ordering and pagination. The native client reads 200 rows
at a time, matching the web gallery. Its tests open a temporary database
without binding a port. Run `cargo test -p gooncave-native`.

`files::saved_source_text` reads descriptions already cached for a file's
enabled source sites. It returns `None` for a missing file and an empty list
when no description or title was saved. `saved_post_text` reads the same
site-and-post cache for an Explore post. Neither operation starts a request
or refreshes stale entries. `files::load_source_text` shares the HTTP route's
online source-text loader and normal cache revalidation behavior.

On macOS with Xcode and the Rust target `aarch64-apple-ios`, run
`bash native/ios/build-unsigned-ipa.sh /absolute/path/GoonCave-preview.ipa`
from the repository root. This preview package has its own bundle identifier
and can be signed separately from the released iPhone app. The script builds
the device binary, copies Makepad resources and embeds the same Swift library
as the Tauri IPA. The package checks require an ARM64 binary and the Swift
share entry point before writing a new unsigned IPA. Use the
[physical iOS validation plan](feasibility/ios-validation.md) after signing.

Settings → Shortcuts reads and writes the shared shortcut settings in the
database. Changes apply when saved and survive restarting the app. A shortcut
applies only to its context, either the detail viewer or a confirmation
dialog. Reset defaults restores the original keys. The Settings menu omits
Shortcuts on iPhone, as in the released interface.

The native client runs the shared best-quality worker. Settings → Extra
enables it per device. Keyboard, pointer, touch and scroll activity reset
the same three-second quiet period as interactive HTTP requests.
The Android activity reports metering changes while started. Mobile
clients wait for an unmetered network before downloading videos and GIFs.
Both Android clients use the same local audio decoder so a video with sound
can be replaced only when the replacement's soundtrack matches.

The native tag menu reads normalized subscription names through
`subscription_tags`. The `set_tag_subscription` operation reuses the saved
search and artist follow rules and returns the new names after a write.
The viewer defers stars and deletes for Undo. Individual and bulk votes
update the cached count and cooldown from the core response, including
refusals. Retry processes only the failed items. Animation timers keep
running while a confirmation is open. Deletion uses the same hash
and retention checks as bulk deletion.

Explore calls `explore_sites`, `explore_search` and `explore_image` directly.
This keeps provider requests, signed media validation and caching in the
core without binding an HTTP port. The native stream keeps unshown results
per site, filters blocked and read posts and deduplicates by site and post
ID. New searches cancel the previous generation. The worker limits
concurrent preview requests to four, and the gallery retains textures
only for visible tiles. When Stack duplicate posts in Explore is on,
the stream compares verified previews with the shared copies matcher
before showing the page. A matching checksum, a source link, or a
matching preview adds the copy to the first group it matches. The
first post sets the tile's size, position, and date. The source badges
switch the active copy, and Previous and Next step between groups.

The Explore heading reads per-site totals through the same provider
operation and cache as the web renderer. Totals load alongside the first
page without delaying the grid. A site with an unknown total contributes
its loaded posts. The count adds a plus sign when more can load. Offline
searches read saved totals, and Subscriptions has no search count.
The separate Matching images policy Keep every favorite is off by default.
With that policy enabled, Explore checks newly loaded posts against the
Library's saved favorites and other copies already in the feed. Gallery
comparison runs after the page is visible in batches of at most 100 signed
previews. Explore uses the existing per-site favorite controls to send one
automatic favorite at a time. Posts already favorited, previously removed,
or unsupported by their account are skipped. A manual addition checks for
new matches. A manual removal also removes the loaded, favorited copies of
the same image. Starting a new search discards automatic work still waiting
to be sent. A write uses the original account revision, and automatic writes
read the saved policy again before contacting the provider.

Both Library and Explore crop the texture to the
tile's ratio without stretching the image. A separate cancellable task
handles the active post. Its reply must match both the search generation
and the selected post request. Native results use signed media links even
for public originals. Videos stream to a private temporary file with the
same 500 MiB limit as the web route. The player requires a local file, so
playback waits for the transfer. Closing the post drops the temporary path.

The Explore panel and stream use the same site eligibility rules. The
Score calendar uses UTC and clamps month and year steps to the last day
of shorter months. Saved queries retain spaces and operators through
`subscribe_search`. Only plain single tags and artists get pill badges.

Library and Explore share tag category order, subscription and blacklist
badges and the tag menu. Both menus centre the tag and Copy button
above the search and subscription actions. Library adds a local search
row. The separate blacklist button turns red when it would hide the tag.
Search from an Explore post keeps the selected
sites, replaces any existing form of that term and returns to New. Long
tag lists fold at 64 rem with 6 rem of tolerance. Only visible pills
receive taps, so hidden rows cannot intercept comment actions.

On opening a post, native Explore asks for detail tags when the listing
has none, has only general tags or comes from Gelbooru. FurAffinity uses
the same read for a missing original. The preview remains available while
the original loads. A signed file address supersedes the sample. An
explicitly empty description counts as known. When the listing omitted
the field, the client uses the detail response first and asks for text
separately only if still unknown. A failed text read retries once after a
second. The user can retry text or a missing original independently.

Posts with a parent or children reserve the related strip during lookup.
Visible thumbnails share the grid's download limit. A related post opens
without moving the search position. If the post is outside the feed, it
occupies a temporary slot removed before a page append or a return to the
grid. A page that includes the open post reuses its real position.
All three lookups belong to the open post, independently of media retries.

Pool navigation uses the site's ordered post IDs. A post that reports an
empty pool list needs no lookup. Open a pool by name to load its pages
in sequence. Thumbnails load for visible tiles only. Moving past a loaded
page preloads one missing post by ID. Next reuses that request. The
result stays available in the reader without adding a tile to the grid. Closing a post opened from a
pool restores the pool grid and its scroll position. Previous and Next
on the inline pool bar open another post without moving the feed anchor.
Following a pool reads its name, count and cover from the provider. The
local subscription is unique by site and pool. Unfollowing works offline.
Reversing the action updates the pending confirmation for that site and
pool in place, keeping messages for other pools intact.

Native Explore reads comments through the same provider adapters and
hourly cache as the web route. A count of zero skips the request. Otherwise
the active post starts a read when the comments section comes within 600
logical pixels of the viewport. Changing posts or leaving Explore cancels
the read. A separate post identifier keeps an older reply out of a new
detail view and lets a media retry proceed without losing the comments.
A failed read retries once after one second, matching the web client's
policy for core responses. Retry and returning to the foreground can
restart a failed read. Empty, unsupported and pending lists stay hidden.

The comment list folds after 96 rem, allowing another 6 rem before adding
Show more. Spoilers stay concealed until selected. At desktop widths of
768 logical pixels and above, overflowing post details reserve a 15-pixel
scrollbar on desktop platforms. The thumb and the media hit areas use
the same bounds when resizing. Fullscreen releases the gutter.

Opening a remote Library item resolves its original from the sync folder
or a favorite. The resolver runs asynchronously so navigation and thumbnail
loading continue while it waits. Only the current viewer generation asks
the worker to decode the result. If recovery fails, the viewer shows the
reason and lets the user retry from the same file. Desktop export and Android
sharing also recover missing originals through the core. Closing a viewer
releases a copy fetched by opening unless the device keeps it. The worker
orders opens, exports and releases for the same file so a late download
cannot leave the new view without an original.

Library details use the same `file_keep` and `set_file_keep` operations as
the HTTP routes. The worker reads the pin when a file opens unless this
device keeps every original. It ignores late reads for previous views.
Writes run off the UI thread, block repeated taps on the same content
and finish before quit. A write updates the open file only for a matching
SHA-256. The menu and shortcut use the same actions for stars, keeping
an original and deleting a file. Fullscreen moves shortcuts into More.

Library Sources reads stored provider runs through the same core operation
as the HTTP route. Opening the panel does not start a search. A manual
scan uses the existing provider jobs and reloads favorite links after the scan.
Reopening Sources joins a request already running for the same file. A reply
for another file leaves the open panel alone. For each provider the latest completed
run supplies the links even after a later failure. SauceNAO scores of at
least 90 and Fluffle scores of at least 95 use the same thresholds as tag
and duplicate matching. A favorite takes precedence over the same URL
in search results. The card strip scrolls sideways. On short screens
vertical scrolling and keyboard focus keep the scan controls reachable.
Desktop copies the local original to a chosen filename and reports a
conflict if the destination already exists. Android shares a private cache
copy through a read-only URI grant. A subsequent share clears copies older
than one day, following the original Android app's retention window.
On iPhone, the shared Swift bridge presents UIKit's share sheet for
Library originals and for Sources and Explore links. The core fetches a
remote original before presenting the sheet and validates web addresses
before sending them to UIKit. Dismissing the sheet releases the pending action.

Settings → File sources calls the same settings, retry and credential
operations as the HTTP page. A stored SauceNAO key is represented by its
presence. Disabled sites remain in the saved selection until the user
changes it. The native shell runs the shared source worker so automatic
scans and retries use the same queue and pause rules.

Explore post details route image and video taps through the same shortcut.
Favorite and Share use one button. Vote splits it into two targets and
requires a press and release on the same side. The menu excludes the
pinned action except in fullscreen, where all supported actions return
to the menu. Unsupported vote controls remain hidden.

Explore detail applies the heart immediately and waits 150 ms before
writing. Choices are keyed by site and post so a response after navigation
cannot change a different post. Additions queue by site. A rate limit
delays retries by 3, 6, 12, 25, 45, 60, 90, 120 and 120 seconds. Taking
back a waiting favorite cancels the queued addition. A change during a
write is reconciled after its reply. The core resolves the file from the
authenticated post and retries unfinished imports on the next launch.
The saved upvote preference applies only on accounts that can vote and
only when the post has no upvote. A vote failure leaves the favorite saved.
The native vote controls use the same validation and serialized provider
writes as the HTTP route. Choosing the active vote removes it. Score and
selection update immediately and revert on failure. During a favorite write,
only the last manual choice is sent after the favorite settles, and only if
it differs from the confirmed vote. Explore remembers confirmed choices
until it closes because some sites omit the account vote from search results.
New search responses keep their own score so the same vote is not added twice.

Explore sends the public post URL to Android's system chooser as plain text.
Dismissing the chooser leaves the clipboard unchanged. If the chooser cannot
open, the preview copies the link, as it does on desktop. The copy button
beside the post number always copies directly.

The native Accounts view calls the same catalog, engine detection, access
check, creation, update and removal operations as the HTTP routes. It
offers the same suggested sites and excludes presets whose site key or
host is already configured. Editing a custom address delays detection
until typing pauses for 600 ms. The check times out after eight seconds.
Changing the address or leaving the page cancels that check. Detection
results apply only to the current address and request.

The account list uses the last access status recorded by the core.
Opening an account or choosing Save and check requests an updated status.
An option change keeps the last access check. Missing credentials take
precedence over that check, and unsupported capabilities stay hidden.
The public site representation exposes credential presence flags.
Credential fields start empty. Saving leaves blank secrets unchanged, and
Clear sends an explicit null. Manual FurAffinity credentials require both
cookies of the same session. Address updates compare the stored origin
inside the write transaction and clear old secrets when the origin changes.

Removing an account shows the counts of online-only and downloaded posts
before submitting the shared removal operation. Online-only posts linked
only to that site leave the library. If downloads are affected, the
confirmation offers keeping them on this device or deleting them.

The native Subscriptions feed shares the saved pages, cursor and background
watcher with the HTTP app. Its worker checks the local count above the first
page every 30 seconds while visible and on resume. New items wait until the
reader requests them. A load reads at most three pages once a result survives
the blacklist, or continues until a result or the end when all were hidden.
Subscription settings use the shared watchlist, search and pool operations.
Removing a search records the following entries so Undo can reinsert it
before the next surviving search while preserving intervening edits.

The native viewer animates changes to and from fullscreen over 250 ms,
starting at the last displayed position even when the direction reverses.
Reduced motion switches directly to the new layout.

Library and Explore use the same picture double-tap rule. A zoomed
picture resets first. Otherwise a double tap enters fullscreen, where
the next one zooms 2.5 times at the tapped point or exits according to
`extra.doubleTap`. The visibility of the action controls is stored
separately in `extra.fullscreenActions`.

Library and Explore show native video in the file or post detail. Double-tap
the middle third to enter or leave fullscreen. The side thirds seek by
`extra.videoSkipSeconds`. The player keeps its position when the layout
changes. Exit remains available in fullscreen and More follows
`extra.fullscreenActions`. The playback bar leaves room for both buttons.
On narrow displays, the bar drops the skip button first and then the elapsed
clock to preserve the seek track. Both side gestures remain available.
Android backgrounding preserves the user's play or pause intent. When the
decoder reaches the last frame, a playing clip waits for its duration before
looping. A paused clip keeps the last frame. Closing a replacement video
opened from Best quality stops playback and returns to Extra.

When debug info is enabled, opening Extra or changing the cache limit
reads the shared cache byte counter on the native worker. Disabling debug
info hides the counter and stops requesting it.

The native cache slider uses the same limits as the core validator.
Dragging changes only a draft. Releasing the pointer or a key saves a
changed limit. Cancelling a touch discards the draft. Both clients use
`apply_settings` to trim cached site responses and media immediately
after the new limit is saved. A failed trim is logged and the next cache
write tries again.

The native worker reads `activity.consent` with the initial preferences.
Missing consent opens Welcome. Both destinations wait for the same database
write as Settings → Extra → Privacy. Declining stores false, so reopening
the app skips Welcome. The preview does not schedule activity reports.
Welcome and Settings → Appearance share the mode and accent in
`data/appearance.json` outside sync. The worker replaces the file atomically.
A failed write restores the last saved choices. The optional `hiddenSections`
array stores section IDs in the order defined by `appearanceStore.ts`.
Unknown IDs are ignored. Library skips the tag editor and its query when
Tags is hidden. Explore skips hidden comment, pool and relation requests
while retaining the metadata needed to display the media.
The local `quickActions` object accepts only actions listed for each page
in the same store. Invalid and missing choices fall back independently.
Explore moves the chosen action out of the search panel. Subscribe requires
a search and Unread only requires History tracking.
Regenerate the section list, quick actions and accent data
with `node native/scripts/generate-appearance.mjs` after frontend theme
changes and use `--check` to detect drift. The same generator converts
the tag rules in `frontend/src/app.css` to sRGB using Lightning CSS.
Library and Explore share the badge colours and switch heading colours
with the page. The detail view uses the media surface around the image
and a black background in fullscreen.

The menu and feed controls resolve the saved appearance against the
host colour scheme. The two search panels share a text field. Opening
either panel sets its text, caret and placeholder colours together.
A mouse or keyboard opening gives the field focus after the first
visible draw, when it has a focusable area. Touch waits for a tap on
the field so the keyboard leaves filter choices visible.
The empty Library and Explore feeds share the site logos and connection
button. Library exposes a separate keyboard target for importing files
where supported.

The native Settings menu opens Accounts, Subscriptions, Matching images,
Blacklist, Trash and Extra. Settings rows use the selected palette for
their background, hover and keyboard focus. Confirmation buttons use
the accent for ordinary choices and red for destructive operations.
Screen readers can open visible configured sites, use the favorites controls,
add a site, go back and read the explanations on account help buttons.
Account help is anchored to its question mark. Hover with a mouse or tap
on a touchscreen. The help panel leaves the positions of the form rows fixed.
On Linux with only a Wayland display, the app reads GNOME's text scale from
the desktop portal and applies it to the window layout. On X11 the display
DPI already includes that scale. Both use the native-size rendering buffer.
Subscriptions and Blacklist share the list editor. Its fields use the
muted surface so placeholder text stays legible in both themes. Active
targets and selected sites use the chosen accent. Close text
editing before adding individual entries. Pending writes finish before
leaving the editor. Blacklist
changes read the current settings before applying a patch. Removing a tag
retains its successors for Undo. Each visibility switch updates only its
own scope. Explore, History and the settings editor request vocabulary
completions, including tags absent from the Library. Library suggestions
remain limited to local tags.

The native worker reads the shared `explore.recentSearches` list when
opening Explore. Confirming a query or opening a result moves the trimmed
query to the front of the current stored list, keeping at most 20 entries.
The worker serializes reads and writes. Empty searches, drafts, History
and Subscriptions leave the list unchanged.

The native History feed reads the shared local history query by cursor.
Local file IDs resolve through the Library viewer. Remote entries use the
saved post snapshot. Browsing History itself does not mark cards on scroll.
Explore records a previously visible card after it passes two average row
heights above the viewport. The worker serializes queued marks before the
next History query. Disabling tracking writes the device preference and
clears post and opened-file marks in one transaction. Other scopes survive.
Subsequent writes check the preference again in the database.
Explore keeps its unread filter in device settings under the original
`imagesearch.unreadOnly.explore` key. History and disabled tracking
suspend the filter without erasing it. Browser local storage remains
separate from native preferences.

Both Android shells use the same CredentialVault Java class for Android Keystore encryption. The preview registers it before opening the database. If the key is unavailable, credential operations fail without storing plaintext.

Accounts uses the same text and caret colours as the search field.
Saved credentials appear as a masked placeholder. A theme change does
not populate the editor with the saved secret.

The native preview supports manual credentials, the enabled switch,
automatic sync and reverse sync. Changing an option saves only that
flag and keeps the credential draft and scroll position. Reverse sync
uses the shared delete operation. A refusal by the site keeps the file.
Library reads whether the owner has a configured site in the initial
preferences read. Listing, saving and removing accounts refreshes
that flag without another site request. Library and Accounts share the
same pending command and sync status. The search panel lays out the
remaining actions in rows and uses the same bounds for input and drawing.

Sync favorites queues a full manual read on enabled accounts with usable
credentials. The native worker runs the shared favorites queue once per
database alongside the same scheduler as the HTTP app. A full read
starts after 30 seconds and repeats daily. Every 15 minutes a shorter
read stops at a page with no new posts. Only enabled accounts with usable
credentials and automatic sync enabled participate. The scheduler skips
a turn if a job is running. A notification from the queue wakes the UI
for both manual and scheduled starts, including jobs that finish before
the first status read. The UI reads progress every two seconds while running, even
when Accounts closes. Cancel asks the queue to stop and retains completed
imports. Favorite retries and pending imports use a device-local account revision.
Name and options changes and a renewed API key for the same named API
account keep the revision. A different site, engine, username or favorite
session gets a new revision. The preview points to Sync favorites when
pending downloads need their original account. If the provider saved
the favorite before a local download failed, a later tap can still
remove it from the site.

The native status distinguishes cancellation from errors while
the HTTP response keeps its original error shape. Browser sign-in remains
unavailable from the native Accounts view.

Re-fetch tags asks for confirmation before starting the same paced job
as the HTTP app. Opening the account reads its progress. The native UI
checks every two seconds while the job runs and shows the counts only
on the matching account. Closing the page leaves the job running.
Stop checks the active site ID before asking the job to stop between
posts. Completed updates stay in the library. Starting again reads
only the posts still missing a complete answer.

The native Library uses installed Noto Sans on Linux and the system UI
face on other platforms. Makepad's packaged IBM Plex Sans covers startup
and missing system faces. The desktop grid uses the full window width
minus the menu and page padding, as in Electron with window controls.
The loading wave requests frames only while it is visible. Makepad's
reduced-motion flag keeps the wave centered and still.

Native detail pages rise into view over 400 ms. Settings sections slide in
and back over 400 ms, and changing a Library picture slides the next view
over 220 ms. A loaded Library or Explore still-image thumbnail flies to
its detail position when its dimensions are known. Reduced motion skips
these page transitions. The fullscreen control also animates pictures and
video playback between the detail slot and the screen edges.

The native drawer and search panel use the gesture rules from
`fingerOpening.ts` and `edgeSwipeBack.ts`. After 8 logical pixels of travel,
a drawer swipe must lead vertical movement by a factor of two. Search
requires vertical travel at least equal to horizontal travel. The drawer
counts from touch-down and the search panel from the point of recognition.
Release commits at 35% of the opening distance or at 30 pixels and 500
pixels per second. Cancellation restores the starting state. Settling
takes 120–280 ms depending on remaining travel, or 200 ms to close from
fully open. Reduced motion skips the glide. The keyboard resizes the
available layout. Android releases search focus on IME dismissal to avoid
requesting it again during the resize.

Native keyboard navigation follows the menu, floating buttons, filter chips
and loaded files in library order. The grid finds an offscreen tile by
binary search within each column, without building a tab list for every
file. Open panels limit traversal to their own controls. Keyboard activation
uses the same control bounds as pointer input. A touch opening the filter
panel leaves the text field unfocused so the keyboard stays out of the way.

The native Library wraps filter chips before laying out tiles. The grid and
hit testing share the offset left after scrolling past the chips. On narrow
screens the title follows the same 24 px top zone and 8 px direction threshold
as the web client. When a filter changes, the client retains only successful
textures from the previous viewport until the new page arrives. It matches
them by full file digest, since a different file can now occupy the same
tile index. Refresh discards the previous textures.

Library source badges reuse favorite site IDs and completed source matches
from the file page. The account list supplies site names and icons for the
whole grid. Favorite sites take precedence when a scan reports the same
source. Up to three icons are shown from the accepted matches and favorites.

Explore uses the same muted tile player and seek controls as Library. Play
downloads a remote video through the existing video cache, with at most two
tile downloads running concurrently. The tile owns the temporary file until
it leaves the retained viewport, changes source or leaves the feed.

The native grid stores selection by file ID. A primary press lasting 500 ms
selects a tile and consumes the release. Movement beyond 10 logical pixels,
a second pointer, scrolling or suspension cancels a pending hold. Select all
takes a snapshot of loaded IDs so later pages cannot silently join a batch.
A new result set removes IDs no longer present. The selection layer joins
adjacent visible tiles and clips the outline to the grid plus its outer
border. The outline, joins and check marks use the selected accent.
Cutouts use the page colour. Notifications and the new-posts button use the current accent and its contrasting text colour. Reduced motion skips the transition. The action bar measures its
buttons before choosing between a row and a menu. Keyboard and pointer
input use the same list of visible actions.
The Library and History selection bars expose those actions to accessibility
clients using the same bounds and action routing as pointer input. Opening
Actions exposes the menu items and keeps Cancel available.

The tag prompt draws over the current Library layout. Its bounds position
the platform text input and determine which touches dismiss or submit the
dialog. Empty or whitespace-only input keeps Apply disabled. Pressing
Enter in that state keeps the text field focused. A successful submission
or dismissal returns focus to the grid. The grid ignores scrolling while
the dialog is open. Tag completion
uses the editor text without scheduling a Library search. Suggestions appear
below the dialog field and above the bottom search field. Both fields
release focus when Android hides the keyboard so it stays hidden.

The native delete confirmation keeps the grid behind a dimmed overlay.
The description wraps before the buttons are positioned. Below 640 logical
pixels the buttons stack. A pointer must start and end on the affirmative
button to confirm. Moving eight logical pixels, leaving the button or
resizing the panel cancels the gesture even if the pointer returns.
Escape, Back and outside taps retain the selection.
Enter confirms once, ignoring repeated key events. Tab switches buttons
and Space activates the focused button.

The native worker serializes batch edits with scans and imports. It calls
`add_manual_tag`, `suppress_file_tags` and `files::change_star` directly.
On an orderly quit, the native worker finishes queued imports, batch edits and
trash changes before stopping sync.
The HTTP handlers use these same operations for aliases, provider tag
suppression, explicit re-adds and the 24-hour voting cooldown. The worker
continues after a file fails and keeps only failed IDs for a retry. The
notification queue holds that batch with its error until the person retries
or the ten-second timer expires. A retry preserves any newer selection.
Successful edits use the same four-second notifications as imports. Multiple
manual tags commit individually, so a later failure can leave earlier tags
on the file. Reapplying a manual tag updates the same record.

The native Library follows the original page breakpoints. The navigation
column appears at 1024 logical pixels. Below 768, the page has 16-pixel
side insets. The grid leaves 8 pixels between tiles and clips their corners
to a 16-pixel radius. The heading and brand use the original Bricolage
Grotesque font at weight 800 and width 85%. Native SVG drawing keeps the
Lucide viewBox so the icons retain their internal spacing.

The native Settings panel sends individual column and star changes to
`update_settings` and uses `set_trash_enabled` for the trash switch. The
worker processes changes in order. Only confirmed values affect the grid
and the deletion warning. Turning off stars while sorting by stars resets
the saved order to newest. A failed write restores the last confirmed value.

The native Trash view reads 200 rows at a time through the same query as
`GET /trash`. It orders ties by digest to keep page boundaries stable.
The confirmation captures the selected file IDs, content hashes and trash
setting. The confirmation and result count selected paths. The worker
groups them by digest and counts all selected paths in each successful
group, even when other identical copies exist outside the selection.
The worker checks the stored hash and setting before deleting each
distinct hash. Restore and Empty use the same operations as the HTTP routes.
The native worker checks for expired entries at startup and once a minute
and refreshes the open Trash view after a purge.

Before permanent removal, the shared purge checks every local copy against
its stored hash before changing site favorites or removing originals. It
checks each copy again just before unlinking, since a site can take time to
respond. If another app replaced a file, the next Library scan hashes that
path again even when its size and timestamp match the old file. A disk error
preserves the records for copies still on disk and removes the rows for those
already gone. Empty reports an error when expired files remain. The web
client refreshes Trash and Library even when the purge only partly succeeded.

The layout tracks the bottom of each column and appends to the shortest,
breaking ties from left to right. A viewport query finds the first intersecting
tile by binary search in each column. Hidden grids retain their old layout
until a positive width is available. The optional column cap applies after
computing the default of one column per 220 logical pixels, minimum two.
Unknown sizes use a square and tall previews stop at twice their width.

Opening an image resolves its ID through the core's local file lookup and
applies EXIF orientation on the worker. Only one original is decoded at a
time. Each opening has a generation number. Late replies are discarded
even when the same file is reopened. The viewer fits the
entire picture, zooms around the pointer or pinch midpoint up to 8× and
toggles 2.5× on double tap. Horizontal swipes navigate while unzoomed.
The image viewer reserves the file aspect ratio up to 80% of the viewport
height. Its zoom anchor and clipping rectangle use the same media bounds.
The native viewer uses the same file tag query as the HTTP detail route.
Results belong to the opening generation. A canonical name appears once,
with manual classification taking priority. Implied tags join general
unless already asserted. Sources include favorites even without tags.
For non-manual sources the viewer looks up local site names by ID in one
query before deduplicating the labels. Synced UUIDs missing from this
device display as unknown site. Named provider keys remain readable.
The manual tag field submits one trimmed name with Enter or Add. The category
selector uses the same list as core validation. After a successful write,
the viewer reloads that file and preserves any newer text in the field.
Editing shows removal controls only for asserted tags. The confirmation lists
each distinct original spelling. One canonical name is sent to the core,
which deletes manual entries and suppresses provider entries for that file.
The returned tag view replaces the open panel only for the same generation.
Refresh tags calls the same source job as the HTTP route on an asynchronous
task. Only a user request starts it. The core serializes source updates,
checks saved matches and reports missing files and unavailable sources.
A successful refresh reads the tag view again. A failure keeps the last
visible groups and displays the error.
Long confirmation messages scroll within the dialog by wheel, drag, arrow
keys, Home, End or Page Up and Page Down. The actions stay in place. Tag
fields disable mobile spelling corrections and automatic capitalization.
Tapping a tag outside edit mode opens its actions. Library search removes
prior occurrences with any include or exclude operator and appends the term.
Blacklist changes read the latest list and update only its tags. The worker
applies exclusions on subsequent queries only when enabled for the gallery.
The still-image panel displays the indexed file type, binary megabytes,
pixel dimensions, creation timestamp and optional star count from the loaded
page. Vertical drags and the wheel scroll unzoomed details. Ctrl+wheel
zooms the image, as does the wheel in fullscreen.
Fullscreen uses the whole viewport and resets zoom when toggled. Navigation
between images retains fullscreen. Escape or Android Back exits fullscreen
before returning to the Library.
Arrow keys step between loaded files. Escape or the back control restores
the grid. Remote downloads are not enabled in this client.

The original viewer streams GIF and animated WebP frames through the image
decoder. One frame can wait for the display timer while the current texture
is visible. The decoder only advances after the viewer accepts a frame.
Pausing suspends display and closing releases the decoder and cancels the
timer. Single-frame GIFs stop after one frame. Static WebP images use the
same orientation-aware path as other stills. Delays up to 10 ms use 100 ms
to avoid a busy loop on files with missing or very short frame durations.

Local videos open in the same window. Closing the viewer or changing files
stops the old player. Before each Library or Explore playback, the player
controls receive the saved `extra.videoSkipSeconds` value. The side
double-tap gestures and skip buttons use the same interval. The player
applies the device's last volume and mute choices before preparing a video.
Library and Explore save both choices together in the local database.
The native crate pins Makepad 2 from Git because the
published 1.0 video widget only runs on physical Android devices. The Linux
player uses GStreamer for WebM and Makepad's MP4 session for MP4, MOV and
M4V. The latter can select the software H.264 decoder on systems where the
default Makepad pipeline disables it. Container support still depends on
the installed parsers and codecs.

The native Library reads the grid column cap, star setting and Gallery
blacklist before the first page. Search or Enter submits a tag expression immediately. Typing alone submits after one second.
Clear removes the expression and preserves the media and download filters.
Explicit search terms override matching blacklist entries. If neither
Photos nor Videos is selected the worker returns an empty page without
querying SQLite. Newest uses the same gallery date as the web UI. The
random order keeps one seed across pages. Most stars is only available
with stars enabled. Changing the query invalidates pending pages and
thumbnails together, including errors from older requests. On Linux and
Android, the native client reads network availability from the operating
system. The Library limits results to local files while offline without
changing the Downloaded filter. If a viewer is open, it keeps its current
file and applies the filter on return to the grid. Empty Explore feeds and
pools offer Show downloaded files. Opening a local file resolves its
existing path while offline. Description and Comments read only saved
source data until the device reconnects. File Info reads the first available
source metadata saved with the favorite, including rating and score, from
the local database. Library uses the same comment
cache and formatting as Explore. It requests comments when the section
is within 600 logical pixels of the visible window. When several posts
were saved to the same file, select a source above the comments.
The Library opens the local copy of a related post when available. It
keeps the original position for Previous and Next. Opening a remote
post or a pool from Library uses the Explore viewer. Back returns to the
Library grid or to the pool when a page was opened from its grid.
The related strip and pool navigator share the drawing and source caches
used by Explore. Native Explore uses cache-only reads for remote pages,
previews and metadata while the device reports that it is offline.

The native client stores only the order in the local
`imagesearch.gallerySort` setting. It does not sync that setting. Each
launch in random order generates a new seed. If stars are disabled, a saved
Most stars order opens as Newest.

The Library search field shows Clear search while the editor holds text,
including during the delay before applying the query. Clearing cancels
pending suggestions and the delayed search, preserves the order and media
filters, and returns focus to the editor.

After 50 ms without typing the Library requests suggestions from the same
core query as `GET /tags/suggest`. Suggestions show the number of matching
files. Up and Down change the selection, Escape dismisses it, and Enter or
a tap applies the selected tag. Replacing a term preserves its operator,
the other terms and any existing separator. Each input revision invalidates
earlier suggestion responses. The list fits within 256 logical pixels and
the space left above the search field or below the tag editor. A wheel
or touch drag scrolls only the list. A press on a suggestion keeps focus
in the editor so lifting the finger after scrolling leaves the software
keyboard and the list in place. Arrow navigation reveals the selected
row. Down reopens the last results after Escape. The label can shorten to
fit beside the count, but picking it always inserts the complete tag.

The native Library opens the saved index while the core scans in the
background. `scan_with_progress` signals a changed file after the database
transaction commits. Existing users of `scan` still await the entire scan.
The native worker signals the first changed file, then at most once a
second and once at completion. The gallery rereads the first page while
it has fewer than 200 items. Existing tiles keep their positions and new
IDs append. If the requested order would move a tile, a file was removed,
or a full page needs refreshing, Refresh library restarts the current
query from the top. Pagination pauses while this choice is pending to
avoid applying an offset to a different ordering.

Android video playback in the native client uses a bounded queue of
decoded NV12 frames. Android MediaPlayer provides the audio clock when
the file has a sound track. Silent videos use a monotonic timer. Seeking
changes the generation so queued frames from an older position cannot
replace the requested picture. While paused, the first frame at or after
the requested time is shown even if its timestamp is later than the
stopped clock. Closing the viewer releases the audio player.

Android passes selected content URIs to the import worker. It opens each
document read-only, checks the provider MIME type and derives the extension
from Android. Only the sanitized first 100 characters of the stem are used.
The worker stages one file at a time in private cache, enforces the 500 MiB
limit while streaming and hands the copy to `import_paths`. The temporary
directory is removed after each result. A refusal does not cancel later files.
Android Back is a consumable event. Closed overlays and an inactive Trash
screen leave it untouched. A visible drawer, search panel, confirmation,
selection or viewer handles it before Android gets the root action.

The Android Activity offers documents and a folder tree through the same
entry point. When both intents resolve to the same activity, the Android
chooser can hide document selection. In that case a system dialog selects
Files or Folder first. Cancellation completes the pending Makepad request.
The Activity retains only the last folder's read grant for the next picker.
It clears the result flags before handing the result to Makepad so individual
document grants expire with the activity.

Rust reads the tree cursor off the render thread, skips non-media and
subdirectories and opens each direct child through the selected tree.
It releases JNI references after each row. Failed files leave successful
imports intact. No storage permission or filesystem path from a provider is
required.

An explicit import in the Library follows the original gallery controller.
On iPhone, Add files opens the system document picker. Turning on Delete from
iPhone after adding in Extra opens Photos instead. The core removes temporary
picker copies and asks iOS to delete only originals that were added successfully.
If deletion fails, the import remains and the client shows the deletion error.
The client reapplies the current filters with Newest first and returns to the top.
The current page stays visible until the replacement arrives. Successful
textures carry over by digest. A new revision drops late thumbnail replies
before the tile indices change. Filters, imports and disabling stars use
the same order persistence step. Background scans preserve the visible order. Import results use the
saved file name for a single upload and the count for a batch. Each message
stays visible for four seconds. The bottom-left column clears the search
controls when they overlap and spans the screen with 16 px margins up to
600 px wide. Above that breakpoint it is 356 px wide with a 24 px left inset.

The desktop native client queues path imports behind the startup scan and
any earlier import. Both the system picker and file drops call the core
`import_paths` function. It copies into the managed root and reports accepted
and rejected items separately. Original files stay in place. The client
ignores dropped text and URLs. Open folder accepts only the resolved
directory from the current database, never a path from dropped content.

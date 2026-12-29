# Feature inventory

This is the list of features the Rust core must cover on every platform:
desktop, iPhone and the Android development build. A platform reaches parity when every row works on it.
The decision behind the core is
[ADR 0004](../adr/0004-flatpak-desktop-and-device-sync.md).

The source is the React routes in `frontend/src/router.tsx` and the core's
HTTP routes in `core/src/`. A feature added to the product after this list must be added
here in the same change.

## Android development build

The [debug APK](development.md#android-debug-apk) shares the local library,
Accounts and Explore routes. Android handles Back gestures and buttons. A dialog closes first, then fullscreen media, then the open detail. Settings and pool pages use their Back link destinations. Unhandled actions fall through to WebView history and Android.
Settings → Extra offers on-device WD14 tagging with the same model and download
as Linux. The native Android preview runs it with the same ONNX Runtime as
the distributed Android app.
Android checks provider certificates using the platform verifier and allows
it to download signed revocation lists from the hosts in its network policy.
The database and library live in app-private storage. Site caches are
separate and Android automatic backup is off. Device sync still transfers
enabled sites. Android reads image dimensions and frames with ImageDecoder
and video metadata and frames with MediaMetadataRetriever. The core converts
Android pixels to RGB for thumbnails. Library and Explore play bounded GIF
previews near the viewport on Android unless reduced motion is enabled.
For online-only favorites, Library can temporarily fetch a GIF up to 25 MiB
from an enabled site, verify it and keep just the preview. Android extracts audio locally for matching.
Android skips automatic GIF replacement because its still decoder cannot
verify the later frames. Animation previews remain available.

Add files copies selected images and videos up to 500 MiB each. Selecting
a folder imports media directly inside it and skips subfolders. Android remembers the last folder grant. Incoming shares require
confirmation. Outgoing shares grant temporary read access to a cached copy.
The next share removes copies older than a day. Save backup
opens the system document creator. Canceling leaves the library intact.

Android supports PIN and biometric unlock, Google Drive through Play services
and periodic background sync. Device checks and Play registration remain in the
[3.0 checklist](release-3.0.md) for release verification.
The native Android preview offers PIN and biometric unlock in Settings → Extra
→ Privacy. A configured lock covers the library on launch and after five
minutes in the background. The preview keeps its own lock settings.
When Android grants a background run, the native preview refreshes
favorites, subscriptions and the configured WebDAV library without opening
a window.

## Website

[Support](../website/support.html) opens from the home and privacy pages
and from Settings → Donate in the app.
Visitors can reveal SEPA details, copy the IBAN or scan the QR code in a
compatible banking app. GitHub Sponsors accepts one-time and monthly
contributions. Contributions are optional and unlock no features.
The website collects no payment information.

## Welcome and daily statistics

Welcome uses the installed desktop icon directly, including its original margins. The desktop layout fits one full row of accent colours.
New and existing installations open Welcome until they choose Allow statistics
or No thanks and continue to Accounts or the library. Existing colours and
accounts stay in place. Changes to mode and accent apply immediately.
Hover over or tap the question mark next to Help improve GoonCave for details
on reporting and retention. The Usage statistics switch in Settings → Extra → Privacy controls future reports independently on each
device. The desktop window and external browser share one choice in the local database. Offline use and sync
work with either answer. See [daily statistics](core.md#optional-daily-statistics).

The native preview saves the same choice on the device. It sends no
daily reports. Welcome applies the selected mode and accent to the main menu,
Library and Explore grids, search panels, Settings menu, Accounts,
Extra, Matching images and detail views. Settings → Appearance lets you
change these colours and hide Pools, Related posts, Description, Tags,
Comments or File info wherever they appear under a file or post. The choices
survive a restart and stay on this device. Hiding a section preserves its data.
For Library, Quick button offers Add files, Sync or None. Sync favorites
appears when a site is configured. Open folder stays in the desktop panel.
For Explore, Quick button offers Unread only, Subscribe or None.
The other available actions stay inside the search panel.
For an open Library file, Star, Keep, Share and Delete can move from More to the
shortcut. Star requires Gallery stars. Keep appears only when the device
does not keep every file. Delete still asks for confirmation.
Share opens Sources. Browse saved matches and favorite posts, copy or open
a link, or start a manual scan. Android also offers link sharing.
For an open Explore post, choose Favorite, Vote, Share or None. Other
supported actions stay in More. In fullscreen, More contains all of them
when fullscreen actions are enabled.

Under Settings → Backup & sync → Backup file, the native preview exports
and imports the same compressed backups as the released app. Imports merge
records and report whether any still wait for their related file or site.
The native preview applies the imported Trash setting without a restart.

## Screens

The experimental [native Library](core.md#native-library-development) scans an isolated library, pages through files, draws visible thumbnails and opens local still images, GIFs and animated WebP with zoom and navigation. It plays local videos in the same window. The shipped screens below remain the reference.
GIF previews animate automatically near the viewport in the native Library and in online Explore. With reduced motion enabled, the previews stay still.
Entering or leaving fullscreen moves the picture or video into place in Library and Explore. Settings slides also follow the depth of nested Accounts pages.
Native detail pages rise into view and Settings sections slide between pages. Reduced motion skips page transitions.
Loaded still-image thumbnails fly into their detail position when dimensions are known.
On Android, system Back returns from a photo or video to the Explore grid. Back from the grid returns to the Library.
Rotating the device keeps the current photo or video open in native Android.
With a mouse, move to the left or right edge of an open photo or video in the native Library or Explore and click the arrow to open the previous or next one. Both arrows show briefly when a Library file opens on desktop. On touchscreens, swipe instead.
Tags can be added to a Library video while it plays, as to a photo.
The status bar and gesture indicator remain visible in fullscreen.

In native Appearance, Open Sync leads to Backup & sync when Keep every file
prevents the Keep shortcut. Open Extra leads to the History and Stars settings
when either prerequisite for a shortcut is disabled.
When the native Library is empty, Connect an account opens Accounts. On desktop and Android, Add files opens the file picker. An empty search offers Clear filters instead.

The gallery shows indexed files during a scan. The native gallery can show a repaired thumbnail in its existing tile during a scan. Refresh library applies a changed order without moving tiles while the user is browsing. The image detail shows grouped tags, sources and file information below the photo. Enter one tag, select its category and press Enter or Add. Sources shows local site names and labels missing synced sites as unknown site. Refresh tags checks the saved sources for this file. Tap a tag to copy its name, search in Library or change the blacklist. Use the pencil and × to review all spellings before removing a tag from that file. Use the lower-right control on the picture or press F to toggle fullscreen. Escape or Android Back leaves fullscreen first, then returns to the grid. The Android preview reads still images, extracts video posters and plays MP4 and WebM video. On Android the player follows the audio position, displays the first frame after a paused seek, loops playing clips and pauses on backgrounding. The iOS client registers the existing ImageIO and AVFoundation decoder before scanning.
On desktop and Android, the import button beside the lens accepts multiple files. Android copies selected documents without altering the originals. Choose Folder on Android to add pictures and videos directly inside a directory. Subfolders are skipped. The next folder selection starts at the last authorized location. On desktop, dropping local files into the grid uses the same importer. Search → Open folder opens the managed library directory. A successful import in the Library switches to Newest and reloads the grid. A confirmation shows the saved name or the number of files added. Refusals include the reason.
Hold a native Library tile or click with Ctrl, Command or Shift to select it. Tap to toggle more files, select all loaded files or leave selection with Cancel, Escape or Back.
Screen readers can activate the selection bar buttons and open Actions when the buttons are folded into its menu.

Selected tiles share a border in the chosen accent colour and each shows a check mark. When the actions no longer fit, open the three-dot menu. Escape or Back closes the menu first and keeps the selection. The selection bar adds or removes space-separated tags and offers Give a star when stars are enabled. Add and Remove become available after entering a tag. Pressing Enter with only spaces keeps the field ready for typing. Cancel or close the dialog to keep the selection. Tag suggestions in the editor leave the Library search unchanged. Scroll the list or use the arrow keys to reach more tags. Escape hides the list and Down brings it back. A confirmation shows how many files changed. If any failed, the first error appears for ten seconds. Retry failed repeats the action on failed files only.

On Linux and Android the native Library, Explore, Subscriptions and History headings show Offline when the operating system reports no network. The Library then shows files already on the device; with none, it says that nothing is saved on this device yet and that everything comes back when you reconnect. Empty remote feeds and pools offer Show downloaded files. Open a Library file to see its source description. Scroll past Tags to see comments when the source provides them. When more than one source has comments, select one above the list. Description, comments, related posts and pool information use the device cache while offline. Explore shows an error on a damaged saved pool page. File Info shows the uploader, post date, rating, score and favorites when the source provided them. From Library, a related post already saved opens its Library copy. Previous and Next continue from the file you originally opened. A remote related post opens in Explore with a return to the Library grid. Open a pool by name to browse it in reading order. Back from a pool page returns to the pool.

The native Library shows the item count, order chip and a floating search button with the selected shortcut. Order by lists Most stars (when stars are on), Newest, Oldest and Random. A tile without a preview says why (for example, the video is not on this device) or names its media type, and a video tile shows its running time at the bottom left until it plays. Load more under the grid fetches the next page, and Refresh library sits at the bottom of the grid; both are reachable with Tab and named for screen readers. A failed duplicate scan shows Duplicate stacks unavailable with the error. The X inside the search field clears the text and keeps the other filters. On wide screens the menu stays on the left. On narrower screens the panel icon opens a drawer that shifts and dims the gallery. Tap outside, use the close button or press Escape to return. Expanding to desktop width resets the drawer. Explore opens from the menu or from a Library tag. Back returns to the previous view. Search by tag and toggle unread posts. Load more at the end of the grid brings the next results. With Unread only on, it also marks the loaded posts as read. When no results are left, Mark as read marks the remaining ones, and the empty feed says that everything has been read. These marks stay out of History. While the first search waits for a subscriptions check, the page shows how many subscriptions are done. When a site has not answered a search for 4 seconds, the page names it and offers Skip, which goes on with the other sites. Use the search panel to select sites, change the order to Hot, Score or New, step between Score periods and subscribe to the full search. Open a post to zoom, browse adjacent posts, inspect tags and metadata or copy the source link. Library and Explore details follow the selected theme. Fullscreen keeps a black background. Remote videos download to private temporary storage before playback. Use the heart or Enter on an open post to add or remove a favorite on the site. Adding saves its managed copy locally. Upvote on favorite in explore follows the saved setting. On sites that support voting, use the Vote shortcut or open More to vote up or down. Tap the active vote again to remove it. Share opens the Android share sheet or copies the post link on desktop. Open a pool by name, follow or unfollow it, and browse pages in the site’s reading order. Close a page to return to the pool. Read the uploader’s description and open related posts. Previous and Next continue from the original search position. Retry a missing FurAffinity original or a failed description separately. Tap a tag to copy it, subscribe, change the blacklist or add it to the current Explore search. A Library tag also offers Search in Library. Use Show more to expand long tag lists. Read comments below the tags, tap a spoiler to reveal it, or use Show more and Show less on long threads. If a site fails to respond, use Retry. On desktop, drag the scrollbar to move through a long post. Use the heart and vote controls directly on post thumbnails. With Stack duplicate posts in Explore enabled in Extra, use the source badges on a tile to show another copy. The tile stays in place. When Matching images is set to Keep every favorite, Explore also favorites eligible copies as it finds them. Open Subscriptions to browse saved results from followed searches, artists and pools. The label on a thumbnail shows why it was included. Filter by site or show only unread posts. When new posts arrive, choose Show new posts to return to the top.

When offline, the Library search panel shows Downloaded as selected and disables it. Reconnecting restores the previous Downloaded choice.

Double-tap a picture to enter fullscreen. In Settings → Extra, choose whether another double tap zooms in or leaves fullscreen. Double-tapping a zoomed picture resets its size first.

Library tiles show saved source icons or a local copy icon. A duplicate group uses one tile and combines the sources of its copies, including sources on later pages. Up to three sources are visible, with a count for any others. In Explore, select Play with a mouse or keyboard to watch a remote video in its tile while online. The video starts muted. Use Pause or Seek in the same row as the post actions. Select the picture to open its detail. On a touchscreen, tapping the poster opens the detail.

In Settings → Extra, set Cache size to 1, 3, 5 or 10 GB, or choose Unlimited. A smaller limit frees space when you release the slider. It affects cached site data and leaves Library originals intact. Turn on Debug info to see how much space the cache uses.

Double-tap the middle third of a Library or Explore video to enter or leave fullscreen. In Settings → Extra, choose a video skip interval of 5, 10, 15 or 30 seconds. Double-tap the left or right third to move backward or forward. Enable Actions in fullscreen to show More beside Exit. Use Tab and Enter to open More with the keyboard. Escape or Android Back closes the menu first. The timeline and volume controls remain available during fullscreen playback. Library and Explore share the last volume and mute setting on this device. Both settings apply when the next video opens and after restarting.

Tap the empty search field in Explore to see recent searches. Choose one to run the whole query again. With a keyboard, use Down to open the list, the arrow keys to select a search and Enter to run it.

Paste a post link from an enabled site into the Library or Explore search box. Press Enter or pause to open the post. Closing the post returns to the previous search. Offline, the post can open if its data is cached.

On Linux, use Ctrl+V in the native Library grid to add a file copied from the file manager or an image copied to the clipboard. The Library saves a copy. Pasting into the search field edits the search.

In the Explore and History grids, use Tab or the arrow keys to focus a tile. Press Enter to open it and Escape to return. Tab also reaches available tile actions, filters, and menu controls. In an empty offline feed, Tab reaches Show downloaded files, which opens the offline Library.

In Explore and Subscriptions, long press a post or select it with the keyboard to act on several posts. The selection offers favorites and voting where the sites support them. Removing favorites asks for confirmation. If an action partly fails, Retry failed repeats it for the failed posts. The selection and retry controls work with a keyboard and a screen reader. Hover over a notice or focus Retry failed to hold it open. Swipe left or down to dismiss a finished notice. Alt+T focuses Notifications. Tab reaches the message and Retry failed when available. Escape lets the countdown resume.

In Settings → Subscriptions, add a search or artist, filter by name and site, open a saved search in Explore, or open a followed pool. Choose Show as text to edit searches one per line. Removing an entry offers Undo.

In Settings → Blacklist, type a tag or paste several separated by spaces, commas or line breaks. Choose where to hide matching posts independently in Explore, Subscriptions and Library. Use the pencil to remove a tag and Undo to put it back.

History lists opened Library files alongside Explore posts you opened or scrolled past, newest first. Filter by site, tags or reading period. Long press to select visits, then confirm Remove from History to clear those visits while keeping Library files. Turn off History in Settings to stop recording on this device. Confirming deletes saved visits, including on devices that receive the deletion through sync. Cancelling leaves the visits and setting unchanged.

The tag menu subscribes to an artist or saves a tag search. The person icon marks active subscriptions. On a still image, undo a star within five seconds or a deletion within eight seconds. Changing images commits the pending star. A pending deletion hides all copies with the same hash from navigation and selection.

Settings in the native client offers automatic columns or a cap of 2 to 12, Library stars and Trash. In landscape, drag the column menu to reach the last choices. Enable Keep the best quality in Extra to compare Library files with posts while idle. Debug info adds the status, outcomes and recent replacements. Choose Open to inspect a replacement and Back to return to Extra. Returning from a replacement video stops playback. Turning off Trash makes future deletions permanent. It leaves files already in Trash alone.

In the native preview, screen readers can navigate the Accounts list and read account help without exposing credential values.

In the native preview, open Settings → Accounts or choose Connect an account in Explore. Add a suggested site or type another site's address. Choose an engine when detection does not recognize it. Open an account to see its access status, enter or clear its credentials, run an access check or change whether it appears in Explore. Delete site shows how many posts are affected and lets you keep local downloads when any are linked only to the site. Sync favorites checks enabled accounts with saved credentials. It keeps downloads missing from the latest list. Cancel sync keeps files already imported. Accounts shows progress, the last totals and errors by site. If the preview reports earlier favorite downloads that need their original account, sign in to that account and choose Sync favorites. Show more expands lists longer than six errors. Under Options, Automatic sync checks for new favorites every 15 minutes while the app runs and checks the full list shortly after launch and daily. Delete locally also unfavorites remotely asks the site to remove the favorite before deleting the file. If the site refuses, the file stays in the library. Choose Re-fetch tags and confirm Start to check posts whose tag categories are incomplete. The site page shows how many posts were checked, updated or failed. Stop keeps completed updates and lets the current request finish. The Linux and iPhone previews can open browser sign-in for supported accounts. On Android, enter the session cookie when a site needs one.

Hover an account setting's question mark with a mouse or tap it on a touchscreen to read its explanation beside the control.

In the native Library, Delete asks for confirmation and explains whether deletion is permanent and how it affects identical copies and synced favorites. The count covers selected files. Deleting a file also affects identical copies outside the selection. Cancel the confirmation to keep the selection. Enter confirms deletion. The grid removes the deleted files immediately and keeps any that failed. Retry failed repeats the deletion only for those files and checks that the original confirmation still applies. Open Settings → Trash to see a line that says how long deleted files stay, thumbnails and remaining days. Restore on a row puts that file back in the Library without a message. Empty trash below the list asks “Empty the trash?” and deletes every entry permanently after you confirm. A trash that fails to load shows the error with Load it again.

On a narrow touchscreen swipe right across the Library to open the menu
and left to close it. Drag up from the lens to open filters and down to
dismiss them. A short, slow drag returns to the starting position. Android
Back hides the keyboard before closing the panel.

In the native Library, use Tab or Shift+Tab to move between controls and
files. Enter or Space activates the focused control or opens the focused file.
Screen readers can open visible Library tiles by file name. The tile label
includes the video type, star count when enabled, related posts and whether
the file needs to be downloaded. In a detail, screen readers can reach the
visible actions, including More actions in Library and Explore.
When stars are enabled, give a star from the bottom-right corner of a
Library tile. The count updates immediately. The clock marks the cooldown,
and pressing the button again becomes available when it ends.
Library tiles mark files stored elsewhere and files with related posts in
the top-right corner. On a video tile, Play starts muted playback in the
tile. Use Play or Pause and the Seek slider along the bottom. Opening the
picture shows its detail. Playback pauses when the tile leaves view.
In Explore, screen readers can go to the previous or next post when
available, open or close fullscreen, go back, and open pages in a pool.
Escape closes the menu or search panel and returns keyboard focus to the
menu button or lens. When tag suggestions are visible, Escape dismisses them
first. On touchscreens tap the search field to bring up the keyboard.

When both media types are off, Show photos and videos restores both without
changing tags, download filters or order. When a search has no matches,
Clear filters removes restrictions and keeps the selected order. A loading
indicator and a library read error have separate states. The empty native
Library opens Accounts from Connect an account. Linux and Android also offer
Add files.

The lens and filter chips open a bottom sheet on narrow screens and a floating panel on desktop. Each distinct search term, including its operator, gets a chip. Select its × to remove it. The lens counts removable chips. Clear all appears beside the chips when two or more can be removed. Reset all clears the search and restores both media types and newest-first ordering. The native search controls suggest tags from the Library, filter photos, videos and downloaded files, and remember the selected order locally. The viewer hides them until the user returns to the Library.

| Area | Frontend route and code | Backend routes | Acceptance check |
| --- | --- | --- | --- |
| Contextual setup | `frontend/src/features/shell/SetupTip.tsx`, `native/src/app/setup_hint.rs`, Library, Accounts, Explore and the sidebar | Local preferences and existing settings reads | [Setup hints](styles.md#setup-hints) offer actions when their prerequisites are available. The native client keeps each dismissal on this device. |
| Library and file detail | `/app/gallery`, `frontend/src/features/library/`, `frontend/src/features/file-detail/` | `GET /files`, `GET /files/:id/content`, `DELETE /files/:id` | Browse, open a file, inspect details, delete a file, and return to the same place. |
| Thumbnails | `frontend/src/features/library/` | `GET /thumbnails/*` | Every image and video in the library shows a thumbnail in the grid. |
| File tags | `frontend/src/features/file-detail/` | `GET /files/:id/tags`, `DELETE /files/:id/tags`, `POST /files/:id/tags/manual`, `POST /files/:id/tags/suppress`, `POST /files/:id/tags/refresh`, `GET /files/:id/tags/refresh/:jobId` | Add and remove a tag by hand, refresh tags from the boorus, and see the result. |
| Library stars | `frontend/src/features/file-detail/` | `POST /files/:id/star` | Give a file a star once per day and sort the Library by stars. |
| File sources | `frontend/src/features/file-detail/` | `GET /files/:id/providers`, `POST /files/:id/providers/:provider`, `POST /files/:id/matches/remove`, `GET /files/:id/source-text` | Run SauceNAO or Fluffle on a file, see the matches, and remove a wrong match. |
| Parent/child posts and pools | `/app/pool`, `frontend/src/features/pools/` | `GET /files/:id/relations`, `GET /files/:id/pools`, `GET /explore/post-relations`, `GET /explore/post-pools`, `GET /explore/pool` | Open a related post or a pool, step through it, and return to the starting result. A related post or pool post already saved opens in the Library, and pool tiles show it as saved. |
| Explore | `/app/explore`, `frontend/src/features/explore/` | `GET /explore/posts`, `GET /explore/post`, `GET /explore/post-tags`, `GET /explore/post-text`, `GET /explore/post-comments`, `POST /explore/gallery-matches`, `GET /explore/totals` | Search configured sites and see how many posts the search finds, summed over its sites, with `+` when a site gives no total (Subscriptions shows no count); open posts, and load more without moving shown posts. Cancelled searches stop reporting slow sites. Posts already in the library are marked. An open post lists its comments after its tags, on sites that publish them. A library file lists the comments of the post it was saved from (`GET /files/:id/comments`). |
| Explore actions | `frontend/src/features/explore/` | `POST /explore/vote`, `POST /explore/favorite`, `POST /explore/unfavorite` | Vote on a post and add or remove a booru favorite where the engine supports it. |
| Booru previews and cache | `frontend/src/features/explore/`, `frontend/src/features/settings/ExtraSettings.tsx` | `GET /explore/media`, `GET /cache` | Previews, post details and search pages already loaded open from the cache on this device; Settings → Extra limits its size and the entries used least recently go first. |
| Recent searches | `frontend/src/features/explore/recentSearches.ts` | `GET/PUT /settings/explore` | An empty Explore search box offers the last 20 searches, shared between devices. |
| Subscriptions feed | `/app/explore?feed=subscribed`, `frontend/src/features/explore/` | `GET /explore/subscriptions` | Browse the feed of followed artists and tags, saved on the device and synced in the background. |
| Read marks and History | `/app/explore?feed=history`, `frontend/src/features/read-marks/`, `frontend/src/features/explore/` | `POST /read-marks`, `DELETE /read-marks`, `GET /read-marks/history`, `POST /read-marks/history/remove` | Mark files and posts as read while scrolling or opening them; the Unread only filter hides them, and the History page lists the read posts and the files opened in the Library, newest first. History filters by site, by tag (posts read before tags were kept have none) and by period. Removing entries makes them unread again. Turning History off in Extra deletes them. |
| Multiple selection | `frontend/src/features/selection/` | Existing file, star, favorite, vote and History endpoints, one request per item except History removal | A long press on a tile, or Ctrl/Cmd/Shift-click, selects it in Library, Explore, Subscriptions and History; taps add or remove tiles. The bar applies one action to all of them (Library: give a star, add or remove tags, delete; Explore and feeds: favorite, unfavorite, vote up or down; History: remove only), confirms destructive ones once, and reports failures with Retry failed. The bar sits at the bottom right on the row of the corner buttons, which hide while it is open; when its buttons do not fit, as on a phone, they open from an Actions menu above the bar. Escape or Cancel leaves. |
| Offline mode | `frontend/src/lib/online.ts`, `frontend/src/features/shell/OfflineChip.tsx`, `frontend/src/features/shell/OfflineNotice.tsx` | `GET /files?location=LOCAL` | Without a network the page heading says Offline and the Library shows only downloaded files. History marks library files that cannot open. Explore, Subscriptions and Pools show what the cache kept and open its posts; a picture never loaded says it loads on reconnecting, and a page with nothing kept asks to reconnect. |
| Tag search and autocomplete | `frontend/src/features/library/` | `GET /tags/suggest` | Search with booru syntax (`a b`, `~a ~b`, `-a`, `score:>5`) and get suggestions from the library's tags. |
| Games tab | `/app/games`, `frontend/src/features/games/` | None | Show the existing placeholder; no game is implemented. |

## Settings

| Area | Frontend route and code | Backend routes | Acceptance check |
| --- | --- | --- | --- |
| Booru accounts | `/app/settings/accounts`, `/app/settings/accounts/add`, `/app/settings/accounts/add/:choice`, `/app/settings/accounts/:siteId`, `frontend/src/features/booru-sites/`, `frontend/src/features/favorites-accounts/` | `GET /booru-sites`, `GET /booru-sites/engines`, `POST /booru-sites`, `POST /booru-sites/detect`, `PUT /booru-sites/:id`, `DELETE /booru-sites/:id`, `POST /booru-sites/:id/test`, `GET /credentials`, `PUT /credentials` | Accounts lists each site A to Z, two per line when the page has room, with three chips, Read, Favorites and Login (only those the site has), each works, needs setup, failed or not checked, and the first problem in words. Add site opens its own page: a field for any address, then the suggested sites not added yet as rows with what each can do. A suggested site shows what it gives and the credentials its favorites need, then Add (FurAffinity signs in at once where the app can). The address field finds the engine as it is typed, and the site is named after its host, with the site's own logo, or lets the person pick the engine when it is not recognized. No credentials are asked there: the site's page opens next. A new site starts with Automatic sync and Auto-favorite source matches on. Opening a site from Accounts slides its page in. Back to Accounts slides it out. A site's page checks the site once on opening and puts the fix beside each line that does not work: Open the key page (Gelbooru engine), Sign in, Enter credentials or Check again; when everything works the lines fold into one and the saved credentials show as text with Change (FurAffinity, where the app opens its sign-in window, shows Sign in or Sign in again instead, with no form). Then the options, Re-fetch tags and Delete site. Suggested providers end with an always visible [Supported features table](styles.md#provider-support) showing what GoonCave supports independently of the current credentials. The list shows what each site last answered: GoonCave keeps it from Explore searches, favorite changes and these checks, so it stays after a restart without asking the sites again. A site with no answer yet (just added, or with new credentials) is checked once when Accounts lists it, and its row says Checking… meanwhile. Works from 375 px wide. |
| Favorites sync | `frontend/src/features/favorites-accounts/` | `GET /favorites/settings`, `PUT /favorites/settings`, `POST /favorites/sync`, `GET /favorites/sync/status`, `POST /favorites/sync/cancel` | Accounts and Library offer Sync favorites only when at least one site is configured. Sync booru favorites both ways, follow its progress, and cancel it. A full sync also notes the favorites the site no longer offers, whose files stay on a device that does not keep every file. Errors under the progress are only those a later sync can fix; a favorite no sync can save (deleted, without a file, or not a picture or a video) goes to the log on Settings → Report issue when logging is enabled. |
| Tag refresh per site | `frontend/src/features/booru-sites/` | `POST /booru-sites/:id/tags/refresh`, `GET /booru-sites/tags/refresh`, `POST /booru-sites/tags/refresh/cancel` | Refresh the tags of every file from one site, follow its progress, and cancel it. |
| Library folder and imported files | `/app/gallery`, `frontend/src/features/folders/` | `GET /folders`, `POST /folders/:id/uploads` | Put files in the single library folder or its subfolders, or drop or paste them into the app, share them to GoonCave from another iPhone app, or pick them with "Add files" on iPhone, and see them in the gallery. Open the library folder from the gallery in the desktop app. |
| File sources settings | `/app/settings/file-sources`, `frontend/src/features/favorites-source/` | `GET /sources`, `PUT /sources/settings`, `POST /sources/search-again` | Turn automatic search on or off. Read the retry schedule. Accept any site or choose preferred sites by icon. See found, pending and stopped files. Retry stopped files once. View matches from every site in the file’s Sources window. |
| Matching images (duplicates) | `/app/settings/duplicates`, `frontend/src/features/duplicates/` | `POST /duplicates/scan/start`, `GET /duplicates/scan/status`, `POST /duplicates/scan/cancel`, `GET /duplicates/settings`, `PUT /duplicates/settings`, `POST /duplicates/policy/preview`, `POST /duplicates/policy/confirm`, `GET /duplicates/policy/status`, `POST /duplicates/policy/retry`, `GET/PUT /duplicates/thumbnails` | Choose what happens to copies (do nothing, keep every favorite, keep chosen sites only); a choice that removes favorites or deletes files asks first, with the planned counts. Retry failed actions. On a device that does not keep every file, match pictures through their thumbnails after a warning, or follow the link to Keep every file. |
| Subscriptions | `/app/settings/subscriptions`, `frontend/src/features/settings/SubscriptionsSettings.tsx` | `GET /settings/subscriptions`, `GET /settings/subscriptions/tags`, `PUT /settings/subscriptions/tags`, `POST /settings/subscriptions/tags`, `POST /settings/subscriptions/artists`, `DELETE /settings/subscriptions/artists` | The search field shrinks to leave room for Subscribe and Help. One input and one list of searches, artists and pools, each marked with the logo of every site where it has results; artist names also sync with the FurAffinity watchlist; filter the list by name and site from the lens; Show as text beside Searches edits or pastes the searches one per row, also when none are followed yet; see the change in the feed. |
| Shortcuts | `/app/settings/shortcuts`, `frontend/src/features/settings/ShortcutSettings.tsx`, `native/src/app/settings/shortcuts.rs` | `GET /settings/shortcuts`, `PUT /settings/shortcuts` | Remap a shortcut and use it. Not listed in Settings on iPhone, which has no keyboard. |
| Blacklist | `/app/settings/blacklist`, `frontend/src/features/settings/BlacklistSettings.tsx` | `GET /settings/blacklist`, `PUT /settings/blacklist` | Hide tags in Explore, Subscriptions, the gallery, or any of them. Laid out like Subscriptions: add a tag or paste a list, hidden tags as pills folded after 8 rows, remove with Edit and Undo, or switch to the list as text with Show as text beside Edit (Subscriptions does the same for its searches). |
| Appearance | `/app/settings/appearance`, `frontend/src/features/settings/AppearanceSettings.tsx` | None; stored on the device | Choose mode, accent and the quick button beside each page's main corner button; the choice survives a restart. |
| Extra settings | `/app/settings/extra`, `frontend/src/features/settings/ExtraSettings.tsx` | `GET /settings/extra`, `PUT /settings/extra`, `GET /cache`, `GET /tagging`, `PUT /tagging` | Change display preferences. Debug info, off by default, shows the counts of automatic tagging, the Keep the best quality progress and the space the cache uses. Errors that tell you what to do stay visible without it. |
| Keep the best quality | `/app/settings/extra`, `frontend/src/features/settings/BestQualityProgress.tsx` | `GET /best-quality/status`, `PUT /settings/extra` | Off by default. When a post shows a library picture, video or GIF with more pixels, or as many with less compression, the better file replaces it in place and keeps its tags, stars, marks, favorites and Library place; the old file goes to the trash. A video or a GIF is replaced only by one of its own format, with the same length, frames and sound. With Debug info also on, Extra shows the progress: state (also when videos wait for Wi-Fi on iPhone), files compared, outcomes and the latest replacements. |
| Donate and credits | Settings, `frontend/src/features/settings/SettingsMenu.tsx` | None | Open the Support page in the system browser from the centered Donate link below the settings list. The credits below it link to laskystar and e1547. |
| Report issue | `/app/settings/report`, `frontend/src/features/settings/ReportIssueSettings.tsx`, `native/src/app/settings/report.rs` | `GET /report`, `POST /report/logging`, `POST /report/window-error` | Logs start off. Turn them on per device before reproducing an issue. Add what happened, review the latest log, copy the report or open a prefilled GitHub issue. |
| New version | `/app/settings` and every main page, `frontend/src/features/app-update/` | `GET /update`, `GET/POST /update/install`, `POST /update/restart` | When GitHub has a newer release, a card says so in the side menu, or at the top of Library and Explore on a phone, until it is closed; What's new shows the release notes. On Linux, Update installs it with its progress and Restart opens it; on iPhone, Open releases opens the page. A failed install offers Try again and the releases page. The native preview opens release notes from the Settings offer or the version notice. Closing the notice saves the version on this device. Its separate Flatpak identity cannot install the desktop release. |
| Health | None | `GET /health` | The interface can tell that the core is running. |

## Background work

These jobs run in the core without a route of their own.

| Job | Acceptance check |
| --- | --- |
| Folder watcher and periodic rescan | A file added to a folder appears in the gallery without a manual scan. |
| Favorites auto-sync | Sites with automatic sync on get new favorites within 15 minutes and a full sync at start and once a day. |
| Tag database refresh | The alias, implication and category tables are imported again each week. |
| WD14 backfill | Files without WD14 tags get them. |
| Missing source scan | Fluffle and SauceNAO search newest files first, daily for a week and then after intervals of 7, 14, 28 and 90 days. Searches stop at an accepted match or the last attempt. SauceNAO follows the quota its answers report; a pause survives a restart. With Debug info on, a file's Sources say its place in the queue. |
| Duplicate policy runs | A confirmed policy runs again when the library changes. |
| Device sync folder | Settings → Backup & sync connects Google Drive or a WebDAV folder, one at a time. |
| Device sync download | While the app is open, changes of other devices are looked for every 2 minutes, or every 10 on an iPhone on mobile data. Only the changes not read yet are downloaded. |
| Device sync upload | A change uploads to the sync folder within 2 minutes, alone in a small file; read marks alone within 10 minutes; leaving the app uploads at once. |
| Preview cache cleanup | Old and least recently viewed booru previews are removed. |
| Keep the best quality worker | With the option on, while the app is idle, posts due for a comparison are compared one a second until none is left, then again every 30 minutes; the iPhone also runs it in the long background window. The favorites sync queues favorites whose post says its file is better. A copy is downloaded only when the disk keeps 1 GiB free; on iPhone, videos and GIFs only on Wi-Fi. |

## Booru engines

The baseline is the nine engines registered in
`core/src/booru_engines.rs`: e621, Danbooru, Gelbooru,
FurAffinity, Moebooru, Philomena, Sankaku, Shimmie and Szurubooru.
Capabilities differ by engine. Compare each site's actions in the engine
code rather than assuming every engine supports every action.

## Media

The core serves media to the interface over local HTTP. Files are not
protected by a login. Video must play and seek; ADR 0004 records that video
fails through the `tauri://` protocol on the Linux Flatpak.

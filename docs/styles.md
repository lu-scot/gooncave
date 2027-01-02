# Interface look

GoonCave has one look: Material 3. Settings → Appearance sets the mode (light,
dark or system), the accent colour, the sections shown under a file and the quick
button of each page. Mode and accent change no layout, content or behaviour.

## Shared components

The owner chose to hide the Android and iPhone status bars in landscape and restore them in
portrait. The iOS controller follows the appearance mode selected in the app. The full-width app frame paints its own background behind the camera.
Lu’s Design takes the larger horizontal inset on each side from the browser safe
area and Android’s display cutout, converted to CSS pixels after load and rotation. In
portrait the background continues behind the transparent status bar. Content
and controls stay clear of the camera in every orientation. The owner requires
a transparent navigation bar with no separate background.

On Android and iPhone, rotate from portrait to landscape in both directions
and back. Open Library, a file and the menu in light and dark modes. The area
behind the camera must follow each screen’s background immediately. Check that
the camera covers no tiles or buttons, that the clock hides in landscape and
returns in portrait, and that no strip appears behind the navigation indicator.

File details use the shared
FileTagsSection with vocabulary suggestions. Settings uses the shared
centered quick action captions.
Library and Explore share the fullscreen zoom handler. Touch gestures update
the media transform directly. Changing the item or leaving fullscreen clears it.

[Lu's Design](https://github.com/lu-scot/lus-design) supplies the shared
controls, icons, dialogs, menu, media tiles, grid, search and settings panels.
Look up components in its [inventory](https://github.com/lu-scot/lus-design/blob/main/INVENTORY.md).
Make new controls and changes there. For example, a switch size change belongs
in Lu's Design and reaches GoonCave through a reviewed [dependency update](development.md#updating-lus-design).

The active route renders inside one `main` landmark so screen readers can
jump past the menu to the page, including comments and file information.
Settings groups donation, privacy and credit links in a navigation landmark
named “Support and credits”, separate from “Main menu”.

GoonCave composes routes and screens, owns preferences and authentication,
and passes data, actions and platform capabilities to the shared views.
`frontend/src/design.ts` connects the views to the existing API at startup.
Use controlled views when a standalone example would start a second store.
For example, the lock screen displays a prompt while GoonCave decides when
to lock and verifies the code. Pass the native code deadline as `retryAt` in
Unix milliseconds to both the lock screen and settings. The shared provider
keeps dialog shortcuts active until the last queued prompt closes.

`frontend/src/index.css` imports the shared base and component styles and
registers GoonCave's sources for Tailwind. Fonts ship in the build. The host
applies the saved mode and accent before rendering.

## Setup hints

With no sites, Accounts shows one hint and Add site. With sites, Sync favorites and Add site use the same standard button size and spacing from their descriptions.

Account setup may require leaving the app to obtain a key. Each empty view
offers its own next step so users can return at their own pace. Library
offers account setup and file import. Explore offers account setup.
Subscriptions links to subscription settings and History to Extra.

After an in-app import, Library suggests automatic lookup below the grid
when it is off. This keeps tiles still while settings load. The hint uses
cached source settings if present. Imports mark the counts stale so File
sources refreshes progress on the next visit. With one enabled site, Accounts checks the shared
sync settings on supported devices. Before replacing a sync folder, the app checks the current number of files stored only there. If the check fails, the change stops. With two or more enabled sites, Accounts can
suggest matching images across sites when matching is off. Explore offers
Blacklist in the search panel when no tags are blocked and a site can be
searched. The existing Subscribe action remains the only subscription prompt.

Opening a card's action or dismissing it hides that hint on this device.
The sidebar waits 24 hours from the first launch that records a timestamp,
including on upgrades, to leave the first day for basic setup. Update notices
take priority. Visiting Extra also retires its hint. The timestamp and choices
stay in local storage and do not sync.

## Provider support

At the bottom of a suggested site's settings, Supported features uses the
same heading as Options. Both rows stay visible so readers can see limitations
without expanding a panel. Unavailable says None when all features work.
The table and the site picker use the same engine catalog and feature checks.
The table also lists newest posts, tag import and source link matching, which
all suggested providers support. The preset key or the same host identifies
a suggested provider even when added by address. Its engine must match the preset. Other hosts may implement
only part of an engine, so they get no table. Account checks stay at the top
and reflect the current credentials. The table adds no requests or storage.

## How the look is applied

| Piece | Where | What it does |
| --- | --- | --- |
| Choice | `frontend/src/stores/appearanceStore.ts` | `mode`, `accent`, the hidden sections under a file and the quick button of each page, saved per device in `localStorage` (`gooncave:appearance`). A saved `style` from an older version is ignored. |
| Accents | `lus-design/helpers/lib/accents` | 13 colours round the colour wheel, from Pastel orange (the default) back to red and orange. |
| Page attributes | `applyAppearance` in `frontend/src/lib/appearanceTheme.ts` | Sets `class="dark"` and `color-scheme` on `<html>`, and writes the accent tokens. |
| Colours | `lus-design/base.css` (base tokens) and `lus-design/helpers/lib/theme` (accent tokens) | See [Colours](#colours). |
| Shapes and motion | `lus-design/components.css` | See [Components](#components). |

## Colours

The page is almost black in dark mode (`--page-background: 0 0% 0%`) and light
grey in light mode. Surfaces just above it (cards, bars, inputs, panels) are
neutral greys in both modes. The chosen colour never changes a surface.

Only these tokens take the accent, and `appearanceTheme.ts` writes them from a
Material 3 scheme (`SchemeExpressive`):
`--primary`, `--primary-foreground`, `--ring`, `--accent-link`. They colour
the selected tab, the chosen button of a group, a switch that is on, the primary
button, links, and the focus ring.

Components read semantic tokens only: `--background`, `--page-background`,
`--foreground`, `--card`, `--popover`, `--primary`, `--primary-foreground`,
`--secondary`, `--muted`, `--muted-foreground`, `--accent`, `--border`,
`--input`, `--ring`, `--accent-link`, `--destructive`, `--warning`, `--success`,
`--section` (the panel behind a settings group), `--surface-media` (the band
behind a picture). Each is an `H S% L%` triple: write `hsl(var(--token))` or
`hsl(var(--token) / 0.5)`. `--accent` is the neutral hover fill, not the chosen
colour.

The detail view takes no colour from the open image.

`frontend/src/lib/appearanceTheme.test.ts` checks that for every accent, in dark
and light, the text on an accent fill reaches 4.5:1 and the accent reaches 4.5:1
on every surface.

Literal colours are allowed only on top of media (picture buttons, video bar):
white ink on a dark fill, because the picture is behind them, not the page.

## Components

Use the shared classes (`.btn`, `.btn-group`, `.list-group-segmented`,
`.form-control`, `Switch`, `.confirm-menu`, `.file-detail-overlay-btn`,
`.explore-action-btn`) and a new feature inherits the look.

| Component (class) | Look |
| --- | --- |
| Button (`.btn`, `.btn-outline-light`) | Pill; tonal fill (`--muted`), edge the same colour; corners square slightly under a press |
| Chosen button (`.btn-primary`) | Accent fill |
| Coloured outline (`.btn-outline-danger` etc.) | Faint fill of its colour |
| Option group (`.btn-group`) | Separate segments, round ends, chosen one fully round |
| List (`.list-group-segmented`) | Separate rows with tight inner corners |
| Panel (`.appearance-group`, `.rounded.border.border-secondary`) | Filled with `--section`, no outline |
| Input (`.form-control`, `.form-select`) | Pill, tonal fill |
| Switch (`Switch` in `lus-design/components/ui/switch`, `role="switch"`) | 52×32 track, handle 16 / 24 / 28 px. Every on/off choice uses it; the app has no square checkboxes |
| Side menu (`.app-menu`, `.app-menu-drawer`) | Column of views; the open one takes the accent fill. Stays showing from 1024 px, slides in below it, follows the full horizontal drag from the initial touch, and pushes the page aside by its own width. On a phone the pushed page's corners curve like the screen's |
| Lens (`.search-lens`) and panel (`.search-panel`) | The only control over the page, in the accent colour. The order always has a chip under the title, without a remove button at its default. The lens counts the filters that can be removed; opens a sheet from the bottom, or a panel over the lens from 1024 px |
| Page title (`.page-title`) | Large display font with the view icon |
| Pool bar (`.pool-nav`) | `--section` panel, no outline; Prev/Next tonal pills |
| Picture buttons, video bar (`.file-detail-overlay-btn`, `.video-controls-bar`) | Tonal fill |
| Choice menu (`.confirm-menu`) | One joined group above the destructive action |
| Messages (toasts, `.file-detail-star-undo`) | Accent fill |

Favourited, starred and voted controls fill with the accent and draw a solid icon
(`.is-on`, `.is-active`, `.is-voted`); card videos show only play/pause and a
time track; tapping the open view in the menu clears its search and glides to the top.

Moving between the views of the menu changes the page at once, with no slide.
Within Settings, opening a deeper page slides it in and returning slides it out.
The moving pages reach the edges of their column, from the menu to the window's
right edge and from its top to its bottom, over the padding of `.page-shell`.
Pages at the same depth switch immediately. Reduced motion disables the slides,
and an interactive back swipe controls the movement itself on platforms with the app gesture.
Android uses only system Back. The Subscriptions search input can shrink with its wrapper so Subscribe and the clear button stay separate.

In Library and Explore, opening a file, changing file or entering fullscreen
shows media controls for four seconds. Tapping the media toggles them on release;
scrolling and dragging leave visibility unchanged. Using a control restarts the
timer after release. Mouse movement anywhere in the detail view restarts the
timer, including over pool indicators and other
controls below the media. Leaving the view also starts a fresh timer.
Mouse hover, keyboard focus and paused custom video playback keep controls
visible. Hidden controls do not take
taps. In inline and fullscreen video views, playback and fullscreen share the
bottom row. Fullscreen shows no other button: stars, votes, favourites, arrows and
the actions menu stay in the normal view, and keyboard shortcuts still work.
Elapsed time and duration stay on one line; the seek track shrinks to make room.
Delete stays in file info. Controls respect device safe areas without reserving
space for native player controls. All platforms, including iPhone, use the app's playback bar and the same visibility
state for playback and fullscreen controls. During playback,
tapping the video toggles all controls together without pausing it. Use the
play/pause button on touch screens; mouse clicks on the video still toggle
playback. Starting playback restarts the four-second timer.

Hover styles apply only to a pointer that can hover (`@media (hover: hover)`),
so a finger passing over a button does not light it up.

Pinching zooms only a fullscreen picture; elsewhere the page does not zoom.
In fullscreen the app scales the picture itself, so the exit button stays on
screen. One finger moves around a zoomed picture and swipes to the next file at
1:1.

On a phone (width under 768 px) the favourite, star and vote buttons leave the picture
and sit at the screen's bottom right (`PhoneActions`), always shown outside
fullscreen. Toasts rise above them.

## Motion

What a finger drags follows the finger from start to end and glides the rest of the
way when let go (`lus-design/helpers/lib/fingerOpening`), never waiting for a threshold to play.

Shapes move on the expressive spring `--ease-spring`. Every animation stops under
`prefers-reduced-motion: reduce`.

## Adding a feature

1. Use semantic tokens. No colour literals outside media overlays.
2. Build from the shared classes. Check the result in light and dark, with a
   few accents, at 375 px and at desktop width.
3. A group with one chosen item: use `.btn-group` with `.btn-primary`.
4. Turn on reduced motion and check that nothing moves.

## Known traps

- **Wrappers break child selectors.** A rule written with `>` skips an item
  inside a wrapper (a button with a help dot sits in `.btn-help`). Use
  descendant selectors for groups, or style the wrapper's child explicitly.
- **`:is()` and `:where()` cannot hold pseudo-elements.** List a `::before` as a
  separate selector.
- **Chosen-state rules can outweigh position rules.** In a joined strip, the
  "chosen" rule must not be more specific than the "first/last" corner rules.
- **Background tabs freeze frames and animations.** Use timers, not
  `requestAnimationFrame`, for anything that must run there; test motion in a
  visible tab.

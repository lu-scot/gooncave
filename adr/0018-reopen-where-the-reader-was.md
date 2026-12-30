# ADR 0018: A Phone Reopens the App Where the Reader Was

## Status

Accepted on 2026-12-30.

## Context

1. iOS and Android close an app in the background without a word when they need
   its memory. The next start opened the Library at its top, so a reader who
   answered a message lost their place in Subscriptions.
2. The app keeps a list and the place in it only in memory. Asking the sites
   again gives other posts, and takes a request for each page already loaded.
3. Android can start the core on another local address, and the browser storage
   of the old address is then out of reach.

## Decision

- **The core keeps the place**, in its cache on the device. It is neither synced
  nor in backups. Two entries: `resume:place`, written each time the app goes
  to the background, and `resume:list`, the posts loaded in Explore, written
  one second after a page loads and in the background when it changed.
- **Phones only.** On a desktop, closing the window is a choice.
- **12 hours.** Later the app starts on the Library.
- **At most 3,000 Explore posts**, about 8 MB. A longer list is not kept, and
  the search reopens from its top.
- **The Library is asked again**, and the reader is put back on the file they
  were at, or the nearest of 50 on each side when it is gone. It waits for the
  grid's width and for the duplicate stacks, which change where tiles are.
- **The history is rebuilt** under the page, so Back works as before.

## Alternatives rejected

- **Keep it in the browser storage.** Lost when the address changes, and capped
  at about 5 MB.
- **Ask the sites for the pages again.** Slow, one request for each page, and
  the posts can be others.
- **Keep only the page, without the position.** The reader still has to scroll
  back through everything they had loaded.

## Limits

An app closed by hand reopens in place too: the phone does not say who closed
it. Open dialogs, unsent text and a video's position are not kept.

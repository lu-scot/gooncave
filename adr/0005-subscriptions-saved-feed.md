# ADR 0005: Subscriptions as a Saved Feed Synced in the Background

## Status

Accepted on 2026-11-19. Replaces the live feed of #714. The rule for a removed
search was replaced on 2026-12-30 (see "A changed subscription keeps the
feed").

## Date

2026-11-19

## Context

1. #526 (2026-10-13) saved the feed: a refresh read new posts into SQLite and
   the feed listed them.
2. #702 (2026-11-16) set the refresh to the newest page (40 posts) of each
   search, at most 24 requests per site, then 3 older pages.
3. On a refresh, older posts appeared inside earlier days (#710): posts past
   the first 40 of a search, and searches past the 24 requests, were reached
   later by backfill.
4. #714 removed the saved feed: each feed page asked every search of every
   site live. Its PR recorded the cost: the first page needs many requests
   with many Danbooru or Gelbooru searches.
5. Measured on the owner's library (359 searches on e621, Danbooru, Rule34
   and FurAffinity): the first page took 108 s, 68 s of it for 181 Danbooru
   requests (two tags per query). With Unread only, posts already read had to
   be downloaded again to be skipped, so a load showed one post or none. A
   five-minute cache of the site pages helped only a reopening within five
   minutes.

## Decision

- **Saved feed.** A sync reads each search newest first until it reaches
  the newest post it saved before, with no cap of posts or requests per
  search. It runs every 15 minutes and when the feed opens, skipping the
  searches read in the last five minutes.
- **Opening asks no site.** The feed lists the saved posts by date. Unread
  only is a database filter.
- **Older posts are read when the reader reaches them.** A search that may
  have older posts limits the list to its oldest saved date until it reads
  further, so a post found later never lands among posts already shown.
- **New posts wait above.** Posts the sync finds while the feed is open are
  not inserted above the reader; a label at the top says how many and
  reloads.
- **A changed subscription keeps the feed** (2026-12-30). Removing a search
  deletes the site's saved posts that show its tags and no tags of a search
  still followed. The open feed drops those posts and keeps the others and the
  reader's place. An added search is read in the background: those of its
  posts that belong among the posts shown join them at their dates, without
  moving what is on screen, and the older ones come with Load more. Only
  counting them in the label for new posts was tried first: they stayed out of
  the list until the reader loaded it again. While a post is open the list waits for it to
  close.
- **Danbooru** searches only the tags that have posts or are aliases there;
  the lookup is kept a day.
- **Device only.** The saved feed is not synced and not in backups.

## Consequences

- The first opening after installing reads one page per search (15 s
  measured on the owner's library).
- A saved post does not record which search found it, so a removed search is
  recognized by its tags. A post that shows the tags of no followed search
  stays: the site listed it for a reason its tags do not tell. Exclusions and
  terms such as `score:>5` are ignored, so a post can stay although the search
  left would not list it.
- The site's saved posts are deleted and read again, and the open feed loads
  from its first page, when tags cannot tell: a search removed or still
  followed has only terms such as `score:>5`, only exclusions or a wildcard, has
  letters other than plain Latin ones, or is a pool on a site other than e621.
  The same happens when a site's address or engine changes.
- The database grows by about 8 MB a month on the owner's subscriptions
  (about 58 posts a day, about 4 KB each). Posts older than 365 days are
  deleted when the feed loads from its first page.
- Saved posts can be read offline.

## Rejected alternatives

- **Live feed (#714):** slow on every opening and with Unread only; see
  Context.
- **Saved feed ordered by discovery time (#710):** moves late posts to the
  top instead of reading them in time.
- **Caching the live feed's site pages:** helps only a reopening within the
  cache time.

- **Recording per post which search found it:** needs a migration, and
  Danbooru answers two tags per request without saying which one matched.
- **Deleting a site's posts on every removed search** (the rule until
  2026-12-30): one Unfollow emptied the feed and sent the reader back to the
  top.

## Before changing this

Going back to a live feed brings back the slow openings. Capping the sync
per search or per site brings back older posts inside earlier days.

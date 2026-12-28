# ADR 0018: Bind pending favorite imports to the original account

## Context

The core saves a pending favorite before contacting the site, in case the
app closes before the local file is imported. A site entry can be edited
to use another account. Its ID stays the same and cannot identify which
account asked for the favorite.

## Decision

Store a device-local account revision on each site. Rotate it when the
address, engine or username changes, or when the session used to write
favorites changes. Keep it when a display name or preference changes,
or when the API key of the same named API account is renewed.

Each new import records the revision and a unique intent ID. A retry or
completion uses both. If a favorited post was removed and added again
while its first download ran, that download cannot clear the new intent.

Keep older pending rows without an account revision, with no automatic
replay. Signing in to the original account and choosing Sync favorites
downloads the posts that account has already favorited. The native
preview shows these instructions when it finds unresolved imports.

## Alternatives considered

- Use the site ID alone. Editing a site's credentials can send an old
  favorite to the replacement account.
- Use the site's last edit time. Renaming a site or changing a sync option
  would discard a valid retry.
- Bind old rows to the site's current account during migration. The old
  schema has no evidence that the current account made those requests.

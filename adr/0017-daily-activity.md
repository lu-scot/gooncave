# Daily activity across installations

## Status

The dedicated Worker and EU D1 database are provisioned on a personal Cloudflare
account. The approved recovery window is seven days on Workers Free. Reassess
retention before changing plans.
Reuse the Worker source across apps with a separate deployment, database and
schedule per app. This keeps reports separate without sending an app identifier.

## Decision

Ask once per installation, including upgrades, with no default. Declining gives
the same access as accepting. Settings → Extra → Privacy changes this choice.
The local database stores the choice for all windows. Only a visible, unlocked app with consent can start a report. A day is UTC.
Neither sync, app updates, builds nor tests initiate reports.

A release sends the UTC day, one daily installation code and optionally one
daily group code to a Cloudflare Worker. Each code comes from a distinct random
UUID, its purpose and the day. The report also says whether it is the first of
the ISO week (`firstThisWeek`). Only the group seed and the date of the week's
first report travel through existing sync. The Worker receives no seeds, folder
identifiers, hardware identifiers, provider details, searches or content.
Cloudflare handles the source IP in transit. The Worker never reads it, matches
on it or logs request bodies.
Treat codes as pseudonymous while they can link reports on the same day.

D1 keeps one row per day and installation. Hourly at minute five UTC the
Worker saves totals for closed days and removes their reports in a single
batch. Reject new reports while an earlier day still has individual reports. Monitor scheduled failures to keep live retention under 48 hours.
[Time Travel](https://developers.cloudflare.com/d1/reference/time-travel/)
can recover deleted data for another seven days on Free or thirty on Paid.
Totals remain indefinitely, including the daily count of first reports of the
week. Withdrawal stops future reports on that device.
No identity lookup exists to retrieve an individual's past reports.

### Weekly users

Unique users of an ISO week, Monday to Sunday in UTC, are the sum of its daily
`firstThisWeek` counts. The flag adds no code that links days. A week is not
measured when a group or unlinked installation reported without the flag, or when
the sum is below the busiest day. With one day of data, that day is the week.
Otherwise it shows the average of its closed days with data and the range
between the busiest day and the sum of the days.

The flag must ship in the first public release that includes statistics. The
latest release, v2.11.1, does not include them. Adding the flag later would
require asking people who already consented again.

### Dashboard

A separate Worker, `gooncave-activity-dashboard`, reads the same D1 database.
It renders HTML on the server, without browser JavaScript. Each ISO week is one
row with its seven days, newest first. The ranges are 30, 90 and 365 days,
extended to whole weeks. A warning appears when reports of earlier days still
wait for cleanup, from 00:10 UTC for yesterday. A D1 failure shows an error,
never zero.

Cloudflare Access protects the whole dashboard Worker. The Worker also requires
`ctx.access.aud` to equal its `ACCESS_AUD` secret and otherwise answers 403.
It is therefore closed before Access is set up. Cloudflare validates the
signature and expiry behind `ctx.access`, so the Worker manages no keys.
D1 bindings have no documented read-only mode. The dashboard code contains only
SELECT statements. `POST /activity` stays public on the ingestion Worker.

## Alternatives and limits

A mandatory account or QR pairing would add setup. Counting installations alone
would count a synced phone and desktop twice. A permanent server-side identifier
would allow tracking across days. A self-hosted backend needs ongoing operations.
The public ingestion endpoint cannot prove that a sender is an actual installation.
Use the report for adoption estimates only. Never use it for billing.

For weekly users, an average alone would give no unique number. A weekly code
would link the days or keep individual data for about nine days instead of under
48 hours. The flag has these limits:

- Two devices of one group count twice if the second reports before syncing the
  first one's date.
- A report whose answer is lost can count again.
- One client that does not send the flag makes its week not measured.
- Unique users from before the flag cannot be recovered.

For the dashboard, Cloudflare Custom Dashboards read GraphQL metrics, Workers
logs and traces, and Log Explorer, not D1 queries. A route in the ingestion
Worker would require scoping Access to a path, and each page change would
redeploy ingestion. Verifying the Access JWT in the Worker would add key
management that `ctx.access` avoids.

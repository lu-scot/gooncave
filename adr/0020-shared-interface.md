# ADR 0020: Use Lu's Design for the shared interface

## Status

Accepted by the owner on 2026-12-31.

## Context

The initial export preserved an independent reference for comparing the two
interfaces. Keeping both implementations would require fixes such as changes
to swipe thresholds to be repeated in every app.

## Decision

The owner chose Lu's Design as the source for shared components and styles.
Pin a public GitHub HTTPS archive by full commit in the frontend manifest and
commit the lockfile with its integrity digest. Start with 1.0.0-rc.1 and
adopt 1.0.0 after parity checks. Review later updates in the consuming app.

The integration uses the same React runtime and query client. GoonCave owns
the router, data transport, local preferences, authentication and native
actions. Controlled components receive state and callbacks from the host.
See [Interface look](../docs/styles.md#shared-components).

## Alternatives and consequences

- Following a moving branch would let a rebuild change the interface without
  a reviewed dependency change.
- Importing a second application shell would duplicate state. A menu could
  open against a different store from the page that should close it.
- A public registry would require separate publication and account setup.
  The selected archive requires access to GitHub during installation.
  The packaged app needs no connection to GitHub to render these controls.

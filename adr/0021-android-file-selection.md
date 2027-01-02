# ADR 0021: Select individual files on Android

## Status

Accepted by the owner.

## Context

The Android chooser introduced in [#802](https://github.com/lu-scot/gooncave/pull/802)
offered both a document picker and a folder picker. Android could open the
folder picker directly. Its "Use this folder" action imported all supported
files at that level and retained permission for the next visit.

## Decision

The owner chose one Add files action using ACTION_OPEN_DOCUMENT with
multiple selection. A separate folder action would preserve bulk import
but retain a permission and a second path the owner no longer needs.

## Consequences

The person selects the files to import, including when importing everything
in a folder. Cancel imports nothing. Existing folder grants are unused.

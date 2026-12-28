#!/bin/sh
set -eu
status=0
/app/lib/gooncave/gooncave-native "${XDG_DATA_HOME:?Flatpak application storage unavailable}/native" || status=$?
# A running sandbox keeps its original version. Open the installed version in a new one.
[ "$status" -eq 75 ] && exec flatpak-spawn --latest-version gooncave-preview
exit "$status"

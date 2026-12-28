#!/bin/sh
set -eu
exec /app/lib/gooncave/gooncave-native "${XDG_DATA_HOME:?Flatpak application storage unavailable}/native"

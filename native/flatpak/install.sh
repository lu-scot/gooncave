#!/usr/bin/env bash
set -euo pipefail

app_id=app.gooncave.nativepreview
install -Dm755 "$1" /app/lib/gooncave/gooncave-native
install -Dm755 native/flatpak/gooncave-preview.sh /app/bin/gooncave-preview
install -Dm644 "native/flatpak/$app_id.desktop" "/app/share/applications/$app_id.desktop"
install -Dm644 desktop/icons/app-icon-512.png "/app/share/icons/hicolor/512x512/apps/$app_id.png"

target="$(rustc -vV | sed -n 's/^host: //p')"
cargo metadata --locked --format-version 1 --filter-platform "$target" | python3 -c '
import json
import shutil
import sys
from pathlib import Path

packages = {p["name"]: Path(p["manifest_path"]).parent
            for p in json.load(sys.stdin)["packages"]}
for package in ("gooncave-native", "makepad-widgets", "makepad-script"):
    destination = Path("/app/share/gooncave/makepad") / package.replace("-", "_") / "resources"
    shutil.copytree(packages[package] / "resources", destination, dirs_exist_ok=True,
                    ignore=shutil.ignore_patterns("android"))
'

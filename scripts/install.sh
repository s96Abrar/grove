#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "$(uname -s)" != Darwin ]; then
  echo "scripts/install.sh installs the macOS app and needs macOS. For the Linux preview see docs/LINUX.md." >&2
  exit 1
fi

bash scripts/build-app.sh
python3 scripts/verify_app.py dist/Stirro.app

destination="${STIRRO_INSTALL_DIR:-/Applications}"
mkdir -p "$destination"
staging=$(mktemp -d "$destination/.stirro-install.XXXXXXXX")
trap 'rm -rf "$staging"' EXIT
ditto dist/Stirro.app "$staging/Stirro.app"
python3 scripts/verify_app.py "$staging/Stirro.app"
if [ -e "$destination/Stirro.app" ]; then
  backup="$destination/Stirro backup $(date +%Y%m%d-%H%M%S).app"
  if [ -e "$backup" ]; then backup="$destination/Stirro backup $(date +%Y%m%d-%H%M%S)-$$.app"; fi
  mv "$destination/Stirro.app" "$backup"
  if ! mv "$staging/Stirro.app" "$destination/Stirro.app"; then
    mv "$backup" "$destination/Stirro.app"
    exit 1
  fi
  echo "Previous installation saved at $backup"
else
  mv "$staging/Stirro.app" "$destination/Stirro.app"
fi
echo "Installed $destination/Stirro.app"
if [ -e "$destination/Grove.app" ]; then
  echo "Grove.app, the old name, is still in $destination. Stirro copies its workspace and settings on the first launch; delete it once you have checked them."
fi
open "$destination/Stirro.app"

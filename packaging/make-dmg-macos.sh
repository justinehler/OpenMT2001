#!/usr/bin/env bash
# Build a drag-to-Applications image without Finder or third-party tooling.
set -euo pipefail
if [[ $# != 2 ]]; then
  echo 'usage: make-dmg-macos.sh APP OUTPUT.dmg' >&2
  exit 2
fi
app=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
output=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
[[ -f "$app/Contents/Info.plist" && -f "$app/Contents/Resources/START HERE.txt" ]] || {
  echo 'DMG needs a complete staged app and its macOS start guide.' >&2
  exit 1
}
scratch=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/openmt-dmg.XXXXXX")
trap 'rm -rf "$scratch"' EXIT
layout="$scratch/layout"
mkdir "$layout"
# Populate the fixed root entries in lexical order; ditto preserves the app's
# extended attributes, notarization ticket and code seal without re-signing it.
ln -s /Applications "$layout/Applications"
ditto --rsrc --extattr "$app" "$layout/OpenMT2001.app"
cp "$app/Contents/Resources/START HERE.txt" "$layout/START HERE.txt"
hdiutil create -volname OpenMT2001 -srcfolder "$layout" -fs HFS+ -format UDZO -ov "$output"
hdiutil verify "$output"
hdiutil imageinfo "$output"

#!/usr/bin/env bash
# Build a drag-to-Applications image without Finder or third-party tooling.
set -euo pipefail
if [[ $# != 2 ]]; then
  echo 'usage: make-dmg-macos.sh APP OUTPUT.dmg' >&2
  exit 2
fi
app=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
output=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
[[ -f "$app/Contents/Info.plist" ]] || {
  echo 'DMG needs a complete staged app.' >&2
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
# Keep installation guidance outside the already sealed, stapled app.
cat > "$layout/START HERE.txt" <<'GUIDE'
OpenMT2001 for macOS (Apple Silicon)

Drag OpenMT2001.app onto Applications, eject this disk image, then open
OpenMT2001 from Applications. Keep the bundled FFmpeg inside the app.

You need your own Monopoly Tycoon game files; none are included here.
Follow setup to select your installed game folder, disc or ISO image.
Keep your original files and saves backed up. This is an alpha build.
The bundled alpha tester guide is inside the app at
Contents/Resources/docs/ALPHA.md (Finder: Show Package Contents).
GUIDE
hdiutil create -volname OpenMT2001 -srcfolder "$layout" -fs HFS+ -format UDZO -ov "$output"
hdiutil verify "$output"
hdiutil imageinfo "$output"

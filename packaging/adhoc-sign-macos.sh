#!/usr/bin/env bash
# Seal the complete app even when Developer ID credentials are unavailable.
set -euo pipefail
app="${1:?usage: adhoc-sign-macos.sh path/to/OpenMT2001.app}"
[[ -f "$app/Contents/Info.plist" ]] || { echo 'Signing needs complete .app metadata.' >&2; exit 1; }

# Sign nested code before the outer bundle so its resource seal covers every
# packaged executable. Metadata and resources must already be in place.
codesign --force --sign - "$app/Contents/MacOS/ffmpeg"
codesign --force --sign - "$app/Contents/MacOS/openmt2001"
codesign --force --sign - "$app"
codesign --verify --deep --strict --verbose=2 "$app"
codesign -dv --verbose=2 "$app"

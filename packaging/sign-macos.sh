#!/usr/bin/env bash
# No credentials are printed, even if the caller enabled shell tracing.
set +x
set -euo pipefail
for variable in MACOS_CERTIFICATE_P12_BASE64 MACOS_CERTIFICATE_PASSWORD MACOS_SIGNING_IDENTITY \
  MACOS_NOTARY_APPLE_ID MACOS_NOTARY_PASSWORD MACOS_NOTARY_TEAM_ID; do
  if [[ -z "${!variable:-}" ]]; then
    echo 'macOS signing/notarization credentials incomplete; sealing app with an ad-hoc signature.'
    exec bash "$(dirname "${BASH_SOURCE[0]}")/adhoc-sign-macos.sh" "$@"
  fi
done

app="${1:?usage: sign-macos.sh path/to/OpenMT2001.app}"
[[ -f "$app/Contents/Info.plist" ]] || { echo 'Signing needs complete .app metadata.' >&2; exit 1; }
scratch=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/var/tmp}}/openmt-sign.XXXXXX")
keychain="$scratch/signing.keychain-db"
cleanup() {
  security delete-keychain "$keychain" >/dev/null 2>&1 || true
  rm -rf "$scratch"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
keychain_password=$(openssl rand -hex 32)
printf '%s' "$MACOS_CERTIFICATE_P12_BASE64" | base64 --decode > "$scratch/certificate.p12"
security create-keychain -p "$keychain_password" "$keychain" >/dev/null
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"
security import "$scratch/certificate.p12" -k "$keychain" -P "$MACOS_CERTIFICATE_PASSWORD" \
  -T /usr/bin/codesign >/dev/null
security set-key-partition-list -S apple-tool:,apple:,codesign: -s \
  -k "$keychain_password" "$keychain" >/dev/null
rm "$scratch/certificate.p12"

# Sign every Mach-O, including ffmpeg and dylibs, inside-out. Do not use
# codesign --deep for signing: each nested executable needs hardened runtime.
while IFS= read -r -d '' executable; do
  if file -b "$executable" | grep -q 'Mach-O'; then
    codesign --force --timestamp --options runtime --keychain "$keychain" \
      --sign "$MACOS_SIGNING_IDENTITY" "$executable"
  fi
done < <(find "$app/Contents" -depth -type f -print0)
while IFS= read -r -d '' bundle; do
  codesign --force --timestamp --options runtime --keychain "$keychain" \
    --sign "$MACOS_SIGNING_IDENTITY" "$bundle"
done < <(find "$app/Contents" -depth -type d \( -name '*.app' -o -name '*.framework' -o -name '*.xpc' -o -name '*.bundle' \) -print0)
codesign --force --timestamp --options runtime --keychain "$keychain" \
  --sign "$MACOS_SIGNING_IDENTITY" "$app"
codesign --verify --deep --strict "$app"

# Credentials live only in the temporary keychain; notarize the fully assembled
# app and staple before the caller creates the final archive and checksums.
xcrun notarytool store-credentials openmt-notary --keychain "$keychain" \
  --apple-id "$MACOS_NOTARY_APPLE_ID" --team-id "$MACOS_NOTARY_TEAM_ID" \
  --password "$MACOS_NOTARY_PASSWORD" >/dev/null
ditto -c -k --keepParent "$app" "$scratch/notarize.zip"
xcrun notarytool submit "$scratch/notarize.zip" --keychain "$keychain" \
  --keychain-profile openmt-notary --wait --timeout 20m --output-format json > "$scratch/result.json"
python3 -c 'import json,sys; sys.exit(0 if json.load(open(sys.argv[1])).get("status") == "Accepted" else "Notarization was not accepted")' "$scratch/result.json"
xcrun stapler staple "$app"
xcrun stapler validate "$app"

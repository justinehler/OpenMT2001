#!/usr/bin/env bash
# Credentials enter only through the signing step's environment; never trace them.
set +x
set -euo pipefail
scripts=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
[[ -z "${GITHUB_OUTPUT:-}" ]] || printf 'signed=false\n' >> "$GITHUB_OUTPUT"
for variable in MACOS_CERT_P12_BASE64 MACOS_CERT_PASSWORD APPLE_API_KEY_P8_BASE64 \
  APPLE_API_KEY_ID APPLE_API_ISSUER_ID APPLE_TEAM_ID; do
  if [[ -z "${!variable:-}" ]]; then
    echo 'macOS signing/notarization credentials incomplete; sealing app with an ad-hoc signature.'
    exec bash "$scripts/adhoc-sign-macos.sh" "$@"
  fi
done

app="${1:?usage: sign-macos.sh path/to/OpenMT2001.app}"
[[ -f "$app/Contents/Info.plist" ]] || { echo 'Signing needs complete .app metadata.' >&2; exit 1; }
IDENTITY='Developer ID Application: Justin Ehler (WB7BUK5Z7C)'
[[ "$APPLE_TEAM_ID" == WB7BUK5Z7C ]] || { echo 'Signing team does not match the configured identity.' >&2; exit 1; }
umask 077
scratch=$(mktemp -d "${RUNNER_TEMP:?}/openmt-sign.XXXXXX")
printf '%s\n' "$scratch" > "$RUNNER_TEMP/openmt-signing-state"
keychain="$scratch/signing.keychain-db"
cleanup() {
  bash "$scripts/cleanup-macos-signing.sh"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
keychain_password=$(openssl rand -hex 32)
printf '%s' "$MACOS_CERT_P12_BASE64" | base64 --decode > "$scratch/certificate.p12"
printf '%s' "$APPLE_API_KEY_P8_BASE64" | base64 --decode > "$scratch/AuthKey.p8"
chmod 600 "$scratch/certificate.p12" "$scratch/AuthKey.p8"
# create-keychain can itself change the search list: snapshot before creating it.
security list-keychains -d user > "$scratch/keychains.txt"
python3 - "$scratch" <<'PY'
import json, pathlib, shlex, sys
root = pathlib.Path(sys.argv[1])
(root / 'keychains.json').write_text(json.dumps(shlex.split((root / 'keychains.txt').read_text())))
PY
security create-keychain -p "$keychain_password" "$keychain" >/dev/null
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"
security import "$scratch/certificate.p12" -k "$keychain" -P "$MACOS_CERT_PASSWORD" \
  -T /usr/bin/codesign >/dev/null
security set-key-partition-list -S apple-tool:,apple:,codesign: -s \
  -k "$keychain_password" "$keychain" >/dev/null
rm "$scratch/certificate.p12"
# Structured paths preserve spaces when putting the temporary keychain first.
python3 - "$scratch" <<'PY'
import json, pathlib, subprocess, sys
root = pathlib.Path(sys.argv[1])
previous = json.loads((root / 'keychains.json').read_text())
subprocess.run(['security', 'list-keychains', '-d', 'user', '-s',
                str(root / 'signing.keychain-db'), *previous], check=True)
PY

# Rust/wgpu Metal and rodio CoreAudio use system frameworks; FFmpeg is a
# separately signed child process. No JIT or unsigned plug-ins need entitlements.
sign() {
  codesign --force --options runtime --timestamp --sign "$IDENTITY" \
    --keychain "$keychain" "$1"
}
sign "$app/Contents/MacOS/ffmpeg"
while IFS= read -r -d '' executable; do
  if [[ "$executable" != "$app/Contents/MacOS/ffmpeg" ]] && file -b "$executable" | grep -q 'Mach-O'; then
    sign "$executable"
  fi
done < <(find "$app/Contents" -depth -type f -print0)
while IFS= read -r -d '' bundle; do
  sign "$bundle"
done < <(find "$app/Contents" -depth -type d \( -name '*.app' -o -name '*.framework' -o -name '*.xpc' -o -name '*.bundle' \) -print0)
sign "$app"
codesign --verify --deep --strict --verbose=2 "$app"
# The temporary keychain is on the search list only during signing.
bash "$scripts/cleanup-macos-signing.sh" --restore-search-list

ditto -c -k --keepParent "$app" "$scratch/notarize.zip"
submit_status=0
xcrun notarytool submit "$scratch/notarize.zip" --key "$scratch/AuthKey.p8" \
  --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER_ID" \
  --wait --timeout 75m --output-format json > "$scratch/result.json" || submit_status=$?
if ! python3 - "$scratch/result.json" "$submit_status" <<'PY'
import json, sys
try:
    with open(sys.argv[1]) as stream:
        result = json.load(stream)
except (ValueError, OSError):
    # No JSON result: the wait timed out or the submission failed; the notarytool message is in the log above.
    print('notarytool returned no result (wait timed out or submission failed).', file=sys.stderr)
    sys.exit(1)
sys.exit(0 if result.get('status') == 'Accepted' and sys.argv[2] == '0' else 1)
PY
then
  submission_id=$(python3 - "$scratch/result.json" <<'PY'
import json, sys
try:
    with open(sys.argv[1]) as stream:
        print(json.load(stream).get('id', ''))
except (ValueError, OSError):
    pass
PY
)
  if [[ -n "$submission_id" ]]; then
    xcrun notarytool log "$submission_id" --key "$scratch/AuthKey.p8" \
      --key-id "$APPLE_API_KEY_ID" --issuer "$APPLE_API_ISSUER_ID" || true
  fi
  echo 'Notarization was not accepted.' >&2
  exit 1
fi
xcrun stapler staple "$app"
xcrun stapler validate "$app"
assessment=$(spctl --assess --type execute -vv "$app" 2>&1) || { printf '%s\n' "$assessment"; exit 1; }
printf '%s\n' "$assessment"
grep -q 'accepted' <<< "$assessment"
grep -q 'Notarized Developer ID' <<< "$assessment"
[[ -z "${GITHUB_OUTPUT:-}" ]] || printf 'signed=true\n' >> "$GITHUB_OUTPUT"

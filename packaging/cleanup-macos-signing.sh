#!/usr/bin/env bash
# Called by the signing trap AND an always() workflow step; needs no secrets.
set +x
set -euo pipefail
state="${RUNNER_TEMP:?}/openmt-signing-state"
[[ -f "$state" ]] || exit 0
IFS= read -r scratch < "$state"
[[ "$scratch" == "$RUNNER_TEMP"/openmt-sign.* && "$scratch" != *'..'* && -d "$scratch" ]] || {
  echo 'Refusing unexpected signing cleanup path.' >&2
  exit 1
}
status=0
if [[ -f "$scratch/keychains.json" ]]; then
  if python3 - "$scratch/keychains.json" <<'PY'
import json, subprocess, sys
with open(sys.argv[1]) as stream:
    previous = json.load(stream)
subprocess.run(['security', 'list-keychains', '-d', 'user', '-s', *previous], check=True)
PY
  then
    rm "$scratch/keychains.json"
  else
    status=1
  fi
fi
[[ "${1:-}" != --restore-search-list ]] || exit "$status"
rm -f "$scratch/certificate.p12" "$scratch/AuthKey.p8"
if [[ -f "$scratch/signing.keychain-db" ]]; then
  security delete-keychain "$scratch/signing.keychain-db" >/dev/null 2>&1 || status=1
fi
# Keep the cleanup state on failure so the workflow's always() step can retry.
if [[ "$status" == 0 ]]; then
  rm -rf "$scratch"
  rm -f "$state"
fi
exit "$status"

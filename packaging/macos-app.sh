#!/bin/bash
# Complete package.py's staged app before signing or archiving it.
set -euo pipefail
if [[ $# != 3 ]]; then
  echo 'usage: macos-app.sh APP_PATH VERSION COMMIT' >&2
  exit 2
fi
script_dir=$(cd -- "$(dirname -- "$0")" && pwd)
exec "${PYTHON:-python3}" "$script_dir/macos_app.py" "$@"

#!/usr/bin/env bash
# Fake render client: validates plugin mounting without building Tauri.
set -euo pipefail
echo "fake-client: started" >&2
if [ -n "${DSH_LITE_URL:-}" ]; then
  echo "fake-client: got DSH_LITE_URL (token redacted): $(printf '%s' "$DSH_LITE_URL" | sed -E 's/(token|t)=[^&]+/\1=<redacted>/')" >&2
else
  echo "fake-client: NO DSH_LITE_URL" >&2
fi
sleep 3
exit 0

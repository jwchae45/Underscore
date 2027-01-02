#!/usr/bin/env bash
# Writes <file>.sig as the updater of the app reads it, with the version that the updater compares
# with the one it is told. Needs minisign, TAURI_SIGNING_PRIVATE_KEY and its _PASSWORD.
# Usage: scripts/sign-update.sh <version> <file>
set -euo pipefail
version=$1 file=$2
name=$(basename "$file")
keys=$(mktemp -d)
trap 'rm -r "$keys"' EXIT
base64 --decode <<< "$TAURI_SIGNING_PRIVATE_KEY" > "$keys/private"
jq --raw-output .plugins.updater.pubkey "$(dirname "$0")/../client/src-tauri/tauri.conf.json" | base64 --decode > "$keys/public"
minisign -S -s "$keys/private" -m "$file" -x "$keys/signature" \
  -t "$(printf 'timestamp:%s\tfile:%s\tversion:%s' "$(date +%s)" "$name" "$version")" \
  <<< "$TAURI_SIGNING_PRIVATE_KEY_PASSWORD" > /dev/null
minisign -V -q -p "$keys/public" -m "$file" -x "$keys/signature"
base64 --wrap=0 "$keys/signature" > "$file.sig"

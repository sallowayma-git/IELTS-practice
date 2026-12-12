#!/usr/bin/env bash
# OTA channel release helper (GitHub prerelease `ielts-evo-ota-stable` + optional mirror).
#
#   ensure                 create the channel release if missing
#   publish FILE...        publish packs, checkpoint the signed OTA state,
#                          then update the GitHub/mirror aliases
#   mirror FILE...         upload FILEs to the mirror only (release installers;
#                          GitHub already hosts them in the versioned release)
#
# The prerelease serves updater clients at a fixed tag. GitHub's latest release
# stays available for desktop downloads.
set -euo pipefail

TAG="${OTA_TAG:-ielts-evo-ota-stable}"
OUT="${OTA_OUT:-dist/ota}"
[[ "$TAG" == ielts-evo-ota-stable ]] || { echo "Unexpected OTA channel" >&2; exit 1; }

ensure() {
  if ! gh release view "$TAG" >/dev/null 2>&1; then
    gh release create "$TAG" --target "${GITHUB_SHA:?}" --prerelease --latest=false \
      --title "IELTS EVO OTA channel (stable)" \
      --notes "Signed OTA channel: ota.json, content packs and the updater manifest. Managed by CI; do not edit by hand."
  fi
}

mirror_upload() {
  local file="$1"
  [ -n "${OTA_MIRROR_BUCKET:-}" ] || return 0
  local prefix="${OTA_MIRROR_PREFIX:-ielts-evo-ota-stable}"
  local endpoint=()
  [ -n "${OTA_MIRROR_ENDPOINT:-}" ] && endpoint=(--endpoint-url "$OTA_MIRROR_ENDPOINT")
  aws s3 cp "$file" "s3://$OTA_MIRROR_BUCKET/$prefix/$(basename "$file")" "${endpoint[@]}" --only-show-errors
}

publish() {
  python "$(dirname "$0")/ota_channel_publish.py" --tag "$TAG" publish --out "$OUT" "$@"
}

case "${1:-}" in
  ensure) ensure ;;
  publish) shift; publish "$@" ;;
  mirror) shift; for file in "$@"; do mirror_upload "$file"; done ;;
  *) echo "usage: $0 ensure|publish FILE...|mirror FILE..." >&2; exit 2 ;;
esac

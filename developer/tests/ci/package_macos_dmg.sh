#!/bin/bash
# Seal only the desktop image. Keep the signed .app.tar.gz byte-for-byte intact.
set -euo pipefail
bundle=target/aarch64-apple-darwin/release/bundle
app="IELTS EVO.app"
guide="首次打开必读.txt"
helper="2-首次打开.command"
assets=assets/release/macos
shopt -s nullglob
images=("$bundle"/dmg/*.dmg)
[[ ${#images[@]} -eq 1 ]] || { echo "Expected one Tauri DMG" >&2; exit 1; }
work="$(mktemp -d "$bundle/dmg/.build.XXXXXX")"
work="$(cd "$work" && pwd -P)"
mount="$work/mounted"
trap 'if [[ -d "$mount/$app" ]]; then hdiutil detach "$mount" || exit 1; fi; rm -rf "$work"' EXIT
mkdir "$work/source" "$mount" "$work/update"
# Exercise the archive layout and signature required by the macOS OTA installer.
archives=("$bundle"/macos/*.app.tar.gz)
[[ ${#archives[@]} -eq 1 && -s "${archives[0]}.sig" ]]
tar -xzf "${archives[0]}" -C "$work/update"
codesign --verify --deep --strict "$work/update/$app"
"$work/update/$app/Contents/MacOS/ielts-evo-tauri" --verify-sidecar
ditto "$bundle/macos/$app" "$work/source/$app"
ln -s /Applications "$work/source/Applications"
install -m 755 "$assets/mac-first-launch.command" "$work/source/$helper"
install -m 644 "$assets/mac-first-launch-guide.txt" "$work/source/$guide"
hdiutil create -volname "IELTS EVO" -srcfolder "$work/source" -format UDZO -fs HFS+ "$work/release.dmg"
hdiutil verify "$work/release.dmg"
hdiutil attach -readonly -nobrowse -mountpoint "$mount" "$work/release.dmg"
[[ "$(readlink "$mount/Applications")" == /Applications ]]
entries=("$mount"/*)
[[ ${#entries[@]} -eq 4 && -f "$mount/$guide" && ! -L "$mount/$guide" ]]
[[ -x "$mount/$helper" && ! -L "$mount/$helper" ]]
cmp "$assets/mac-first-launch.command" "$mount/$helper"
bash -n "$mount/$helper"
cmp "$assets/mac-first-launch-guide.txt" "$mount/$guide"
[[ "$(plutil -extract CFBundleIdentifier raw "$mount/$app/Contents/Info.plist")" == com.sallowayma.ieltsevo ]]
codesign --verify --deep --strict --verbose=2 "$mount/$app"
"$mount/$app/Contents/MacOS/ielts-evo-tauri" --verify-sidecar
mkdir "$work/installed"
ditto --qtn "$mount/$app" "$work/installed/$app"
"$mount/$helper" --verify-copy "$work/installed/$app"
if "$mount/$helper" --verify-copy "$work/absent.app"; then
  echo "First-launch helper accepted a missing app" >&2
  exit 1
fi
hdiutil detach "$mount"
mv -f "$work/release.dmg" "${images[0]}"

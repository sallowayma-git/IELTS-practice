#!/usr/bin/env bash
# linuxdeploy can patch the RPATH of every ELF in usr/bin after build.rs hashes it.
set -euo pipefail
shopt -s nullglob
images=(target/{,x86_64-unknown-linux-gnu/}release/bundle/appimage/*.AppImage)
[[ ${#images[@]} -eq 1 ]] || { echo "Expected one AppImage" >&2; exit 1; }
image="$(realpath "${images[0]}")"
runtime=src-tauri/binaries/ielts-agent-runtime-x86_64-unknown-linux-gnu
work="$(mktemp -d "$(dirname "$image")/.finalize.XXXXXX")"
trap 'rm -rf "$work"' EXIT
(cd "$work" && "$image" --appimage-extract >/dev/null)
root="$work/squashfs-root"
sidecar="$root/usr/bin/ielts-agent-runtime"
[[ -f "$sidecar" && ! -L "$sidecar" ]]
if cmp -s "$runtime" "$sidecar"; then
  exit 0
fi

echo "Restoring the frozen sidecar after linuxdeploy RPATH changes"
install -m 755 "$runtime" "$sidecar"
"$root/usr/bin/ielts-evo-tauri" --verify-sidecar
offset="$("$image" --appimage-offset)"
[[ "$offset" =~ ^[1-9][0-9]*$ ]]
[[ "$(dd if="$image" bs=1 count=4 skip="$offset" status=none)" == hsqs ]]
rebuilt="$work/$(basename "$image")"
head -c "$offset" "$image" > "$rebuilt"
mksquashfs "$root" "$work/data.squashfs" -noappend -all-root -no-progress -comp gzip
cat "$work/data.squashfs" >> "$rebuilt"
chmod 755 "$rebuilt"
tauri signer sign "$rebuilt"
mv -f "$rebuilt" "$image"
mv -f "$rebuilt.sig" "$image.sig"

#!/bin/bash
set -eu
export PATH=/usr/bin:/bin:/usr/sbin:/sbin

echo "IELTS EVO · 首次打开"
echo "本版本未经 Apple 公证。请确认镜像来自 IELTS EVO 官方 GitHub 发布页。"
volume="$(cd "$(dirname "$0")" && pwd -P)"
source_app="$volume/IELTS EVO.app"
for app in "/Applications/IELTS EVO.app" "$HOME/Applications/IELTS EVO.app"; do
  [[ -d "$app" && ! -L "$app" ]] || continue
  if [[ "$(defaults read "$app/Contents/Info.plist" CFBundleIdentifier)" != "com.sallowayma.ieltsevo" ]] ||
     ! cmp -s "$source_app/Contents/MacOS/ielts-evo-tauri" "$app/Contents/MacOS/ielts-evo-tauri" ||
     ! codesign --verify --deep --strict "$app"; then
    echo "应用与镜像不匹配或校验失败。请确认复制完成，并检查下载来源。"
    exit 1
  fi
  echo "正在打开 $app"
  echo "若系统无法验证开发者，确认来源可信后，请前往「系统设置 → 隐私与安全性」选择「仍要打开」。"
  if ! open "$app"; then
    open "x-apple.systempreferences:com.apple.preference.security?General" || true
    exit 1
  fi
  exit 0
done

echo "请先将 IELTS EVO 拖入「应用程序」，等复制完成后，再双击本脚本。"
exit 1

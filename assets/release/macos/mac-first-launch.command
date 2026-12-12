#!/bin/bash
# Double-click from the mounted DMG. Keep macOS quarantine and user consent intact.
set -eu
export PATH=/usr/bin:/bin:/usr/sbin:/sbin
volume="$(cd "$(dirname "$0")" && pwd -P)"
source_app="$volume/IELTS EVO.app"
guide="$volume/首次打开必读.txt"
identifier=com.sallowayma.ieltsevo

fail() {
  echo "$1" >&2
  if [[ "${check_only:-0}" != 1 ]]; then
    osascript - "$1" <<'APPLESCRIPT' || true
on run argv
  display dialog (item 1 of argv) with title "IELTS EVO · 首次打开" buttons {"好"} default button 1 with icon caution
end run
APPLESCRIPT
    [[ ! -f "$guide" ]] || open "$guide" || true
  fi
  exit 1
}

check_app() {
  local app="$1"
  [[ -d "$app" && ! -L "$app" ]] &&
    [[ "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" == "$identifier" ]] &&
    codesign --verify --deep --strict "$app" &&
    cmp -s "$source_app/Contents/MacOS/ielts-evo-tauri" "$app/Contents/MacOS/ielts-evo-tauri" &&
    cmp -s "$source_app/Contents/_CodeSignature/CodeResources" "$app/Contents/_CodeSignature/CodeResources"
}

# Test the mounted helper against a separate copy without launching any UI.
if [[ "${1:-}" == --verify-copy ]]; then
  check_only=1
  check_app "$source_app" && check_app "$2" || exit 1
  exit 0
fi

echo "IELTS EVO · 首次打开。正在检查镜像，请稍候。"
check_app "$source_app" || fail "镜像中的应用校验失败。请停止安装，从官方发布页重新下载完整镜像。"

app=""
existing=0
for candidate in "/Applications/IELTS EVO.app" "$HOME/Applications/IELTS EVO.app"; do
  [[ -e "$candidate" || -L "$candidate" ]] || continue
  existing=1
  if check_app "$candidate"; then
    app="$candidate"
    break
  fi
done

if [[ -z "$app" ]]; then
  [[ "$existing" == 0 ]] || fail "已安装的 IELTS EVO 与镜像不一致，或仍在复制。请等复制完成。若已安装其他版本，请从应用内检查更新。助手不会覆盖已有文件。"
  destination=/Applications
  if [[ ! -w "$destination" ]]; then
    destination="$HOME/Applications"
    mkdir -p "$destination" || fail "无法创建个人应用程序文件夹。请按说明手动安装。"
  fi
  app="$destination/IELTS EVO.app"
  echo "首次安装到 $app"
  # Reserve a new directory only. Never merge into an existing installation.
  mkdir "$app" || fail "无法创建应用目录。请检查权限，或手动拖入「应用程序」。"
  ditto --qtn "$source_app" "$app" || fail "复制未完成。请检查磁盘空间，移走本次未完成的副本后重试。"
  check_app "$app" || fail "安装副本校验失败，已停止。请检查磁盘空间和下载来源。"
fi

echo "正在打开 $app"
echo "如果系统无法验证开发者，确认来源可信后，在「隐私与安全性」找到 IELTS EVO，选择「仍要打开」。"
# LaunchServices can accept the request before Gatekeeper finishes.
if open "$app"; then
  for attempt in {1..10}; do
    if osascript -l JavaScript - "$app" <<'JXA' | grep -qx true
function run(argv) {
  ObjC.import('AppKit')
  const apps = $.NSWorkspace.sharedWorkspace.runningApplications
  for (let i = 0; i < apps.count; ++i) {
    const url = apps.objectAtIndex(i).bundleURL
    if (url && ObjC.unwrap(url.path) === argv[0]) return true
  }
  return false
}
JXA
    then
      echo "IELTS EVO 已启动。可以关闭此窗口并推出镜像。"
      exit 0
    fi
    sleep 1
  done
fi

choice="$(osascript <<'APPLESCRIPT'
set answer to display dialog "尚未确认 IELTS EVO 已启动。如果应用已打开，请点「完成」。若系统只是无法验证开发者，请先关闭系统提示，确认来源可信后，前往「隐私与安全性」下方的「安全性」，找到 IELTS EVO，点「仍要打开」并确认。若提示会损害电脑或文件损坏，请停止安装。" with title "IELTS EVO · 首次打开" buttons {"完成", "查看说明", "前往设置"} default button "前往设置"
return button returned of answer
APPLESCRIPT
)" || exit 1
case "$choice" in
  前往设置)
    open "x-apple.systempreferences:com.apple.preference.security?General" ||
      open -a "System Settings" || open "$guide"
    ;;
  查看说明) open "$guide" ;;
esac

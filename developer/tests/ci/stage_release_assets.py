#!/usr/bin/env python3
"""Stage the three desktop downloads and the signed files used by Tauri."""
from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import tempfile
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import quote

from ota_channel import read_release_notes, require_repository, evo_version
from release_mirror import decoded
from verify_updater_manifest import validate_manifest


PUBLIC_NOTES = "public-notes.md"


@dataclass(frozen=True)
class Package:
    platform: str
    bundle: str
    glob: str
    suffix: str
    target: str | None
    public: bool = False

    def name(self, version: str) -> str:
        return f"IELTS-EVO-{version.replace('+', '_')}-{self.suffix}"


PACKAGES = (
    Package("windows", "nsis", "*-setup.exe", "Windows-x64-Setup.exe", "windows-x86_64-nsis", True),
    Package("macos", "dmg", "*.dmg", "macOS-Apple-Silicon.dmg", None, True),
    Package("linux", "appimage", "*.AppImage", "Linux-x64.AppImage", "linux-x86_64-appimage", True),
    Package("windows", "msi", "*.msi", "Windows-x64.msi", "windows-x86_64-msi"),
    Package("macos", "macos", "*.app.tar.gz", "macOS-Apple-Silicon.app.tar.gz", "darwin-aarch64"),
    Package("linux", "deb", "*.deb", "Linux-x64.deb", "linux-x86_64-deb"),
    Package("linux", "rpm", "*.rpm", "Linux-x64.rpm", "linux-x86_64-rpm"),
)

DEFAULT_TARGETS = {
    "windows-x86_64": "windows-x86_64-nsis",
    "linux-x86_64": "linux-x86_64-appimage",
}


@dataclass(frozen=True)
class ReleaseLayout:
    repository: str
    tag: str
    version: str

    @property
    def machine_tag(self) -> str:
        return f"ota-{self.tag}"

    def asset_url(self, package: Package) -> str:
        tag = self.tag if package.public else self.machine_tag
        return f"https://github.com/{self.repository}/releases/download/{quote(tag, safe='')}/{package.name(self.version)}"

    @property
    def public_names(self) -> tuple[str, ...]:
        return tuple(package.name(self.version) for package in PACKAGES if package.public)

    @property
    def machine_names(self) -> tuple[str, ...]:
        payloads = tuple(package.name(self.version) for package in PACKAGES if not package.public)
        signatures = tuple(f"{package.name(self.version)}.sig" for package in PACKAGES if package.target)
        return payloads + signatures

    @property
    def updater_urls(self) -> dict[str, str]:
        urls = {package.target: self.asset_url(package) for package in PACKAGES if package.target}
        return urls | {target: urls[variant] for target, variant in DEFAULT_TARGETS.items()}

    @property
    def installation_instructions(self) -> str:
        windows, macos, linux = [self.asset_url(package) for package in PACKAGES if package.public]
        appimage = self.public_names[2]
        return (
            "## 下载安装\n\n"
            f"- [Windows（x64）]({windows}) · 下载 `.exe` 后双击安装。本版未做 Authenticode 签名，Windows 可能显示「未知发布者」，请核对下载来源。\n"
            f"- [macOS（Apple 芯片）]({macos}) · 双击镜像中的 `2-首次打开.command` 自动安装并尝试启动。若脚本被拦，可将 IELTS EVO 拖进「应用程序」并从那里双击打开。详见「首次打开必读.txt」，启动成功后再推出镜像。本社区版未经 Apple 公证。如提示 Apple 无法检查应用，仅在确认来源可信后关闭提示，前往「系统设置 → 隐私与安全性 → 安全性」，找到 IELTS EVO，点击「仍要打开」并确认。若提示会损害电脑或文件损坏，请停止安装。[Apple 说明](https://support.apple.com/zh-cn/102445)\n"
            f"- [Linux（x64）]({linux}) · 为 AppImage 添加执行权限后打开。需要 FUSE 2，保存凭据需要桌面密钥环。\n\n"
            "### 确认系统架构\n\n"
            "- Windows：打开「设置 → 系统 → 关于」，在「系统类型」中确认是 64 位操作系统、基于 x64 的处理器。\n"
            "- macOS：打开「 → 关于本机」，确认「芯片」显示 Apple 芯片（如 Apple M1）。\n"
            "- Linux：在终端运行 `uname -m`，确认输出为 `x86_64`。\n\n"
            "当前没有 Windows ARM64 或 32 位、Intel Mac、Linux ARM 或 32 位的安装包。\n\n"
            "### 启动 Linux AppImage\n\n"
            "```bash\n"
            f"chmod +x {appimage}\n"
            f"./{appimage}\n"
            "```\n"
        )


def release_layout(repository: str, tag: str) -> ReleaseLayout:
    version = evo_version(tag)
    return ReleaseLayout(require_repository(repository), tag, version)


def validate_release_manifest(document: object, layout: ReleaseLayout) -> list[str]:
    errors = validate_manifest(document, layout.version)
    if errors:
        return errors
    expected = layout.updater_urls
    platforms = document["platforms"]
    if platforms.keys() != expected.keys():
        errors.append("updater manifest does not contain exactly the release installer targets")
    for target, entry in platforms.items():
        if entry["url"] != expected.get(target):
            errors.append(f"platform {target} URL does not identify its release asset")
    for target, variant in DEFAULT_TARGETS.items():
        if platforms.get(target) != platforms.get(variant):
            errors.append(f"platform {target} does not match {variant}")
    return errors


def find_package(root: Path, package: Package) -> Path:
    platform_root = root / f"tauri-downloads-{package.platform}"
    matches = [path for path in platform_root.rglob(f"{package.bundle}/{package.glob}") if path.is_file()]
    if len(matches) != 1 or not matches[0].stat().st_size:
        raise ValueError(f"expected exactly one nonempty {package.suffix} build, found {matches}")
    if package.target and matches[0].stat().st_size > 512 * 1024 * 1024:
        raise ValueError(f"updater package exceeds 512 MiB: {package.suffix}")
    return matches[0]


def signed_entry(payload: Path, signature: Path, key: Path, work: Path, url: str) -> dict:
    value = signature.read_text(encoding="utf-8").strip()
    work.write_bytes(decoded(value))
    subprocess.run(
        ["minisign", "-V", "-H", "-q", "-m", str(payload), "-x", str(work), "-p", str(key)],
        check=True,
    )
    return {"url": url, "signature": value}


def stage_release_assets(root: Path, output: Path, layout: ReleaseLayout, public_key: str) -> None:
    files = {package: find_package(root, package) for package in PACKAGES}
    for name in ("installers", "machine"):
        (output / name).mkdir(parents=True, exist_ok=False)

    platforms = {}
    with tempfile.TemporaryDirectory() as temporary:
        key, work = (Path(temporary) / name for name in ("updater.pub", "bundle.minisig"))
        key.write_bytes(decoded(public_key))
        for package, original in files.items():
            name = package.name(layout.version)
            payload = output / ("installers" if package.public else "machine") / name
            shutil.copyfile(original, payload)
            if package.target:
                signature = output / "machine" / f"{name}.sig"
                shutil.copyfile(Path(f"{original}.sig"), signature)
                platforms[package.target] = signed_entry(payload, signature, key, work, layout.asset_url(package))
    platforms.update({target: platforms[variant] for target, variant in DEFAULT_TARGETS.items()})
    manifest = {"version": layout.version, "platforms": platforms}
    errors = validate_release_manifest(manifest, layout)
    if errors:
        raise ValueError("\n".join(errors))
    changes = read_release_notes(layout.version)
    public_notes = layout.installation_instructions
    if changes:
        public_notes += f"\n## 本版更新\n\n{changes}\n"
    (output / PUBLIC_NOTES).write_text(public_notes, encoding="utf-8")
    (output / "latest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--artifacts", type=Path)
    mode.add_argument("--manifest", type=Path)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--repository", required=True)
    parser.add_argument("--tag", required=True)
    args = parser.parse_args()
    try:
        layout = release_layout(args.repository, args.tag)
        if args.manifest:
            errors = validate_release_manifest(json.loads(args.manifest.read_bytes()), layout)
            if errors:
                raise ValueError("\n".join(errors))
        else:
            if not args.out:
                parser.error("--out is required with --artifacts")
            stage_release_assets(args.artifacts, args.out, layout, os.environ.get("TAURI_UPDATER_PUBKEY", ""))
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()

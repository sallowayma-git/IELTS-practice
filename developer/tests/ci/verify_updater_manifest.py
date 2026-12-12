#!/usr/bin/env python3
"""Validate the updater manifest before a draft GitHub release is published."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
from urllib.parse import unquote, urlparse

from ota_channel import evo_version


REQUIRED_TARGETS = {
    "windows-x86_64": ("nsis", "msi"),
    "darwin-aarch64": ("app",),
}
LINUX_INSTALLERS = {f"linux-x86_64-{kind}": f".{kind}" for kind in ("appimage", "deb", "rpm")}


def validate_manifest(document: object, expected_version: str) -> list[str]:
    errors: list[str] = []
    if not isinstance(document, dict):
        return ["updater manifest must be a JSON object"]

    version = str(document.get("version") or "").lstrip("v")
    if version != expected_version.lstrip("v"):
        errors.append(f"manifest version {version!r} does not match tag {expected_version!r}")

    platforms = document.get("platforms")
    if not isinstance(platforms, dict):
        return errors + ["updater manifest platforms must be an object"]

    for target, installers in REQUIRED_TARGETS.items():
        if target in platforms:
            continue
        for installer in installers:
            if f"{target}-{installer}" not in platforms:
                errors.append(f"missing updater platform: {target}-{installer} (or {target})")

    for target in LINUX_INSTALLERS:
        if target not in platforms:
            errors.append(f"missing updater platform: {target}")

    for target, entry in platforms.items():
        if not isinstance(entry, dict):
            errors.append(f"platform {target} must be an object")
            continue
        signature = entry.get("signature")
        if not isinstance(signature, str) or len(signature.strip()) < 32:
            errors.append(f"platform {target} has no valid signature")
        url = str(entry.get("url") or "").strip()
        try:
            parsed = urlparse(url)
        except ValueError:
            errors.append(f"platform {target} has an invalid download URL")
            continue
        if parsed.scheme != "https" or not parsed.netloc or parsed.username or parsed.password:
            errors.append(f"platform {target} has an invalid download URL")
        suffix = LINUX_INSTALLERS.get(target)
        if suffix and not unquote(parsed.path).lower().endswith(suffix):
            errors.append(f"platform {target} must point to a native {suffix} package")
    if "linux-x86_64" in platforms and platforms["linux-x86_64"] != platforms.get("linux-x86_64-appimage"):
        errors.append("legacy linux-x86_64 must match the linux-x86_64-appimage entry")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--tag", required=True)
    args = parser.parse_args()

    path = Path(args.manifest)
    try:
        document = json.loads(path.read_text(encoding="utf-8"))
        errors = validate_manifest(document, evo_version(args.tag))
    except (OSError, ValueError) as error:
        print(f"invalid updater manifest: {error}")
        return 1
    if errors:
        print(json.dumps({"status": "failed", "errors": errors}, indent=2))
        return 1
    print(json.dumps({"status": "passed", "platforms": sorted(document["platforms"])}, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

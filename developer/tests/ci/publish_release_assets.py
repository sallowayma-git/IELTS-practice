#!/usr/bin/env python3
"""Publish the staged installer and updater releases under the shared OTA lock."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.parse import unquote, urlsplit

from ota_channel import MAX_INSTALLER_BYTES, SAFE_NAME, evo_tag, evo_version
from release_mirror import Fingerprint, Mirror, verify_file_signature
from stage_release_assets import PUBLIC_NOTES, ReleaseLayout, release_layout, validate_release_manifest


READY_ASSET = "latest.json"
FROZEN_ASSET = "frozen-build.json"
MARKERS = (FROZEN_ASSET, READY_ASSET)


def file_digest(path: Path) -> str:
    with path.open("rb") as source:
        if path.stat().st_size == 0:
            raise ValueError(f"empty staged asset: {path}")
        return f"sha256:{hashlib.file_digest(source, 'sha256').hexdigest()}"


class GitHubReleases:
    def __init__(self, repository: str):
        self.repository = repository

    def gh(self, *args: str) -> None:
        subprocess.run(["gh", "release", *args, "--repo", self.repository], check=True)

    def latest_tag(self) -> str | None:
        lookup = subprocess.run(
            ["gh", "release", "view", "--repo", self.repository, "--json", "tagName"],
            capture_output=True, text=True,
        )
        if lookup.returncode:
            if lookup.stderr.strip() == "release not found":
                return None
            raise ValueError(f"unable to find the latest release: {lookup.stderr.strip()}")
        return json.loads(lookup.stdout)["tagName"]

    def make_latest(self, tag: str) -> None:
        subprocess.run(["gh", "release", "edit", tag, "--latest", "--repo", self.repository],
                       check=True, stdout=sys.stderr)

    def view(self, tag: str) -> dict | None:
        lookup = subprocess.run(
            ["gh", "release", "view", tag, "--repo", self.repository, "--json", "databaseId"],
            capture_output=True, text=True,
        )
        if lookup.returncode:
            if lookup.stderr.strip() == "release not found":
                return None
            raise ValueError(f"unable to find release {tag}: {lookup.stderr.strip()}")
        release_id = json.loads(lookup.stdout)["databaseId"]
        return json.loads(subprocess.check_output(["gh", "api", f"repos/{self.repository}/releases/{release_id}"]))

    def read(self, tag: str, name: str) -> bytes:
        return subprocess.check_output([
            "gh", "release", "download", tag, "--repo", self.repository, "--pattern", name, "--output", "-",
        ])

    def download(self, tag: str, name: str, output: Path) -> Path:
        self.gh("download", tag, "--pattern", name, "--output", str(output))
        return output


def inventory(release: dict, tag: str, prerelease: bool) -> dict[str, dict]:
    if release["tag_name"] != tag or release["prerelease"] != prerelease:
        raise ValueError(f"release identity does not match {tag}")
    assets = {asset["name"]: asset for asset in release["assets"]}
    if len(assets) != len(release["assets"]):
        raise ValueError(f"duplicate asset name in {tag}")
    return assets


def uploaded(asset: dict) -> bool:
    return asset.get("state") == "uploaded" and asset.get("size", 0) > 0


def checked_assets(release: dict | None, tag: str, prerelease: bool, names: set[str]) -> dict[str, dict]:
    if release is None:
        raise ValueError(f"release {tag} is missing")
    assets = inventory(release, tag, prerelease)
    if set(assets) != names or not all(uploaded(asset) for asset in assets.values()):
        raise ValueError(f"release {tag} has missing, incomplete, or unexpected assets")
    return assets


def check_draft(release: dict | None, tag: str, prerelease: bool, files: dict[str, Path]) -> None:
    if release is None:
        return
    assets = inventory(release, tag, prerelease)
    extra = assets.keys() - files.keys()
    if prerelease:
        extra -= {name for name in MARKERS if assets.get(name, {}).get("state") == "starter"}
    if not release["draft"] or extra:
        raise ValueError(f"refusing to replace a published release or unexpected assets on {tag}")


def stage_draft(remote: GitHubReleases, release: dict | None, tag: str, prerelease: bool,
                files: dict[str, Path], notes: Path) -> dict[str, dict]:
    if release is None:
        version = evo_version(tag.removeprefix("ota-"))
        title = f"IELTS EVO updater v{version}" if prerelease else f"IELTS EVO v{version}"
        identity = ["--prerelease", "--target", os.environ["GITHUB_SHA"]] if prerelease else ["--verify-tag"]
        remote.gh("create", tag, "--draft", "--latest=false", "--title", title, "--notes-file", str(notes), *identity)
        assets = {}
    else:
        assets = inventory(release, tag, prerelease)
        if prerelease:
            for name in MARKERS:
                if name in assets:
                    remote.gh("delete-asset", tag, name, "--yes")
        remote.gh("edit", tag, "--notes-file", str(notes))
    hashes = {name: file_digest(path) for name, path in files.items()}
    for name, path in files.items():
        asset = assets.get(name, {})
        if uploaded(asset) and asset.get("digest") == hashes[name]:
            continue
        options = ["--clobber"] if asset else []
        remote.gh("upload", tag, str(path), *options)
    confirmed = checked_assets(remote.view(tag), tag, prerelease, set(files))
    if any(confirmed[name].get("digest") != digest for name, digest in hashes.items()):
        raise ValueError(f"uploaded bytes do not match staged assets for {tag}")
    return confirmed


def updater_payloads(body: bytes, repository: str, version: str, *, historical: bool = False) -> dict[str, tuple[str, str]]:
    document = json.loads(body)
    layout = release_layout(repository, evo_tag(version))
    if not historical:
        errors = validate_release_manifest(document, layout)
        if errors:
            raise ValueError("; ".join(errors))
    platforms = document.get("platforms") if isinstance(document, dict) else None
    if (not isinstance(platforms, dict) or not platforms
            or str(document.get("version", "")).removeprefix("v") != version):
        raise ValueError("updater manifest must name installer platforms for the signed app version")
    payloads = {}
    for target, entry in platforms.items():
        signature = entry.get("signature") if isinstance(entry, dict) else None
        if not isinstance(signature, str) or len(signature.strip()) < 32:
            raise ValueError(f"platform {target} has no valid signature")
        address = entry.get("url")
        if not isinstance(address, str) or any(char.isspace() for char in address):
            raise ValueError(f"platform {target} has an invalid download URL")
        url = urlsplit(address)
        prefix = f"/{repository}/releases/download/"
        parts = url.path.removeprefix(prefix).split("/")
        if (url.scheme != "https" or url.netloc != "github.com" or not url.path.startswith(prefix)
                or url.query or url.fragment or len(parts) != 2
                or unquote(parts[0]) not in (layout.tag, layout.machine_tag)
                or not SAFE_NAME.fullmatch(parts[1])):
            raise ValueError(f"updater URL does not identify an asset of {repository} {layout.tag}: {address}")
        tag, name = unquote(parts[0]), parts[1]
        source = (tag, signature.strip())
        if payloads.setdefault(name, source) != source:
            raise ValueError(f"conflicting updater entries for mirror object {name}")
    return payloads


def ensure_updater_payloads(mirror: Mirror, remote: GitHubReleases, payloads: dict[str, tuple[str, str]],
                            sources: dict[str, Path] | None = None, releases: dict[str, dict] | None = None) -> None:
    sources = sources or {}
    releases = dict(releases or {})
    for tag, _ in payloads.values():
        if tag not in releases:
            releases[tag] = remote.view(tag)

    def ensure(name: str) -> None:
        tag, signature = payloads[name]
        release = releases[tag]
        if release is None:
            raise ValueError(f"updater release {tag} is missing")
        asset = inventory(release, tag, tag.startswith("ota-")).get(name, {})
        if not uploaded(asset):
            raise ValueError(f"updater asset {tag}/{name} is missing or incomplete")

        def source(path: Path) -> Path:
            payload = sources.get(name) or remote.download(tag, name, path)
            verify_file_signature(payload, signature)
            return payload

        match = re.fullmatch(r"sha256:([0-9a-f]{64})", asset.get("digest") or "")
        if match:
            mirror.ensure(name, Fingerprint(asset["size"], match[1]), source)
        else:
            # Older GitHub assets predate digest metadata. Verify from bytes.
            with tempfile.TemporaryDirectory() as temporary:
                path = source(Path(temporary) / name)
                expected = Fingerprint.file(path)
                if expected.size != asset["size"]:
                    raise ValueError(f"downloaded updater asset size does not match {tag}/{name}")
                mirror.ensure(name, expected, lambda _: path)

    if mirror.installer_workers == 1:
        for name in payloads:
            ensure(name)
        return
    # Names are unique and each task owns its download and signature verification.
    # Propagate every failure before any mutable alias can be written.
    with ThreadPoolExecutor(max_workers=mirror.installer_workers) as pool:
        list(pool.map(ensure, payloads))


def verify_manifest_assets(body: bytes, layout: ReleaseLayout, read_signature) -> None:
    document = json.loads(body)
    errors = validate_release_manifest(document, layout)
    if errors:
        raise ValueError("; ".join(errors))
    signatures = {}
    for entry in document["platforms"].values():
        name = entry["url"].rsplit("/", 1)[-1]
        if name not in signatures:
            signatures[name] = read_signature(f"{name}.sig").decode("utf-8").strip()
        if signatures[name] != entry["signature"].strip():
            raise ValueError(f"updater signature differs from staged signature: {name}")


def has_staged_build(machine: dict | None, layout: ReleaseLayout) -> bool:
    if machine is None:
        return False
    assets = inventory(machine, layout.machine_tag, True)
    return any(uploaded(assets.get(name, {})) for name in MARKERS)


def checked_marker(remote: GitHubReleases, tag: str, name: str, asset: dict) -> bytes:
    body = remote.read(tag, name)
    if asset.get("digest") != f"sha256:{hashlib.sha256(body).hexdigest()}" or asset["size"] != len(body):
        label = "updater manifest" if name == READY_ASSET else "frozen build"
        raise ValueError(f"downloaded {label} digest does not match {tag}")
    return body


def asset_fingerprints(assets: dict[str, dict], names: tuple[str, ...]) -> dict[str, dict]:
    return {name: {"size": assets[name]["size"], "digest": assets[name]["digest"]} for name in names}


def freeze_build(remote: GitHubReleases, output: Path, layout: ReleaseLayout, body: bytes,
                 public: dict[str, dict], machine: dict[str, dict]) -> None:
    frozen = output / FROZEN_ASSET
    frozen.write_text(json.dumps({
        "tag": layout.tag,
        "manifest": body.decode("utf-8"),
        "installers": asset_fingerprints(public, layout.public_names),
        "machine": asset_fingerprints(machine, layout.machine_names),
    }), encoding="utf-8")
    remote.gh("upload", layout.machine_tag, str(frozen))


def staged_manifest(remote: GitHubReleases, layout: ReleaseLayout, public: dict | None,
                    machine: dict | None) -> tuple[bytes, bool]:
    tag, machine_tag = layout.tag, layout.machine_tag
    installers = checked_assets(public, tag, False, set(layout.public_names))
    if not has_staged_build(machine, layout):
        raise ValueError(f"release {machine_tag} has no staged build")
    assets = inventory(machine, machine_tag, True)
    ready = uploaded(assets.get(READY_ASSET, {}))
    frozen = uploaded(assets.get(FROZEN_ASSET, {}))
    expected = set(layout.machine_names) | {name for name in MARKERS if uploaded(assets.get(name, {}))}
    # An interrupted readiness upload can leave a zero-byte starter beside the frozen build.
    incomplete_ready = frozen and assets.get(READY_ASSET, {}).get("state") == "starter" and machine["draft"]
    present = assets.keys() - ({READY_ASSET} if incomplete_ready else set())
    if present != expected or not all(uploaded(assets[name]) for name in expected):
        raise ValueError(f"release {machine_tag} has missing, incomplete, or unexpected assets")
    if not ready and (not public["draft"] or not machine["draft"]):
        raise ValueError(f"release {tag} was published without its readiness marker")
    body = checked_marker(remote, machine_tag, READY_ASSET, assets[READY_ASSET]) if ready else None
    if frozen:
        record = json.loads(checked_marker(remote, machine_tag, FROZEN_ASSET, assets[FROZEN_ASSET]))
        if not isinstance(record, dict) or not isinstance(record.get("manifest"), str):
            raise ValueError(f"release {tag} has an invalid frozen build")
        if (record.get("tag") != tag or record.get("installers") != asset_fingerprints(installers, layout.public_names)
                or record.get("machine") != asset_fingerprints(assets, layout.machine_names)):
            raise ValueError(f"release {tag} assets differ from the frozen build")
        original = record["manifest"].encode("utf-8")
        if ready and body != original:
            raise ValueError(f"release {tag} updater manifest differs from the frozen build")
        body = original
    verify_manifest_assets(body, layout, lambda name: remote.read(machine_tag, name))
    return body, ready


def write_manifest(output: Path, body: bytes) -> Path:
    output.mkdir(parents=True, exist_ok=True)
    path = output / READY_ASSET
    path.write_bytes(body)
    return path


def recover(remote: GitHubReleases, output: Path, tag: str, *, read_only: bool = False,
            sources: dict[str, Path] | None = None, download_installers: bool = False) -> None:
    layout = release_layout(remote.repository, tag)
    machine_tag = layout.machine_tag
    public = remote.view(tag)
    machine = remote.view(machine_tag)
    body, ready = staged_manifest(remote, layout, public, machine)
    manifest = write_manifest(output, body)
    if download_installers:
        # A retry must hash the exact frozen bytes, never a runner's rebuild.
        for name, (source_tag, signature) in updater_payloads(body, remote.repository, layout.version).items():
            is_machine = source_tag == machine_tag
            assets = inventory(machine if is_machine else public, source_tag, is_machine)
            path = output / ("machine" if is_machine else "installers") / name
            path.parent.mkdir(parents=True, exist_ok=True)
            if assets[name]["size"] > MAX_INSTALLER_BYTES:
                raise ValueError(f"oversized frozen installer: {name}")
            remote.download(source_tag, name, path)
            if file_digest(path) != assets[name]["digest"]:
                raise ValueError(f"frozen installer digest mismatch: {name}")
            verify_file_signature(path, signature)
    if read_only:
        return
    mirror = Mirror.configured()
    if mirror:
        payloads = updater_payloads(body, remote.repository, layout.version)
        ensure_updater_payloads(mirror, remote, payloads, sources=sources, releases={tag: public, machine_tag: machine})
    if not ready:
        if READY_ASSET in inventory(machine, machine_tag, True):
            remote.gh("delete-asset", machine_tag, READY_ASSET, "--yes")
        remote.gh("upload", machine_tag, str(manifest))
        asset = inventory(remote.view(machine_tag), machine_tag, True)[READY_ASSET]
        if not uploaded(asset) or asset["digest"] != file_digest(manifest):
            raise ValueError(f"uploaded updater manifest differs from the frozen build for {machine_tag}")
    if machine["draft"]:
        remote.gh("edit", machine_tag, "--draft=false", "--prerelease", "--latest=false")
    if public["draft"]:
        remote.gh("edit", tag, "--draft=false", "--latest=false")


def publish(remote: GitHubReleases, output: Path, tag: str) -> None:
    layout = release_layout(remote.repository, tag)
    machine_tag = layout.machine_tag
    machine_release = remote.view(machine_tag)
    if has_staged_build(machine_release, layout):
        recover(remote, output, tag)
        return
    installers = {path.name: path for path in (output / "installers").iterdir()}
    machine = {path.name: path for path in (output / "machine").iterdir()}
    if set(installers) != set(layout.public_names) or set(machine) != set(layout.machine_names):
        raise ValueError(f"{tag} release assets do not match the installer and updater layout")
    manifest = output / READY_ASSET
    body = manifest.read_bytes()
    verify_manifest_assets(body, layout, lambda name: machine[name].read_bytes())
    payloads = updater_payloads(body, remote.repository, layout.version)
    sources = installers | machine
    for name, (_, signature) in payloads.items():
        verify_file_signature(sources[name], signature)
    public_release = remote.view(tag)
    check_draft(public_release, tag, False, installers)
    check_draft(machine_release, machine_tag, True, machine)
    machine_notes = output / "machine-notes.md"
    machine_notes.write_text("Signed updater assets for automated updates. Managed by CI.\n", encoding="utf-8")
    public_assets = stage_draft(remote, public_release, tag, False, installers, output / PUBLIC_NOTES)
    machine_assets = stage_draft(remote, machine_release, machine_tag, True, machine, machine_notes)
    # Freeze the exact build before writing any versioned URL to the mirror.
    freeze_build(remote, output, layout, body, public_assets, machine_assets)
    recover(remote, output, tag, sources=sources)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--repository", required=True)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--recover", action="store_true")
    mode.add_argument("--preflight", action="store_true")
    mode.add_argument("--read-manifest", action="store_true")
    parser.add_argument("--download-installers", action="store_true")
    args = parser.parse_args()
    if not args.preflight and args.out is None:
        parser.error("--out is required")
    if args.download_installers and not args.read_manifest:
        parser.error("--download-installers requires --read-manifest")
    remote = GitHubReleases(args.repository)
    try:
        if args.preflight:
            layout = release_layout(args.repository, args.tag)
            print(str(has_staged_build(remote.view(layout.machine_tag), layout)).lower())
        elif args.recover or args.read_manifest:
            recover(remote, args.out, args.tag, read_only=args.read_manifest,
                    download_installers=args.download_installers)
        else:
            publish(remote, args.out, args.tag)
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

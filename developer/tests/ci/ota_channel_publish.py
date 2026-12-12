#!/usr/bin/env python3
"""Commit and recover an OTA publication under the shared workflow lock."""
from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
import re
import subprocess
import sys
import tarfile
import tempfile
from dataclasses import dataclass
from pathlib import Path

from ota_channel import (
    OTA_CHANNEL, RELEASE_REPOSITORY, SCHEMA_VERSION, SAFE_NAME, evo_tag, require_semver, verify_winning_reading_pack,
    winning_reading_entry,
)
from publish_release_assets import GitHubReleases, ensure_updater_payloads, inventory, updater_payloads, uploaded
from release_mirror import Fingerprint, Mirror, decoded, verify_file_signature


SNAPSHOT_NAME = re.compile(r"ota-snapshot-([0-9]{12})-([1-9][0-9]*)\.json")
STAGED_PACK_NAME = re.compile(r"content-(?:reading|writing-topics)-[0-9]+-([0-9a-f]{64})\.tar\.gz")
# Tauri's original release matrix shipped Windows and Linux x64 and Apple Silicon.
LEGACY_INSTALLERS = {
    "windows-x86_64": {
        "nsis": r"_x64-setup\.exe",
        "msi": r"_x64(?:_[a-z]{2}-[a-z]{2})?\.msi",
    },
    "darwin-aarch64": {
        "app": r"^IELTS[-._]EVO(?:_aarch64)?\.app\.tar\.gz",
    },
    "linux-x86_64": {
        "appimage": r"_amd64\.AppImage",
        "deb": r"_amd64\.deb",
        "rpm": r"\.x86_64\.rpm",
    },
}


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def encoded(data: bytes) -> str:
    return base64.b64encode(data).decode("ascii")


def verify_signature(body: bytes, signature: bytes) -> None:
    with tempfile.TemporaryDirectory() as temporary:
        message = Path(temporary) / "ota.json"
        message.write_bytes(body)
        verify_file_signature(message, signature)


@dataclass(frozen=True)
class Publication:
    body: bytes
    signature: bytes
    manifest: dict
    updater: bytes | None = None

    @property
    def sequence(self) -> int:
        return self.manifest.get("publication", {}).get("sequence", 0)

    @property
    def run_id(self) -> str:
        return self.manifest.get("publication", {}).get("id", "")

    @property
    def name(self) -> str:
        return f"ota-snapshot-{self.sequence:012d}-{self.run_id}.json"

    def serialize(self) -> bytes:
        return json.dumps({
            "body": encoded(self.body), "signature": encoded(self.signature),
            "updater": encoded(self.updater) if self.updater is not None else None,
        }, separators=(",", ":")).encode("utf-8")


def verified_manifest(body: bytes, signature: bytes) -> dict:
    verify_signature(body, signature)
    manifest = json.loads(body)
    if (not isinstance(manifest, dict) or manifest.get("schemaVersion") != SCHEMA_VERSION
            or not manifest.get("app", {}).get("version")):
        raise ValueError("invalid signed OTA manifest")
    if manifest.get("channel") != OTA_CHANNEL:
        raise ValueError("unexpected signed OTA channel")
    return manifest


def verified_publication(body: bytes, signature: bytes, updater: bytes | None = None) -> Publication:
    manifest = verified_manifest(body, signature)
    expected = manifest.get("publication", {}).get("updaterSha256")
    if (digest(updater) if updater is not None else None) != expected:
        raise ValueError("updater JSON does not match its signed OTA digest")
    if updater is not None:
        verify_updater_policy(manifest, updater)
    return Publication(body, signature, manifest, updater)


def verify_updater_policy(manifest: dict, updater: bytes) -> None:
    document = json.loads(updater)
    app = manifest["app"]
    platforms = document.get("platforms") if isinstance(document, dict) else None
    if not isinstance(platforms, dict) or not platforms:
        raise ValueError("updater manifest must contain installer platforms")
    signatures = set()
    for entry in platforms.values():
        signature = entry.get("signature") if isinstance(entry, dict) else None
        if not isinstance(signature, str) or not signature.strip():
            raise ValueError("updater platform is missing its installer signature")
        signatures.add(signature.strip())
    if str(document.get("version", "")).removeprefix("v") != app["version"] or signatures != set(app.get("installerSignatures", [])):
        raise ValueError("updater version or installer signatures differ from the signed OTA policy")


def legacy_updater_payloads(manifest: dict, body: bytes, repository: str, tag: str) -> dict[str, tuple[str, str]]:
    signed = manifest.get("publication", {})
    if "updaterSha256" in signed and digest(body) != signed["updaterSha256"]:
        raise ValueError("updater JSON does not match its signed OTA digest")
    verify_updater_policy(manifest, body)
    payloads = updater_payloads(body, repository, manifest["app"]["version"], historical=True)
    if any(source != tag for source, _ in payloads.values()):
        raise ValueError(f"legacy updater must reference assets in {repository} {tag}")
    platforms = json.loads(body)["platforms"]
    covered = set()
    for target, entry in platforms.items():
        family = target if target in LEGACY_INSTALLERS else target.rsplit("-", 1)[0]
        name = entry["url"].rsplit("/", 1)[-1]
        installers = LEGACY_INSTALLERS.get(family, {})
        kind = next((kind for kind, suffix in installers.items()
                     if re.search(suffix + r"\Z", name, re.IGNORECASE)), None)
        if kind is None or target not in (family, f"{family}-{kind}"):
            raise ValueError(f"legacy updater platform {target} does not match its installer {name}")
        if target == family and platforms.get(f"{family}-{kind}", entry) != entry:
            raise ValueError(f"legacy updater platform {target} conflicts with its {kind} entry")
        covered.add(family)
    if covered != LEGACY_INSTALLERS.keys():
        raise ValueError("legacy updater is missing a release platform")
    return payloads


def verify_release_fingerprint(tag: str, name: str, asset: dict, actual: Fingerprint) -> None:
    if actual.size != asset["size"] or (asset.get("digest") is not None
                                        and asset["digest"] != f"sha256:{actual.sha256}"):
        raise ValueError(f"downloaded bytes do not match the release asset {tag}/{name}")


def verify_legacy_installer_name(name: str, signature: str, version: str) -> None:
    # Check the authenticated filename using the same normalization as tauri-action.
    lines = decoded(signature).decode("utf-8").splitlines()
    comment = lines[2] if len(lines) >= 3 else ""
    match = re.fullmatch(r"trusted comment: timestamp:[0-9]+\t ?file:([^\t]+)(?:\t ?version:([^\t]+))?", comment)
    if match and match[2] in (None, version):
        original = re.sub(r"\.\.", ".", re.sub(r"[ ()\[\]{}]", ".", match[1].strip()))
        if name == original or (original.endswith(".app.tar.gz")
                                and name == f"{original.removesuffix('.app.tar.gz')}_aarch64.app.tar.gz"):
            return
    raise ValueError(f"updater asset {name} does not match the filename in its trusted signature")


class ReleaseAssets:
    def __init__(self, tag: str):
        self.tag = tag
        self.mirror = Mirror.configured()
        self.repository = os.environ.get("GITHUB_REPOSITORY", RELEASE_REPOSITORY)
        self.releases = GitHubReleases(self.repository)

    def assets(self) -> dict[str, bool]:
        result = subprocess.run(["gh", "release", "view", self.tag, "--repo", self.repository, "--json", "assets"],
                                check=True, capture_output=True)
        assets = json.loads(result.stdout)["assets"]
        # GitHub can leave an empty `starter` asset after a failed upload.
        self.metadata = {item["name"]: item for item in assets}
        if len(self.metadata) != len(assets):
            raise ValueError(f"duplicate asset name in {self.tag}")
        return {name: item.get("state") == "uploaded" and item.get("size", 0) > 0
                for name, item in self.metadata.items()}

    def content_digest(self, name: str) -> str | None:
        value = self.metadata.get(name, {}).get("digest")
        return value.removeprefix("sha256:") if value else None

    def get(self, name: str) -> bytes:
        return self.releases.read(self.tag, name)

    def put(self, name: str, data: bytes, *, replace: bool = False) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            file = Path(temporary) / name
            file.write_bytes(data)
            args = ["gh", "release", "upload", self.tag, str(file), "--repo", self.repository]
            if replace:
                args.append("--clobber")
            subprocess.run(args, check=True, stdout=sys.stderr)

    def download(self, name: str, output: Path) -> Path:
        return self.releases.download(self.tag, name, output)

    def recover_legacy_updater(self, manifest: dict, alias: bytes | None) -> bytes:
        version = require_semver(manifest["app"]["version"], "signed app version")
        tag = evo_tag(version)
        release = self.releases.view(tag)
        if release is None or release["draft"]:
            raise ValueError(f"signed app {tag} has no public desktop release for updater recovery")
        assets = inventory(release, tag, False)

        def verify(body: bytes) -> None:
            payloads = legacy_updater_payloads(manifest, body, self.repository, tag)
            with tempfile.TemporaryDirectory() as temporary:
                for name, (_, signature) in payloads.items():
                    asset = assets.get(name, {})
                    if not uploaded(asset):
                        raise ValueError(f"updater asset {tag}/{name} is missing or incomplete")
                    path = self.releases.download(tag, name, Path(temporary) / name)
                    verify_release_fingerprint(tag, name, asset, Fingerprint.file(path))
                    verify_file_signature(path, signature)
                    verify_legacy_installer_name(name, signature, version)
                    path.unlink()

        alias_error = None
        if alias is not None:
            try:
                verify(alias)
            except (ValueError, subprocess.CalledProcessError) as error:
                alias_error = error
            else:
                return alias
        marker = assets.get("latest.json", {})
        if not uploaded(marker):
            message = f"signed app release {tag} is missing a recoverable latest.json"
            if alias_error is not None:
                message += f"; stable alias validation failed: {alias_error}"
            raise ValueError(message)
        body = self.releases.read(tag, "latest.json")
        verify_release_fingerprint(tag, "latest.json", marker, Fingerprint(len(body), digest(body)))
        verify(body)
        return body

    def mirror_installers(self, publication: Publication) -> None:
        payloads = updater_payloads(
            publication.updater, self.repository, publication.manifest["app"]["version"], historical=True,
        )
        ensure_updater_payloads(self.mirror, self.releases, payloads)

    def ensure_latest_app(self, version: str) -> None:
        tag = evo_tag(version)
        if self.releases.latest_tag() == tag:
            return
        release = self.releases.view(tag)
        if (release is None or release["tag_name"] != tag or release["draft"] or release["prerelease"]):
            raise ValueError(f"signed app {tag} has no public desktop release to mark as Latest")
        self.releases.make_latest(tag)


def read_snapshot(remote: ReleaseAssets, name: str) -> Publication:
    snapshot = json.loads(remote.get(name))
    updater = snapshot.get("updater")
    publication = verified_publication(
        decoded(snapshot["body"]), decoded(snapshot["signature"]), decoded(updater) if updater is not None else None,
    )
    if publication.name != name:
        raise ValueError("OTA snapshot name does not match its signed publication identity")
    return publication


def current_publication(remote: ReleaseAssets, assets: dict[str, bool]) -> tuple[Publication | None, dict[str, str]]:
    snapshots = sorted((name, match) for name, ready in assets.items() if ready and (match := SNAPSHOT_NAME.fullmatch(name)))
    runs = {match[2]: name for name, match in snapshots}
    if len(runs) != len(snapshots) or len({match[1] for _, match in snapshots}) != len(snapshots):
        raise ValueError("duplicate OTA publication sequence or run ID")
    canonical = assets.get("ota.json") and assets.get("ota.json.sig")
    if snapshots:
        latest = read_snapshot(remote, snapshots[-1][0])
        if canonical:
            body, signature = remote.get("ota.json"), remote.get("ota.json.sig")
            if body != latest.body or signature != latest.signature:
                try:
                    document = verified_manifest(body, signature)
                except (ValueError, subprocess.CalledProcessError):
                    pass  # The two aliases can straddle an interrupted replacement.
                else:
                    sequence = document.get("publication", {}).get("sequence", 0)
                    if sequence >= latest.sequence and body != latest.body:
                        raise ValueError("a signed canonical manifest has no matching latest snapshot")
        return latest, runs
    if canonical:
        body, signature = remote.get("ota.json"), remote.get("ota.json.sig")
        manifest = verified_manifest(body, signature)
        if manifest.get("publication", {}).get("sequence"):
            raise ValueError("OTA channel snapshot is missing for the signed canonical manifest")
        alias = remote.get("latest.json") if assets.get("latest.json") else None
        updater = remote.recover_legacy_updater(manifest, alias)
        return Publication(body, signature, manifest, updater), runs
    for name, ready in assets.items():
        if not ready and SNAPSHOT_NAME.fullmatch(name):
            continue
        staged_pack = STAGED_PACK_NAME.fullmatch(name)
        if staged_pack and (not ready or (remote.content_digest(name) or digest(remote.get(name))) == staged_pack[1]):
            continue
        raise ValueError("nonempty OTA channel is missing a trusted manifest or publication snapshot")
    return None, runs


def ensure_mirror_dependencies(remote: ReleaseAssets, assets: dict[str, bool], publication: Publication,
                               staged: dict[str, Path] | None = None) -> None:
    mirror = remote.mirror
    if not mirror:
        return
    staged = staged or {}
    names = set()
    for pack in publication.manifest.get("content", []):
        name = pack["file"]
        sha256 = pack["sha256"]
        if (not SAFE_NAME.fullmatch(name) or not re.fullmatch(r"[0-9a-f]{64}", sha256)
                or pack["size"] <= 0 or name in names):
            raise ValueError(f"invalid signed content reference {name}")
        names.add(name)
        if not assets.get(name):
            raise ValueError(f"GitHub is missing signed content {name}")
        canonical_digest = remote.content_digest(name)
        if canonical_digest and canonical_digest != sha256:
            raise ValueError(f"GitHub bytes differ from the signed content {name}")
        mirror.ensure(name, Fingerprint(pack["size"], sha256),
                      lambda path: staged.get(name) or remote.download(name, path))
    if publication.updater is None:
        raise ValueError("the signed OTA policy has no updater manifest to restore to the mirror")
    remote.mirror_installers(publication)


def finalize_publication(remote: ReleaseAssets, assets: dict[str, bool], publication: Publication) -> None:
    aliases = [("ota.json.sig", publication.signature), ("ota.json", publication.body)]
    if publication.updater is not None:
        aliases.insert(0, ("latest.json", publication.updater))
    for name, data in aliases:
        if remote.mirror:
            remote.mirror.ensure_bytes(name, data, mutable=True)
        if not assets.get(name) or remote.get(name) != data:
            remote.put(name, data, replace=name in assets)
    if publication.sequence and publication.updater is not None:
        remote.ensure_latest_app(publication.manifest["app"]["version"])


def prepare(remote: ReleaseAssets, output: Path, run_id: str) -> str:
    assets = remote.assets()
    previous, runs = current_publication(remote, assets)
    output.mkdir(parents=True, exist_ok=True)
    (output / "latest.json").unlink(missing_ok=True)
    if previous is None:
        (output / "ota.json").write_bytes(b"{}\n")
        return "new"
    ensure_mirror_dependencies(remote, assets, previous)
    finalize_publication(remote, assets, previous)
    (output / "ota.json").write_bytes(previous.body)
    if previous.updater is not None:
        (output / "latest.json").write_bytes(previous.updater)
    if run_id not in runs:
        return "new"
    if previous.run_id == run_id:
        return "current"
    read_snapshot(remote, runs[run_id])
    return "superseded"


def publish(remote: ReleaseAssets, output: Path, run_id: str, packs: list[Path]) -> None:
    assets = remote.assets()
    previous, runs = current_publication(remote, assets)
    if run_id in runs:
        if previous.run_id != run_id:
            read_snapshot(remote, runs[run_id])
        ensure_mirror_dependencies(remote, assets, previous)
        finalize_publication(remote, assets, previous)
        return
    body = (output / "ota.json").read_bytes()
    signature = (output / "ota.json.sig").read_bytes()
    updater_file = output / "latest.json"
    updater = updater_file.read_bytes() if updater_file.is_file() else previous.updater if previous else None
    publication = verified_publication(body, signature, updater)
    if publication.run_id != run_id or publication.sequence != (previous.sequence if previous else 0) + 1:
        raise ValueError("signed publication does not advance the current OTA sequence")
    old_content = {pack["id"]: pack for pack in previous.manifest.get("content", [])} if previous else {}
    changed = {pack["file"]: pack for pack in publication.manifest["content"] if old_content.get(pack["id"]) != pack}
    if {pack.name for pack in packs} != changed.keys():
        raise ValueError("local content payloads differ from the signed changes")
    for file in packs:
        data = file.read_bytes()
        entry = changed[file.name]
        staged_pack = STAGED_PACK_NAME.fullmatch(file.name)
        if not staged_pack or staged_pack[1] != entry["sha256"]:
            raise ValueError(f"content payload {file.name} is not named by its signed digest")
        if len(data) != entry["size"] or digest(data) != entry["sha256"]:
            raise ValueError(f"content payload {file.name} does not match the signed OTA manifest")
        if assets.get(file.name):
            if (remote.content_digest(file.name) or digest(remote.get(file.name))) != entry["sha256"]:
                raise ValueError(f"staged content bytes differ for {file.name}; publish a new content minute")
        else:
            remote.put(file.name, data, replace=file.name in assets)
    if packs:
        assets = remote.assets()
    ensure_mirror_dependencies(remote, assets, publication, {file.name: file for file in packs})
    if not SNAPSHOT_NAME.fullmatch(publication.name):
        raise ValueError("invalid signed publication identity")
    snapshot = publication.serialize()
    remote.put(publication.name, snapshot, replace=publication.name in assets)
    if remote.get(publication.name) != snapshot:
        raise ValueError("uploaded OTA checkpoint does not match the verified bytes")
    finalize_publication(remote, assets, publication)


def restore_latest(remote: ReleaseAssets) -> None:
    # Never promote an unfinished publication or rewrite any OTA aliases here.
    if remote.releases.view(OTA_CHANNEL) is None:
        print("No EVO channel yet")
        return
    current, _ = current_publication(remote, remote.assets())
    if current is None:
        return
    if (not current.updater or current.body != remote.get("ota.json")
            or current.signature != remote.get("ota.json.sig")
            or current.updater != remote.get("latest.json")):
        raise ValueError("incomplete OTA publication, resume its original release workflow")
    version = current.manifest["app"]["version"]
    updater_payloads(current.updater, remote.repository, version)
    remote.ensure_latest_app(version)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", default=os.environ.get("OTA_TAG") or OTA_CHANNEL)
    command = parser.add_subparsers(dest="command", required=True)
    for name in ("prepare", "publish"):
        sub = command.add_parser(name)
        sub.add_argument("--out", type=Path, required=True)
        sub.add_argument("--run-id", default=os.environ.get("GITHUB_RUN_ID"))
        if name == "publish":
            sub.add_argument("packs", type=Path, nargs="*")
    command.add_parser("restore-latest")
    app = command.add_parser("check-app")
    app.add_argument("--previous", type=Path, required=True)
    app.add_argument("--app-version", required=True)
    app.add_argument("--commit-time", type=int, required=True)
    app.add_argument("--bundled-manifest", type=Path, required=True)

    args = parser.parse_args()
    if args.tag != OTA_CHANNEL:
        parser.error("only the IELTS EVO stable channel may be updated")
    try:
        remote = ReleaseAssets(args.tag)
        if args.command == "restore-latest":
            restore_latest(remote)
        elif args.command == "check-app":
            previous = json.loads(args.previous.read_bytes())
            winner = winning_reading_entry(previous, args.app_version, args.commit_time)
            if winner:
                name = winner["file"]
                if not SAFE_NAME.fullmatch(name):
                    raise ValueError("invalid channel reading pack filename")
                verify_winning_reading_pack(winner, remote.get(name), args.bundled_manifest)
        elif not re.fullmatch(r"[1-9][0-9]*", args.run_id or ""):
            raise ValueError("GITHUB_RUN_ID or --run-id is required")
        elif args.command == "prepare":
            print(prepare(remote, args.out, args.run_id))
        else:
            publish(remote, args.out, args.run_id, args.packs)
    except (ValueError, KeyError, OSError, subprocess.SubprocessError, tarfile.TarError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

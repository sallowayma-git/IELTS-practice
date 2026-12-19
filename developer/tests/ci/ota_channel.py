#!/usr/bin/env python3
"""Build OTA content packs and the channel manifest (`ota.json`).

The client trusts only the updater key: `ota.json` is signed with
`tauri signer sign`, and each pack's sha256 lives inside it. Everything here
is deterministic so the same input always yields the same bytes.

  pack      build content-<id>-<version>.tar.gz from a pack directory
  manifest  merge app release info and/or packs into the channel manifest
  stamp-bundled / add-mirror   release-build helpers

Pack versions are UTC timestamps (YYYYMMDDHHMM), shared with the
`ota-pack.json` markers of the packs bundled in the app.
The pack command runs the client preflight offline. Prepare it once with
`cargo build --locked -p ielts-ota --example ota_pack_preflight`.

Examples:
  python developer/tests/ci/ota_channel.py pack --id reading \\
      --source assets/resource-pack/reading --version 202611021530 --out dist/ota
  python developer/tests/ci/ota_channel.py manifest --previous dist/ota/previous.json \\
      --pack dist/ota/content-reading-202611021530.json --out dist/ota/ota.json
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import io
import json
import re
import subprocess
import sys
import tarfile
import tempfile
import time
from collections.abc import Sequence
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import BinaryIO
from urllib.parse import quote, urlsplit

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(Path(__file__).resolve().parent))

SCHEMA_VERSION = 1
OTA_CHANNEL = "ielts-evo-ota-stable"
SAFE_NAME = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$")
SEMVER = re.compile(
    r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
    r"(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?"
    r"(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?"
)
MAX_MANIFEST_BYTES = 256 * 1024
MAX_PACK_BYTES = 256 * 1024 * 1024
MAX_INSTALLER_BYTES = 512 * 1024 * 1024
INSTALLER_CHUNK_SIZE = 2 * 1024 * 1024
MARKER_FILE = "ota-pack.json"
KNOWN_SLOTS = {"reading", "writing-topics"}
POLICY_PATH = ROOT / "src-tauri/ota/release-policy.json"
RELEASE_NOTES_DIR = ROOT / "developer/docs/release-notes"
RELEASE_REPOSITORY = "sallowayma-git/IELTS-practice"


def semver_key(value: str) -> tuple:
    core, _, pre = value.split("+", 1)[0].partition("-")
    major, minor, patch = (int(part) for part in core.split("."))
    # A release orders after any of its prereleases.
    identifiers = tuple(
        (0, int(part)) if part.isdigit() else (1, part)
        for part in pre.split(".")
    )
    return (major, minor, patch, pre == "", identifiers)


def require_semver(value: str, name: str) -> str:
    value = value.strip().removeprefix("v")
    parts = SEMVER.fullmatch(value)
    if (not parts or any(int(n) >= 2**64 for n in parts.groups()[:3])
            or any(part.isdigit() and len(part) > 1 and part.startswith("0")
                   for part in (parts[4] or "").split("."))):
        raise ValueError(f"{name} must be semver, got {value!r}")
    return value


EVO_TAG_PREFIX = "evo-v"


def evo_tag(version: str) -> str:
    return EVO_TAG_PREFIX + require_semver(version, "EVO version")


def evo_version(tag: str) -> str:
    version = require_semver(tag.removeprefix(EVO_TAG_PREFIX), "release tag")
    if tag != evo_tag(version) or "-" in version or "+" in version:
        raise ValueError("stable release tag must be evo-vX.Y.Z")
    return version


def require_https(url: str, name: str) -> str:
    parsed = urlsplit(url)
    if (parsed.scheme != "https" or not parsed.hostname or parsed.username is not None
            or parsed.port == 0 or "\\" in url or any(c.isspace() for c in url)):
        raise ValueError(f"{name} must be an https URL without credentials")
    return url


def require_repository(value: str) -> str:
    if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", value):
        raise ValueError("repository must have the form owner/repo")
    return value


# ------------------------------------------------------------------ packs

def exam_ids(directory: Path) -> set[str]:
    return manifest_exam_ids((directory / "manifest.json").read_bytes())


def manifest_exam_ids(data: bytes) -> set[str]:
    manifest = json.loads(data)
    return {entry["examId"] for entry in manifest["entries"]}


def validate_slot(pack_id: str, source: Path, baselines: Sequence[Path]) -> None:
    if pack_id == "reading":
        from verify_reading_resources import verify_reading_resources

        verify_reading_resources(source)
        previous_ids = {exam for baseline in baselines for exam in exam_ids(baseline)}
        missing = previous_ids - exam_ids(source)
        if missing:
            raise ValueError(f"reading pack drops existing exams: {sorted(missing)[:5]}")
    elif pack_id == "writing-topics":
        catalogs = list(source.glob("*.catalog.json"))
        if [path.name for path in catalogs] != ["bc-task2-2024-12_2025-01.catalog.json"]:
            raise ValueError("writing-topics pack must contain exactly bc-task2-2024-12_2025-01.catalog.json")
        if not json.loads(catalogs[0].read_text(encoding="utf-8")).get("topics"):
            raise ValueError("writing catalog has no topics")
    else:
        raise ValueError(f"unknown content slot {pack_id!r}; the app loads {sorted(KNOWN_SLOTS)}")


def write_deterministic_tar_gz(source: Path, marker: dict, output: BinaryIO) -> None:
    # Stream input files straight into gzip. Keep the random staging path
    # and wall clock out of the archive headers.
    with gzip.GzipFile(filename="", fileobj=output, mode="wb", mtime=0, compresslevel=9) as gz, \
            tarfile.open(fileobj=gz, mode="w|", format=tarfile.PAX_FORMAT) as tar:
        def add(name: str, size: int, data: BinaryIO) -> None:
            info = tarfile.TarInfo(name)
            info.size = size
            info.mode = 0o644
            info.mtime = 0
            tar.addfile(info, data)

        for path in sorted(source.rglob("*")):
            if path.is_symlink():
                raise ValueError(f"symlinks are not allowed in packs: {path}")
            relative = path.relative_to(source).as_posix()
            if path.is_file() and relative != MARKER_FILE:
                with path.open("rb") as stream:
                    add(relative, path.stat().st_size, stream)
        data = (json.dumps(marker, sort_keys=True) + "\n").encode("utf-8")
        add(MARKER_FILE, len(data), io.BytesIO(data))


def client_preflight(metadata: Path) -> None:
    """Run the locked desktop code before exposing a pack or its metadata."""
    result = subprocess.run(
        ["cargo", "run", "--locked", "--offline", "--quiet", "-p", "ielts-ota",
         "--example", "ota_pack_preflight", "--", str(metadata.resolve())],
        cwd=ROOT, capture_output=True, encoding="utf-8", errors="replace",
    )
    if result.returncode:
        raise ValueError(f"OTA pack preflight failed: {result.stderr.strip()}")


def build_pack(
    pack_id: str,
    source: Path,
    version: int,
    out: Path,
    *,
    min_app_version: str | None = None,
    title: str | None = None,
    notes: str | None = None,
    baselines: Sequence[Path] = (),
) -> dict:
    if not SAFE_NAME.match(pack_id):
        raise ValueError(f"invalid pack id {pack_id!r}")
    if version <= 0:
        raise ValueError("pack version must be positive")
    validate_slot(pack_id, source, baselines)
    marker = {"id": pack_id, "version": version}
    if min_app_version:
        marker["minAppVersion"] = require_semver(min_app_version, "minAppVersion")
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out, prefix=".preflight-") as work:
        archive = Path(work) / "pack.tar.gz"
        with archive.open("wb") as output:
            write_deterministic_tar_gz(source, marker, output)
        size = archive.stat().st_size
        if size > MAX_PACK_BYTES:
            raise ValueError("pack exceeds client size limit")
        digest = hashlib.sha256()
        with archive.open("rb") as stream:
            while block := stream.read(1024 * 1024):
                digest.update(block)
        sha256 = digest.hexdigest()
        file_name = f"content-{pack_id}-{version}-{sha256}.tar.gz"
        staged = archive.rename(Path(work) / file_name)
        entry = {**marker, "file": file_name, "sha256": sha256, "size": size}
        if title:
            entry["title"] = title
        if notes:
            entry["notes"] = notes
        metadata = Path(work) / f"content-{pack_id}-{version}.json"
        metadata.write_text(json.dumps(entry, indent=2) + "\n", encoding="utf-8")
        client_preflight(metadata)
        staged.replace(out / file_name)
        metadata.replace(out / metadata.name)
        return entry


# ------------------------------------------------------------------ manifest

def load_policy(path: Path = POLICY_PATH) -> dict:
    return json.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}


def read_release_notes(app_version: str, directory: Path = RELEASE_NOTES_DIR) -> str:
    version = require_semver(app_version, "release notes version")
    try:
        return (directory / f"v{version}.md").read_text(encoding="utf-8").strip()
    except FileNotFoundError:
        return ""


def installer_chunks(path: Path, signature: str) -> dict:
    """Hash the verified installer once, including any short final range."""
    size = path.stat().st_size
    if not 0 < size <= MAX_INSTALLER_BYTES:
        raise ValueError(f"invalid installer size: {path.name}")
    digest = hashlib.sha256()
    chunks = []
    with path.open("rb") as stream:
        while block := stream.read(INSTALLER_CHUNK_SIZE):
            chunks.append(hashlib.sha256(block).hexdigest())
            digest.update(block)
        if stream.tell() != size:
            raise ValueError(f"installer changed while hashing: {path.name}")
    return {"signature": signature, "size": size, "sha256": digest.hexdigest(),
            "chunkSize": INSTALLER_CHUNK_SIZE, "chunkHashes": chunks}


def staged_chunk_maps(directory: Path, platforms: dict) -> list[dict]:
    # Windows and Linux each have a default target alias. Hash each file once.
    files = {(entry["signature"].strip(), entry["url"].rsplit("/", 1)[-1]) for entry in platforms.values()}
    if len({sig for sig, _ in files}) != len(files) or len({name for _, name in files}) != len(files):
        raise ValueError("ambiguous installer signatures or file names")
    maps = []
    for signature, name in sorted(files):
        if not SAFE_NAME.fullmatch(name):
            raise ValueError(f"invalid installer name: {name}")
        candidates = [directory / folder / name for folder in ("installers", "machine")]
        matches = [path for path in candidates if path.is_file()]
        if len(matches) != 1:
            raise ValueError(f"expected exactly one staged installer: {name}")
        maps.append(installer_chunks(matches[0], signature))
    return maps


def compose_manifest(
    previous: dict | None,
    *,
    app_version: str | None = None,
    updater_manifest: dict | None = None,
    notes: str | None = None,
    policy: dict | None = None,
    repository: str = RELEASE_REPOSITORY,
    packs: list[dict] = (),
    now: str | None = None,
    publication_id: str | None = None,
    updater_bytes: bytes | None = None,
    previous_updater_bytes: bytes | None = None,
    installer_dir: Path | None = None,
) -> dict:
    """Merge into the previous manifest: packs replace same-id packs, an app
    release replaces the app section. Nothing ever moves backwards."""
    if updater_bytes and len(updater_bytes) > MAX_MANIFEST_BYTES:
        raise ValueError("latest.json exceeds client size limit")
    previous = previous or {}
    if previous and previous.get("channel") != OTA_CHANNEL:
        raise ValueError("cannot compose from a different OTA channel")
    app = dict(previous.get("app") or {})
    if app_version:
        version = require_semver(app_version, "app version")
        if app.get("version") and semver_key(version) < semver_key(app["version"]):
            raise ValueError(f"app version {version} is older than published {app['version']}")
        policy = policy or {}
        if not updater_manifest or require_semver(updater_manifest.get("version", ""), "updater version") != version:
            raise ValueError("app release requires --updater-manifest with the same version")
        platforms = updater_manifest.get("platforms")
        if not isinstance(platforms, dict) or not platforms:
            raise ValueError("updater manifest must contain installer platforms")
        signatures = []
        for platform in platforms.values():
            signature = platform.get("signature") if isinstance(platform, dict) else None
            if not isinstance(signature, str) or not signature.strip():
                raise ValueError("updater platform is missing its installer signature")
            signatures.append(signature.strip())
        app = {"version": version, "installerSignatures": sorted(set(signatures))}
        if installer_dir is not None:
            app["installerChunks"] = staged_chunk_maps(installer_dir, platforms)
        for key in ("minOtaVersion", "minSupportedVersion"):
            if policy.get(key):
                floor = require_semver(policy[key], key)
                if semver_key(floor) > semver_key(version):
                    raise ValueError(f"{key} {floor} is newer than the release {version}")
                app[key] = floor
        if notes and notes.strip():
            app["notes"] = notes.strip()[:4000]
        tag = quote(evo_tag(version), safe="")
        repository = require_repository(repository)
        pages = [
            {
                "label": page["label"],
                "url": require_https(
                    page["url"].replace("{repository}", repository).replace("{tag}", tag),
                    "downloadPages.url",
                ),
            }
            for page in policy.get("downloadPages") or []
        ]
        if pages:
            app["downloadPages"] = pages
    if not app.get("version"):
        raise ValueError("the first manifest needs --app-version")

    content = {pack["id"]: pack for pack in previous.get("content") or []}
    for pack in packs:
        old = content.get(pack["id"])
        if old and int(pack["version"]) <= int(old["version"]):
            raise ValueError(f"pack {pack['id']} version {pack['version']} is not newer than {old['version']}")
        content[pack["id"]] = pack
    result = {
        "schemaVersion": SCHEMA_VERSION,
        "channel": OTA_CHANNEL,
        "publishedAt": now or datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
        "app": app,
        "content": [content[key] for key in sorted(content)],
    }
    if publication_id is not None:
        if not re.fullmatch(r"[1-9][0-9]*", publication_id):
            raise ValueError("publication ID must be a GitHub run ID")
        last = previous.get("publication", {})
        publication = {"id": publication_id, "sequence": last.get("sequence", 0) + 1}
        if app_version:
            if updater_bytes is None or json.loads(updater_bytes) != updater_manifest:
                raise ValueError("publication requires the exact updater manifest bytes")
            publication["updaterSha256"] = hashlib.sha256(updater_bytes).hexdigest()
        elif last.get("updaterSha256"):
            publication["updaterSha256"] = last["updaterSha256"]
        elif previous_updater_bytes is not None:
            publication["updaterSha256"] = hashlib.sha256(previous_updater_bytes).hexdigest()
        result["publication"] = publication
    return result


# ------------------------------------------------------------------ sources

def add_mirror_source(sources_path: Path, template: str, label: str = "国内镜像", *, source_id: str = "mirror") -> dict:
    """Release builds can include multiple independent file mirrors."""
    require_https(template, "mirror template")
    if template.count("{file}") != 1 or "{url}" in template:
        raise ValueError("mirror template must contain exactly one {file}")
    config = json.loads(sources_path.read_text(encoding="utf-8"))
    sources = [source for source in config["sources"] if source["id"] != source_id]
    sources.insert(1, {"id": source_id, "label": label, "template": template})
    config["sources"] = sources
    sources_path.write_text(json.dumps(config, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    return config


BUNDLED_SLOTS = {
    "reading": ROOT / "assets/resource-pack/reading",
    "writing-topics": ROOT / "assets/generated/writing-topics",
}


def stamp_bundled(version: int, slots: dict[str, Path] = BUNDLED_SLOTS) -> None:
    """Release builds stamp the bundled packs with the release commit time,
    so content shipped inside a new app always beats older downloads."""
    if version < 200001010000 or version > 999912312359:
        raise ValueError("bundled pack version must be YYYYMMDDHHMM")
    for pack_id, directory in slots.items():
        marker = {"id": pack_id, "version": version}
        (directory / MARKER_FILE).write_text(json.dumps(marker) + "\n", encoding="utf-8")


def next_content_minute(previous: dict, bundled_time: int, now: datetime) -> datetime:
    """Keep the existing client clock. Only wait when two publications share a minute."""
    published = [pack["version"] for pack in previous.get("content", [])]
    floor = max(bundled_pack_version(bundled_time), max(published, default=0))
    minute = int(now.strftime("%Y%m%d%H%M"))
    if floor > minute:
        raise ValueError(f"published content clock {floor} is ahead of UTC {minute}")
    if floor == minute:
        return now.replace(second=0, microsecond=0) + timedelta(minutes=1)
    return now


def bundled_pack_version(commit_time: int) -> int:
    return int(datetime.fromtimestamp(commit_time, timezone.utc).strftime("%Y%m%d%H%M"))


def winning_reading_entry(manifest: dict, app_version: str, commit_time: int) -> dict | None:
    bundled = bundled_pack_version(commit_time)
    app = semver_key(require_semver(app_version, "app version"))
    for pack in manifest.get("content", []):
        if pack["id"] != "reading" or pack["version"] <= bundled:
            continue
        floor = pack.get("minAppVersion")
        if not floor or app >= semver_key(require_semver(floor, "minAppVersion")):
            return pack
    return None


def verify_winning_reading_pack(pack: dict, archive: bytes, bundled_manifest: Path) -> None:
    if len(archive) != pack["size"] or hashlib.sha256(archive).hexdigest() != pack["sha256"]:
        raise ValueError("winning reading pack does not match the signed size and SHA-256")
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as tar:
        marker_file = tar.extractfile(MARKER_FILE)
        reading_file = tar.extractfile("manifest.json")
        if marker_file is None or reading_file is None:
            raise ValueError("winning reading pack is missing its marker or manifest")
        marker = json.load(marker_file)
        if (marker["id"], marker["version"], marker.get("minAppVersion")) != (
            pack["id"], pack["version"], pack.get("minAppVersion"),
        ):
            raise ValueError("winning reading pack marker does not match the signed channel")
        missing = manifest_exam_ids(bundled_manifest.read_bytes()) - manifest_exam_ids(reading_file.read())
        if missing:
            raise ValueError(f"winning channel reading pack drops exams bundled in the new app: {sorted(missing)[:5]}")


def previous_pack_file(manifest_path: Path, pack_id: str) -> str:
    """File name of the published pack for `pack_id`, or '' if none."""
    if not manifest_path.is_file():
        return ""
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    for pack in manifest.get("content") or []:
        if pack.get("id") == pack_id and SAFE_NAME.match(str(pack.get("file", ""))):
            return pack["file"]
    return ""


# ------------------------------------------------------------------ cli

def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)

    pack = sub.add_parser("pack")
    pack.add_argument("--id", required=True)
    pack.add_argument("--source", type=Path, required=True)
    pack.add_argument("--version", type=int, required=True)
    pack.add_argument("--out", type=Path, required=True)
    pack.add_argument("--min-app-version")
    pack.add_argument("--title")
    pack.add_argument("--notes")
    pack.add_argument("--baseline", type=Path, action="append", default=[], help="repeat for each published reading baseline")

    version = sub.add_parser("content-version")
    version.add_argument("--previous", type=Path, required=True)
    version.add_argument("--bundled-time", type=int, required=True)

    manifest = sub.add_parser("manifest")
    manifest.add_argument("--previous", type=Path)
    manifest.add_argument("--app-version")
    manifest.add_argument("--updater-manifest", type=Path)
    manifest.add_argument("--installer-dir", type=Path, help="verified release staging directory")
    manifest.add_argument("--repository", default=RELEASE_REPOSITORY)
    manifest.add_argument("--policy", type=Path, default=POLICY_PATH)
    manifest.add_argument("--publication-id")
    manifest.add_argument("--pack", type=Path, action="append", default=[])
    manifest.add_argument("--out", type=Path, required=True)

    mirror = sub.add_parser("add-mirror")
    mirror.add_argument("--template", required=True)
    mirror.add_argument("--sources", type=Path, default=ROOT / "src-tauri/ota/sources.json")

    stamp = sub.add_parser("stamp-bundled")
    stamp.add_argument("--version", type=int, required=True, help="YYYYMMDDHHMM")

    previous = sub.add_parser("previous-file")
    previous.add_argument("--manifest", type=Path, required=True)
    previous.add_argument("--id", required=True)

    args = parser.parse_args()
    try:
        if args.command == "pack":
            entry = build_pack(
                args.id, args.source, args.version, args.out,
                min_app_version=args.min_app_version, title=args.title,
                notes=args.notes, baselines=args.baseline,
            )
            print(json.dumps(entry, indent=2))
        elif args.command == "content-version":
            now = datetime.now(timezone.utc)
            previous = json.loads(args.previous.read_text(encoding="utf-8"))
            instant = next_content_minute(previous, args.bundled_time, now)
            time.sleep((instant - now).total_seconds())
            print(instant.strftime("%Y%m%d%H%M"))
        elif args.command == "manifest":
            previous = None
            previous_updater_bytes = None
            if args.previous:
                previous = json.loads(args.previous.read_text(encoding="utf-8"))
                previous_updater = args.previous.with_name("latest.json")
                if not args.app_version and previous_updater.is_file():
                    previous_updater_bytes = previous_updater.read_bytes()
            updater_bytes = args.updater_manifest.read_bytes() if args.updater_manifest else None
            result = compose_manifest(
                previous,
                app_version=args.app_version,
                updater_manifest=json.loads(updater_bytes) if updater_bytes is not None else None,
                notes=read_release_notes(args.app_version) if args.app_version else None,
                policy=load_policy(args.policy),
                repository=args.repository,
                packs=[json.loads(path.read_text(encoding="utf-8")) for path in args.pack],
                publication_id=args.publication_id,
                updater_bytes=updater_bytes,
                previous_updater_bytes=previous_updater_bytes,
                installer_dir=args.installer_dir,
            )
            args.out.parent.mkdir(parents=True, exist_ok=True)
            data = (json.dumps(result, indent=2, ensure_ascii=False) + "\n").encode("utf-8")
            if len(data) > MAX_MANIFEST_BYTES:
                raise ValueError("ota.json exceeds client size limit")
            args.out.write_bytes(data)
            print(args.out)
        elif args.command == "previous-file":
            print(previous_pack_file(args.manifest, args.id))
        elif args.command == "stamp-bundled":
            stamp_bundled(args.version)
        else:
            add_mirror_source(args.sources, args.template)
            print(args.sources)
    except (ValueError, KeyError, OSError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

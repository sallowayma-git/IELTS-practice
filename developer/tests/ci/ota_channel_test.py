#!/usr/bin/env python3
"""Contract tests for the OTA channel tooling."""
from __future__ import annotations

import io
import json
import gzip
import os
import subprocess
import sys
import tarfile
import tempfile
import threading
import unittest
from http.client import IncompleteRead
from unittest.mock import patch
from pathlib import Path
from datetime import datetime, timezone
from contextlib import redirect_stdout

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ota_channel  # noqa: E402
import ota_channel_publish as publisher  # noqa: E402
import gitcode_mirror as gitcode  # noqa: E402
from publish_release_assets_test import REPOSITORY, ReleaseCommands  # noqa: E402
from stage_release_assets import release_layout  # noqa: E402

ROOT = ota_channel.ROOT
READING = ROOT / "assets/resource-pack/reading"
WRITING = ROOT / "assets/generated/writing-topics"


def public_response(data, length=None):
    response = io.BytesIO(data)
    response.headers = {"Content-Length": str(len(data) if length is None else length)}
    return response


def updater(version: str) -> dict:
    return {"version": version.lstrip("v"), "platforms": {
        "windows-x86_64": {"signature": "installer-signature"},
        "linux-x86_64": {"signature": "linux-signature"},
    }}


class PackTest(unittest.TestCase):
    def test_reject_invalid_policy_before_signing(self) -> None:
        for version in ["01.0.0", "0.1.0-00", "0.1.0+..", f"{2**64}.0.1", "1.０.1"]:
            with self.assertRaisesRegex(ValueError, "semver"):
                ota_channel.require_semver(version, "minAppVersion")
        self.assertEqual(ota_channel.require_semver("v1.0.0-rc.1+01", "tag"), "1.0.0-rc.1+01")
        for url in ["https:///bad", "https://a:65536/", "https://@host/"]:
            with self.assertRaises(ValueError):
                ota_channel.require_https(url, "mirror")
        with self.assertRaisesRegex(ValueError, "latest.json exceeds"):
            ota_channel.compose_manifest({}, updater_bytes=b"x" * (ota_channel.MAX_MANIFEST_BYTES + 1))
        with tempfile.TemporaryDirectory() as tmp, patch.object(ota_channel, "MAX_PACK_BYTES", 1):
            with self.assertRaisesRegex(ValueError, "pack exceeds"):
                ota_channel.build_pack("writing-topics", WRITING, 1, Path(tmp))

    def test_reading_pack_is_deterministic_and_marked(self) -> None:
        with tempfile.TemporaryDirectory() as first, tempfile.TemporaryDirectory() as second:
            a = ota_channel.build_pack("reading", READING, 2026110201, Path(first), baselines=[READING])
            b = ota_channel.build_pack("reading", READING, 2026110201, Path(second))
            self.assertEqual(a["sha256"], b["sha256"])
            data = (Path(first) / a["file"]).read_bytes()
            self.assertEqual(len(data), a["size"])
            with tarfile.open(fileobj=io.BytesIO(gzip.decompress(data))) as tar:
                names = tar.getnames()
                marker = json.load(tar.extractfile("ota-pack.json"))
            self.assertEqual(marker, {"id": "reading", "version": 2026110201})
            self.assertEqual(names.count("ota-pack.json"), 1)
            self.assertIn("manifest.json", names)
            self.assertTrue(all(not name.startswith(("/", "..")) for name in names))

    def test_reading_pack_must_keep_existing_exams(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            shrunk = Path(tmp) / "reading"
            shrunk.mkdir()
            manifest = json.loads((READING / "manifest.json").read_text(encoding="utf-8"))
            dropped = manifest["entries"].pop()
            manifest["assetCount"] -= 1
            (shrunk / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
            for entry in manifest["entries"]:
                target = shrunk / entry["file"]
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes((READING / entry["file"]).read_bytes())
            with self.assertRaisesRegex(ValueError, dropped["examId"]):
                ota_channel.build_pack("reading", shrunk, 2, Path(tmp) / "out", baselines=[shrunk, READING])

    def test_writing_pack_and_unknown_slots(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            entry = ota_channel.build_pack("writing-topics", WRITING, 7, Path(tmp), min_app_version="0.1.0")
            self.assertEqual(entry["minAppVersion"], "0.1.0")
            with self.assertRaises(ValueError):
                ota_channel.build_pack("listening", WRITING, 7, Path(tmp))

    def test_client_import_rejects_invalid_writing_before_exposing_assets(self) -> None:
        topic = {"sourceId": "item-0", "type": "task2", "prompt": "Discuss education.",
                 "category": "education", "difficulty": 2}
        alias = {key: value for key, value in topic.items() if key != "sourceId"}
        many = [dict(topic, sourceId=f"item-{n}") for n in range(501)]
        cases = [
            ([], "writing catalog has no topics"),
            ([topic, dict(alias, source_id=" item-0 ")], "duplicate writing catalog topic id"),
            ([{key: value for key, value in topic.items() if key != "prompt"}], "missing field.*prompt"),
            ([dict(topic, difficulty=6)], "difficulty must be between 1 and 5"),
            ([dict(topic, type="unknown")], "invalid task type"),
            (many, "more than 500 topics"),
        ]
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / "source"
            source.mkdir()
            catalog = source / "bc-task2-2024-12_2025-01.catalog.json"
            out = Path(tmp) / "out"
            out.mkdir()
            for topics, reason in cases:
                with self.subTest(reason=reason):
                    catalog.write_text(json.dumps({"topics": topics}), encoding="utf-8")
                    with self.assertRaisesRegex(ValueError, reason):
                        ota_channel.build_pack("writing-topics", source, 7, out)
                    self.assertEqual(list(out.iterdir()), [])
            catalog.write_text(json.dumps({"topics": many[:500]}), encoding="utf-8")
            entry = ota_channel.build_pack("writing-topics", source, 7, out)
            self.assertTrue((out / entry["file"]).is_file())
            self.assertEqual(json.loads((out / "content-writing-topics-7.json").read_bytes()), entry)

    def test_client_extractor_enforces_both_archive_limits_before_import(self) -> None:
        # Headers alone trigger the real client limits without a GiB fixture.
        huge = tarfile.TarInfo("huge.json")
        huge.size = 1024 ** 3 + 1
        directory = tarfile.TarInfo("empty")
        directory.type = tarfile.DIRTYPE
        for headers, reason in [
            (huge.tobuf(), "expands beyond the size limit"),
            (directory.tobuf() * 20_001, "too many entries"),
        ]:
            with self.subTest(reason=reason), tempfile.TemporaryDirectory() as tmp:
                data = gzip.compress(headers + bytes(1024), mtime=0)
                (Path(tmp) / "pack.tar.gz").write_bytes(data)
                metadata = Path(tmp) / "entry.json"
                metadata.write_text(json.dumps({
                    "id": "writing-topics", "version": 7, "file": "pack.tar.gz",
                    "sha256": publisher.digest(data), "size": len(data),
                }), encoding="utf-8")
                with self.assertRaisesRegex(ValueError, reason):
                    ota_channel.client_preflight(metadata)

    def test_content_workflow_requires_client_preflight_before_signing(self) -> None:
        workflow = (ROOT / ".github/workflows/ota-content.yml").read_text(encoding="utf-8")
        stages = ["cargo build --locked -p ielts-ota --example ota_pack_preflight",
                  "ota_channel_test.py", "ota_channel.py pack", "ota_channel.py manifest",
                  "tauri signer sign", "ota_channel_release.sh publish"]
        positions = [workflow.index(stage) for stage in stages]
        self.assertEqual(positions, sorted(positions))
        with tempfile.TemporaryDirectory() as tmp, patch.object(
            ota_channel.subprocess, "run", return_value=subprocess.CompletedProcess([], 1, stderr="unavailable"),
        ) as invoke:
            with self.assertRaisesRegex(ValueError, "preflight failed.*unavailable"):
                ota_channel.build_pack("writing-topics", WRITING, 7, Path(tmp))
            self.assertEqual(list(Path(tmp).iterdir()), [])
            self.assertIn("--offline", invoke.call_args.args[0])
            self.assertIn("--locked", invoke.call_args.args[0])

    def test_bundled_markers_match_slots(self) -> None:
        for slot, directory in (("reading", READING), ("writing-topics", WRITING)):
            marker = json.loads((directory / "ota-pack.json").read_text(encoding="utf-8"))
            self.assertEqual(marker["id"], slot)
            self.assertGreater(marker["version"], 0)


    def test_stamp_bundled(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            slot = Path(tmp) / "reading"
            slot.mkdir()
            ota_channel.stamp_bundled(202611021530, {"reading": slot})
            marker = json.loads((slot / "ota-pack.json").read_text(encoding="utf-8"))
            self.assertEqual(marker, {"id": "reading", "version": 202611021530})
            with self.assertRaises(ValueError):
                ota_channel.stamp_bundled(2026110215, {"reading": slot})


class ManifestTest(unittest.TestCase):
    pack = {"id": "reading", "version": 5, "file": "content-reading-5.tar.gz", "sha256": "a" * 64, "size": 1}

    def test_first_manifest_needs_app_release(self) -> None:
        with self.assertRaises(ValueError):
            ota_channel.compose_manifest(None, packs=[self.pack])

    def test_previous_legacy_channel_cannot_seed_the_new_channel(self) -> None:
        with self.assertRaisesRegex(ValueError, "different OTA channel"):
            ota_channel.compose_manifest(
                {"channel": "stable", "app": {"version": "0.3.0"}},
                app_version="0.4.0", updater_manifest=updater("0.4.0"),
            )

    def test_merge_keeps_app_and_moves_forward_only(self) -> None:
        policy = {"minOtaVersion": "0.1.0", "downloadPages": [{"label": "GitHub", "url": "https://github.com/x"}]}
        first = ota_channel.compose_manifest(None, app_version="v0.2.0", updater_manifest=updater("v0.2.0"), policy=policy, now="t")
        self.assertEqual(first["app"]["minOtaVersion"], "0.1.0")
        second = ota_channel.compose_manifest(first, packs=[self.pack], now="t2")
        self.assertEqual(second["app"], first["app"])
        self.assertEqual(second["content"], [self.pack])
        with self.assertRaises(ValueError):
            ota_channel.compose_manifest(second, packs=[self.pack])
        with self.assertRaises(ValueError):
            ota_channel.compose_manifest(second, app_version="0.1.9", updater_manifest=updater("0.1.9"))
        third = ota_channel.compose_manifest(second, app_version="0.3.0", updater_manifest=updater("0.3.0"), policy={}, now="t3")
        self.assertEqual(third["content"], [self.pack])
        self.assertNotIn("minOtaVersion", third["app"])

    def test_policy_floors_cannot_exceed_release(self) -> None:
        with self.assertRaises(ValueError):
            ota_channel.compose_manifest(None, app_version="0.2.0", updater_manifest=updater("0.2.0"), policy={"minOtaVersion": "0.3.0"})
        with self.assertRaises(ValueError):
            ota_channel.compose_manifest(None, app_version="0.2.0", updater_manifest=updater("0.2.0"), policy={"downloadPages": [{"label": "x", "url": "http://x"}]})

    def test_installer_signatures_are_bound_to_the_release_and_preserved(self) -> None:
        latest = updater("0.2.0")
        latest["platforms"]["duplicate"] = {"signature": " installer-signature "}
        first = ota_channel.compose_manifest(None, app_version="0.2.0", updater_manifest=latest)
        self.assertEqual(first["app"]["installerSignatures"], ["installer-signature", "linux-signature"])
        second = ota_channel.compose_manifest(first, packs=[self.pack])
        self.assertEqual(second["app"], first["app"])

    def test_signed_chunk_maps_include_the_short_tail_and_survive_content_updates(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            installers = root / "installers"
            installers.mkdir()
            payload = installers / "desktop.exe"
            first = b"x" * ota_channel.INSTALLER_CHUNK_SIZE
            payload.write_bytes(first + b"tail")
            entry = {"url": "https://example.org/desktop.exe", "signature": "signed"}
            updater_path = root / "latest.json"
            updater_path.write_text(json.dumps({"version": "0.2.0", "platforms": {
                "windows-x86_64": entry, "windows-x86_64-nsis": entry,
            }}), encoding="utf-8")
            output = root / "ota.json"
            argv = ["ota_channel.py", "manifest", "--app-version", "0.2.0", "--publication-id", "1",
                    "--updater-manifest", str(updater_path), "--installer-dir", str(root), "--out", str(output)]
            with patch.object(sys, "argv", argv), redirect_stdout(io.StringIO()):
                self.assertEqual(ota_channel.main(), 0)
            manifest = json.loads(output.read_bytes())
            self.assertEqual(manifest["publication"]["updaterSha256"], publisher.digest(updater_path.read_bytes()))
            self.assertEqual(manifest["app"]["installerChunks"], [{
                "signature": "signed", "size": len(first) + 4, "sha256": publisher.digest(first + b"tail"),
                "chunkSize": len(first), "chunkHashes": [publisher.digest(first), publisher.digest(b"tail")],
            }])
            next_release = ota_channel.compose_manifest(manifest, packs=[self.pack], publication_id="2")
            self.assertEqual(next_release["app"], manifest["app"])
            payload.write_bytes(first)
            self.assertEqual(ota_channel.installer_chunks(payload, "signed")["chunkHashes"], [publisher.digest(first)])
            payload.write_bytes(b"")
            with self.assertRaisesRegex(ValueError, "invalid installer size"):
                ota_channel.installer_chunks(payload, "signed")
            with self.assertRaisesRegex(ValueError, "exactly one staged"):
                ota_channel.staged_chunk_maps(root, {"missing": dict(entry, url="missing.exe")})
            for other in [dict(entry, url="other.exe"), dict(entry, signature="other")]:
                with self.assertRaisesRegex(ValueError, "ambiguous installer"):
                    ota_channel.staged_chunk_maps(root, {"original": entry, "alias": other})

    def test_six_maximum_installers_fit_the_existing_signed_manifest_limit(self) -> None:
        signatures = [str(n) * 512 for n in range(6)]
        count = ota_channel.MAX_INSTALLER_BYTES // ota_channel.INSTALLER_CHUNK_SIZE
        maps = [{"signature": sig, "size": ota_channel.MAX_INSTALLER_BYTES, "sha256": "a" * 64,
                 "chunkSize": ota_channel.INSTALLER_CHUNK_SIZE, "chunkHashes": ["b" * 64] * count}
                for sig in signatures]
        app = {"version": "0.2.0", "installerChunks": maps, "installerSignatures": signatures, "notes": "文" * 4000}
        body = json.dumps({"app": app, "content": [self.pack]}, indent=2, ensure_ascii=False).encode()
        self.assertLess(len(body), ota_channel.MAX_MANIFEST_BYTES)

    def test_app_release_rejects_missing_mismatched_or_unsigned_installers(self) -> None:
        cases = [None, updater("0.3.0"), {"version": "0.2.0", "platforms": {}},
                 {"version": "0.2.0", "platforms": {"windows-x86_64": {"signature": " "}}},
                 {"version": "0.2.0", "platforms": {"windows-x86_64": {}}},
                 {"version": "0.2.0", "platforms": {"windows-x86_64": None}}]
        for latest in cases:
            with self.subTest(latest=latest), self.assertRaises(ValueError):
                ota_channel.compose_manifest(None, app_version="0.2.0", updater_manifest=latest)

    def test_previous_pack_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "ota.json"
            self.assertEqual(ota_channel.previous_pack_file(path, "reading"), "")
            path.write_text(json.dumps({"content": [self.pack]}), encoding="utf-8")
            self.assertEqual(ota_channel.previous_pack_file(path, "reading"), "content-reading-5.tar.gz")
            self.assertEqual(ota_channel.previous_pack_file(path, "writing-topics"), "")

    def test_semver_order(self) -> None:
        self.assertLess(ota_channel.semver_key("1.0.0-rc.2"), ota_channel.semver_key("1.0.0-rc.10"))
        self.assertLess(ota_channel.semver_key("0.1.0-beta"), ota_channel.semver_key("0.1.0"))
        self.assertLess(ota_channel.semver_key("0.9.9"), ota_channel.semver_key("0.10.0"))

    def test_repo_policy_is_valid(self) -> None:
        manifest = ota_channel.compose_manifest(None, app_version="9.9.9", updater_manifest=updater("9.9.9"), policy=ota_channel.load_policy(), now="t")
        self.assertEqual(manifest["schemaVersion"], 1)

    def test_busy_publication_preserves_legacy_clock_across_midnight(self) -> None:
        now = datetime(2026, 12, 31, 23, 59, 58, tzinfo=timezone.utc)
        earlier = int(now.timestamp()) - 120
        for previous, bundled in (({}, int(now.timestamp())),
                                  ({"content": [{"version": 202612312359}]}, earlier)):
            with self.subTest(previous=previous):
                next_minute = ota_channel.next_content_minute(previous, bundled, now)
                self.assertEqual(next_minute.strftime("%Y%m%d%H%M"), "202701010000")
                self.assertEqual((next_minute - now).total_seconds(), 2)
        self.assertEqual(ota_channel.next_content_minute({}, earlier, now), now)


class InterruptedPublication(Exception):
    pass


class FakeChannel:
    def __init__(self, assets=None):
        self.github = dict(assets or {})
        self.mirrored = {}
        self.fail = None
        self.mirror = self
        self.events = []
        self.latest_version = None

    def assets(self):
        return {name: data is not None for name, data in self.github.items()}

    def get(self, name):
        return self.github[name]

    def content_digest(self, name):
        data = self.github.get(name)
        return publisher.digest(data) if data is not None else None

    def put(self, name, data, *, replace=False):
        if replace:
            self.github.pop(name)
        elif name in self.github:
            raise AssertionError(f"attempted to overwrite the immutable asset {name}")
        if self.fail == ("github", name):
            if publisher.SNAPSHOT_NAME.fullmatch(name):
                self.github[name] = None  # GitHub reports an empty starter asset.
            raise InterruptedPublication(name)
        self.github[name] = data
        self.events.append(("github", name))

    def download(self, name, output):
        self.events.append(("download", name))
        output.write_bytes(self.get(name))
        return output

    def ensure_bytes(self, name, data, *, mutable=False):
        if self.mirrored.get(name) == data:
            return
        if self.fail == ("mirror", name):
            raise InterruptedPublication(name)
        self.events.append(("mirror", name))
        self.mirrored[name] = data

    def ensure(self, name, expected, source):
        cached = self.mirrored.get(name)
        if cached and publisher.Fingerprint(len(cached), publisher.digest(cached)) == expected:
            return
        with tempfile.TemporaryDirectory() as temporary:
            data = source(Path(temporary) / name).read_bytes()
        if publisher.Fingerprint(len(data), publisher.digest(data)) != expected:
            raise ValueError(f"source bytes differ for mirror object {name}")
        self.ensure_bytes(name, data)

    def mirror_installers(self, publication):
        version = publication.manifest["app"]["version"]
        self.ensure_bytes(f"installer-{version}", publication.updater)

    def ensure_latest_app(self, version):
        if version != self.latest_version:
            self.events.append(("latest", version))
            self.latest_version = version


class PublicationRecoveryTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.remote = FakeChannel()
        verifier = patch.object(publisher, "verify_signature", side_effect=self.verify_test_signature)
        verifier.start()
        self.addCleanup(verifier.stop)

    @staticmethod
    def signature(body):
        return f"test-key:{publisher.digest(body)}".encode()

    def verify_test_signature(self, body, signature):
        if signature != self.signature(body):
            raise ValueError("untrusted signature")

    def build(self, run_id, *, version=None, packs=()):
        directory = self.root / run_id
        self.assertEqual(publisher.prepare(self.remote, directory / "previous", run_id), "new")
        previous = json.loads((directory / "previous/ota.json").read_bytes())
        manifest = updater(version) if version else None
        updater_bytes = json.dumps(manifest).encode() if manifest else None
        body = json.dumps(ota_channel.compose_manifest(
            previous, app_version=version, updater_manifest=manifest, updater_bytes=updater_bytes,
            previous_updater_bytes=(directory / "previous/latest.json").read_bytes()
            if (directory / "previous/latest.json").is_file() else None,
            publication_id=run_id, packs=list(packs),
        )).encode()
        (directory / "ota.json").write_bytes(body)
        (directory / "ota.json.sig").write_bytes(self.signature(body))
        if updater_bytes:
            (directory / "latest.json").write_bytes(updater_bytes)
        return directory

    def stage_fixture(self, text, *, version=5):
        data = text.encode()
        sha256 = publisher.digest(data)
        return {"id": "reading", "version": version, "file": f"content-reading-{version}-{sha256}.tar.gz",
                "sha256": sha256, "size": len(data)}, data

    def start_app(self):
        initial = self.build("10", version="0.2.0")
        publisher.publish(self.remote, initial, "10", [])
        return initial

    def test_valid_signature_cannot_publish_a_different_channel(self):
        body = json.dumps({"schemaVersion": ota_channel.SCHEMA_VERSION, "channel": "stable",
                           "app": {"version": "0.2.0"}}).encode()
        with self.assertRaisesRegex(ValueError, "unexpected signed OTA channel"):
            publisher.verified_manifest(body, self.signature(body))

    def assert_aliases(self, run, updater_bytes):
        body = (run / "ota.json").read_bytes()
        for assets in (self.remote.github, self.remote.mirrored):
            self.assertEqual(assets["ota.json"], body)
            self.assertEqual(assets["ota.json.sig"], self.signature(body))
            self.assertEqual(assets["latest.json"], updater_bytes)

    def test_bootstrap_recovers_app_after_each_mutable_upload_boundary(self):
        aliases = ("latest.json", "ota.json.sig", "ota.json")
        for destination in ("github", "mirror"):
            for index, alias in enumerate(aliases, start=20):
                with self.subTest(destination=destination, alias=alias):
                    self.remote = FakeChannel()
                    run_id = str(index + (10 if destination == "mirror" else 0))
                    initial = self.build(run_id, version="0.2.0")
                    self.remote.fail = (destination, alias)
                    with self.assertRaises(InterruptedPublication):
                        publisher.publish(self.remote, initial, run_id, [])
                    self.remote.fail = None
                    self.assertEqual(publisher.prepare(self.remote, initial / "resumed", run_id), "current")
                    self.assert_aliases(initial, (initial / "latest.json").read_bytes())
                    self.assertEqual(sum(name.startswith("ota-snapshot-") for name in self.remote.github), 1)

    def test_first_publication_reuses_content_staged_before_checkpoint(self):
        descriptor, data = self.stage_fixture("reading payload")
        initial = self.build("20", version="0.2.0", packs=[descriptor])
        file = initial / descriptor["file"]
        file.write_bytes(data)
        self.remote.fail = ("github", "ota-snapshot-000000000001-20.json")
        with self.assertRaises(InterruptedPublication):
            publisher.publish(self.remote, initial, "20", [file])
        self.assertEqual(self.remote.github[file.name], data)
        self.assertNotIn("ota.json", self.remote.github)
        self.remote.fail = None
        self.assertEqual(publisher.prepare(self.remote, initial / "resumed", "20"), "new")
        publisher.publish(self.remote, initial, "20", [file])
        self.assert_aliases(initial, (initial / "latest.json").read_bytes())

    def test_existing_release_and_content_restore_deleted_aliases(self):
        initial = self.start_app()
        for run_id, newer, failed_alias in (("20", "0.3.0", "latest.json"), ("30", None, "ota.json.sig"), ("40", None, "ota.json")):
            with self.subTest(failed_alias=failed_alias):
                descriptor, data = self.stage_fixture(f"pack {run_id}", version=int(run_id))
                run = self.build(run_id, version=newer, packs=[descriptor])
                file = run / descriptor["file"]
                file.write_bytes(data)
                self.remote.fail = ("github", failed_alias)
                with self.assertRaises(InterruptedPublication):
                    publisher.publish(self.remote, run, run_id, [file])
                self.assertNotIn(failed_alias, self.remote.github)
                self.remote.fail = None
                self.assertEqual(publisher.prepare(self.remote, run / "resumed", run_id), "current")
                if newer:
                    initial = run
                self.assert_aliases(run, (initial / "latest.json").read_bytes())
                self.assertEqual(self.remote.mirrored[file.name], data)

    def test_older_retry_recovers_newer_checkpoint_without_downgrading(self):
        first = self.start_app()
        newer = self.build("20", version="0.3.0")
        self.remote.fail = ("github", "ota.json")
        with self.assertRaises(InterruptedPublication):
            publisher.publish(self.remote, newer, "20", [])
        self.remote.fail = None
        self.assertEqual(publisher.prepare(self.remote, first / "resumed", "10"), "superseded")
        publisher.publish(self.remote, first, "10", [])
        self.assert_aliases(newer, (newer / "latest.json").read_bytes())

    def test_changed_mirror_before_and_after_marker_restores_inherited_assets(self):
        old_reading, reading_data = self.stage_fixture("reading pack")
        initial = self.build("10", version="0.2.0", packs=[old_reading])
        reading = initial / old_reading["file"]
        reading.write_bytes(reading_data)
        publisher.publish(self.remote, initial, "10", [reading])
        old_mirror = self.remote.mirrored

        self.remote.mirrored = {}
        newer = self.build("20", version="0.3.0")
        self.assertEqual(self.remote.mirrored[reading.name], reading_data)
        self.remote.fail = ("mirror", "installer-0.3.0")
        with self.assertRaises(InterruptedPublication):
            publisher.publish(self.remote, newer, "20", [])
        self.assertNotIn("ota-snapshot-000000000002-20.json", self.remote.github)
        self.assert_aliases(initial, (initial / "latest.json").read_bytes())

        self.remote.mirrored = {}
        self.remote.fail = ("mirror", "latest.json")
        with self.assertRaises(InterruptedPublication):
            publisher.publish(self.remote, newer, "20", [])
        self.assertIn("ota-snapshot-000000000002-20.json", self.remote.github)
        self.assertNotIn("ota.json", self.remote.mirrored)

        self.remote.mirrored = {}
        self.remote.fail = ("mirror", reading.name)
        with self.assertRaises(InterruptedPublication):
            publisher.prepare(self.remote, newer / "resumed", "20")
        self.assertEqual(self.remote.mirrored, {})
        self.remote.fail = None
        self.remote.events.clear()
        self.assertEqual(publisher.prepare(self.remote, newer / "resumed", "20"), "current")
        self.assert_aliases(newer, (newer / "latest.json").read_bytes())
        self.assertEqual(self.remote.mirrored[reading.name], reading_data)
        marker_events = self.remote.events
        first_alias = marker_events.index(("mirror", "latest.json"))
        for name in (reading.name, "installer-0.3.0"):
            self.assertLess(marker_events.index(("mirror", name)), first_alias)
        prior = len(marker_events)
        self.assertEqual(publisher.prepare(self.remote, newer / "resumed", "20"), "current")
        self.assertEqual(len(marker_events), prior)
        self.assertEqual(old_mirror["ota.json"], (initial / "ota.json").read_bytes())

    def test_corrupt_inherited_source_cannot_publish_mirror_aliases(self):
        descriptor, data = self.stage_fixture("reading pack")
        initial = self.build("10", version="0.2.0", packs=[descriptor])
        file = initial / descriptor["file"]
        file.write_bytes(data)
        publisher.publish(self.remote, initial, "10", [file])
        self.remote.mirrored = {}
        self.remote.github[file.name] = b"corruption"
        with self.assertRaisesRegex(ValueError, "GitHub bytes differ"):
            publisher.prepare(self.remote, initial / "resumed", "10")
        self.assertEqual(self.remote.mirrored, {})

    def test_cannot_use_a_tampered_snapshot_or_reset_unknown_channel(self):
        for assets in ({"latest.json": b"untrusted"}, {self.stage_fixture("pack")[0]["file"]: b"bad"}):
            with self.subTest(assets=assets), self.assertRaisesRegex(ValueError, "nonempty"):
                publisher.prepare(FakeChannel(assets), self.root / "untrusted", "10")
        self.start_app()
        original = "ota-snapshot-000000000001-10.json"
        snapshot = json.loads(self.remote.github[original])
        snapshot["updater"] = publisher.encoded(b"unexpected latest.json")
        self.remote.github[original] = json.dumps(snapshot).encode()
        with self.assertRaisesRegex(ValueError, "signed OTA digest"):
            publisher.prepare(self.remote, self.root / "untrusted", "10")

    def test_missing_newest_snapshot_cannot_roll_back_a_newer_signed_canonical_pair(self):
        self.start_app()
        newer = self.build("20", version="0.3.0")
        publisher.publish(self.remote, newer, "20", [])
        del self.remote.github["ota-snapshot-000000000002-20.json"]
        with self.assertRaisesRegex(ValueError, "no matching latest snapshot"):
            publisher.prepare(self.remote, self.root / "untrusted", "10")
        self.assert_aliases(newer, (newer / "latest.json").read_bytes())


class ChannelCommands(ReleaseCommands):
    tag = ota_channel.OTA_CHANNEL

    def __init__(self):
        super().__init__()
        self.latest = None
        self.add_release(self.tag, prerelease=True)

    def add_release(self, tag, *, prerelease=False):
        self.releases[tag] = {
            "id": len(self.releases) + 1, "tag_name": tag, "draft": False,
            "prerelease": prerelease, "assets": [],
        }

    def add_asset(self, tag, name, body, *, has_digest=True):
        self.payloads[tag, name] = body
        assets = self.releases[tag]["assets"]
        assets[:] = [asset for asset in assets if asset["name"] != name]
        assets.append({"name": name, "state": "uploaded", "size": len(body),
                       "digest": f"sha256:{publisher.digest(body)}" if has_digest else None})

    def call(self, args, **options):
        if args[0] == "minisign":
            payload = Path(args[args.index("-m") + 1]).read_bytes()
            _, checksum, comment, comment_checksum = Path(args[args.index("-x") + 1]).read_bytes().splitlines()
            if checksum.decode() != publisher.digest(payload) or comment_checksum.decode() != publisher.digest(checksum + comment):
                raise subprocess.CalledProcessError(1, args)
            self.record("verified", Path(args[args.index("-m") + 1]).name)
            return
        command = args[:3]
        if command == ["gh", "release", "view"]:
            if args[3:] == ["--repo", REPOSITORY, "--json", "tagName"]:
                if self.latest is None:
                    return subprocess.CompletedProcess(args, 1, "", "release not found\n")
                return subprocess.CompletedProcess(args, 0, json.dumps({"tagName": self.latest}), "")
            if args[3:] == [self.tag, "--repo", REPOSITORY, "--json", "assets"]:
                return subprocess.CompletedProcess(args, 0, json.dumps({"assets": self.releases[self.tag]["assets"]}), "")
        if command == ["gh", "release", "upload"] and args[3] == self.tag:
            file = Path(args[4])
            self.record("channel", file.name)
            self.add_asset(self.tag, file.name, file.read_bytes())
            return
        if command == ["gh", "release", "edit"] and "--latest" in args:
            tag = args[3]
            release = self.releases[tag]
            assert options.get("stdout") is sys.stderr, args
            assert not release["draft"] and not release["prerelease"], args
            self.record("latest", tag)
            self.latest = tag
            return
        return super().call(args, **options)


class ChannelIntegrationTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.commands = ChannelCommands()
        for method in ("run", "check_output"):
            patcher = patch.object(subprocess, method, side_effect=self.commands.call)
            patcher.start()
            self.addCleanup(patcher.stop)
        environment = patch.dict(os.environ, {
            "GITHUB_REPOSITORY": REPOSITORY, "OTA_TAG": self.commands.tag,
            "TAURI_UPDATER_PUBKEY": "dGVzdC1rZXk=", "OTA_MIRROR_BUCKET": "",
            "OTA_MIRROR_PREFIX": "", "OTA_MIRROR_ENDPOINT": "", "OTA_MIRROR_TEMPLATE": "",
        })
        environment.start()
        self.addCleanup(environment.stop)

    @staticmethod
    def signature(body, name="ota.json"):
        checksum = publisher.digest(body).encode()
        comment = f"trusted comment: timestamp:12345\tfile:{name}".encode()
        signature = b"\n".join((b"untrusted comment: fixture", checksum, comment, publisher.digest(checksum + comment).encode()))
        return publisher.encoded(signature)

    def historical_updater(self, version):
        tag = f"evo-v{version}"
        self.commands.add_release(tag)
        platforms = {}
        for target, file, signed_name in (
            ("windows-x86_64", f"IELTS.EVO_{version}_x64-setup.exe", f"IELTS EVO_{version}_x64-setup.exe"),
            ("darwin-aarch64", "IELTS.EVO_aarch64.app.tar.gz", "IELTS EVO.app.tar.gz"),
            ("linux-x86_64", f"IELTS-EVO_{version}_amd64.AppImage", f"IELTS-EVO_{version}_amd64.AppImage"),
        ):
            data = f"test installer for {tag}/{file}".encode()
            self.commands.add_asset(tag, file, data, has_digest=False)
            platforms[target] = {
                "url": f"https://github.com/{REPOSITORY}/releases/download/{tag}/{file}",
                "signature": self.signature(data, signed_name),
            }
        self.commands.add_asset(tag, "unreferenced.msi", b"extra installer", has_digest=False)
        return {"version": version, "platforms": platforms}

    def staged_updater(self, version):
        layout = release_layout(REPOSITORY, f"evo-v{version}")
        self.commands.add_release(layout.tag)
        self.commands.add_release(layout.machine_tag, prerelease=True)
        platforms = {}
        for target, url in layout.updater_urls.items():
            _, tag, name = url.rsplit("/", 2)
            body = f"test installer for {tag}/{name}".encode()
            self.commands.add_asset(tag, name, body)
            platforms[target] = {"url": url, "signature": self.signature(body)}
        return {"version": version, "platforms": platforms}

    def prepare_as(self, run_id, destination):
        output = io.StringIO()
        with patch.object(sys, "argv", ["ota_channel_publish.py", "prepare", "--out", str(destination)]), \
                patch.dict(os.environ, {"GITHUB_RUN_ID": run_id}), redirect_stdout(output):
            self.assertEqual(publisher.main(), 0)
        return output.getvalue().strip()

    def seed_legacy_channel(self, updater, *, signed_digest=None):
        manifest = ota_channel.compose_manifest(None, app_version=updater["version"], updater_manifest=updater)
        if signed_digest is not None:
            manifest["publication"] = {"updaterSha256": signed_digest}
        body = json.dumps(manifest).encode()
        self.commands.add_asset(self.commands.tag, "ota.json", body)
        self.commands.add_asset(self.commands.tag, "ota.json.sig", self.signature(body).encode())
        return body

    def test_versioned_updater_repairs_missing_or_stale_legacy_alias_without_mirror(self):
        version = "0.2.0"
        updater = self.historical_updater(version)
        updater_body = json.dumps(updater, indent=2).encode() + b"\n"
        manifest_body = self.seed_legacy_channel(updater)
        tag = f"evo-v{version}"
        self.commands.add_asset(tag, "latest.json", updater_body, has_digest=False)
        for stable_app in (None, self.historical_updater("0.3.0")):
            with self.subTest(stable_app=stable_app):
                if stable_app is not None:
                    self.commands.add_asset(self.commands.tag, "latest.json", json.dumps(stable_app).encode())
                self.commands.events.clear()
                destination = self.root / ("missing" if stable_app is None else "stale")
                self.assertEqual(self.prepare_as("10", destination), "new")
                self.assertEqual((destination / "ota.json").read_bytes(), manifest_body)
                self.assertEqual((destination / "latest.json").read_bytes(), updater_body)
                self.assertEqual(self.commands.payloads[self.commands.tag, "latest.json"], updater_body)
                installer_names = {entry["url"].rsplit("/", 1)[-1] for entry in updater["platforms"].values()}
                self.assertTrue({("verified", name) for name in installer_names}.issubset(self.commands.events))
                self.assertEqual([event for event in self.commands.events if event[0] == "channel"],
                                 [("channel", "latest.json")])

        directory = self.root / "stale"
        body = json.dumps(ota_channel.compose_manifest(
            json.loads(manifest_body), publication_id="10",
            previous_updater_bytes=(directory / "latest.json").read_bytes(),
        )).encode()
        (directory / "ota.json").write_bytes(body)
        (directory / "ota.json.sig").write_text(self.signature(body), encoding="ascii")
        with patch.object(sys, "argv", ["ota_channel_publish.py", "publish", "--run-id", "10", "--out", str(directory)]):
            self.assertEqual(publisher.main(), 0)
        snapshot = json.loads(self.commands.payloads[self.commands.tag, "ota-snapshot-000000000001-10.json"])
        self.assertEqual(publisher.decoded(snapshot["updater"]), updater_body)
        self.assertEqual(json.loads(body)["publication"]["updaterSha256"], publisher.digest(updater_body))

    def test_untrusted_legacy_updater_cannot_write_aliases_or_snapshot(self):
        version = "0.2.0"
        tag = f"evo-v{version}"
        for invalid, message in (
            ("missing", "missing a recoverable latest.json"),
            ("wrong-asset", "missing or incomplete"),
            ("wrong-repository", "does not identify an asset"),
            ("web-tag", "does not identify an asset"),
            ("wrong-tag", "does not identify an asset"),
            ("wrong-same-version-release", "must reference assets"),
            ("wrong-platform", "does not match its installer"),
            ("wrong-format", "does not match its installer"),
            ("renamed-installers", "does not match the filename in its trusted signature"),
            ("wrong-signature", "differ from the signed OTA policy"),
            ("changed-installer", "minisign"),
            ("draft", "no public desktop release"),
            ("marker-digest", "downloaded bytes do not match the release asset"),
            ("signed-digest", "does not match its signed OTA digest"),
            ("ota-signature", "minisign"),
        ):
            with self.subTest(invalid=invalid):
                self.commands.__init__()
                updater = self.historical_updater(version)
                self.seed_legacy_channel(updater, signed_digest="0" * 64 if invalid == "signed-digest" else None)
                platforms = updater["platforms"]
                windows = platforms["windows-x86_64"]
                windows_name = windows["url"].rsplit("/", 1)[-1]
                if invalid == "wrong-asset":
                    self.commands.releases[tag]["assets"] = [
                        asset for asset in self.commands.releases[tag]["assets"] if asset["name"] != windows_name
                    ]
                elif invalid == "wrong-repository":
                    windows["url"] = windows["url"].replace(REPOSITORY, "wrong/app")
                elif invalid == "web-tag":
                    windows["url"] = windows["url"].replace(tag, f"v{version}")
                elif invalid == "wrong-tag":
                    windows["url"] = windows["url"].replace(tag, "evo-v0.3.0")
                elif invalid == "wrong-same-version-release":
                    windows["url"] = windows["url"].replace(tag, f"ota-{tag}")
                elif invalid == "wrong-platform":
                    platforms["windows-x86_64"], platforms["linux-x86_64"] = platforms["linux-x86_64"], windows
                elif invalid == "wrong-format":
                    platforms["windows-x86_64-msi"] = platforms.pop("windows-x86_64")
                elif invalid == "renamed-installers":
                    linux = platforms["linux-x86_64"]
                    linux_name = linux["url"].rsplit("/", 1)[-1]
                    windows_data = self.commands.payloads[tag, windows_name]
                    linux_data = self.commands.payloads[tag, linux_name]
                    self.commands.add_asset(tag, windows_name, linux_data)
                    self.commands.add_asset(tag, linux_name, windows_data)
                    windows["signature"], linux["signature"] = linux["signature"], windows["signature"]
                elif invalid == "wrong-signature":
                    windows["signature"] = self.signature(b"unrelated")
                elif invalid == "changed-installer":
                    self.commands.add_asset(tag, windows_name, b"changed installer")
                elif invalid == "draft":
                    self.commands.releases[tag]["draft"] = True
                elif invalid == "ota-signature":
                    self.commands.add_asset(self.commands.tag, "ota.json.sig", self.signature(b"unrelated").encode())
                if invalid != "missing":
                    updater_body = json.dumps(updater).encode()
                    self.commands.add_asset(tag, "latest.json", updater_body)
                    if invalid == "marker-digest":
                        self.commands.payloads[tag, "latest.json"] = updater_body.replace(b"0.2.0", b"0.3.0")
                old_alias = json.dumps({"version": "0.3.0"}).encode()
                self.commands.add_asset(self.commands.tag, "latest.json", old_alias)
                for command in ("prepare", "publish"):
                    destination = self.root / f"{command}-{invalid}"
                    with patch.object(sys, "argv", [
                        "ota_channel_publish.py", command, "--out", str(destination), "--run-id", "10",
                    ]), patch.object(sys, "stderr", io.StringIO()) as error, self.assertRaises(SystemExit) as failed:
                        publisher.main()
                    self.assertEqual(failed.exception.code, 2)
                    self.assertIn(message, error.getvalue())
                    self.assertFalse(destination.exists())
                self.assertEqual(self.commands.payloads[self.commands.tag, "latest.json"], old_alias)
                self.assertFalse(any(event[0] in {"channel", "mirror", "latest"} for event in self.commands.events))

    def test_gitcode_sync_verifies_dependencies_before_publishing_aliases(self):
        updater = self.staged_updater("0.2.0")
        latest = json.dumps(updater).encode()
        manifest = ota_channel.compose_manifest(None, app_version="0.2.0", updater_manifest=updater,
                                                publication_id="20", updater_bytes=latest)
        pack = b"question pack"
        manifest["content"] = [{"file": "content-reading.tar.gz", "size": len(pack), "sha256": publisher.digest(pack)}]
        body = json.dumps(manifest).encode()
        aliases = {"latest.json": latest, "ota.json.sig": self.signature(body).encode(), "ota.json": body}
        for name, data in {**aliases, "content-reading.tar.gz": pack}.items():
            self.commands.add_asset(self.commands.tag, name, data)
        copies = {}
        release = {"tag_name": self.commands.tag, "assets": []}
        with patch.object(gitcode.GitCodeMirror, "request", return_value=release):
            mirror = gitcode.GitCodeMirror("owner/repo", "test")
        remote = publisher.ReleaseAssets(self.commands.tag)
        installers = threading.Barrier(2, timeout=5)

        def upload(name, path):
            if name not in aliases and name != "content-reading.tar.gz":
                installers.wait()
            copies[name] = path.read_bytes()

        def download(request, **kwargs):
            return public_response(copies[request.full_url.rsplit("/", 1)[1]])

        with patch.object(mirror, "upload", side_effect=upload), patch.object(mirror, "request", return_value=release), \
                patch.object(gitcode, "urlopen", side_effect=download):
            gitcode.sync(remote, mirror)
        self.assertEqual(list(copies)[-3:], list(aliases))
        self.assertEqual(len(copies), 10)
        self.assertEqual(copies["content-reading.tar.gz"], pack)
        for name, data in aliases.items():
            self.assertEqual(copies[name], data)
        with patch.object(mirror, "upload"), patch.object(gitcode.time, "sleep"), \
                patch.object(gitcode, "urlopen", side_effect=lambda *a, **kw: public_response(b"?" * len(pack))), \
                patch.object(mirror, "publish_alias") as publish:
            with self.assertRaisesRegex(ValueError, "anonymous download"):
                gitcode.sync(remote, mirror)
            publish.assert_not_called()

        def fail_one_installer(name, expected, source):
            if name.endswith(".rpm"):
                raise ValueError("broken installer")

        with patch.object(mirror, "ensure", side_effect=fail_one_installer), patch.object(mirror, "publish_alias") as publish:
            with self.assertRaisesRegex(ValueError, "broken installer"):
                gitcode.sync(remote, mirror)
            publish.assert_not_called()

    def test_mirror_detects_concurrent_publishers_before_and_after_alias_updates(self):
        remote = publisher.ReleaseAssets(self.commands.tag)
        old = publisher.Publication(b"old", b"sig", {}, b"updater")
        new = publisher.Publication(b"new", b"sig", {}, b"updater")
        release = {"tag_name": self.commands.tag, "assets": []}
        changed = {**release, "assets": [{"name": "ota.json", "type": "attach", "id": 10}]}
        for live, latest, error, writes in (
            ([old, new], release, "channel changed", 0),
            ([old], changed, "aliases changed", 0),
            ([old, old, new], release, "channel advanced", 3),
        ):
            with self.subTest(error=error), patch.object(gitcode, "live_publication", side_effect=live), \
                    patch.object(gitcode, "ensure_mirror_dependencies") as copy, \
                    patch.object(gitcode.GitCodeMirror, "request", side_effect=[release, latest]), \
                    patch.object(gitcode.GitCodeMirror, "publish_alias") as publish, \
                    patch.object(gitcode.GitCodeMirror, "verify_public") as verify:
                mirror = gitcode.GitCodeMirror("owner/repo", "test")
                with self.assertRaisesRegex(ValueError, error):
                    gitcode.sync(remote, mirror)
                copy.assert_called_once()
                self.assertEqual(publish.call_count, writes)
                self.assertEqual(verify.call_count, writes)

    def test_historical_signed_manifest_mirrors_only_its_existing_payloads_after_destination_change(self):
        updater = self.historical_updater("0.2.0")
        ota_body = json.dumps(ota_channel.compose_manifest(None, app_version="0.2.0", updater_manifest=updater)).encode()
        updater_body = json.dumps(updater).encode()
        assets = {"ota.json": ota_body, "ota.json.sig": self.signature(ota_body).encode(), "latest.json": updater_body}
        for name, body in assets.items():
            self.commands.add_asset(self.commands.tag, name, body)
        names = {entry["url"].rsplit("/", 1)[-1] for entry in updater["platforms"].values()}
        for bucket, prefix in (("previous-bucket", "stable"), ("next-bucket", "new/prefix")):
            with self.subTest(bucket=bucket, prefix=prefix), patch.dict(os.environ, {
                "OTA_MIRROR_BUCKET": bucket, "OTA_MIRROR_PREFIX": prefix,
            }):
                self.commands.events.clear()
                self.assertEqual(self.prepare_as("20", self.root / bucket), "new")
                self.assertEqual((self.root / bucket / "latest.json").read_bytes(), updater_body)
                copied = {path.rsplit("/", 1)[-1] for path in self.commands.mirrors if path.startswith(f"s3://{bucket}/{prefix}/")}
                self.assertEqual(copied, names | assets.keys())
                for name in names:
                    self.assertIn(("verified", name), self.commands.events)
                    self.assertEqual(self.commands.mirrors[f"s3://{bucket}/{prefix}/{name}"][0], self.commands.payloads["evo-v0.2.0", name])
                self.assertNotIn(("latest", "evo-v0.2.0"), self.commands.events)
        with self.assertRaisesRegex(ValueError, "missing updater platform"):
            publisher.updater_payloads(updater_body, REPOSITORY, "0.2.0")
        self.commands.add_asset("evo-v0.2.0", sorted(names)[0], b"corrupt installer", has_digest=False)
        with patch.dict(os.environ, {"OTA_MIRROR_BUCKET": "third-bucket", "OTA_MIRROR_PREFIX": "stable"}), \
                redirect_stdout(io.StringIO()), patch.object(sys, "stderr", io.StringIO()) as error:
            with self.assertRaises(SystemExit) as failed:
                self.prepare_as("20", self.root / "third-bucket")
            self.assertEqual(failed.exception.code, 2)
            self.assertIn("minisign", error.getvalue())
        self.assertNotIn("s3://third-bucket/stable/latest.json", self.commands.mirrors)

    def test_latest_repair_never_promotes_the_same_version_web_release(self):
        self.commands.latest = "v0.2.0"
        self.commands.add_release("v0.2.0")
        remote = publisher.ReleaseAssets(self.commands.tag)
        with self.assertRaisesRegex(ValueError, "no public desktop release"):
            remote.ensure_latest_app("0.2.0")
        self.commands.add_release("evo-v0.2.0")
        remote.ensure_latest_app("0.2.0")
        self.assertEqual(self.commands.latest, "evo-v0.2.0")

    def test_content_workflow_prepare_repairs_latest_after_interrupted_app_publish(self):
        old = self.historical_updater("0.2.0")
        app = self.staged_updater("0.3.0")
        self.commands.latest = "evo-v0.2.0"
        for run_id, updater in (("10", old), ("20", app)):
            run = self.root / run_id
            self.assertEqual(self.prepare_as(run_id, run / "previous"), "new")
            updater_body = json.dumps(updater).encode()
            previous = json.loads((run / "previous/ota.json").read_bytes())
            body = json.dumps(ota_channel.compose_manifest(
                previous, app_version=updater["version"], updater_manifest=updater, updater_bytes=updater_body,
                publication_id=run_id,
            )).encode()
            (run / "ota.json").write_bytes(body)
            (run / "ota.json.sig").write_text(self.signature(body), encoding="ascii")
            (run / "latest.json").write_bytes(updater_body)
            if run_id == "10":
                publisher.publish(publisher.ReleaseAssets(self.commands.tag), run, run_id, [])
            else:
                self.commands.fail_once = ("latest", "evo-v0.3.0")
                with self.assertRaises(subprocess.CalledProcessError):
                    publisher.publish(publisher.ReleaseAssets(self.commands.tag), run, run_id, [])
        checkpoint = "ota-snapshot-000000000002-20.json"
        self.assertIn((self.commands.tag, checkpoint), self.commands.payloads)
        checkpoint_position = self.commands.events.index(("channel", checkpoint))
        latest_position = self.commands.events.index(("latest", "evo-v0.3.0"))
        self.assertEqual(self.commands.events[checkpoint_position + 1:latest_position],
                         [("channel", name) for name in ("latest.json", "ota.json.sig", "ota.json")])
        self.assertEqual(self.commands.latest, "evo-v0.2.0")
        destination = self.root / "content-prepare"
        self.assertEqual(self.prepare_as("30", destination), "new")
        self.assertEqual((destination / "ota.json").read_bytes(), body)
        self.assertEqual((destination / "latest.json").read_bytes(), updater_body)
        self.assertEqual(self.commands.latest, "evo-v0.3.0")
        self.commands.events.clear()
        self.assertEqual(self.prepare_as("10", self.root / "older-retry"), "superseded")
        self.assertEqual(self.commands.latest, "evo-v0.3.0")
        self.assertFalse(any(event[0] == "latest" for event in self.commands.events))
        self.commands.latest = "v0.3.0"
        remote = publisher.ReleaseAssets(self.commands.tag)
        publisher.restore_latest(remote)
        self.assertEqual(self.commands.latest, "evo-v0.3.0")
        self.commands.latest = "v0.3.0"
        self.commands.add_asset(self.commands.tag, "latest.json", b"tampered")
        with self.assertRaisesRegex(ValueError, "incomplete OTA publication"):
            publisher.restore_latest(remote)
        self.assertEqual(self.commands.latest, "v0.3.0")


class WinningReadingPackTest(unittest.TestCase):
    @staticmethod
    def archive(source, marker):
        data = io.BytesIO()
        ota_channel.write_deterministic_tar_gz(source, marker, data)
        return data.getvalue()

    def test_new_channel_pack_can_outrank_later_app_with_an_older_commit(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            source = root / "published"
            source.mkdir()
            bundled = root / "bundled.json"
            bundled.write_text(json.dumps({"entries": [{"examId": "older"}, {"examId": "new-app-exam"}]}))
            (source / "manifest.json").write_text(json.dumps({"entries": [{"examId": "older"}]}))
            commit_time = int(datetime(2026, 11, 2, 15, 30, tzinfo=timezone.utc).timestamp())
            entry = {"id": "reading", "version": 202611021531, "minAppVersion": "0.2.0"}
            data = self.archive(source, entry)
            entry.update(size=len(data), sha256=publisher.digest(data))
            manifest = {"content": [entry]}
            self.assertIsNone(ota_channel.winning_reading_entry(manifest, "0.1.0", commit_time))
            self.assertIsNone(ota_channel.winning_reading_entry(manifest, "0.2.0", commit_time + 60))
            self.assertIs(ota_channel.winning_reading_entry(manifest, "0.2.0", commit_time), entry)
            with self.assertRaisesRegex(ValueError, "new-app-exam"):
                ota_channel.verify_winning_reading_pack(entry, data, bundled)
            with self.assertRaisesRegex(ValueError, "signed size and SHA-256"):
                ota_channel.verify_winning_reading_pack(entry, data + b"tampered", bundled)
            (source / "manifest.json").write_bytes(bundled.read_bytes())
            marker = {key: entry[key] for key in ("id", "version", "minAppVersion")}
            data = self.archive(source, marker)
            entry.update(size=len(data), sha256=publisher.digest(data))
            ota_channel.verify_winning_reading_pack(entry, data, bundled)


class SourcesTest(unittest.TestCase):
    def test_gitee_creates_missing_release_and_uses_attachment_ids(self):
        calls = []
        tag = ota_channel.OTA_CHANNEL
        release = {"id": 12, "tag_name": tag}
        responses = iter([None, None, release, [{"id": 42, "name": "ota.json"}], None, None])

        def respond(request, **kwargs):
            self.assertEqual(request.get_header("Authorization"), "Bearer test")
            if request.full_url.endswith("/attach_files") and request.get_method() == "POST":
                self.assertEqual(int(request.get_header("Content-length")), len(payload := b"".join(request.data)))
                self.assertIn(b'name="file"; filename="ota.json"', payload)
                self.assertIn(b"\r\n\r\nnew\r\n", payload)
            calls.append(request)
            return io.BytesIO(json.dumps(next(responses)).encode())

        with patch.object(gitcode, "urlopen", side_effect=respond):
            mirror = gitcode.GiteeMirror("org/project", "test")
            with patch.object(mirror, "public_digest", side_effect=[publisher.digest(b"old"), publisher.digest(b"new")]):
                mirror.publish_alias("ota.json", b"new")
        self.assertEqual([r.get_method() for r in calls], ["GET", "POST", "GET", "GET", "DELETE", "POST"])
        self.assertEqual(json.loads(calls[1].data)["tag_name"], tag)
        self.assertTrue(calls[4].full_url.endswith("/12/attach_files/42"))
        self.assertTrue(calls[5].full_url.endswith("/12/attach_files"))

    def test_gitee_rechecks_after_interrupted_upload(self):
        release = {"id": 1, "tag_name": ota_channel.OTA_CHANNEL}
        for existing in ([], [{"name": "pack", "id": 42}]):
            responses = [release, [], TimeoutError(), existing, None]
            with patch.object(gitcode.GiteeMirror, "request", side_effect=responses) as api, \
                    patch.object(gitcode.time, "sleep"), redirect_stdout(io.StringIO()):
                mirror = gitcode.GiteeMirror("org/project", "test")
                mirror.upload("pack", Path(__file__))
                self.assertEqual(api.call_count, 4 if existing else 5)

    def test_gitee_limits_stalled_uploads_and_verifies_lost_final_response(self):
        release = {"id": 1, "tag_name": ota_channel.OTA_CHANNEL}
        with patch.object(gitcode.GiteeMirror, "request", side_effect=[release, []]):
            mirror = gitcode.GiteeMirror("org/project", "test")
        requests = []

        def respond(route, method="GET", parts=None, *args):
            requests.append(method)
            if method == "GET":
                return [] if len(requests) == 2 else [{"name": "pack", "id": 42}]
            b"".join(parts)
            raise IncompleteRead(b"")

        expected = publisher.Fingerprint.file(Path(__file__))
        with patch.object(mirror, "request", side_effect=respond), patch.object(gitcode.time, "sleep"), \
                patch.object(gitcode.time, "monotonic", side_effect=[0, 481, 500, 501]), \
                patch.object(mirror, "public_digest", return_value=expected.sha256) as digest, redirect_stdout(io.StringIO()):
            mirror.ensure("pack", expected, lambda _: Path(__file__))
        self.assertEqual(requests, ["POST", "GET", "POST", "GET"])
        digest.assert_called_once_with("pack", expected.size)

    def test_gitee_extends_only_progressing_transfers_and_enforces_total_limit(self):
        mirror = gitcode.GiteeMirror.__new__(gitcode.GiteeMirror)
        mirror.attachment_route = "1/attach_files"
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "pack"
            path.write_bytes(b"x" * (6 * 256 * 1024))

            def send(route, method, parts, content_type, length):
                self.assertEqual(len(b"".join(parts)), length)

            with patch.object(mirror, "request", side_effect=send), patch.object(mirror, "list_attachments", return_value={}), \
                    patch.object(gitcode.time, "sleep"), redirect_stdout(io.StringIO()):
                with patch.object(gitcode.time, "monotonic", side_effect=[0, 0, 240, 480, 720, 960, 1200]):
                    mirror.upload("pack", path)
                for times in ([0, 0, 480], [0, 0, 240, 480, 960], [0, 0, 240, 480, 720, 960, 1440]):
                    with self.subTest(times=times), patch.object(gitcode.time, "monotonic", side_effect=times * 2):
                        with self.assertRaises(TimeoutError):
                            mirror.upload("pack", path)

    def test_gitee_large_upload_survives_measured_slow_link(self):
        mirror = gitcode.GiteeMirror.__new__(gitcode.GiteeMirror)
        mirror.attachment_route = "1/attach_files"
        size = 61_747_562
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "linux.deb"
            with path.open("wb") as stream:
                stream.truncate(size)

            def send(route, method, parts, content_type, length):
                self.assertEqual(sum(map(len, parts)), length)

            # One 256 KiB chunk every 15 seconds, about 17.5 KB/s.
            with patch.object(mirror, "request", side_effect=send), redirect_stdout(io.StringIO()), \
                    patch.object(gitcode.time, "monotonic", side_effect=range(0, 3600, 15)):
                mirror.upload(path.name, path)

    def test_gitee_retries_attachment_lookup_and_never_blindly_reposts(self):
        release = {"id": 1, "tag_name": ota_channel.OTA_CHANNEL}
        throttled = gitcode.HTTPError("url", 429, "slow down", {"Retry-After": "9"}, None)
        responses = [release, [], TimeoutError(), throttled, ConnectionResetError(), [{"id": 7, "name": "pack"}]]
        with patch.object(gitcode.GiteeMirror, "request", side_effect=responses) as api, \
                patch.object(gitcode.time, "sleep") as sleep, redirect_stdout(io.StringIO()):
            mirror = gitcode.GiteeMirror("org/project", "test")
            mirror.upload("pack", Path(__file__))
            sleep.assert_any_call(9)
            self.assertEqual(sum("POST" in call.args for call in api.call_args_list), 1)
        with patch.object(mirror, "request", side_effect=TimeoutError()) as api, \
                patch.object(gitcode.time, "sleep"), redirect_stdout(io.StringIO()):
            with self.assertRaises(TimeoutError):
                mirror.upload("pack", Path(__file__))
            self.assertEqual(sum("POST" in call.args for call in api.call_args_list), 1)

    def test_gitee_short_http_200_cannot_delete_a_correct_alias(self):
        release = {"id": 1, "tag_name": ota_channel.OTA_CHANNEL}
        assets = [{"name": "ota.json", "id": 42, "size": 8}]
        with patch.object(gitcode.GiteeMirror, "request", side_effect=[release, assets]):
            mirror = gitcode.GiteeMirror("org/project", "test")
        for body, declared in ((b"trunc", 8), (b"trunc", 5), (b"complete", 12)):
            with self.subTest(declared=declared), patch.object(mirror, "request") as api, \
                    patch.object(gitcode, "urlopen", side_effect=lambda *a, **kw: public_response(body, declared)), \
                    patch.object(gitcode.time, "sleep"), redirect_stdout(io.StringIO()):
                with self.assertRaisesRegex(ValueError, "anonymous download"):
                    mirror.publish_alias("ota.json", b"complete")
                api.assert_not_called()

    def test_gitee_retries_transient_public_failures_without_replacing_unverified_bytes(self):
        release = {"id": 1, "tag_name": ota_channel.OTA_CHANNEL}
        assets = [{"name": name, "id": n} for n, name in enumerate(("pack", "ota.json"))]
        with patch.object(gitcode.GiteeMirror, "request", side_effect=[release, assets]):
            mirror = gitcode.GiteeMirror("org/project", "test")
        expected = publisher.Fingerprint(1, publisher.digest(b"x"))
        with patch.object(mirror, "request") as api, patch.object(gitcode.time, "sleep"), redirect_stdout(io.StringIO()):
            for name, mutable in (("pack", False), ("ota.json", True)):
                with patch.object(mirror, "public_digest", side_effect=[BrokenPipeError(), IncompleteRead(b""), expected.sha256]):
                    mirror.ensure(name, expected, None, mutable=mutable)
                with patch.object(mirror, "public_digest", side_effect=ConnectionResetError()) as digest:
                    with self.assertRaisesRegex(ValueError, "anonymous download"):
                        mirror.ensure(name, expected, None, mutable=mutable)
                    self.assertEqual(digest.call_count, 3)
            api.assert_not_called()

    def test_gitee_reuses_verified_bytes_and_skips_only_oversized_files(self):
        release = {"id": 1, "tag_name": ota_channel.OTA_CHANNEL}
        with patch.object(gitcode.GiteeMirror, "request", side_effect=[release, [{"name": "pack", "id": 2}]]):
            mirror = gitcode.GiteeMirror("org/project", "test")
        expected = publisher.Fingerprint(1, publisher.digest(b"x"))
        with patch.object(mirror, "public_digest", return_value=expected.sha256) as check, redirect_stdout(io.StringIO()):
            mirror.ensure("large.AppImage", publisher.Fingerprint(146237944, "0" * 64), None)
            mirror.ensure("pack", expected, None)
            check.assert_called_once_with("pack", expected.size)

    def test_gitcode_bootstrap_on_404_only(self):
        missing = gitcode.HTTPError("url", 404, "missing", {}, None)
        release = {"tag_name": ota_channel.OTA_CHANNEL, "assets": []}
        with patch.object(gitcode.GitCodeMirror, "request", side_effect=[missing, None, release]) as api:
            gitcode.GitCodeMirror("org/project", "test")
            self.assertEqual(json.loads(api.call_args_list[1].args[2])["release_status"], "pre")
        with patch.object(gitcode.GitCodeMirror, "request", side_effect=gitcode.HTTPError("url", 403, "", {}, None)) as api:
            with self.assertRaises(gitcode.HTTPError):
                gitcode.GitCodeMirror("org/project", "test")
            self.assertEqual(api.call_count, 1)

    def test_gitcode_only_replaces_changed_alias_and_keeps_token_on_api(self):
        data = b"verified manifest"
        release = {"tag_name": ota_channel.OTA_CHANNEL, "assets": [
            {"type": "attach", "name": "ota.json", "id": 5, "digest": "sha256:old"},
            {"type": "attach", "name": "pack.tar.gz", "id": 6, "digest": "sha256:old"},
        ]}
        calls = []

        def respond(request, **kwargs):
            if request.full_url.startswith("https://gitcode.com/org/project/releases/download/"):
                self.assertFalse(request.has_header("Authorization"))
                self.assertEqual(request.get_header("Cache-control"), "no-cache")
                return public_response(data)
            calls.append(request.get_method())
            if request.get_method() == "PUT":
                self.assertFalse(request.has_header("Authorization"))
                self.assertEqual(request.data.read(), data)
                return io.BytesIO()
            self.assertEqual(request.get_header("Authorization"), "Bearer test")
            if request.get_method() == "DELETE":
                self.assertTrue(request.full_url.endswith("/attach_files/5"))
                return io.BytesIO()
            result = release if "/tags/" in request.full_url else {"url": "https://storage.test/file", "headers": {}}
            return io.BytesIO(json.dumps(result).encode())

        with patch.object(gitcode, "urlopen", side_effect=respond):
            mirror = gitcode.GitCodeMirror("org/project", "test")
            mirror.publish_alias("ota.json", data)
            mirror.assets["ota.json"]["digest"] = "sha256:" + publisher.digest(data)
            mirror.publish_alias("ota.json", data)
            with self.assertRaisesRegex(ValueError, "immutable"):
                mirror.ensure("pack.tar.gz", publisher.Fingerprint(1, "0" * 64), None)
        self.assertEqual(calls, ["GET", "DELETE", "GET", "PUT"])

    def test_manual_mirror_refresh_cannot_publish_or_sign(self):
        workflow = (ROOT / ".github/workflows/ota-content.yml").read_text(encoding="utf-8")
        refresh, publish = workflow.split("  publish:\n")
        self.assertIn("if: github.ref == 'refs/heads/IELTS-EVO' && inputs.packs == 'mirrors-only'", refresh)
        self.assertIn("&& inputs.packs != 'mirrors-only'", publish)
        self.assertIn("provider: [gitcode, gitee]", refresh)
        self.assertIn("contents: read", refresh.split("  sync-mirrors:")[1])
        self.assertNotIn("TAURI_SIGNING_PRIVATE_KEY", refresh)
        self.assertNotIn("ota_channel_release.sh", refresh)
        self.assertNotIn("group: ota-channel", refresh)
        self.assertIn("group: ota-channel", publish)
        self.assertIn("group: ota-mirror-${{ matrix.provider }}", refresh)
        self.assertIn("fail-fast: false", refresh)
        self.assertIn("gitcode_mirror.py sync --provider ${{ matrix.provider }}", refresh)
        self.assertNotIn("|| echo", refresh)
        self.assertNotIn("continue-on-error", refresh)
        for provider in ("gitcode", "gitee"):
            self.assertIn(f"matrix.provider == '{provider}' && vars.OTA_{provider.upper()}_REPOSITORY != ''", refresh)
            self.assertIn(f"matrix.provider == '{provider}' && secrets.OTA_{provider.upper()}_TOKEN || ''", refresh)

    def test_only_successful_publications_dispatch_independent_mirror_sync(self):
        for filename, job in (("release.yml", "publish-release"), ("ota-content.yml", "publish")):
            workflow = (ROOT / ".github/workflows" / filename).read_text(encoding="utf-8")
            before, after = workflow.split(f"  {job}:\n")[1].split("  dispatch-mirrors:\n")
            self.assertIn("ota_channel_release.sh publish", before)
            self.assertNotIn("OTA_GITCODE_TOKEN", before)
            self.assertNotIn("OTA_GITEE_TOKEN", before)
            self.assertNotIn("actions: write", before)
            self.assertIn(f"needs: {job}\n", after)
            self.assertIn(f"needs.{job}.result == 'success'", after)
            self.assertIn("vars.OTA_GITCODE_REPOSITORY != '' || vars.OTA_GITEE_REPOSITORY != ''", after)
            self.assertIn("actions: write", after)
            self.assertNotIn("contents: write", after)
            self.assertNotIn("secrets.", after)
            self.assertNotIn("checkout", after)
            self.assertIn('gh workflow run ota-content.yml --repo "$GITHUB_REPOSITORY" --ref IELTS-EVO -f packs=mirrors-only', after)
            self.assertIn("$GITHUB_STEP_SUMMARY", after)
            self.assertIn("::error::GitHub publication completed", after)
            self.assertTrue(after.strip().endswith("exit 1"))
            if job == "publish":
                self.assertIn("inputs.packs != 'mirrors-only'", after)
            else:
                self.assertIn("github.event_name == 'push' && startsWith(github.ref, 'refs/tags/evo-v')", after)
                self.assertIn("!cancelled()", after)

    def test_gitcode_coexists_with_other_mirrors_and_free_proxies(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "sources.json"
            path.write_bytes((ROOT / "src-tauri/ota/sources.json").read_bytes())
            ota_channel.add_mirror_source(path, "https://example.org/{file}")
            for _ in range(2):
                ota_channel.add_mirror_source(path, gitcode.template("org/project", "gitee"), source_id="gitee")
                config = ota_channel.add_mirror_source(path, gitcode.template("org/project"), source_id="gitcode")
            ids = [source["id"] for source in config["sources"]]
            self.assertEqual(ids, ["github", "gitcode", "gitee", "mirror", "ghproxy-net", "ghfast", "gh-proxy"])
            self.assertEqual(config["sources"][2]["template"],
                             "https://gitee.com/org/project/releases/download/ielts-evo-ota-stable/{file}")
            self.assertEqual(config["sources"][1]["template"],
                             "https://gitcode.com/org/project/releases/download/ielts-evo-ota-stable/{file}")
            for invalid in ("org/..", "org/repo?token=x", "https://example.org", "org"):
                with self.assertRaises(ValueError):
                    gitcode.template(invalid)

    def test_mirror_is_inserted_after_github_once(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "sources.json"
            path.write_bytes((ROOT / "src-tauri/ota/sources.json").read_bytes())
            ota_channel.add_mirror_source(path, "https://cos.example.cn/ota/{file}")
            config = ota_channel.add_mirror_source(path, "https://cos.example.cn/ota2/{file}")
            ids = [source["id"] for source in config["sources"]]
            self.assertEqual(ids[:2], ["github", "mirror"])
            self.assertEqual(ids.count("mirror"), 1)
            for bad in ("http://x/{file}", "https://x/{url}", "https://x/none"):
                with self.assertRaises(ValueError):
                    ota_channel.add_mirror_source(path, bad)


if __name__ == "__main__":
    unittest.main()

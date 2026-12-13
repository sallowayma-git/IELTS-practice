#!/usr/bin/env python3
"""Exercise the release publisher with offline GitHub and S3 command fixtures."""
from __future__ import annotations

import hashlib
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch
from urllib.error import HTTPError
from urllib.parse import urlsplit

import ota_channel
import publish_release_assets as publisher
import release_mirror
from stage_release_assets import PUBLIC_NOTES, release_layout


REPOSITORY = "example/app"
TAG = "evo-v1.2.3"
MACHINE_TAG = "ota-evo-v1.2.3"


class ReleaseCommands:
    """Capture commands and model the uploaded asset states GitHub reports."""

    def __init__(self) -> None:
        self.releases = {}
        self.payloads = {}
        self.mirrors = {}
        self.public_cache = {}
        self.events = []
        self.fail_once = None
        self.public_requests = []

    def open_public(self, request, **options):
        self.public_requests.append((request.full_url, request.method))
        parsed = urlsplit(request.full_url)
        url = f"s3://{parsed.hostname}{parsed.path}"
        if url not in self.public_cache:
            if url not in self.mirrors:
                raise HTTPError(request.full_url, 404, "Not Found", {}, None)
            self.public_cache[url] = self.mirrors[url][0]
        body = self.public_cache[url]
        response = io.BytesIO(body if request.method == "GET" else b"")
        response.headers = {"Content-Length": str(len(body)), "x-amz-meta-sha256": hashlib.sha256(body).hexdigest()}
        return response

    def record(self, *event: str) -> None:
        self.events.append(event)
        if self.fail_once == event:
            self.fail_once = None
            raise subprocess.CalledProcessError(1, event)

    def call(self, args, **options):
        command = args[:3]
        if command == ["aws", "s3api", "head-object"]:
            _, bucket, _, key, *flags = args[3:]
            url = f"s3://{bucket}/{key}"
            if url in self.mirrors:
                body, flags = self.mirrors[url]
                metadata = {"sha256": flags[flags.index("--metadata") + 1].removeprefix("sha256=")} if "--metadata" in flags else {}
                result = {"ContentLength": len(body), "Metadata": metadata}
                return subprocess.CompletedProcess(args, 0, json.dumps(result), "")
            return subprocess.CompletedProcess(args, 254, "", "An error occurred (404) when calling the HeadObject operation: Not Found")
        if command == ["aws", "s3api", "get-object"]:
            _, bucket, _, key, *flags = args[3:]
            Path(flags[-1]).write_bytes(self.mirrors[f"s3://{bucket}/{key}"][0])
            return
        if command == ["aws", "s3", "cp"]:
            path, url = args[3:5]
            self.record("mirror", Path(path).name)
            self.mirrors[url] = (Path(path).read_bytes(), args[5:])
            return
        if command[:2] == ["gh", "api"]:
            prefix = f"repos/{REPOSITORY}/releases/"
            assert command[2].startswith(prefix), args
            release_id = int(command[2].removeprefix(prefix))
            release = next(value for value in self.releases.values() if value["id"] == release_id)
            return json.dumps(release).encode()
        repository = args.index("--repo")
        assert args[:2] == ["gh", "release"] and args[repository + 1] == REPOSITORY, args
        action, tag = args[2:4]
        flags = args[4:repository] + args[repository + 2:]
        if action == "view":
            assert flags == ["--json", "databaseId"], args
            if tag not in self.releases:
                return subprocess.CompletedProcess(args, 1, "", "release not found\n")
            body = {"databaseId": self.releases[tag]["id"]}
            return subprocess.CompletedProcess(args, 0, json.dumps(body), "")
        if action == "download":
            assert flags[0] == "--pattern" and flags[2] == "--output", args
            data = self.payloads[tag, flags[1]]
            if flags[3] == "-":
                return data
            self.record("download", tag, flags[1])
            Path(flags[3]).write_bytes(data)
            return
        if action == "create":
            self.record("create", tag)
            assert "--draft" in flags and "--latest=false" in flags, args
            assert ("--prerelease" in flags) == (tag == MACHINE_TAG), args
            assert ("--verify-tag" in flags) == (tag == TAG), args
            if tag == TAG:
                assert flags[flags.index("--title") + 1] == "IELTS EVO v1.2.3", args
            else:
                assert flags[flags.index("--target") + 1] == "a" * 40, args
            notes = Path(flags[flags.index("--notes-file") + 1]).read_text(encoding="utf-8")
            self.releases[tag] = {
                "id": len(self.releases) + 1, "tag_name": tag, "draft": True,
                "prerelease": "--prerelease" in flags, "assets": [], "body": notes,
            }
            return
        release = self.releases[tag]
        assert release["draft"], f"attempted to change published release: {args}"
        if action == "upload":
            path = Path(flags[0])
            asset = {"name": path.name, "state": "starter", "size": 0}
            if "--clobber" in flags:
                release["assets"] = [item for item in release["assets"] if item["name"] != path.name]
            assert all(item["name"] != path.name for item in release["assets"]), args
            release["assets"].append(asset)
            self.record("upload", tag, path.name)
            body = path.read_bytes()
            asset.update(state="uploaded", size=len(body), digest=f"sha256:{hashlib.sha256(body).hexdigest()}")
            self.payloads[tag, path.name] = body
        elif action == "delete-asset":
            name, = flags[:-1]
            assert flags[-1] == "--yes", args
            self.record("delete-asset", tag, name)
            release["assets"] = [item for item in release["assets"] if item["name"] != name]
            self.payloads.pop((tag, name), None)
        elif action == "edit" and "--draft=false" in flags:
            self.record("promote", tag)
            assert "--latest=false" in flags, args
            assert ("--prerelease" in flags) == (tag == MACHINE_TAG), args
            release["draft"] = False
        else:
            assert action == "edit" and flags[0] == "--notes-file", args
            release["body"] = Path(flags[1]).read_text(encoding="utf-8")


class PublishReleaseTests(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.output = Path(temporary.name) / "release"
        self.remote = publisher.GitHubReleases(REPOSITORY)
        self.commands = ReleaseCommands()
        for name in ("run", "check_output"):
            patcher = patch.object(publisher.subprocess, name, side_effect=self.commands.call)
            patcher.start()
            self.addCleanup(patcher.stop)
        environment = patch.dict(os.environ, {
            "GITHUB_SHA": "a" * 40,
            "OTA_MIRROR_BUCKET": "test-mirror", "OTA_MIRROR_PREFIX": "stable",
            "OTA_MIRROR_ENDPOINT": "https://mirror.example.org", "OTA_MIRROR_TEMPLATE": "",
        })
        environment.start()
        self.addCleanup(environment.stop)
        verifier = patch.object(publisher, "verify_file_signature", side_effect=self.verify_fixture)
        verifier.start()
        self.addCleanup(verifier.stop)

        self.layout = release_layout(REPOSITORY, TAG)
        self.document = {"version": "1.2.3", "platforms": {}}
        for folder, names in (("installers", self.layout.public_names), ("machine", self.layout.machine_names)):
            directory = self.output / folder
            directory.mkdir(parents=True)
            for name in names:
                (directory / name).write_text(f"fixture bytes for {name}", encoding="utf-8")
        for target, url in self.layout.updater_urls.items():
            signature = (self.output / "machine" / f"{url.rsplit('/', 1)[-1]}.sig").read_text(encoding="utf-8")
            self.document["platforms"][target] = {"url": url, "signature": signature}
        self.manifest = self.output / "latest.json"
        self.write_manifest()
        (self.output / PUBLIC_NOTES).write_text(self.layout.installation_instructions, encoding="utf-8")

    def write_manifest(self) -> None:
        self.manifest.write_text(json.dumps(self.document), encoding="utf-8")

    def run_cli(self, *mode: str, output: Path | None = None) -> str:
        argv = ["publish_release_assets.py", "--repository", REPOSITORY, "--tag", TAG, *mode]
        if output is not None:
            argv.extend(("--out", str(output)))
        with patch.object(sys, "argv", argv), redirect_stdout(io.StringIO()) as stdout:
            self.assertEqual(publisher.main(), 0)
        return stdout.getvalue().strip()

    @staticmethod
    def verify_fixture(path, signature) -> None:
        body = path.read_bytes().decode("utf-8")
        if body not in (f"fixture bytes for {path.name}", f"rebuild bytes for {path.name}") or signature != f"{body}.sig":
            raise ValueError("untrusted updater payload")

    def test_publishes_three_human_downloads_and_six_signed_mirror_payloads(self) -> None:
        publisher.publish(self.remote, self.output, TAG)
        public = self.commands.releases[TAG]
        machine = self.commands.releases[MACHINE_TAG]
        self.assertEqual(set(self.commands.releases), {TAG, MACHINE_TAG})
        public_names = {asset["name"] for asset in public["assets"]}
        self.assertEqual(public_names, {
            "IELTS-EVO-1.2.3-Windows-x64-Setup.exe",
            "IELTS-EVO-1.2.3-macOS-Apple-Silicon.dmg",
            "IELTS-EVO-1.2.3-Linux-x64.AppImage",
        })
        self.assertEqual({asset["name"] for asset in machine["assets"]},
                         set(self.layout.machine_names) | {"latest.json", publisher.FROZEN_ASSET})
        self.assertEqual(len(self.commands.mirrors), 6)
        for entry in self.document["platforms"].values():
            tag, name = entry["url"].rsplit("/", 2)[-2:]
            mirror_url = f"s3://test-mirror/stable/{name}"
            self.assertEqual(tag, TAG if name in public_names else MACHINE_TAG)
            self.assertEqual(self.commands.mirrors[mirror_url], (
                self.commands.payloads[tag, name], [
                    "--only-show-errors", "--metadata", f"sha256={hashlib.sha256(self.commands.payloads[tag, name]).hexdigest()}",
                    "--endpoint-url", "https://mirror.example.org",
                ],
            ))
            self.assertEqual(self.commands.payloads[MACHINE_TAG, f"{name}.sig"].decode(), entry["signature"])
        events = self.commands.events
        marker = events.index(("upload", MACHINE_TAG, "latest.json"))
        freeze = events.index(("upload", MACHINE_TAG, publisher.FROZEN_ASSET))
        self.assertLess(freeze, next(index for index, event in enumerate(events) if event[0] == "mirror"))
        self.assertTrue(all(event[0] != "mirror" for event in events[marker:]))
        self.assertEqual(events[marker + 1:], [("promote", MACHINE_TAG), ("promote", TAG)])

    def test_recovered_installers_produce_the_same_six_verified_chunk_maps(self) -> None:
        publisher.publish(self.remote, self.output, TAG)
        expected = ota_channel.staged_chunk_maps(self.output, self.document["platforms"])
        self.assertEqual(len(expected), 6)
        retry = self.output.parent / "retry"
        self.run_cli("--read-manifest", "--download-installers", output=retry)
        latest = json.loads((retry / "latest.json").read_bytes())
        self.assertEqual(ota_channel.staged_chunk_maps(retry, latest["platforms"]), expected)
        name = self.document["platforms"]["windows-x86_64"]["url"].rsplit("/", 1)[-1]
        self.commands.payloads[TAG, name] = b"stale installer"
        with self.assertRaisesRegex(ValueError, "frozen installer digest mismatch"):
            publisher.recover(self.remote, retry.parent / "bad", TAG, read_only=True, download_installers=True)

    def test_failed_marker_upload_is_replaced_on_frozen_retry(self) -> None:
        self.commands.fail_once = ("upload", MACHINE_TAG, "latest.json")
        with self.assertRaises(subprocess.CalledProcessError):
            publisher.publish(self.remote, self.output, TAG)
        self.assertTrue(all(release["draft"] for release in self.commands.releases.values()))
        marker, = [asset for asset in self.commands.releases[MACHINE_TAG]["assets"] if asset["name"] == "latest.json"]
        self.assertEqual(marker["state"], "starter")
        original = dict(self.commands.payloads)
        manifest = self.manifest.read_bytes()
        self.manifest.write_bytes(manifest.replace(b"fixture", b"rebuild"))
        for path in (self.output / "installers").iterdir():
            path.write_bytes(path.read_bytes().replace(b"fixture", b"rebuild"))
        publisher.publish(self.remote, self.output, TAG)
        self.assertEqual(self.commands.payloads, original | {(MACHINE_TAG, "latest.json"): manifest})
        self.assertIn(("delete-asset", MACHINE_TAG, "latest.json"), self.commands.events)
        self.assertTrue(all(not release["draft"] for release in self.commands.releases.values()))

    def test_new_run_recovers_frozen_build_after_partial_mirror_write(self) -> None:
        name = self.document["platforms"]["darwin-aarch64"]["url"].rsplit("/", 1)[-1]
        self.commands.fail_once = ("mirror", name)
        manifest = self.manifest.read_bytes()
        mirror_template = "https://test-mirror/stable/{file}"
        with patch.object(release_mirror, "urlopen", side_effect=self.commands.open_public), \
                patch.dict(os.environ, {"OTA_MIRROR_TEMPLATE": mirror_template}):
            self.assertEqual(self.run_cli("--preflight"), "false")
            with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                self.run_cli(output=self.output)
            self.assertTrue(all(release["draft"] for release in self.commands.releases.values()))
            self.assertNotIn(("upload", MACHINE_TAG, "latest.json"), self.commands.events)
            original_uploads = dict(self.commands.payloads)
            cached = dict(self.commands.public_cache)
            self.assertTrue(cached)

            # A clean runner may already have rebuilt packages with different signing bytes.
            rebuilt = self.output.parent / "new-run"
            for folder in ("installers", "machine"):
                (rebuilt / folder).mkdir(parents=True)
                for path in (self.output / folder).iterdir():
                    (rebuilt / folder / path.name).write_bytes(path.read_bytes().replace(b"fixture", b"rebuild"))
            (rebuilt / "latest.json").write_bytes(manifest.replace(b"fixture", b"rebuild"))
            (rebuilt / PUBLIC_NOTES).write_text("rebuilt notes", encoding="utf-8")
            prior = len(self.commands.events)
            self.assertEqual(self.run_cli("--preflight"), "true")
            self.run_cli("--read-manifest", output=rebuilt)
            self.assertEqual((rebuilt / "latest.json").read_bytes(), manifest)
            self.assertEqual(self.commands.events[prior:], [])
            self.run_cli("--recover", output=rebuilt)
            retry_events = self.commands.events[prior:]
            self.assertEqual([event for event in retry_events if event[0] == "upload"],
                             [("upload", MACHINE_TAG, "latest.json")])
            for url, original in cached.items():
                self.assertEqual(self.commands.mirrors[url][0], original)
                self.assertEqual(self.commands.public_cache[url], original)
                self.assertNotIn(("mirror", url.rsplit("/", 1)[-1]), retry_events)
            self.assertEqual(self.commands.payloads, original_uploads | {(MACHINE_TAG, "latest.json"): manifest})
            self.assertEqual(len(self.commands.mirrors), 6)
            self.assertTrue(all(not release["draft"] for release in self.commands.releases.values()))

    def test_installer_mirror_preserves_matching_legacy_object_and_refuses_different_bytes(self) -> None:
        name = self.document["platforms"]["windows-x86_64"]["url"].rsplit("/", 1)[-1]
        url = f"s3://test-mirror/stable/{name}"
        self.commands.mirrors[url] = (b"unrecognized installer", [])
        with self.assertRaisesRegex(ValueError, "immutable mirror object"):
            publisher.publish(self.remote, self.output, TAG)
        self.assertFalse(any(event[:2] == ("mirror", name) for event in self.commands.events))
        original = (self.output / "installers" / name).read_bytes()
        self.commands.mirrors[url] = (original, [])
        publisher.recover(self.remote, self.output, TAG)
        self.assertEqual(self.commands.mirrors[url], (original, []))
        self.assertFalse(any(event[:2] == ("mirror", name) for event in self.commands.events))

    def test_legacy_readiness_marker_remains_recoverable(self) -> None:
        self.commands.fail_once = ("promote", TAG)
        with self.assertRaises(subprocess.CalledProcessError):
            publisher.publish(self.remote, self.output, TAG)
        self.commands.releases[MACHINE_TAG]["assets"] = [
            asset for asset in self.commands.releases[MACHINE_TAG]["assets"] if asset["name"] != publisher.FROZEN_ASSET
        ]
        del self.commands.payloads[MACHINE_TAG, publisher.FROZEN_ASSET]
        self.assertEqual(self.run_cli("--preflight"), "true")
        self.run_cli("--recover", output=self.output.parent / "retry")
        self.assertFalse(self.commands.releases[TAG]["draft"])

    def test_frozen_build_binds_unsigned_public_installer(self) -> None:
        self.commands.fail_once = ("upload", MACHINE_TAG, "latest.json")
        with self.assertRaises(subprocess.CalledProcessError):
            publisher.publish(self.remote, self.output, TAG)
        dmg = next(asset for asset in self.commands.releases[TAG]["assets"] if asset["name"].endswith(".dmg"))
        dmg["digest"] = "sha256:" + "1" * 64
        prior = len(self.commands.events)
        with self.assertRaisesRegex(ValueError, "assets differ from the frozen build"):
            publisher.recover(self.remote, self.output.parent / "retry", TAG)
        self.assertEqual(self.commands.events[prior:], [])

    def test_retry_after_machine_promotion_preserves_uploaded_and_mirrored_bytes(self) -> None:
        self.commands.fail_once = ("promote", TAG)
        with self.assertRaises(subprocess.CalledProcessError):
            publisher.publish(self.remote, self.output, TAG)
        self.assertFalse(self.commands.releases[MACHINE_TAG]["draft"])
        self.assertTrue(self.commands.releases[TAG]["draft"])
        prior = len(self.commands.events)
        retry = self.output.parent / "retry"
        publisher.recover(self.remote, retry, TAG)
        self.assertEqual(self.commands.events[prior:], [("promote", TAG)])
        self.assertEqual((retry / "latest.json").read_bytes(), self.manifest.read_bytes())
        self.assertFalse((retry / PUBLIC_NOTES).exists())
        publisher.recover(self.remote, retry, TAG)
        self.assertEqual(self.commands.events[prior:], [("promote", TAG)])

    def test_retry_rehydrates_changed_destination_before_promotion(self) -> None:
        self.commands.fail_once = ("promote", TAG)
        with self.assertRaises(subprocess.CalledProcessError):
            publisher.publish(self.remote, self.output, TAG)
        self.commands.fail_once = ("mirror", next(iter(self.layout.updater_urls.values())).rsplit("/", 1)[-1])
        with patch.dict(os.environ, {"OTA_MIRROR_BUCKET": "new-bucket", "OTA_MIRROR_PREFIX": "channels/stable"}):
            with self.assertRaises(subprocess.CalledProcessError):
                publisher.recover(self.remote, self.output.parent / "retry", TAG)
            self.assertTrue(self.commands.releases[TAG]["draft"])
            prior = len(self.commands.events)
            publisher.recover(self.remote, self.output.parent / "retry", TAG)
            events = self.commands.events[prior:]
            self.assertEqual(events[-1], ("promote", TAG))
            self.assertEqual(sum(event[0] == "mirror" for event in events), 6)
            self.assertEqual(sum(event[0] == "download" for event in events), 6)
            for url in set(self.layout.updater_urls.values()):
                tag, name = url.rsplit("/", 2)[-2:]
                self.assertEqual(self.commands.mirrors[f"s3://new-bucket/channels/stable/{name}"][0],
                                 self.commands.payloads[tag, name])
            publisher.recover(self.remote, self.output.parent / "retry", TAG)
            self.assertEqual(self.commands.events[prior:], events)

    def test_recovery_rejects_a_mismatched_signature_before_promotion(self) -> None:
        self.commands.fail_once = ("promote", MACHINE_TAG)
        with self.assertRaises(subprocess.CalledProcessError):
            publisher.publish(self.remote, self.output, TAG)
        name = "IELTS-EVO-1.2.3-Linux-x64.rpm.sig"
        self.commands.payloads[MACHINE_TAG, name] = b"different signature bytes"
        with self.assertRaisesRegex(ValueError, "signature differs"):
            publisher.recover(self.remote, self.output, TAG)
        self.assertTrue(all(release["draft"] for release in self.commands.releases.values()))

    def test_public_template_must_serve_the_exact_installer_objects(self) -> None:
        with patch.object(release_mirror, "urlopen", side_effect=self.commands.open_public):
            with patch.dict(os.environ, {"OTA_MIRROR_TEMPLATE": "https://test-mirror/wrong/{file}"}):
                with self.assertRaisesRegex(ValueError, "public mirror URL"):
                    publisher.publish(self.remote, self.output, TAG)
            self.assertNotIn(("upload", MACHINE_TAG, "latest.json"), self.commands.events)
            with patch.dict(os.environ, {"OTA_MIRROR_TEMPLATE": "https://test-mirror/stable/{file}"}):
                self.commands.public_requests.clear()
                publisher.publish(self.remote, self.output, TAG)
                self.assertEqual(
                    set(self.commands.public_requests),
                    {(f"https://test-mirror/stable/{url.rsplit('/', 1)[-1]}", "HEAD")
                     for url in set(self.layout.updater_urls.values())},
                )
                prior = len(self.commands.events)
                publisher.recover(self.remote, self.output.parent / "retry", TAG)
                self.assertEqual(len(self.commands.events), prior)

    def test_recovery_rejects_an_altered_marker_before_promotion(self) -> None:
        self.commands.fail_once = ("promote", MACHINE_TAG)
        with self.assertRaises(subprocess.CalledProcessError):
            publisher.publish(self.remote, self.output, TAG)
        self.commands.payloads[MACHINE_TAG, "latest.json"] += b"\n"
        with self.assertRaisesRegex(ValueError, "manifest digest does not match"):
            publisher.recover(self.remote, self.output, TAG)
        self.assertTrue(all(release["draft"] for release in self.commands.releases.values()))

    def test_wrong_release_url_is_rejected_before_creating_drafts(self) -> None:
        entry = self.document["platforms"]["darwin-aarch64"]
        entry["url"] = entry["url"].replace("ota-evo-v1.2.3", "evo-v1.2.3")
        self.write_manifest()
        with self.assertRaisesRegex(ValueError, "URL does not identify its release asset"):
            publisher.publish(self.remote, self.output, TAG)
        self.assertEqual(self.commands.releases, {})


if __name__ == "__main__":
    unittest.main()

import copy
import hashlib
import json
from pathlib import Path
import stat
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import download_ci_evidence as evidence


SOURCE = "a" * 40


def artifact(identifier=90, created="2027-01-02T09:11:39Z", name="android-study-workflow-26-phone"):
    return dict(id=identifier, name=name, created_at=created, expired=False,
                digest="sha256:" + "b" * 64, workflow_run=dict(id=123, head_sha=SOURCE))


class ArtifactSelectionTests(unittest.TestCase):
    def select(self, items):
        return evidence.select_artifacts(items, "android-study-workflow-[0-9]*", 123, SOURCE)

    def test_newer_retry_with_lower_id_wins_in_either_api_order(self):
        old = artifact(18456872552)
        retry = artifact(18456864778, "2027-01-02T09:36:19Z")
        for items in ([old, retry], [retry, old]):
            with self.subTest(items=items):
                selected, superseded = self.select(items)
                self.assertEqual([retry], selected)
                self.assertEqual([old["id"]], superseded)

    def test_selects_latest_per_name_and_excludes_aggregate_report(self):
        phone = artifact()
        tablet = artifact(91, name="android-study-workflow-37.0-tablet")
        summary = artifact(92, name="android-study-workflow-verification")
        selected, superseded = self.select([summary, tablet, phone])
        self.assertEqual([phone, tablet], selected)
        self.assertEqual([], superseded)

    def test_expired_latest_does_not_fall_back_to_old_attempt(self):
        retry = artifact(80, "2027-01-02T10:00:00Z")
        retry["expired"] = True
        with self.assertRaisesRegex(ValueError, "expired"):
            self.select([artifact(), retry])

    def test_expired_superseded_artifact_does_not_prevent_newest(self):
        old = artifact()
        old["expired"] = True
        retry = artifact(80, "2027-01-02T10:00:00Z")
        self.assertEqual([retry], self.select([old, retry])[0])

    def test_rejects_wrong_source_and_run(self):
        for key, value in (("id", 456), ("head_sha", "c" * 40)):
            item = artifact()
            item["workflow_run"][key] = value
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, "another run or source"):
                self.select([item])

    def test_rejects_duplicate_ids(self):
        item = artifact()
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.select([item, copy.deepcopy(item)])

    def test_rejects_missing_group_and_invalid_digest(self):
        with self.assertRaisesRegex(ValueError, "No artifacts"):
            self.select([])
        for digest in (None, "sha256:bad", "md5:" + "b" * 64):
            item = artifact()
            item["digest"] = digest
            with self.subTest(digest=digest), self.assertRaisesRegex(ValueError, "digest"):
                self.select([item])

    def test_creation_time_compares_actual_instants(self):
        old = artifact(100, "2027-01-02T10:00:00+01:00")
        retry = artifact(80, "2027-01-02T09:30:00Z")
        self.assertEqual([retry], self.select([old, retry])[0])

    def test_equal_timestamp_uses_id_as_deterministic_tiebreaker(self):
        self.assertEqual([artifact(100)], self.select([artifact(90), artifact(100)])[0])

    def test_rejects_timestamp_without_timezone(self):
        with self.assertRaisesRegex(ValueError, "timezone"):
            self.select([artifact(created="2027-01-02T09:30:00")])

    def test_cli_reads_every_page_and_downloads_selected_ids_only(self):
        old = artifact()
        retry = artifact(80, "2027-01-02T10:00:00Z")
        with tempfile.TemporaryDirectory() as directory:
            report = Path(directory) / "selection.json"
            argv = ["download_ci_evidence.py", "--repository", "owner/repo", "--run", "123",
                    "--source", SOURCE, "--group", "android-study-workflow-[0-9]*", directory + "/raw",
                    "--report", str(report)]
            with patch("sys.argv", argv), patch.object(evidence, "gh", side_effect=[
                    dict(id=123, head_sha=SOURCE), [dict(artifacts=[old]), dict(artifacts=[retry])]
            ]) as gh, patch.object(evidence, "download") as download:
                evidence.main()
            self.assertEqual(("--paginate", "--slurp"), gh.call_args.args[-2:])
            self.assertEqual(retry, download.call_args.args[1])
            saved = json.loads(report.read_text())
            self.assertTrue(saved["passed"])
            self.assertEqual([90], saved["groups"][0]["superseded_artifact_ids"])


class ArchiveValidationTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.archive, self.target = self.root / "artifact.zip", self.root / "evidence"

    def write(self, entries):
        with zipfile.ZipFile(self.archive, "w") as archive:
            for name, payload in entries:
                if isinstance(name, str):
                    entry = zipfile.ZipInfo(name)
                    entry.filename = name  # Preserve raw separators on Windows as well as Linux.
                    name = entry
                archive.writestr(name, payload)
        return "sha256:" + hashlib.sha256(self.archive.read_bytes()).hexdigest()

    def test_extracts_exact_verified_bytes(self):
        digest = self.write([("nested/report.json", b'{"passed":false}'), ("database-wal", b"wal")])
        evidence.extract_verified(self.archive, self.target, digest)
        self.assertEqual(b'{"passed":false}', (self.target / "nested/report.json").read_bytes())
        self.assertEqual(b"wal", (self.target / "database-wal").read_bytes())

    def test_bad_digest_fails_before_extraction(self):
        self.write([("report.json", b"altered")])
        with self.assertRaisesRegex(ValueError, "digest"):
            evidence.extract_verified(self.archive, self.target, "sha256:" + "0" * 64)
        self.assertFalse(self.target.exists())

    def test_rejects_unsafe_and_duplicate_paths_before_extraction(self):
        link = zipfile.ZipInfo("link")
        link.external_attr = (stat.S_IFLNK | 0o777) << 16
        for entries in ([('../outside', b'bad')], [('/absolute', b'bad')], [('C:drive', b'bad')],
                        [('nested\\escape', b'bad')], [(link, b'../outside')],
                        [('report', b'one'), ('./report', b'two')]):
            with self.subTest(entries=entries):
                digest = self.write(entries)
                with self.assertRaises(ValueError):
                    evidence.extract_verified(self.archive, self.target, digest)
                self.assertFalse(self.target.exists())

    def test_existing_evidence_is_never_overwritten(self):
        digest = self.write([("report", b"new")])
        self.target.mkdir()
        (self.target / "report").write_bytes(b"old")
        with self.assertRaisesRegex(ValueError, "already exists"):
            evidence.extract_verified(self.archive, self.target, digest)
        self.assertEqual(b"old", (self.target / "report").read_bytes())


if __name__ == "__main__":
    unittest.main()

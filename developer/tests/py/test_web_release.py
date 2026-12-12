import hashlib
import json
import tempfile
import zipfile
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "ci"))
import publish_web_release as web


class WebReleaseTest(unittest.TestCase):
    def test_tag_scope(self):
        for tag in ("evo-v1.2.3", "ota-evo-v1.2.3", "ielts-evo-ota-stable", "v1.2", "v1.2.3-rc"):
            with self.assertRaises(ValueError):
                web.signed_target(tag)
        self.assertEqual(web.web_version("v0.6.3.2"), "0.6.3.2")

    def setUp(self):
        self.tag = "v1.2.3"
        assets = [{"name": name, "size": 1, "id": i, "digest": str(i), "state": "uploaded"}
                  for i, name in enumerate((*web.names(self.tag), "SHA256SUMS"))]
        self.draft = dict(tagName=self.tag, databaseId=1, assets=assets, body="notes", isDraft=True)
        self.published = dict(self.draft, isDraft=False, isPrerelease=False, name="IELTS Atlas v1.2.3")
        self.latest = {"tag_name": "evo-v1.2.3"}

    def simulate(self, *, latest=None, second=None, published=None):
        responses = [json.dumps(self.draft), b"", json.dumps(second or self.draft),
                     b"", json.dumps(published or self.published)]
        with (patch.object(web, "signed_target", return_value="sha"),
              patch.object(web, "verify_files") as self.check,
              patch.object(web, "api", side_effect=latest or [self.latest] * 3),
              patch.object(web, "gh", side_effect=responses) as self.cli):
            web.publish(self.tag)

    def edits(self):
        return [call.args for call in self.cli.call_args_list if call.args[:2] == ("release", "edit")]

    def test_publish_keeps_desktop_latest(self):
        self.simulate()
        self.check.assert_called_once()
        command, = self.edits()
        self.assertEqual(command[2], self.tag)
        self.assertEqual(command[command.index("--tag") + 1], self.tag)
        for option in ("--verify-tag", "--draft=false", "--prerelease=false", "--latest=false",
                       self.published["name"]):
            self.assertIn(option, command)

    def test_invalid_latest_blocks_publication(self):
        for tag in ("v0.6.4", "evo-v1.2.3-rc", "ota-evo-v1.2.3", "ielts-evo-ota-stable"):
            with self.assertRaisesRegex(ValueError, "Latest"):
                self.simulate(latest=[{"tag_name": tag}])
            self.assertFalse(self.edits())

    def test_latest_changes(self):
        for index in (1, 2):
            latest = [self.latest] * 3
            latest[index] = {"tag_name": "evo-v1.2.4"}
            with self.assertRaisesRegex(ValueError, "Latest changed"):
                self.simulate(latest=latest)
            self.assertEqual(len(self.edits()), index - 1)

    def test_changed_draft_or_published_assets(self):
        with self.assertRaisesRegex(ValueError, "draft or tag changed"):
            self.simulate(second=dict(self.draft, body="changed"))
        self.assertFalse(self.edits())
        assets = [dict(item, id=123) for item in self.draft["assets"]]
        with self.assertRaisesRegex(ValueError, "assets changed"):
            self.simulate(published=dict(self.published, assets=assets))

    def test_refuse_existing_publication_or_incomplete_upload(self):
        for release in (self.published, dict(self.draft, assets=[]), dict(self.draft, body="")):
            with patch.object(web, "gh", return_value=json.dumps(release)), self.assertRaises(ValueError):
                web.release_state(self.tag)
        self.draft["assets"][0]["state"] = "starter"
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            self.simulate()
        self.assertFalse(self.edits())

    def test_signed_tag_and_frozen_branch(self):
        ref = {"object": {"type": "tag", "sha": "tag"}}
        signed = {"tag": self.tag, "verification": {"verified": True},
                  "object": {"type": "commit", "sha": "frozen"}}
        tip = {"object": {"type": "commit", "sha": "frozen"}}
        with patch.object(web, "api", side_effect=[ref, signed, tip]):
            self.assertEqual(web.signed_target(self.tag), "frozen")
        for replies in ([tip], [ref, dict(signed, verification={"verified": False})],
                        [ref, signed, {"object": {"sha": "moved"}}]):
            with patch.object(web, "api", side_effect=replies), self.assertRaises(ValueError):
                web.signed_target(self.tag)

    def test_zip_bound_to_git_even_with_consistent_report_and_checksums(self):
        archive, report = web.names(self.tag)
        original = b"official\n"
        tree = {"truncated": False, "tree": [{"type": "blob", "path": "index.html", "sha": web.blob(original)}]}
        with tempfile.TemporaryDirectory() as folder, patch.object(web, "api", return_value=tree):
            root = Path(folder)
            def digest(name):
                return hashlib.sha256((root / name).read_bytes()).hexdigest()
            for content in (original, b"modified"):
                with zipfile.ZipFile(root / archive, "w") as package:
                    package.writestr("index.html", content)
                data = dict(tag=self.tag, applicationVersion="1.2.3", stage="accepted-pre-publication",
                            sourceValidation=dict(status="pass"),
                            candidateValidation=dict(status="pass", candidateSha="abc"),
                            distribution=dict(status="pass", candidateSha="abc", runtimeFileCount=1,
                                              runtimeArchive=dict(name=archive, sha256=digest(archive))),
                            manifest=[dict(role="runtime", path="index.html", gitBlob=web.blob(original),
                                           sha256=hashlib.sha256(content).hexdigest())])
                (root / report).write_text(json.dumps(data), encoding="utf-8")
                (root / "SHA256SUMS").write_text("".join(
                    f"{digest(name)}  {name}\n" for name in (archive, report)), encoding="utf-8")
                if content == original:
                    web.verify_files(self.tag, root, "abc")
                else:
                    with self.assertRaisesRegex(ValueError, "signed Web tree"):
                        web.verify_files(self.tag, root, "abc")

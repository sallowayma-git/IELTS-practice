"""Offline GitHub Actions evidence and fallback tests. No publishing credentials."""
from __future__ import annotations

import hashlib
import io
import json
import os
import subprocess
import tempfile
import unittest
import zipfile
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import patch

import release_evidence as evidence
import run_static_suite as suite


REPO = "example/project"
SHA = "a" * 40
ROOT = f"repos/{REPO}/actions"
BUILD = {"rustc": "1.95.0", "ImageVersion": "20261201.1", "sidecarSource": "b" * 64,
         "devDebug": "0", "testDebug": "0"}
SUCCESS = {"status": "completed", "conclusion": "success"}


class BuildContextTest(unittest.TestCase):
    def test_runner_and_installed_tools_are_read_from_the_current_build(self):
        environment = {"RUNNER_OS": "Windows", "RUNNER_ARCH": "X64", "ImageVersion": "20261207.389.1",
                       "IELTS_REQUIRE_FROZEN_SIDECAR": "1"}
        self.enterContext(patch.object(suite, "windows_native_context", return_value={"sdk": "10"}))
        with patch.dict(os.environ, environment, clear=True), patch.object(Path, "read_text", return_value="b" * 64 + "\n"), \
                patch.object(subprocess, "check_output", side_effect=["v20\n", "10\n", "rustc 1.100\n", "cargo 1.100\n"]) as tools:
            context = suite.build_context()
        self.assertEqual(context, {**environment, "sdk": "10", "devDebug": "default", "testDebug": "default",
                                   "python": suite.platform.python_version(), "node": "v20", "npm": "10",
                                   "rustc": "rustc 1.100", "cargo": "cargo 1.100", "sidecarSource": "b" * 64})
        self.assertEqual([call.args[0] for call in tools.call_args_list],
                         [[tool, "--version"] for tool in ("node", "npm.cmd" if os.name == "nt" else "npm", "rustc", "cargo")])


def archive(body: bytes, *, extra=False) -> bytes:
    stream = io.BytesIO()
    with zipfile.ZipFile(stream, "w", zipfile.ZIP_DEFLATED) as bundle:
        bundle.writestr("static-ci-report.json", body)
        if extra:
            bundle.writestr("../other-file", b"unexpected")
    return stream.getvalue()


class JavaScriptCoverageTest(unittest.TestCase):
    @staticmethod
    def passed(name, command, **kwargs):
        return {"name": name, "status": "pass", "exitCode": 0, "detail": "passed"}

    def test_named_groups_and_new_tests_each_run_once(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        grouped = "developer/tests/js/special.test.mjs"
        new = ["developer/tests/dev-mock/new.test.js", "developer/tests/js/nested/new.test.mjs"]
        excluded = ["developer/tests/js/fixtures/example.test.js", "developer/tests/e2e/browser.test.mjs"]
        for relative in [grouped, *new, *excluded, "developer/tests/js/support.mjs"]:
            path = root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.touch()

        special = ["node", "--experimental-vm-modules", "--test", grouped]
        with patch.object(suite, "ROOT", root), \
                patch.object(suite, "registered_checks", lambda run: [run("special", special)]), \
                patch.object(suite, "execute_command", side_effect=self.passed) as run:
            checks = suite.collect_checks(run)
        expected = [special] + [["node", "--test", path] for path in new]
        self.assertEqual([call.args[1] for call in run.call_args_list], expected)
        self.assertEqual(checks[0]["name"], "special")
        coverage = checks[-1]
        self.assertEqual(coverage["name"], suite.JS_COVERAGE)
        self.assertEqual(coverage["status"], "pass")
        self.assertEqual(set(coverage["detail"]["excluded"]), set(excluded))
        self.assertTrue(all(coverage["detail"]["excluded"].values()))

    def test_duplicate_and_stale_registrations_fail_without_running_them_twice(self):
        path = "developer/tests/js/example.test.mjs"
        stale = "developer/tests/js/removed.test.mjs"

        def registrations(run):
            return [run("first", ["node", path]), run("duplicate", ["node", "--test", path]),
                    run("removed", ["node", stale])]

        with patch.object(suite, "javascript_tests", return_value=({path}, {})), \
                patch.object(suite, "registered_checks", registrations), \
                patch.object(suite, "execute_command", side_effect=self.passed) as run:
            checks = suite.collect_checks(run)
        run.assert_called_once()
        self.assertEqual([check["status"] for check in checks], ["pass", "fail", "fail", "fail"])
        self.assertEqual(checks[-1]["detail"]["duplicate"], [path])
        self.assertEqual(checks[-1]["detail"]["stale"], [stale])

    def test_shipping_node_groups_preserve_flags_and_cover_the_regressions(self):
        with patch.object(suite, "execute_command", side_effect=self.passed) as run:
            checks = suite.collect_checks(run)
        commands = {call.args[0]: call.args[1] for call in run.call_args_list if call.args[1][0] == "node"}
        self.assertEqual(commands["Idictation product bridge boundaries"],
                         ["node", "--experimental-vm-modules", "--test", "developer/tests/js/idictationBridge.test.mjs"])
        self.assertEqual(commands["Reading Library truth contract"],
                         ["node", "developer/tests/js/practiceReadingCore10.test.js"])
        paths = [arg for command in commands.values() for arg in command if arg.endswith(suite.JS_TEST_SUFFIXES)]
        self.assertCountEqual(paths, suite.javascript_tests(suite.ROOT)[0])
        for name in ("coachTurnRouting", "companionMarkdown", "libraryProgressMerge",
                     "practiceLibraryQueue", "vocabAnswerHistory"):
            self.assertIn(f"developer/tests/js/{name}.test.mjs", paths)
        self.assertEqual(checks[-1]["status"], "pass")

    def test_plain_node_cannot_treat_a_second_script_argument_as_coverage(self):
        paths = ["developer/tests/js/a.test.mjs", "developer/tests/js/b.test.mjs"]
        with patch.object(suite, "javascript_tests", return_value=(set(paths), {})), \
                patch.object(suite, "registered_checks", lambda run: [run("two scripts", ["node", *paths])]), \
                patch.object(suite, "execute_command") as run:
            checks = suite.collect_checks(run)
        run.assert_not_called()
        self.assertEqual(checks[-1]["status"], "fail")
        self.assertEqual(checks[-1]["detail"]["missing"], paths)


class EvidenceTest(unittest.TestCase):
    def setUp(self):
        directory = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.output = directory / "outputs"
        self.report = directory / "static-ci-report.json"
        self.enterContext(patch.object(evidence.suite, "REPORT", self.report))
        self.enterContext(patch.object(evidence.suite, "build_context", return_value=BUILD))
        self.enterContext(patch.dict(os.environ, {
            "GITHUB_REPOSITORY": REPO, "GITHUB_REPOSITORY_ID": "42", "GITHUB_SHA": SHA,
            "GITHUB_EVENT_NAME": "push", "GITHUB_REF": "refs/tags/evo-v0.2.0", "GITHUB_OUTPUT": str(self.output),
        }))
        self.enterContext(redirect_stdout(io.StringIO()))
        self.enterContext(patch.object(subprocess, "check_output", return_value=SHA + "\n"))
        self.run_record = {
            **SUCCESS, "id": 81, "run_attempt": 2, "path": ".github/workflows/tauri-ci.yml", "event": "push",
            "head_branch": "IELTS-EVO", "head_sha": SHA, "repository": {"full_name": REPO, "id": 42},
            "head_repository": {"full_name": REPO, "id": 42},
        }
        self.jobs = [
            {**SUCCESS, "name": name, "labels": [runner], "run_id": 81, "run_attempt": 2, "head_sha": SHA,
             "steps": [{**SUCCESS, "name": step} for step in sorted(steps)]}
            for name, (runner, steps) in evidence.GATES.items()
        ]
        self.artifact = {
            "id": 90, "name": "static-ci-report-2", "expired": False,
            "workflow_run": {"id": 81, "head_sha": SHA, "head_branch": "IELTS-EVO",
                             "repository_id": 42, "head_repository_id": 42},
        }
        self.responses = {
            f"{ROOT}/workflows/tauri-ci.yml/runs?branch=IELTS-EVO&event=push&head_sha={SHA}&per_page=1":
                {"workflow_runs": [self.run_record]},
            f"{ROOT}/runs/81/attempts/2/jobs?per_page=100": {"total_count": 6, "jobs": self.jobs},
            f"{ROOT}/runs/81/artifacts?name=static-ci-report-2": {"total_count": 1, "artifacts": [self.artifact]},
        }
        self.new_run = {}
        self.api = self.enterContext(patch.object(evidence, "api", side_effect=self.fetch))

    def fetch(self, path):
        if path == f"{ROOT}/artifacts/90/zip":
            self.run_record.update(self.new_run)
            return self.payload
        return json.dumps(self.responses[path]).encode()

    def branch_report(self):
        def passed(name, *args, **kwargs):
            return {"name": name, "status": "pass", "exitCode": 0, "detail": "passed"}

        with patch.dict(os.environ, {
            "GITHUB_REF": "refs/heads/IELTS-EVO", "GITHUB_RUN_ID": "81", "GITHUB_RUN_ATTEMPT": "2",
            "GITHUB_WORKFLOW_REF": f"{REPO}/.github/workflows/tauri-ci.yml@refs/heads/IELTS-EVO",
        }), patch.object(evidence.suite, "execute_command", side_effect=passed):
            self.assertEqual(evidence.suite.main(), 0)
        body = self.report.read_bytes()
        self.report.unlink()
        return body

    def upload(self, payload):
        self.payload = payload
        self.artifact.update(size_in_bytes=len(payload), digest="sha256:" + hashlib.sha256(payload).hexdigest())

    def fallback(self):
        evidence.main()
        self.assertFalse(self.output.exists())
        self.assertFalse(self.report.exists())

    def test_reuses_only_the_verified_report_and_keeps_original_bytes(self):
        body = self.branch_report()
        self.upload(archive(body))
        with patch.object(evidence.suite, "execute_command", side_effect=AssertionError("unexpected test run")):
            evidence.main()
        self.assertEqual(self.output.read_text().strip(), "reused=true")
        self.assertEqual(self.report.read_bytes(), body)
        self.assertEqual(self.api.call_count, 5)

    def test_missing_new_test_or_modified_group_cannot_supply_release_evidence(self):
        report = json.loads(self.branch_report())
        self.upload(archive(json.dumps(report).encode()))
        files, excluded = suite.javascript_tests(suite.ROOT)
        with patch.object(suite, "javascript_tests",
                          return_value=(files | {"developer/tests/js/added.test.mjs"}, excluded)):
            self.fallback()
        coverage = next(check for check in report["checks"] if check["name"] == suite.JS_COVERAGE)
        coverage["detail"]["groups"][0]["command"].pop()
        self.upload(archive(json.dumps(report).encode()))
        self.fallback()

    def test_manual_non_release_or_wrong_checkout_never_queries_for_reuse(self):
        for changes in ({"GITHUB_EVENT_NAME": "workflow_dispatch"}, {"GITHUB_REF": "refs/heads/IELTS-EVO"},
                        {"GITHUB_REF": "refs/tags/v1.0.0"}, {"GITHUB_SHA": "b" * 40}):
            with self.subTest(changes=changes), patch.dict(os.environ, changes):
                self.fallback()
        self.api.assert_not_called()

    def test_image_rotation_with_identical_tools_allows_verified_rehearsal(self):
        report = json.loads(self.branch_report())
        report["ci"]["build"]["ImageVersion"] = "20261213.394.1"
        self.upload(archive(json.dumps(report).encode()))
        with patch.dict(os.environ, GITHUB_EVENT_NAME="workflow_dispatch", VERIFY_REUSE="true"):
            self.fallback()  # A manual dispatch on a tag cannot opt in.
            os.environ["GITHUB_REF"] = "refs/heads/IELTS-EVO"
            evidence.main()
        self.assertEqual(self.output.read_text().strip(), "reused=true")

    def test_native_change_reruns_every_cargo_command_and_propagates_failures(self):
        report = json.loads(self.branch_report())
        report["ci"]["build"]["rustc"] = "different"
        self.upload(archive(json.dumps(report).encode()))
        evidence.main()
        key, digest = self.output.read_text().strip().split("=")
        self.assertEqual(key, "recheck")
        original = self.report.read_bytes()
        self.report.write_bytes(original + b" ")
        with self.assertRaises(ValueError):
            suite.main(digest)
        self.report.write_bytes(original)
        executed = []

        def run(name, command, **kwargs):
            executed.append(name)
            return {"name": name, "status": "fail" if command[0] == "cargo" else "pass"}

        with patch.object(suite, "execute_command", side_effect=run):
            self.assertEqual(suite.main(digest), 1)
        result = json.loads(self.report.read_bytes())
        self.assertEqual([c["name"] for c in result["checks"]], [c["name"] for c in report["checks"]])
        self.assertTrue(result["partialReuse"]["reused"])
        self.assertIn("Vue production build", executed)
        suite.collect_checks(lambda name, command, **kw: self.assertIn(name, executed) if command[0] == "cargo" else None)

    def test_sidecar_change_or_missing_native_fields_forces_full_gate(self):
        report = json.loads(self.branch_report())
        for build in ({**BUILD, "sidecarSource": "changed"}, {"ImageVersion": "1"},
                      {**BUILD, "devDebug": "default"}, {**BUILD, "testDebug": "2"}):
            report["ci"]["build"] = build
            self.upload(archive(json.dumps(report).encode()))
            self.fallback()

    def test_no_run_or_unreadable_actions_service_falls_back(self):
        for result in (b'{"workflow_runs": []}', b"invalid", subprocess.TimeoutExpired("gh", 20), PermissionError()):
            self.api.side_effect = [result]
            self.fallback()

    def test_wrong_run_job_or_artifact_never_skips_checks(self):
        self.upload(archive(self.branch_report()))
        for target, changes in (
            (self.run_record, {"head_sha": "b" * 40}), (self.run_record, {"event": "pull_request"}),
            (self.run_record, {"path": ".github/workflows/other.yml"}), (self.run_record, {"head_branch": "main"}),
            (self.run_record["head_repository"], {"id": 43}), (self.run_record, {"conclusion": "failure"}),
            (self.run_record, {"status": "in_progress"}), (self.jobs[0], {"labels": ["windows-latest"]}),
            (self.jobs[0], {"run_attempt": 1}), (self.jobs[0], {"steps": self.jobs[0]["steps"][:-1]}),
            (self.jobs[-1], {"name": "other"}), (self.jobs[-1], {"conclusion": "skipped"}),
            (self.jobs[2]["steps"][0], {"conclusion": "failure"}), (self.artifact, {"expired": True}),
            (self.artifact, {"name": "static-ci-report-1"}), (self.artifact["workflow_run"], {"head_repository_id": 43}),
            (self.artifact, {"digest": "sha256:" + "0" * 64}), (self.artifact, {"size_in_bytes": evidence.MAX_BYTES + 1}),
            (self.responses[f"{ROOT}/runs/81/attempts/2/jobs?per_page=100"], {"total_count": 2, "jobs": self.jobs[-2:]}),
        ):
            with self.subTest(changes=changes), patch.dict(target, changes):
                self.fallback()

    def test_new_push_or_attempt_during_download_forces_a_full_gate(self):
        self.upload(archive(self.branch_report()))
        for changes in ({"run_attempt": 3}, {"id": 82}, {"status": "in_progress"}):
            with self.subTest(changes=changes), patch.dict(self.run_record, {}):
                self.new_run = changes
                self.fallback()

    def test_bad_archive_incomplete_or_wrong_environment_report_falls_back(self):
        body = self.branch_report()
        for payload in (b"invalid", archive(body, extra=True), archive(b"x" * (evidence.MAX_BYTES + 1)), archive(b"{}")):
            self.upload(payload)
            self.fallback()
        report = json.loads(body)
        for target, changes in (
            (report, {"status": "fail"}), (report, {"schemaVersion": 1}), (report, {"scope": "different"}),
            (report["ci"], {"attempt": 1}), (report["ci"], {"sha": "b" * 40}), (report["ci"], {"build": {}}),
            (report["summary"], {"failed": 1}), (report["checks"][-1], {"status": "fail"}),
            (report["checks"][-1], {"exitCode": 1}), (report["checks"][1], {"name": report["checks"][0]["name"]}),
        ):
            with self.subTest(changes=changes), patch.dict(target, changes):
                self.upload(archive(json.dumps(report).encode()))
                self.fallback()
        report["checks"].pop()
        report["summary"]["total"] -= 1
        report["summary"]["passed"] -= 1
        self.upload(archive(json.dumps(report).encode()))
        self.fallback()


if __name__ == "__main__":
    unittest.main()

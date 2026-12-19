#!/usr/bin/env python3
"""Behavior tests for Phase 10 release config and bundle verification."""
from __future__ import annotations

import base64
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import check_mock_contracts
import ota_channel
import prepare_tauri_release
import release_evidence
import stage_release_assets
import verify_code_signature
import verify_tauri_bundle
import verify_updater_manifest


def load_tests(loader, tests, pattern):
    import packaged_sidecar_test
    import publish_release_assets_test
    import release_evidence_test
    import sidecar_signing_test
    import sidecar_memory_test
    import reading_resource_test

    tests.addTests(loader.loadTestsFromModule(packaged_sidecar_test))
    tests.addTests(loader.loadTestsFromModule(publish_release_assets_test))
    tests.addTests(loader.loadTestsFromModule(release_evidence_test))
    tests.addTests(loader.loadTestsFromModule(sidecar_signing_test))
    tests.addTests(loader.loadTestsFromModule(sidecar_memory_test))
    tests.addTests(loader.loadTestsFromModule(reading_resource_test))
    return tests


def workflow_block(document: str, key: str, indent: int = 0) -> str:
    lines = document.splitlines()
    heading = f"{' ' * indent}{key}:"
    start = next(
        (index for index, line in enumerate(lines) if line == heading),
        None,
    )
    if start is None:
        raise AssertionError(f"missing workflow key: {key}")

    end = len(lines)
    for index in range(start + 1, len(lines)):
        line = lines[index]
        if line.strip() and len(line) - len(line.lstrip()) <= indent:
            end = index
            break
    return "\n".join(lines[start:end])


class MockEnvelopeTests(unittest.TestCase):
    def test_only_literal_envelope_codes_are_extracted(self):
        source = """
            ErrorEnvelope { code: "reading.legacy".into(), message }
            ErrorEnvelope::new("writing.error", message, false)
            ErrorEnvelope::invalid_input("listening.invalid", message)
            ErrorEnvelope::classified(
                "reading.conflict", message, kind)
            error.into_envelope("writing.topic_changed")
            ErrorEnvelope::new(code, "writing.message", false)
            Other::new("reading.unrelated")
            result.into_envelope_extra("listening.unrelated")
        """
        self.assertEqual(check_mock_contracts.RUST_ENVELOPE_CODE.findall(source), [
            "reading.legacy", "writing.error", "listening.invalid",
            "reading.conflict", "writing.topic_changed",
        ])

    def test_only_envelope_comparisons_accept_native_error_codes(self):
        context = {"error_codes": check_mock_contracts.command_error_codes(),
                   "skills": {"reading.tfng"}, "criteria": set()}
        source = """
            error.envelope?.code === 'writing.error'
            error.envelope?.code === 'writing.topic_changed'
            error.envelope.code === 'listening.error'
            error.envelope.code === 'writing.invented_error'
            error.envelope.code === 'reading.tfng'
            const skill = 'writing.error'
            const other = 'writing.topic_changed'
        """
        failures = []
        with patch.object(check_mock_contracts, "read", return_value=source):
            check_mock_contracts.check_file(Path("integrationContracts.test.mjs"), context, failures)
        self.assertEqual(len(failures), 4)
        self.assertIn("error code 'writing.invented_error'", failures[0])
        self.assertIn("error code 'reading.tfng'", failures[1])
        self.assertIn("skill key 'writing.error'", failures[2])
        self.assertIn("skill key 'writing.topic_changed'", failures[3])


class WorkflowTriggerTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        root = Path(__file__).resolve().parents[3]
        workflows = cls.workflows = root / ".github/workflows"
        cls.branch_ci = (workflows / "tauri-ci.yml").read_text(encoding="utf-8")
        cls.release = (workflows / "release.yml").read_text(encoding="utf-8")

    def test_branch_ci_runs_gates_without_packaging_the_desktop_app(self) -> None:
        trigger = workflow_block(self.branch_ci, "on")
        self.assertIn("push:", trigger)
        self.assertIn("branches:", trigger)
        self.assertNotIn("tags:", trigger)

        for forbidden in (
            "cargo tauri build",
            "tauri-apps/tauri-action",
            "packaged-e2e:",
            "tauri-build:",
        ):
            self.assertNotIn(forbidden, self.branch_ci)

    def test_release_supports_manual_gates_and_owns_desktop_packaging(self) -> None:
        trigger = workflow_block(self.release, "on")
        self.assertIn("push:", trigger)
        self.assertIn("tags:", trigger)
        self.assertIn("- 'evo-v*'", trigger)
        self.assertNotIn("branches:", trigger)
        self.assertNotIn("pull_request:", trigger)
        self.assertIn("workflow_dispatch:", trigger)
        self.assertIn("tauri build --ci --no-bundle", self.release)
        self.assertIn("tauri build --ci ${{ matrix.args }} --config", self.release)

    def test_product_isolation_and_manual_acceptance(self) -> None:
        self.assertNotIn("- 'v*'", workflow_block(self.release, "on"))
        self.assertEqual(self.release.count('--app-version "$APP_VERSION"'), 2)
        self.assertIn("needs.release-preflight.outputs.version", self.release)
        content = (self.workflows / "ota-content.yml").read_text(encoding="utf-8")
        self.assertIn("if: github.ref == 'refs/heads/IELTS-EVO'", content)
        self.assertIn("refs/tags/evo-v$released_version", content)
        acceptance = (self.workflows / "release-acceptance.yml").read_text(encoding="utf-8")
        self.assertNotIn("push:", workflow_block(acceptance, "on"))
        with self.assertRaises(ValueError):
            stage_release_assets.release_layout("example/app", "v0.1.0")

    def test_manual_runs_cannot_sign_attach_or_publish_a_release(self) -> None:
        self.assertEqual(workflow_block(self.release, "permissions"), "permissions:\n  contents: read\n")
        tag_push_only = "if: github.event_name == 'push' && startsWith(github.ref, 'refs/tags/evo-v')"
        for name in ("release-preflight", "tauri-release", "publish-release"):
            with self.subTest(job=name):
                job = workflow_block(self.release, name, indent=2)
                # A dispatch on a tag must also stop before certificate import,
                # signing, or creating draft assets. Guard the complete job.
                self.assertIn(tag_push_only.removeprefix("if: "), job)
                if name != "tauri-release":
                    self.assertIn("\n    permissions:\n      contents: write\n", job)
                else:
                    self.assertNotIn("contents: write", job)
                self.assertNotIn("always()", job)
                self.assertNotIn("continue-on-error", job)
        for name in ("shipping-gate", "rust-test", "visual-regression"):
            job = workflow_block(self.release, name, indent=2)
            self.assertNotIn("\n    if:", job)
            self.assertNotIn("contents: write", job)
            self.assertNotIn("secrets.", job)

    def test_durable_machine_manifest_reuses_existing_installer_assets(self) -> None:
        preflight = workflow_block(self.release, "release-preflight", indent=2)
        packaging = workflow_block(self.release, "tauri-release", indent=2)
        publish = workflow_block(self.release, "publish-release", indent=2)
        self.assertIn("publish_release_assets.py --preflight", preflight)
        self.assertIn("staged == 'false'", packaging)
        self.assertIn("staged == 'true' && needs.tauri-release.result == 'skipped'", publish)
        self.assertLess(publish.index("publish_release_assets.py --preflight"), publish.index("actions/download-artifact@v4"))
        self.assertIn("steps.release.outputs.staged == 'false'", publish)
        self.assertIn("steps.release.outputs.staged == 'true'", publish)
        self.assertIn("publish_release_assets.py --out dist/release --read-manifest --download-installers", publish)
        self.assertIn("--installer-dir dist/release", publish)
        self.assertIn("publish_release_assets.py --out dist/release --recover", publish)
        self.assertNotIn("--json body", publish)
        self.assertIn("group: release-${{ github.ref }}", self.release)

    def test_channel_is_ready_before_desktop_release_becomes_latest(self) -> None:
        publish = workflow_block(self.release, "publish-release", indent=2)
        content = (self.workflows / "ota-content.yml").read_text(encoding="utf-8")
        for workflow in (publish, content):
            self.assertIn("group: ota-channel", workflow)
            self.assertIn("queue: max", workflow)
            self.assertIn("contents: write", workflow)
            self.assertNotIn("gh release edit", workflow)
        stages = (
            "stage_release_assets.py --manifest", "ota_channel.py manifest", "tauri signer sign",
            "Publish the staged downloads and machine assets", "ota_channel_release.sh publish",
        )
        positions = [publish.index(stage) for stage in stages]
        self.assertEqual(positions, sorted(positions))
        self.assertLess(publish.index("ota_channel_publish.py check-app"), publish.index("ota_channel.py manifest"))
        self.assertIn('--repository "$GITHUB_REPOSITORY"', publish.split("ota_channel.py manifest", 1)[1])
        for workflow in (publish, content):
            self.assertIn("ota_channel_publish.py prepare", workflow)
            self.assertIn('--publication-id "$GITHUB_RUN_ID"', workflow)

    def test_parallel_release_gates_join_before_preflight(self) -> None:
        for name in ("shipping-gate", "rust-test", "visual-regression"):
            job = workflow_block(self.release, name, indent=2)
            self.assertNotIn("needs:", job)
            self.assertNotIn("continue-on-error", job)
        rust = workflow_block(self.release, "rust-test", indent=2)
        self.assertIn("run: cargo test --workspace --locked", rust)
        self.assertNotIn("if:", rust.split("- name: Rust workspace tests")[1])
        preflight = workflow_block(self.release, "release-preflight", indent=2)
        self.assertIn("needs: [shipping-gate, rust-test, visual-regression]", preflight)
        self.assertNotIn("!cancelled()", preflight)
        self.assertIn("needs: release-preflight", workflow_block(self.release, "tauri-release", indent=2))

    def test_reusable_evidence_covers_all_named_steps_in_the_branch_workflow(self) -> None:
        gates = {}
        for key in ("static-gate", "rust-test", "visual-regression", "sidecar-portability", "ci-result"):
            job = workflow_block(self.branch_ci, key, indent=2)
            title = job.split("    name: ", 1)[1].splitlines()[0]
            steps = {line.strip()[8:] for line in job.splitlines() if line.strip().startswith("- name: ")}
            if key == "sidecar-portability":
                for entry in job.split("- runner: ")[1:]:
                    target = entry.split("target: ", 1)[1].splitlines()[0]
                    gates[title.replace("${{ matrix.target }}", target)] = (entry.splitlines()[0], steps)
            else:
                gates[title] = (job.split("    runs-on: ", 1)[1].splitlines()[0], steps)
        self.assertEqual(gates, release_evidence.GATES)

    def test_rust_test_profiles_and_dependency_cache_boundaries(self) -> None:
        profiles = ("CARGO_PROFILE_DEV_DEBUG: '0'", "CARGO_PROFILE_TEST_DEBUG: '0'")
        for workflow, name, key in (
            (self.branch_ci, "static-gate", "evo-static-msvc"),
            (self.branch_ci, "rust-test", "evo-workspace-msvc"),
            (self.release, "rust-test", "evo-workspace-msvc"),
        ):
            job = workflow_block(workflow, name, indent=2)
            cache = next(step for step in job.split("\n      - ") if "Swatinem/rust-cache@v2" in step)
            self.assertIn(f"shared-key: {key}", cache)
            self.assertIn("cache-bin: false", cache)
            self.assertNotIn("cache-workspace-crates: true", cache)
            for setting in profiles:
                self.assertIn(setting, job.split("    steps:")[0])
        shipping = workflow_block(self.release, "shipping-gate", indent=2)
        for script in ("release_evidence.py", "run_static_suite.py"):
            step = next(step for step in shipping.split("\n      - ") if script in step)
            for setting in profiles:
                self.assertIn(setting, step)
        for workflow in (self.branch_ci, self.release):
            self.assertNotIn("CARGO_PROFILE_", workflow.split("\njobs:")[0])
            self.assertNotIn("DEBUG_ASSERTIONS", workflow)
            self.assertNotIn("OVERFLOW_CHECKS", workflow)
        self.assertNotIn("CARGO_PROFILE_", shipping.split("Install Tauri WebDriver tooling")[1])
        self.assertNotIn("CARGO_PROFILE_", workflow_block(self.release, "tauri-release", indent=2))

    def test_release_saves_rust_cache_for_failed_tags_only(self) -> None:
        for name in ("shipping-gate", "rust-test", "tauri-release"):
            job = workflow_block(self.release, name, indent=2)
            cache = next(step for step in job.split("\n      - ") if "Swatinem/rust-cache@v2" in step)
            self.assertIn("cache-on-failure: true", cache)
            condition = "job.status == 'failure'"
            if name != "tauri-release":
                condition = "github.ref_type != 'tag' || " + condition
            self.assertIn("save-if: ${{ " + condition + " }}", cache)

    def test_shipping_always_runs_native_after_static_evidence(self) -> None:
        job = workflow_block(self.release, "shipping-gate", indent=2)
        markers = (
            "run: python developer/tests/ci/release_evidence.py",
            "run: cargo fetch --locked --target x86_64-pc-windows-msvc",
            "run: python developer/tests/ci/run_static_suite.py",
            "run: tauri build --ci --no-bundle",
            "./developer/tests/ci/run_native_practice_acceptance.ps1",
        )
        positions = [job.index(marker) for marker in markers]
        self.assertEqual(positions, sorted(positions))
        self.assertIn("actions: read", job)
        self.assertNotIn("actions: write", job)
        self.assertIn("path: developer/tests/e2e/reports/static-ci-report.json", self.branch_ci)
        self.assertIn("name: static-ci-report-${{ github.run_attempt }}", self.branch_ci)
        self.assertIn("developer/tests/e2e/reports/static-ci-report.json", job)
        for index, marker in enumerate(markers):
            step = next(step for step in job.split("\n      - ") if marker in step)
            if index == 0:
                self.assertIn("id: static-evidence", step)
                self.assertIn("github.event_name == 'push' && startsWith(github.ref, 'refs/tags/evo-v')", step)
                self.assertIn("github.ref == 'refs/heads/IELTS-EVO' && inputs.verify_reuse", step)
            elif index <= 2:
                self.assertIn("if: steps.static-evidence.outputs.reused != 'true'", step)
            else:
                self.assertNotIn("\n        if:", step)
            self.assertNotIn("continue-on-error", step)
        self.assertIn("developer/tests/e2e/reports/native-diagnostics/**", job)

        self.assertIn("STATIC_RECHECK: ${{ steps.static-evidence.outputs.recheck }}", job)
        self.assertNotIn("run_visual_regressions.py", job)

    def test_isolated_visual_gate_runs_complete_branch_matrix(self):
        visual = workflow_block(self.release, "visual-regression", indent=2)
        self.assertIn("runs-on: windows-2022", visual)
        self.assertIn("name: release-visual-evidence", visual)
        self.assertIn("if-no-files-found: error", visual)
        self.assertIn("path: developer/tests/e2e/reports/visual-ci-evidence", visual)
        self.assertEqual(visual.count("if:"), 1)
        self.assertIn("if: always()", visual)
        markers = ["npm --prefix apps/writing-vue ci", "npm --prefix apps/writing-vue run build",
                   "playwright install chromium", "visual_test_support_test.py", "visual_evidence_test.py",
                   "python developer/tests/e2e/run_visual_regressions.py", "actions/upload-artifact@v4"]
        positions = [visual.index(marker) for marker in markers]
        self.assertEqual(positions, sorted(positions))

    def test_release_prepares_sidecar_in_every_consuming_job(self) -> None:
        consumers = (
            ("shipping-gate", "x86_64-pc-windows-msvc", "run: python developer/tests/ci/run_static_suite.py"),
            ("rust-test", "x86_64-pc-windows-msvc", "run: cargo test --workspace --locked"),
            ("tauri-release", "${{ matrix.target }}", "run: tauri build --ci ${{ matrix.args }} --config"),
        )
        for job_name, target, consumer in consumers:
            with self.subTest(job=job_name):
                self.assert_sidecar_preparation(job_name, target, consumer)

    def assert_sidecar_preparation(self, job_name: str, target: str, consumer: str) -> None:
        job = workflow_block(self.release, job_name, indent=2)
        install = (
            "run: python -m pip install --disable-pip-version-check "
            "-r agent-runtime-python/requirements-build.lock "
            "-r agent-runtime-python/requirements.lock"
        )
        markers = (
            "uses: actions/setup-python@v5",
            install,
            f"run: python developer/tests/ci/build_agent_runtime_sidecar.py --target {target}",
            consumer,
        )
        positions = []
        for marker in markers:
            self.assertEqual(job.count(marker), 1, marker)
            positions.append(job.index(marker))
        self.assertEqual(positions, sorted(positions))
        python_step = next(step for step in job.split("\n      - ") if markers[0] in step)
        self.assertIn("python-version: '3.12'", python_step)
        for step in job.split("\n      - "):
            if any(marker in step for marker in markers[:3]):
                self.assertNotIn("\n        if:", step)
                self.assertNotIn("continue-on-error:", step)

    def test_release_matrix_matches_native_sidecar_targets(self) -> None:
        job = workflow_block(self.release, "tauri-release", indent=2)
        matrix = workflow_block(job, "include", indent=8)
        entries = [
            dict(line.strip().split(": ", 1) for line in entry.splitlines())
            for entry in matrix.split("          - ")[1:]
        ]
        self.assertEqual(len(entries), 3)
        self.assertEqual(
            {
                entry["platformKey"]: (entry["platform"], entry.get("target"), entry.get("pythonArchitecture"))
                for entry in entries
            },
            {
                "windows": ("windows-2022", "x86_64-pc-windows-msvc", "x64"),
                "macos": ("macos-latest", "aarch64-apple-darwin", "arm64"),
                "linux": ("ubuntu-22.04", "x86_64-unknown-linux-gnu", "x64"),
            },
        )
        self.assertIn("targets: ${{ matrix.target }}", job)
        self.assertIn("architecture: ${{ matrix.pythonArchitecture }}", job)
        macos = next(entry for entry in entries if entry["platformKey"] == "macos")
        self.assertEqual(macos["args"].strip("'\""), "--target aarch64-apple-darwin")
        self.assertNotIn("--sign", job)
        self.assertIn("--community --require-signing-key", job)
        self.assertNotIn("secrets.APPLE_", job)
        self.assertNotIn("secrets.WINDOWS_", job)
        self.assertIn("git merge-base --is-ancestor HEAD FETCH_HEAD", self.release)
        for workflow in (self.release, (self.workflows / "release-acceptance.yml").read_text()):
            self.assertLess(workflow.index("cargo fetch --locked"), workflow.index("run_static_suite.py"))
            self.assertLess(workflow.index("package_macos_dmg.sh"), workflow.index("verify_tauri_bundle.py"))
            self.assertLess(workflow.index("finalize_appimage.sh"), workflow.index("verify_packaged_sidecar.py"))
            self.assertIn("--require-updater --require-signatures", workflow)

    def test_signed_sidecar_identity_is_final_before_compile_and_checked_after_bundle(self) -> None:
        job = workflow_block(self.release, "tauri-release", indent=2)
        build = "run: python developer/tests/ci/build_agent_runtime_sidecar.py --target ${{ matrix.target }}"
        bundle = "run: tauri build --ci ${{ matrix.args }} --config"
        verify = "run: python developer/tests/ci/verify_packaged_sidecar.py --platform ${{ matrix.platformKey }}"
        self.assertLess(job.index(build), job.index(bundle))
        pinned_cli = "npm install --global @tauri-apps/cli@${{ env.TAURI_CLI_VERSION }}"
        self.assertLess(job.index(pinned_cli), job.index(bundle))
        self.assertLess(job.index(bundle), job.index(verify))
        self.assertLess(job.index("verify_tauri_bundle.py"), job.index("Upload verified Tauri packages and evidence"))
        self.assertLess(job.index("package_macos_dmg.sh"), job.index(verify))
        step = next(step for step in job.split("\n      - ") if verify in step)
        self.assertNotIn("if:", step)
        self.assertNotIn("continue-on-error", step)
        self.assertNotIn("continue-on-error", job)
        publish = workflow_block(self.release, "publish-release", indent=2)
        self.assertIn("needs: [release-preflight, tauri-release]", publish)
        self.assertIn("needs.tauri-release.result == 'success'", publish)
        self.assertNotIn("if: always()", publish)

    def test_sidecar_workflows_require_frozen_sidecar_and_upload_fresh_smoke_report(self) -> None:
        acceptance = (self.workflows / "release-acceptance.yml").read_text(encoding="utf-8")
        fresh = "path: target/agent-runtime-sidecar/smoke-report.json\n          if-no-files-found: error"
        build = "run: python developer/tests/ci/build_agent_runtime_sidecar.py"
        for name, document in (("release", self.release), ("acceptance", acceptance), ("ci", self.branch_ci)):
            with self.subTest(workflow=name):
                self.assertIn("IELTS_REQUIRE_FROZEN_SIDECAR: '1'", workflow_block(document, "env"))
                self.assertNotIn("benchmarks/reports/m3_sidecar_release.json", document)
        for name, document in (("release", self.release), ("acceptance", acceptance)):
            with self.subTest(workflow=name):
                self.assertEqual(document.count(fresh), document.count(build))

    def test_pull_requests_freeze_and_smoke_macos_and_linux_sidecars(self) -> None:
        job = workflow_block(self.branch_ci, "sidecar-portability", indent=2)
        self.assertIn(
            "runner: macos-15\n            target: aarch64-apple-darwin\n            pythonArchitecture: arm64", job
        )
        self.assertIn("runner: ubuntu-22.04", job)
        self.assertIn(
            "run: python developer/tests/ci/build_agent_runtime_sidecar.py --target ${{ matrix.target }}\n", job
        )
        self.assertNotIn("--sign", job)
        self.assertIn("path: target/agent-runtime-sidecar/smoke-report.json", job)
        result = workflow_block(self.branch_ci, "ci-result", indent=2)
        self.assertIn("sidecar-portability]", result)
        self.assertIn('"$SIDECAR_RESULT"; do', result)


class ReleaseConfigTests(unittest.TestCase):
    def test_overlay_enables_signed_updater_artifacts(self) -> None:
        overlay = prepare_tauri_release.build_overlay(
            prepare_tauri_release.DEFAULT_ENDPOINT,
            "A" * 64,
        )
        self.assertIs(overlay["bundle"]["createUpdaterArtifacts"], True)
        updater = overlay["plugins"]["updater"]
        self.assertEqual(updater["endpoints"], [prepare_tauri_release.DEFAULT_ENDPOINT])
        self.assertTrue(prepare_tauri_release.DEFAULT_ENDPOINT.endswith("/releases/download/ielts-evo-ota-stable/latest.json"))
        self.assertEqual(updater["pubkey"], "A" * 64)

    def test_release_inputs_fail_closed(self) -> None:
        for endpoint in ("http://example.test/latest.json", "https://example.test/latest.txt"):
            with self.assertRaises(ValueError):
                prepare_tauri_release.build_overlay(endpoint, "A" * 64)
        for pubkey in ("", "short", "PRIVATE KEY " + "A" * 64, "A" * 32 + "\nB"):
            with self.assertRaises(ValueError):
                prepare_tauri_release.build_overlay(
                    prepare_tauri_release.DEFAULT_ENDPOINT,
                    pubkey,
                )

    def test_shipping_versions_must_match_tag(self) -> None:
        root = Path(__file__).resolve().parents[3]
        version = prepare_tauri_release.shipping_versions(root)["tauri"]
        self.assertEqual(prepare_tauri_release.validate_release_version(root, f"evo-v{version}"), version)
        for bad_tag in (version, f"v{version}", f"ota-evo-v{version}", f"evo-v{version}-mismatch", f"evo-v{version}+metadata"):
            with self.assertRaises(ValueError):
                prepare_tauri_release.validate_release_version(root, bad_tag)
        versions = prepare_tauri_release.shipping_versions(root)
        for key in ("cargo.lock", "vue.lock", "vue.lock.root"):
            with patch.object(prepare_tauri_release, "shipping_versions", return_value=versions | {key: "stale"}):
                with self.assertRaisesRegex(ValueError, "must match tag"):
                    prepare_tauri_release.validate_release_version(root, f"evo-v{version}")

    def test_community_build_preserves_frozen_sidecar_and_ota_requirements(self) -> None:
        overlay = prepare_tauri_release.platform_bundle_overlay
        self.assertEqual(overlay("windows", {}, community=True), {"windows": {"allowDowngrades": False}})
        mac = overlay("macos", {}, community=True)
        self.assertEqual(mac["externalBin"], [])
        self.assertEqual(mac["macOS"]["signingIdentity"], "-")
        self.assertIn("MacOS/ielts-agent-runtime", mac["macOS"]["files"])
        root = Path(__file__).resolve().parents[3]
        assets = root / "assets/release/macos"
        guide = (assets / "mac-first-launch-guide.txt").read_text(encoding="utf-8")
        script = (root / "developer/tests/ci/package_macos_dmg.sh").read_text(encoding="utf-8")
        helper = (assets / "mac-first-launch.command").read_bytes()
        self.assertNotIn(b"\r", helper)
        for text in ("codesign --verify --deep --strict", "ditto --qtn", "com.sallowayma.ieltsevo",
                     "runningApplications", "x-apple.systempreferences:", "--verify-copy"):
            self.assertIn(text.encode(), helper)
        self.assertIn("2-首次打开.command", guide)
        for text in ("应用程序", "IELTS EVO", "隐私与安全性", "仍要打开", "未经 Apple 公证", "停止安装"):
            self.assertIn(text, guide)
        for text in ("codesign --verify --deep --strict", "com.sallowayma.ieltsevo",
                     "mac-first-launch-guide.txt", "首次打开必读.txt", "CFBundleIdentifier", "--verify-sidecar"):
            self.assertIn(text, script)
        for text in ("2-首次打开.command", "install -m 755", "bash -n", "--verify-copy"):
            self.assertIn(text, script)
        for text in ("xattr", "--force", "--noqtn", "spctl --", "sudo "):
            self.assertNotIn(text, script)
            self.assertNotIn(text.encode(), helper)

    def test_platform_code_signing_inputs_fail_closed(self) -> None:
        with self.assertRaises(ValueError):
            prepare_tauri_release.platform_bundle_overlay("windows", {})
        with self.assertRaises(ValueError):
            prepare_tauri_release.platform_bundle_overlay("macos", {})
        windows = prepare_tauri_release.platform_bundle_overlay(
            "windows",
            {
                "WINDOWS_CERTIFICATE": "pfx",
                "WINDOWS_CERTIFICATE_PASSWORD": "password",
                "WINDOWS_CERTIFICATE_THUMBPRINT": "A" * 40,
                "WINDOWS_TIMESTAMP_URL": "https://timestamp.example.test",
            },
        )
        self.assertFalse(windows["windows"]["allowDowngrades"])
        self.assertEqual(windows["windows"]["digestAlgorithm"], "sha256")
        macos = prepare_tauri_release.platform_bundle_overlay(
            "macos",
            {
                "APPLE_CERTIFICATE": "p12",
                "APPLE_CERTIFICATE_PASSWORD": "password",
                "APPLE_SIGNING_IDENTITY": "Developer ID Application: Example",
                "APPLE_ID": "release@example.test",
                "APPLE_PASSWORD": "password",
                "APPLE_TEAM_ID": "TEAMID",
            },
        )
        self.assertTrue(macos["macOS"]["hardenedRuntime"])
        self.assertEqual(macos["externalBin"], [])
        self.assertEqual(
            macos["macOS"]["files"],
            {"MacOS/ielts-agent-runtime": "binaries/ielts-agent-runtime-aarch64-apple-darwin"},
        )


class BundleVerificationTests(unittest.TestCase):
    def test_linux_staging_placeholder_does_not_fail_bundle(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            installer = root / "IELTS EVO_0.1.0_amd64.AppImage"
            placeholder = root / "rpm" / "IELTS EVO-0.1.0-1.x86_64" / "empty"
            placeholder.parent.mkdir(parents=True)
            installer.write_bytes(b"artifact")
            placeholder.write_bytes(b"")
            result = verify_tauri_bundle.verify_artifacts(
                [installer, placeholder],
                "linux",
                require_updater=False,
                require_signatures=False,
            )
            self.assertEqual(result["status"], "passed")

    def test_zero_byte_installable_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            installer = Path(directory) / "IELTS EVO_0.1.0_amd64.AppImage"
            installer.write_bytes(b"")
            result = verify_tauri_bundle.verify_artifacts(
                [installer],
                "linux",
                require_updater=False,
                require_signatures=False,
            )
            self.assertEqual(result["status"], "failed")
            self.assertIn("zero-byte publishable artifacts", result["errors"][0])

    def test_windows_signed_updater_bundle_passes(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            installer = root / "IELTS EVO_0.1.0_x64-setup.exe"
            msi = root / "IELTS EVO_0.1.0_x64.msi"
            files = [installer, msi, Path(f"{installer}.sig"), Path(f"{msi}.sig")]
            for path in files:
                path.write_bytes(b"artifact")
            result = verify_tauri_bundle.verify_artifacts(
                files,
                "windows",
                require_updater=True,
                require_signatures=True,
            )
            self.assertEqual(result["status"], "passed")
            self.assertEqual(set(result["updaterArchives"]), {str(installer), str(msi)})

    def test_linux_v2_updaters_use_native_packages(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            packages = [
                root / f"IELTS-EVO_0.1.0_amd64{suffix}"
                for suffix in (".AppImage", ".deb", ".rpm")
            ]
            files = packages + [Path(f"{package}.sig") for package in packages]
            for path in files:
                path.write_bytes(b"artifact")
            result = verify_tauri_bundle.verify_artifacts(files, "linux", True, True)
            self.assertEqual(result["status"], "passed")
            self.assertEqual(set(result["updaterArchives"]), {str(package) for package in packages})

    def test_macos_still_requires_the_signed_app_archive(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            dmg = root / "IELTS EVO_0.1.0_aarch64.dmg"
            archive = root / "IELTS EVO.app.tar.gz"
            signature = Path(f"{archive}.sig")
            files = [dmg, archive, signature]
            for path in files:
                path.write_bytes(b"artifact")
            result = verify_tauri_bundle.verify_artifacts(files, "macos", True, True)
            self.assertEqual(result["status"], "passed")
            self.assertEqual(result["updaterArchives"], [str(archive)])

    def test_every_native_updater_requires_its_own_nonempty_signature(self) -> None:
        cases = (
            ("windows", "setup.exe"), ("windows", "app.msi"),
            ("linux", "app.AppImage"), ("linux", "app.deb"), ("linux", "app.rpm"),
        )
        for platform_name, name in cases:
            with self.subTest(platform=platform_name, name=name), tempfile.TemporaryDirectory() as directory:
                artifact = Path(directory) / name
                artifact.write_bytes(b"artifact")
                result = verify_tauri_bundle.verify_artifacts([artifact], platform_name, True, True)
                self.assertTrue(any("missing updater signatures" in error for error in result["errors"]))
                signature = Path(f"{artifact}.sig")
                signature.write_bytes(b"")
                result = verify_tauri_bundle.verify_artifacts([artifact, signature], platform_name, True, True)
                self.assertTrue(any("missing updater signatures" in error for error in result["errors"]))

    def test_legacy_archive_signature_cannot_replace_native_package_signature(self) -> None:
        cases = (
            ("windows", "app.nsis.zip", "app-setup.exe"),
            ("windows", "app.msi.zip", "app.msi"),
            ("linux", "app.AppImage.tar.gz", "app.AppImage"),
        )
        for platform_name, name, native_name in cases:
            with self.subTest(platform=platform_name, name=name), tempfile.TemporaryDirectory() as directory:
                artifact = Path(directory) / native_name
                legacy = Path(directory) / name
                signature = Path(f"{legacy}.sig")
                artifact.write_bytes(b"artifact")
                legacy.write_bytes(b"legacy archive")
                signature.write_bytes(b"legacy signature")
                result = verify_tauri_bundle.verify_artifacts(
                    [artifact, legacy, signature], platform_name, True, True,
                )
                self.assertEqual(result["updaterArchives"], [str(artifact)])
                self.assertEqual(result["status"], "failed")
                self.assertTrue(any("missing updater signatures" in error for error in result["errors"]))

    def test_missing_signature_fails(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            installer = root / "IELTS EVO_0.1.0_amd64.AppImage"
            installer.write_bytes(b"artifact")
            result = verify_tauri_bundle.verify_artifacts(
                [installer],
                "linux",
                require_updater=True,
                require_signatures=True,
            )
            self.assertEqual(result["status"], "failed")
            self.assertTrue(any("missing updater signatures" in error for error in result["errors"]))


class UpdaterManifestTests(unittest.TestCase):
    def fixture(self) -> dict:
        extensions = {
            "windows-x86_64-nsis": ".exe", "windows-x86_64-msi": ".msi",
            "linux-x86_64-appimage": ".AppImage", "linux-x86_64-deb": ".deb",
            "linux-x86_64-rpm": ".rpm", "darwin-aarch64": ".app.tar.gz",
        }
        document = {
            "version": "0.2.0",
            "platforms": {
                platform: {
                    "signature": "S" * 64,
                    "url": f"https://github.com/example/app/releases/download/evo-v0.2.0/{platform}{ext}",
                }
                for platform, ext in extensions.items()
            },
        }
        document["platforms"]["linux-x86_64"] = dict(document["platforms"]["linux-x86_64-appimage"])
        return document

    def test_complete_cross_platform_manifest_passes(self) -> None:
        document = self.fixture()
        self.assertEqual(verify_updater_manifest.validate_manifest(document, "v0.2.0"), [])
        platforms = document["platforms"]
        platforms["darwin-x86_64"] = platforms.pop("darwin-aarch64")
        self.assertTrue(any("darwin-aarch64" in error for error in
                            verify_updater_manifest.validate_manifest(document, "v0.2.0")))

    def test_linux_legacy_alias_cannot_cover_missing_or_wrong_native_formats(self) -> None:
        for suffix in ("appimage", "deb", "rpm"):
            with self.subTest(suffix=suffix):
                name = f"linux-x86_64-{suffix}"
                document = self.fixture()
                entry = document["platforms"].pop(name)
                self.assertIn(f"missing updater platform: {name}", verify_updater_manifest.validate_manifest(document, "0.2.0"))
                entry["url"] += f".tar.gz?download={suffix}"
                document["platforms"][name] = entry
                self.assertTrue(any(f"{name} must point" in error for error in verify_updater_manifest.validate_manifest(document, "0.2.0")))
        document = self.fixture()
        document["platforms"]["linux-x86_64"] = document["platforms"]["linux-x86_64-rpm"]
        self.assertTrue(any("legacy linux-x86_64" in error for error in verify_updater_manifest.validate_manifest(document, "0.2.0")))

    def test_missing_platform_and_signature_fail(self) -> None:
        errors = verify_updater_manifest.validate_manifest(
            {
                "version": "0.2.0",
                "platforms": {
                    "windows-x86_64-nsis": {
                        "signature": "",
                        "url": "http://example.test/update.zip",
                    }
                },
            },
            "v0.2.0",
        )
        self.assertTrue(any("missing updater platform: linux" in error for error in errors))
        self.assertTrue(any("no valid signature" in error for error in errors))
        self.assertTrue(any("invalid download URL" in error for error in errors))


class StagedReleaseTests(unittest.TestCase):
    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        self.artifacts = root / "artifacts"
        self.output = root / "release"
        self.layout = stage_release_assets.release_layout("example/app", "evo-v0.2.0")
        self.pubkey = base64.b64encode(b"minisign key").decode("ascii")
        self.signatures = {}
        for package in stage_release_assets.PACKAGES:
            payload = (self.artifacts / f"tauri-downloads-{package.platform}" / "target/release/bundle"
                       / package.bundle / package.glob.replace("*", "IELTS EVO"))
            payload.parent.mkdir(parents=True, exist_ok=True)
            payload.write_bytes(package.suffix.encode())
            if package.target:
                signature = f"specific signature for {package.suffix}".encode()
                Path(f"{payload}.sig").write_bytes(base64.b64encode(signature))
                self.signatures[package.name(self.layout.version)] = signature

    def test_three_public_downloads_and_independently_signed_updater_formats(self) -> None:
        verified = {}

        def minisign(args: list[str], *, check: bool) -> None:
            self.assertTrue(check)
            self.assertEqual(args[0], "minisign")
            self.assertEqual(Path(args[args.index("-p") + 1]).read_bytes(), b"minisign key")
            payload = Path(args[args.index("-m") + 1])
            verified[payload.name] = Path(args[args.index("-x") + 1]).read_bytes()
            self.assertTrue(payload.name.endswith(payload.read_text()))

        changes = "- 阅读题库可在当前会话中更新。"
        with (patch("stage_release_assets.subprocess.run", side_effect=minisign),
              patch("stage_release_assets.read_release_notes", return_value=changes) as version_notes):
            stage_release_assets.stage_release_assets(self.artifacts, self.output, self.layout, self.pubkey)
        version_notes.assert_called_once_with("0.2.0")

        public_names = sorted(path.name for path in (self.output / "installers").iterdir())
        self.assertEqual(public_names, [
            "IELTS-EVO-0.2.0-Linux-x64.AppImage",
            "IELTS-EVO-0.2.0-Windows-x64-Setup.exe",
            "IELTS-EVO-0.2.0-macOS-Apple-Silicon.dmg",
        ])
        self.assertEqual({path.name for path in (self.output / "machine").iterdir()}, set(self.layout.machine_names))
        self.assertEqual(verified, self.signatures)

        notes = (self.output / stage_release_assets.PUBLIC_NOTES).read_text(encoding="utf-8")
        self.assertIn("chmod +x IELTS-EVO-0.2.0-Linux-x64.AppImage", notes)
        for text in ("2-首次打开.command", "首次打开必读.txt", "仍要打开", "隐私与安全性", "未经 Apple 公证", "推出镜像", "未知发布者", "系统类型", "关于本机", "`uname -m`", "`x86_64`", "Windows ARM64", "Intel Mac", "Linux ARM"):
            self.assertIn(text, notes)
        self.assertIn(f"## 本版更新\n\n{changes}", notes)
        for name in public_names:
            self.assertIn(f"https://github.com/example/app/releases/download/evo-v0.2.0/{name}", notes)

        manifest = json.loads((self.output / "latest.json").read_bytes())
        self.assertEqual(stage_release_assets.validate_release_manifest(manifest, self.layout), [])
        platforms = manifest["platforms"]
        for target, entry in platforms.items():
            location = entry["url"].rsplit("/", 2)[-2]
            expected = "evo-v0.2.0" if target in {"linux-x86_64", "linux-x86_64-appimage", "windows-x86_64", "windows-x86_64-nsis"} else "ota-evo-v0.2.0"
            self.assertEqual(location, expected)
        platforms["linux-x86_64-deb"]["url"] = platforms["linux-x86_64-deb"]["url"].replace("ota-evo-v0.2.0", "evo-v0.2.0")
        self.assertIn("platform linux-x86_64-deb URL does not identify its release asset",
                      stage_release_assets.validate_release_manifest(manifest, self.layout))

    def test_missing_or_ambiguous_artifact_stops_publication(self) -> None:
        package = stage_release_assets.PACKAGES[0]
        source = stage_release_assets.find_package(self.artifacts, package)
        source.with_name("second-setup.exe").write_bytes(b"duplicate")
        with self.assertRaisesRegex(ValueError, "expected exactly one"):
            stage_release_assets.stage_release_assets(self.artifacts, self.output, self.layout, self.pubkey)
        self.assertFalse((self.output / "latest.json").exists())

    def test_invalid_native_signature_stops_publication(self) -> None:
        with patch("stage_release_assets.subprocess.run", side_effect=subprocess.CalledProcessError(1, "minisign")):
            with self.assertRaises(subprocess.CalledProcessError):
                stage_release_assets.stage_release_assets(self.artifacts, self.output, self.layout, self.pubkey)
        self.assertFalse((self.output / "latest.json").exists())


class SignedReleaseNotesTests(unittest.TestCase):
    def test_tag_checkout_supplies_notes_on_first_publication_and_retry(self) -> None:
        script = Path(ota_channel.__file__).resolve()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            updater = root / "latest.json"
            body = root / stage_release_assets.PUBLIC_NOTES
            out = root / "ota.json"

            def compose(tag: str, *args: str) -> dict:
                updater.write_text(json.dumps({
                    "version": tag.removeprefix("v"),
                    "platforms": {"windows-x86_64": {"signature": "fixture signature"}},
                }), encoding="utf-8")
                subprocess.run([
                    sys.executable, str(script), "manifest", "--app-version", tag,
                    "--updater-manifest", str(updater), "--repository", "example/app",
                    "--out", str(out), *args,
                ], check=True, capture_output=True)
                return json.loads(out.read_bytes())

            first = compose("0.1.0")
            body.write_text("## 下载安装\n\nEdited public release body", encoding="utf-8")
            retry = compose("0.1.0")
            release_app = first["app"]
            self.assertEqual(release_app, retry["app"])
            self.assertEqual(release_app["notes"], ota_channel.read_release_notes("v0.1.0"))
            self.assertNotIn("下载安装", release_app["notes"])
            self.assertEqual(release_app["downloadPages"], [
                {"label": "GitHub", "url": "https://github.com/example/app/releases/tag/evo-v0.1.0"},
            ])

            previous = root / "previous.json"
            previous.write_text(json.dumps(first), encoding="utf-8")
            next_app = compose("0.1.1+example", "--previous", str(previous))["app"]
            self.assertNotIn("notes", next_app)
            self.assertEqual(next_app["downloadPages"][0]["url"],
                             "https://github.com/example/app/releases/tag/evo-v0.1.1%2Bexample")


class CodeSignatureEvidenceTests(unittest.TestCase):
    def test_platform_candidates_are_exact(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            bundle = root / "release" / "bundle"
            (bundle / "nsis").mkdir(parents=True)
            (bundle / "nsis" / "setup.exe").write_bytes(b"installer")
            (bundle / "nsis" / "ignored.zip").write_bytes(b"archive")
            windows = verify_code_signature.find_candidates(root, "windows")
            self.assertEqual([path.name for path in windows], ["setup.exe"])

            app = bundle / "macos" / "IELTS EVO.app"
            app.mkdir(parents=True)
            dmg = bundle / "dmg" / "IELTS EVO.dmg"
            dmg.parent.mkdir(parents=True)
            dmg.write_bytes(b"dmg")
            macos = verify_code_signature.find_candidates(root, "macos")
            self.assertEqual({path.name for path in macos}, {"IELTS EVO.app", "IELTS EVO.dmg"})


if __name__ == "__main__":
    unittest.main()

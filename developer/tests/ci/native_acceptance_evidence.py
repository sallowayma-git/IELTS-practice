#!/usr/bin/env python3
"""Identify the native acceptance build. Installer checks live in verify_packaged_sidecar."""
from __future__ import annotations

import argparse
import json
import platform
import subprocess
from pathlib import Path


ROOT = Path(__file__).resolve().parents[3]
REPORT = ROOT / "developer/tests/e2e/reports/native-acceptance"


def source_metadata(target: str) -> dict[str, object]:
    def git_revision(ref: str) -> str:
        return subprocess.check_output(["git", "rev-parse", ref], cwd=ROOT, text=True).strip()

    return {
        "sourceCommit": git_revision("HEAD"),
        "sourceTree": git_revision("HEAD^{tree}"),
        "target": target,
        "host": platform.platform(),
        "architecture": platform.machine(),
        "python": platform.python_version(),
        "productionSigning": False,
        "productionUpdaterAcceptance": False,
        "installedApplicationAcceptance": False,
        "boundary": "Disposable updater keys only. Production signing and installed updates require separate verification.",
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=["source"])
    parser.add_argument("--target", required=True)
    args = parser.parse_args()
    REPORT.mkdir(parents=True, exist_ok=True)
    result = source_metadata(args.target)
    (REPORT / "source.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

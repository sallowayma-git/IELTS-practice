"""Reuse only the complete static report of a trusted push of the tagged commit."""
from __future__ import annotations

import hashlib
import io
import json
import os
import re
import subprocess
import zipfile
from pathlib import Path

import run_static_suite as suite


BRANCH = "IELTS-EVO"
WORKFLOW = ".github/workflows/tauri-ci.yml"
MAX_BYTES = 2 * 1024 * 1024
SIDECAR_DEPS = "Install pinned sidecar build and runtime dependencies"
SIDECAR_STEPS = {SIDECAR_DEPS, "Freeze and smoke unsigned native sidecar", "Upload fresh sidecar smoke report"}
GATES = {
    "Vue and static gate": ("windows-2022", {
        "Install frontend dependencies", SIDECAR_DEPS,
        "Build and smoke native sidecar before static compilation",
        "Fetch locked test dependencies before offline static checks", "Run static gate", "Upload static gate report",
    }),
    "Rust workspace tests": ("windows-2022", {
        "Install frontend dependencies", "Compile Vue test assets (no desktop package)", SIDECAR_DEPS,
        "Build and smoke native sidecar before workspace tests", "Run all Rust workspace tests",
    }),
    "Vue U1-U25 visual and state regressions": ("windows-2022", {
        "Install frontend dependencies", "Compile Vue browser-test assets (no desktop package)", "Install pinned Playwright",
        "Verify shared visual assertions", "Verify visual evidence collection",
        "Run visual regression matrix", "Upload visual regression evidence",
    }),
    "Sidecar freeze and smoke (aarch64-apple-darwin)": ("macos-15", SIDECAR_STEPS),
    "Sidecar freeze and smoke (x86_64-unknown-linux-gnu)": ("ubuntu-22.04", SIDECAR_STEPS),
    "CI result": ("ubuntu-latest", {"Require every gate to pass"}),
}


def require(condition: bool, reason: str) -> None:
    if not condition:
        raise ValueError(reason)


def succeeded(item: dict) -> bool:
    return item["status"] == "completed" and item["conclusion"] == "success"


def validate_run(run: dict, repo: str, repo_id: int, sha: str) -> None:
    require(run["path"] == WORKFLOW and run["event"] == "push" and run["head_branch"] == BRANCH
            and run["head_sha"] == sha and succeeded(run), "no successful branch push for this commit")
    for key in ("repository", "head_repository"):
        require(run[key]["id"] == repo_id and run[key]["full_name"] == repo, "unexpected CI repository")


def validate_jobs(response: dict, run: dict) -> None:
    jobs = response["jobs"]
    require(response["total_count"] == len(jobs) == len(GATES) and {j["name"] for j in jobs} == GATES.keys(),
            "incomplete CI job list")
    for job in jobs:
        runner, required = GATES[job["name"]]
        require(job["run_id"] == run["id"] and job["run_attempt"] == run["run_attempt"]
                and job["head_sha"] == run["head_sha"] and job["labels"] == [runner] and succeeded(job),
                "job is from a different build or did not pass")
        steps = job["steps"]
        require(required <= {step["name"] for step in steps} and all(map(succeeded, steps)),
                "incomplete or unsuccessful CI steps")


def read_report(archive: bytes, artifact: dict) -> bytes:
    require(len(archive) == artifact["size_in_bytes"] and
            artifact["digest"] == "sha256:" + hashlib.sha256(archive).hexdigest(), "artifact digest mismatch")
    # Never extract a CI archive into the release checkout or execute any of its contents.
    with zipfile.ZipFile(io.BytesIO(archive)) as bundle:
        require(bundle.namelist() == [suite.REPORT.name], "unexpected archive contents")
        item = bundle.infolist()[0]
        require(0 < item.file_size <= MAX_BYTES, "invalid report size")
        return bundle.read(item)


def validate_report(report: dict, run: dict) -> bool:
    require(report["schemaVersion"] == 2 and report["scope"] == "tauri-vue-shipping-baseline"
            and report["status"] == "pass", "incompatible static report")
    build = report["ci"]["build"]
    require(report["ci"] == {
        "workflow": f"{run['repository']['full_name']}/{WORKFLOW}@refs/heads/{BRANCH}",
        "sha": run["head_sha"], "run": run["id"], "attempt": run["run_attempt"], "build": build,
    }, "different workflow, commit or CI attempt")
    current = suite.build_context()
    require(build.keys() == current.keys() and all(isinstance(v, str) and v.strip()
            for context in (build, current) for v in context.values()),
            "incomplete build context")
    changed = {key for key in current if build[key] != current[key]}
    native = {"windows", "msvc", "sdk", "cl.exe", "link.exe", "rustc", "cargo"}
    require(changed <= native | {"ImageVersion"}, "different build inputs: " + ", ".join(sorted(changed)))
    if changed:
        print("Static evidence differences: " + ", ".join(sorted(changed)))
    # Rebuild the source checks and JS inventory without launching any subprocess checks.
    expected = suite.collect_checks(lambda name, *args, **kwargs: {"name": name, "status": "pass", "exitCode": 0})
    checks = report["checks"]
    count = len(expected)
    require(len({check["name"] for check in checks}) == len(checks), "duplicate check name")
    require(report["summary"] == {"total": count, "passed": count, "failed": 0} and len(checks) == count,
            "incomplete static report")
    for check, wanted in zip(checks, expected):
        require(check["status"] == wanted["status"] == "pass" and check["name"] == wanted["name"] and
                "detail" in check and check.get("exitCode") == wanted.get("exitCode"), "static check mismatch")
        if wanted["name"] == suite.JS_COVERAGE:
            require(check["detail"] == wanted["detail"], "JavaScript test coverage mismatch")
    return bool(changed & native)


def api(path: str) -> bytes:
    # gh follows the signed download redirect without forwarding the GitHub token.
    return subprocess.run(["gh", "api", path], check=True, capture_output=True, timeout=20).stdout


def fetch_report(repo: str, repo_id: int, sha: str) -> tuple[int, bytes, bool]:
    root = f"repos/{repo}/actions"
    query = f"branch={BRANCH}&event=push&head_sha={sha}&per_page=1"

    def latest_run() -> dict:
        # Never search backwards for a green run when the latest run is pending or failed.
        runs = json.loads(api(f"{root}/workflows/tauri-ci.yml/runs?{query}"))["workflow_runs"]
        require(len(runs) == 1, "no branch build for this commit")
        validate_run(runs[0], repo, repo_id, sha)
        return runs[0]

    run = latest_run()
    run_id, attempt = int(run["id"]), int(run["run_attempt"])
    path = f"{root}/runs/{run_id}"
    validate_jobs(json.loads(api(f"{path}/attempts/{attempt}/jobs?per_page=100")), run)
    name = f"static-ci-report-{attempt}"
    result = json.loads(api(f"{path}/artifacts?name={name}"))
    require(result["total_count"] == len(result["artifacts"]) == 1, "missing or ambiguous report artifact")
    artifact = result["artifacts"][0]
    origin = artifact["workflow_run"]
    require(artifact["name"] == name and artifact["expired"] is False and 0 < artifact["size_in_bytes"] <= MAX_BYTES
            and origin["head_sha"] == sha and origin["id"] == run_id and origin["head_branch"] == BRANCH
            and origin["repository_id"] == origin["head_repository_id"] == repo_id, "untrusted report artifact")
    data = read_report(api(f"{root}/artifacts/{int(artifact['id'])}/zip"), artifact)
    recheck = validate_report(json.loads(data), run)
    current = latest_run()
    require((current["id"], current["run_attempt"]) == (run_id, attempt), "CI rerun during verification")
    return run_id, data, recheck


def main() -> None:
    event, ref = os.environ.get("GITHUB_EVENT_NAME"), os.environ.get("GITHUB_REF", "")
    rehearsal = event == "workflow_dispatch" and ref == f"refs/heads/{BRANCH}" and os.getenv("VERIFY_REUSE") == "true"
    if not rehearsal and not (event == "push" and ref.startswith("refs/tags/evo-v")):
        return
    try:
        repo, sha = os.environ["GITHUB_REPOSITORY"], os.environ["GITHUB_SHA"]
        head = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True, timeout=10).strip()
        require(sha == head and re.fullmatch("[a-f0-9]{40}", sha) is not None, "checkout does not match the tag")
        run_id, data, recheck = fetch_report(repo, int(os.environ["GITHUB_REPOSITORY_ID"]), sha)
        suite.REPORT.parent.mkdir(parents=True, exist_ok=True)
        suite.REPORT.write_bytes(data)
    except Exception as error:
        # The optimization is optional. Only a successful verification can suppress the full suite.
        reason = str(error) if type(error) is ValueError else type(error).__name__
        print(f"::notice::Running the full static suite ({reason})")
        return
    print(f"Reusing verified static report for {sha} from https://github.com/{repo}/actions/runs/{run_id}")
    with Path(os.environ["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as output:
        if recheck:
            print("Native inputs changed. Rebuilding Vue and rerunning native checks.")
            print("recheck=" + hashlib.sha256(data).hexdigest(), file=output)
        else:
            print("reused=true", file=output)


if __name__ == "__main__":
    main()

"""Verify generated plan explanations in a developer-enabled packaged Tauri app.

Build the Vue bundle with VITE_FEATURE_AGENT_WORKSPACE_V1=true, then build the
Tauri executable against that bundle. Pass that executable as the sole argument.
"""
import os
from pathlib import Path
import shutil
import sys
import tempfile

from packaged_tauri_flow import (
    Driver, choose_shared_kind, question_kinds, weekly_attempt_answers, invoke_data, pick_ports, require, select_native_driver, stage_test_runtime,
    start_tauri_driver, stop_process, wait_for_value, wait_for_vue,
)


def verify(driver):
    assets = invoke_data(driver, "reading_list_assets", {})
    payloads = {}
    kinds = {}
    for asset in assets:
        asset_id = asset["id"]
        payload = invoke_data(driver, "reading_get_asset_payload", {"assetId": asset_id})["payload"]
        payloads[asset_id] = payload
        kinds[asset_id] = set(question_kinds(payload))
        shared = choose_shared_kind(kinds)
        if shared:
            break
    else:
        raise AssertionError("two reading assets with a shared question kind required")
    selected = [asset_id for asset_id in payloads if shared in kinds[asset_id]][:2]
    for index, asset_id in enumerate(selected):
        answers = weekly_attempt_answers(payloads[asset_id], shared)
        invoke_data(driver, "reading_submit_attempt", {"cmd": {
            "attemptId": f"research-attempt-{index}", "assetId": asset_id, "answers": answers,
            "markedQuestions": [], "questionTimeline": [], "idempotencyKey": f"research-submit-{index}",
        }})
    driver.script("location.hash = '#/dev/agent'")
    wait_for_value(driver, "return !!document.querySelector('[data-agent-console]')")
    wait_for_value(driver, """
        const button = Array.from(document.querySelectorAll('.agent-plan-zone button'))
          .find(el => el.textContent.trim() === '生成计划' && !el.disabled);
        if (button) button.click();
        return !!button;
    """)
    visible = wait_for_value(driver, """
        const rows = [...document.querySelectorAll('.agent-plan-item__copy small')];
        return rows.length ? rows.map(el => el.textContent.trim()) : null;
    """, timeout_seconds=45, label="generated plan explanations")
    saved = invoke_data(driver, "study_plan_get_latest", {"userId": "local"})
    require(visible == [item["whyText"] for item in saved["items"]], "display differs from stored plan")
    require(all("条练习记录" in reason and "。" in reason for reason in visible), str(visible))
    require(any("2 份材料" in reason for reason in visible), str(visible))
    print(*visible, sep="\n")


def main(app):
    ports = pick_ports(None)
    driver = Driver(f"http://127.0.0.1:{ports[0]}")
    tauri = shutil.which("tauri-driver")
    require(bool(tauri), "tauri-driver is required")
    native = select_native_driver().path
    stage, exe, _ = stage_test_runtime(app)
    with stage, tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as data:
        env = dict(os.environ, APPDATA=data, WEBVIEW2_USER_DATA_FOLDER=str(Path(data) / "webview"))
        with tempfile.TemporaryFile(mode="w+") as log:
            proc = start_tauri_driver(driver, tauri, native, ports, env, log)
            try:
                driver.create(str(exe))
                wait_for_vue(driver)
                verify(driver)
            finally:
                driver.close()
                stop_process(proc)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())

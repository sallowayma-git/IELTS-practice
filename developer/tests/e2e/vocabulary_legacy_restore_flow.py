"""Exercise one-file legacy vocabulary restore through the desktop WebView.

Pass a built custom-protocol desktop executable. The test stages its resources
and starts WebDriver with temporary app data. No provider sign-in is required.
"""

import json
import os
import shutil
import sys
import tempfile
import time
from contextlib import closing
from pathlib import Path

from packaged_tauri_flow import (
    Driver,
    ROOT,
    database_connection,
    pick_ports,
    require,
    select_native_driver,
    start_tauri_driver,
    stop_process,
    wait_for_value,
    wait_for_vue,
)


FIXTURE = ROOT / "developer/tests/fixtures/vocabulary_legacy_export.json"
INBOX = "vocabulary-reading-import-inbox"


def stage_runtime(binary, directory):
    config_path = ROOT / "src-tauri/tauri.conf.json"
    config = json.loads(config_path.read_text(encoding="utf-8"))
    runtime = directory / binary.name
    shutil.copy2(binary, runtime)
    for source, target in config["bundle"]["resources"].items():
        origin = (config_path.parent / source).resolve()
        destination = (directory / target).resolve()
        require(directory in destination.parents, f"Resource escapes the fixture directory: {target}")
        destination.parent.mkdir(parents=True, exist_ok=True)
        if origin.is_dir():
            shutil.copytree(origin, destination)
        else:
            shutil.copy2(origin, destination)
    return runtime


def click(driver, selector, text):
    wait_for_value(driver, """
        const button = [...document.querySelectorAll(arguments[0])]
          .find(el => el.getClientRects().length && !el.disabled && el.textContent.trim() === arguments[1]);
        if (!button) return false;
        button.click();
        return true;
    """, args=[selector, text], label=f"click {text}")


def wait_text(driver, text, selector="body"):
    wait_for_value(driver, """
        return document.querySelector(arguments[0])?.innerText.includes(arguments[1]);
    """, args=[selector, text], label=text)


def restore_fixture(driver, expect_due=True):
    click(driver, "button", "词库管理")
    selector = 'input[type="file"][aria-label="恢复学习进度"]'
    wait_for_value(driver, """
        const input = document.querySelector(arguments[0]);
        return input && !input.disabled;
    """, args=[selector], label="vocabulary restore file input")
    element = driver.call("POST", f"/session/{driver.sid}/element", {
        "using": "css selector", "value": selector,
    })["value"]["element-6066-11e4-a52e-4f735466cecf"]
    try:
        driver.call("POST", f"/session/{driver.sid}/element/{element}/value", {"text": str(FIXTURE)})
    except RuntimeError as error:
        if "element not interactable" not in str(error).lower():
            raise
        driver.script("""
            const input = document.querySelector(arguments[0]);
            const transfer = new DataTransfer();
            transfer.items.add(new File([arguments[1]], arguments[2], {type: "application/json"}));
            input.files = transfer.files;
            input.dispatchEvent(new Event("change", {bubbles: true}));
        """, [selector, FIXTURE.read_text(encoding="utf-8"), FIXTURE.name])
    wait_text(driver, "同时恢复 2 篇阅读来源", "dialog[open]")
    click(driver, "dialog[open] button", "确认恢复")
    wait_for_value(driver, """
        const list = document.querySelector('select[aria-label="切换学习词库"]');
        return list?.value === "custom" && !list.disabled;
    """, label="restored custom study list")
    if expect_due:
        wait_text(driver, "embassy", ".vocab-session__term")


def setting(conn, namespace, key):
    row = conn.execute("SELECT value_json FROM settings WHERE namespace=? AND key=?", (namespace, key)).fetchone()
    require(row is not None, f"Missing setting: {namespace}/{key}")
    return json.loads(row[0])


def read_restore(folder, completed_imports, verify_original_custom=True):
    with closing(database_connection(folder)) as conn:
        items = conn.execute("SELECT id FROM vocabulary_items WHERE normalized_term='embassy'").fetchall()
        require(len(items) == 1, "A restored term must have one canonical row")
        item_id = items[0]["id"]
        notes = setting(conn, "frontend-preferences", "vocabulary-notes")
        progress = {}
        for scope, label, box, interval, count in [
            ("default", "Default", 2, 6, 3),
            ("custom", "Custom", 4, 15, 5),
        ]:
            key = json.dumps([scope, item_id], separators=(",", ":"))
            review = setting(conn, "vocabulary-review", key)
            content = setting(conn, "vocabulary-list-content", scope)
            require(notes[scope][item_id] == f"{label} fixture note", f"{scope}: wrong scoped note")
            require(content[item_id]["definition"] == f"{label} fixture definition", f"{scope}: wrong definition")
            require(review["box"] == box, f"{scope}: wrong legacy box")
            if scope == "default" or verify_original_custom:
                require(review["intervalDays"] == interval, f"{scope}: wrong imported interval")
                require(review["correctCount"] == count, f"{scope}: wrong imported review count")
            progress[scope] = review
        inbox = conn.execute("SELECT value_json FROM settings WHERE namespace=?", (INBOX,)).fetchall()
        require(len(inbox) == completed_imports and all(row[0] == "null" for row in inbox),
                "Reading source restore receipts were not acknowledged exactly once each")
        return progress


def check_shelf(driver, folder):
    click(driver, "button", "词库管理")
    click(driver, "button", "阅读生词来源")
    wait_text(driver, "1 篇旧版阅读来源待匹配。")
    wait_text(driver, "A Brief History of Tea", ".reading-shelf__article")
    click(driver, ".reading-shelf__article a", "打开原文")
    wait_text(driver, "embassy", "[data-practice-reading-page]")
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        with closing(database_connection(folder)) as conn:
            sources = setting(conn, "frontend-preferences", "reading-vocabulary-occurrences")
        tea = sources['["reading","p1-high-01"]']
        occurrences = tea.get("occurrences", [])
        if len(occurrences) == 1 and occurrences[0]["quote"] == "embassy":
            break
        time.sleep(0.1)
    else:
        raise RuntimeError(f"The opened passage did not bind its imported embassy anchor: {tea}")
    click(driver, "button", "返回阅读生词")
    try:
        wait_for_value(driver, r"""
            const summary = document.querySelector(".reading-sources__occurrences summary");
            return summary?.textContent.includes("A Brief History of Tea")
              && /·\s*1 处高亮/.test(summary.textContent);
        """, label="one restored highlight in the shelf")
    except RuntimeError as error:
        state = driver.script("return [location.hash, document.body.innerText.slice(0, 2000)]")
        raise RuntimeError(f"Expected a restored highlight after returning to the shelf: {state}") from error


def review_word(driver):
    wait_for_value(driver, """
        const reveal = document.querySelector('.vocab-session__reveal[aria-expanded="false"]');
        if (!reveal) return false;
        reveal.click();
        return true;
    """, label="reveal scoped definition")
    wait_text(driver, "Custom fixture definition", "#vocab-recall-meaning")
    wait_for_value(driver, """
        const rating = [...document.querySelectorAll(".vocab-session__ratings button")]
          .find(button => button.textContent.trim().startsWith("很熟"));
        if (!rating) return false;
        rating.click();
        return true;
    """, label="rate embassy")
    wait_for_value(driver, "return !!document.querySelector('.vocab-session__input')", label="spelling input")
    driver.script("""
        const input = document.querySelector(".vocab-session__input");
        input.value = "embassy";
        input.dispatchEvent(new Event("input", {bubbles: true}));
        input.form.requestSubmit();
    """)
    wait_text(driver, "下次复习", ".vocab-session__feedback")


def main(binary):
    tauri = shutil.which("tauri-driver")
    require(tauri, "tauri-driver was not found on PATH")
    native = select_native_driver()
    require(native and native.path, "A compatible native WebDriver was not found")
    with (
        tempfile.TemporaryDirectory(prefix="atlas-vocab-runtime-", ignore_cleanup_errors=True) as runtime_folder,
        tempfile.TemporaryDirectory(prefix="atlas-vocab-db-", ignore_cleanup_errors=True) as data_folder,
        tempfile.TemporaryFile(mode="w+", encoding="utf-8") as log,
    ):
        runtime = stage_runtime(binary, Path(runtime_folder).resolve())
        folder = Path(data_folder).resolve()
        env = {**os.environ, "APPDATA": str(folder), "WEBVIEW2_USER_DATA_FOLDER": str(folder / "webview")}
        ports = pick_ports(None)
        driver = Driver(f"http://127.0.0.1:{ports[0]}")
        process = start_tauri_driver(driver, tauri, str(native.path), ports, env, log)
        try:
            driver.create(str(runtime))
            mounted = wait_for_vue(driver)
            require(mounted["url"].startswith(("http://tauri.localhost", "tauri://localhost")),
                    f"Expected the local desktop protocol, got {mounted['url']}")
            driver.script("location.hash='#/vocabulary'")
            restore_fixture(driver)
            initial = read_restore(folder, completed_imports=1)
            review_word(driver)
            reviewed = read_restore(folder, completed_imports=1, verify_original_custom=False)
            require(reviewed["default"] == initial["default"], "Custom review changed the default list")
            require(reviewed["custom"]["lastReviewedAt"] != initial["custom"]["lastReviewedAt"],
                    "Spelling review did not persist")
            check_shelf(driver, folder)
            click(driver, "button", "返回背词")
            restore_fixture(driver, expect_due=False)
            repeated = read_restore(folder, completed_imports=2, verify_original_custom=False)
            require(repeated == reviewed, "Repeating the import rolled back local review progress")
            print(json.dumps({"legacyRestore": "passed", "scopedReview": "passed",
                              "readingShelf": "passed", "repeatedImport": "passed"}))
        finally:
            driver.close()
            stop_process(process)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())

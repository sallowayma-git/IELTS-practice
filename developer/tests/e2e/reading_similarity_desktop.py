"""Exercise bundled related reading from a completed review without AI configuration."""

import argparse
import json
import os
from pathlib import Path
import shutil
import tempfile

from packaged_tauri_flow import (
    Driver, invoke_data, pick_ports, require, select_native_driver, sha256_file,
    stage_test_runtime, start_tauri_driver, stop_process, wait_for_value, wait_for_vue,
)
from practice_library_desktop import set_route


def replay(driver):
    current = "p1-high-01"
    target = "p1-high-90"
    attempt = "offline-similar-reading"
    set_route(driver, f"#/reading/{current}")
    require(
        not driver.script("return !!document.querySelector('[data-reading-similar-practice]')"),
        "recommendations appeared before submission",
    )
    submitted = invoke_data(driver, "reading_submit_attempt", {"cmd": {
        "attemptId": attempt, "assetId": current, "answers": {"q1": "viii"},
        "idempotencyKey": attempt,
    }})
    require(submitted["attempt"]["status"] == "completed", "reading did not submit")
    set_route(driver, f"#/reading/{current}/review/{attempt}")
    wait_for_value(driver, """
        const toggle = document.querySelector('[data-reading-similar-practice] button');
        if (!toggle) return false;
        toggle.click();
        return true;
    """, label="open similar practice from review")
    links = wait_for_value(driver, """
        const links = [...document.querySelectorAll('[data-similar-practice-asset]')];
        return links.length && links.map(link => link.dataset.similarPracticeAsset);
    """, label="offline reading recommendations")
    require(links[0] == target, f"expected other tea material, got {links}")
    require(current not in links and len(set(links)) == len(links), f"repeated source: {links}")
    result = invoke_data(driver, "reading_get_similar_practice", {"attemptId": attempt})
    first = result["recommendations"][0]
    quotes = driver.script("""
        const card = document.querySelector('[data-reading-similar-practice] li');
        card.querySelector('summary').click();
        return [...card.querySelectorAll('blockquote')].map(node => node.innerText);
    """)
    require(first["sourceExcerpt"] in quotes[0] and first["excerpt"] in quotes[1],
            f"missing visible compared excerpts: {quotes}")
    driver.script("document.querySelector('[data-similar-practice-asset]').click()")
    route = wait_for_value(driver, f"""
        return location.hash.startsWith('#/reading/{target}?') && location.hash;
    """, label="open a recommended reading")
    focus = wait_for_value(driver, """
        return document.querySelector('[data-reading-library-focus]')?.dataset.readingLibraryFocus;
    """, label="focus the compared target passage")
    require(focus == first["locator"], f"focus {focus!r} differs from returned {first['locator']!r}")
    return {"source": current, "opened": target, "locator": focus, "route": route, "matches": links}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("app", type=Path)
    cli = parser.parse_args()
    ports = pick_ports(None)
    driver = Driver(f"http://127.0.0.1:{ports[0]}")
    tauri = shutil.which("tauri-driver")
    require(tauri, "tauri-driver is required")
    native = select_native_driver().path
    staged, executable, _ = stage_test_runtime(cli.app.resolve(strict=True))
    with staged, tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as data:
        env = dict(os.environ, APPDATA=data, WEBVIEW2_USER_DATA_FOLDER=str(Path(data) / "webview"))
        with tempfile.TemporaryFile(mode="w+") as log:
            proc = start_tauri_driver(driver, tauri, native, ports, env, log)
            try:
                driver.create(str(executable))
                wait_for_vue(driver)
                receipt = replay(driver)
                receipt["binarySha256"] = sha256_file(executable)
                print(json.dumps(receipt, ensure_ascii=True))
            finally:
                driver.close()
                stop_process(proc)


if __name__ == "__main__":
    main()

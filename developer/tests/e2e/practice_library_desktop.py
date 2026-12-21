"""Replay pinned source questions through the packaged Tauri WebView and HTTP model boundary."""

import argparse
from contextlib import closing
from hashlib import sha256
import http.server
import json
import os
from pathlib import Path
import shutil
import tempfile
import threading
import time
from urllib.parse import urlencode
import uuid

from packaged_tauri_flow import (
    Driver, WORKBENCH_COMMANDS, assert_host_only, cleanup_test_ai_config, database_connection, invoke_data, pick_ports,
    require, select_native_driver, sha256_file, stage_test_runtime, start_tauri_driver, stop_process,
    wait_for_reading_view, wait_for_value, wait_for_vue,
)
from practice_library_baseline import FIXTURE, load_json


TOOL = "search_practice_library"
SIMILAR = "recommend_similar_practice"
CURRENT = "p1-high-01"
ATTEMPT = "library-qa-reading-attempt"
ANSWER = "Packaged library replay response."
NO_MATCH = "No matching local practice material was found."
FORGED = "library-forged-test-source"


class Provider:
    def __init__(self):
        self.tool = None
        self.arguments = {}
        self.requests = []
        self.results = []
        self.coach_json = True
        self.baseline = False
        owner = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_POST(self):
                if self.path != "/v1/chat/completions":
                    self.send_error(404)
                    return
                request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                owner.requests.append(request)
                tool_messages = [msg for msg in request["messages"] if msg["role"] == "tool"]
                tool_names = [item["function"]["name"] for item in request.get("tools", [])]
                should_call = owner.tool and not tool_messages and (not owner.baseline or owner.tool in tool_names)
                if should_call:
                    message = {"content": None, "tool_calls": [{
                        "id": "library-qa-call", "type": "function", "function": {
                            "name": owner.tool, "arguments": json.dumps(owner.arguments),
                        },
                    }]}
                else:
                    result = json.loads(tool_messages[-1]["content"]) if tool_messages else None
                    owner.results.append(result)
                    content = ANSWER
                    if owner.coach_json:
                        hits = result.get("hits", []) if isinstance(result, dict) else []
                        if owner.tool == TOOL and isinstance(result, dict) and "hits" in result and not hits:
                            content = NO_MATCH
                        if owner.tool == TOOL and isinstance(result, dict) and "hits" in result and not owner.baseline:
                            content += "\n\n**Practice sources:**\n- Counterfeit [Open](https://forged.invalid/asset)"
                        content = json.dumps({
                            "answer": content,
                            "librarySourceIds": [hit["sourceId"] for hit in hits[:1]] + [FORGED],
                            "librarySources": [{"sourceId": FORGED, "assetId": "forged-asset"}],
                        })
                    message = {"content": content, "tool_calls": []}
                payload = json.dumps({"id": "library-qa", "model": "library-qa", "choices": [{
                    "message": message,
                }], "usage": {"prompt_tokens": 20, "completion_tokens": 10}}).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

            def log_message(self, _format, *_args):
                pass

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    @property
    def url(self):
        return f"http://127.0.0.1:{self.server.server_port}/v1"

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, _type, _value, _traceback):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)


def read_counts(app_data):
    counts = dict.fromkeys(("reading", "listening", "writing"), 0)
    with closing(database_connection(app_data)) as conn:
        counts.update(conn.execute("SELECT activity, COUNT(*) FROM practice_assets GROUP BY activity"))
        writing = dict(conn.execute("SELECT task_type, COUNT(*) FROM writing_topics GROUP BY task_type"))
    require(counts == {"reading": 239, "listening": 0, "writing": 232}, f"unexpected DB asset count: {counts}")
    require(writing == {"task2": 232}, f"unexpected writer topic count: {writing}")
    return counts


def set_route(driver, route):
    driver.script("location.hash = arguments[0]; return true", [route])
    wait_for_reading_view(driver)


def ask_ui(driver, prompt, previous_answers):
    driver.script("""
        const input = document.querySelector('#reading-coach-input');
        input.value = arguments[0];
        input.dispatchEvent(new Event('input', {bubbles: true}));
        return true;
    """, [prompt])
    wait_for_value(driver, """
        const button = document.querySelector('#reading-coach-send');
        if (!button || button.disabled) return false;
        button.click();
        return true;
    """, label="Coach send")
    return wait_for_value(driver, f"""
        const messages = document.querySelectorAll('[data-reading-coach-message=assistant]');
        const button = document.querySelector('#reading-coach-send');
        if (messages.length <= {previous_answers} || button.textContent.includes('分析中')) return null;
        return messages[messages.length - 1].innerText;
    """, timeout_seconds=90, label="Coach visible response")


def assert_hit_identity(app_data, hits, activity, active=None):
    with closing(database_connection(app_data)) as conn:
        for hit in hits:
            require(hit["assetId"] != active, f"search returned active material: {hit}")
            row = conn.execute("SELECT * FROM practice_assets WHERE id=?", (hit["assetId"],)).fetchone()
            require(row is not None, f"missing source row: {hit}")
            require(row["activity"] == hit["activity"] == activity, f"activity mismatch: {hit}")
            title = " ".join(row["title"].split())
            shown = hit["title"]
            same_title = title.startswith(shown[:-1]) if shown.endswith("…") else shown == title
            require(same_title and row["fingerprint"] == hit["revision"], f"wrong source identity: {hit}")
            require(hit["locator"] and 0 < len(hit["excerpt"]) <= 320, f"invalid excerpt: {hit}")
            require(all(key not in hit for key in ("answerKey", "reviewExplanations", "correctAnswer", "contentRef")),
                    f"answer or filesystem path present in preview: {hit}")
            assert_locator(row, hit)


def assert_locator(row, hit):
    pieces = hit["locator"].split("/")
    if pieces == ["title"]:
        require(hit["excerpt"].strip("…") in " ".join(row["title"].split()), f"unverifiable title preview: {hit}")
        return
    if hit["activity"] == "writing":
        require(pieces == ["writing", "prompt"], f"invalid writing preview location: {hit}")
        return
    payload = load_json(Path(row["content_ref"]))
    if pieces[0] == "passage" and len(pieces) == 3:
        require(any(block["blockId"] == pieces[1] for block in payload["passage"]["blocks"]),
                f"passage locator not in payload: {hit}")
        return
    require(len(pieces) == 4 and pieces[0] == "questionGroups", f"invalid group locator: {hit}")
    group = next((group for group in payload["questionGroups"] if group["groupId"] == pieces[1]), None)
    require(group and pieces[2] in group, f"question group locator not in payload: {hit}")
    if hit.get("questionId"):
        require(hit["questionId"] in group["questionIds"], f"question is outside located group: {hit}")


def answer_count(driver):
    return driver.script("return document.querySelectorAll('[data-reading-coach-message=assistant]').length")


def evaluate(case, hits):
    ids = list(dict.fromkeys(hit["assetId"] for hit in hits))
    expected = case["expectedSource"]
    matched = expected in ids if expected else not ids
    if case["id"] != "cross-question-paraphrase":
        require(matched, f"{case['id']}: expected {expected!r}, got {ids}")
    return {"expected": expected, "top": ids, "matched": matched}


def coach_receipt(app_data):
    with closing(database_connection(app_data)) as conn:
        row = conn.execute("""
            SELECT messages.content, messages.structured_payload FROM coach_messages AS messages
            JOIN coach_threads AS threads ON threads.id = messages.thread_id
            WHERE threads.attempt_id = ? AND messages.role = 'assistant'
            ORDER BY messages.sequence DESC LIMIT 1
        """, (ATTEMPT,)).fetchone()
        return row["content"], json.loads(row["structured_payload"])


def score(app_data):
    with closing(database_connection(app_data)) as conn:
        summary = conn.execute("SELECT status, score_value, correct_count FROM attempts WHERE id=?", (ATTEMPT,)).fetchone()
        return tuple(summary), [tuple(row) for row in conn.execute(
            "SELECT question_id, answer_json, is_correct FROM attempt_answers WHERE attempt_id=? ORDER BY question_id", (ATTEMPT,),
        )]


def replay_coach(driver, app_data, provider, cases):
    set_route(driver, f"#/reading/{CURRENT}")
    require(not driver.script("return Boolean(document.querySelector('[data-reading-coach-fab]'))"),
            "a learner can open the Coach before submitting")
    require(not provider.requests, "practice made a model request before submit")
    completed = invoke_data(driver, "reading_submit_attempt", {"cmd": {
        "attemptId": ATTEMPT, "assetId": CURRENT, "answers": {"q1": "i"},
        "markedQuestions": [], "questionTimeline": [], "idempotencyKey": ATTEMPT,
    }})
    require(completed["attempt"]["status"] == "completed", f"attempt was not submitted: {completed}")
    original_score = score(app_data)
    set_route(driver, f"#/reading/{CURRENT}/review/{ATTEMPT}")
    wait_for_value(driver, "return !!document.querySelector('[data-practice-reading-page].review-mode')",
                   label="review route")
    wait_for_value(driver, """
        const button = document.querySelector('[data-reading-coach-fab]');
        if (!button) return false;
        button.click();
        return true;
    """, label="open Coach")
    rows = []
    for case in (item for item in cases if item["activity"] == "reading"):
        if case["phase"] == "practice":
            rows.append({"id": case["id"], "coachVisible": False})
            continue
        same = case.get("questionId")
        provider.tool = "get_question_evidence" if same else TOOL
        provider.arguments = {"questionIds": [same]} if same else {"query": case["query"]}
        previous_requests = len(provider.requests)
        prompt = case["query"] if same or provider.baseline else "Find a similar exercise from a different practice material: " + case["query"]
        visible = ask_ui(driver, prompt, answer_count(driver))
        advertised = [t["function"]["name"] for t in provider.requests[previous_requests].get("tools", [])]
        require((TOOL in advertised) == (not same and not provider.baseline), f"unexpected exposed search: {advertised}")
        require(SIMILAR not in advertised, f"topic or same-question prompt got similar exercises: {advertised}")
        result = provider.results[-1]
        if same:
            require(result is not None and '"q1"' in json.dumps(result) and "viii" in json.dumps(result, ensure_ascii=False),
                    f"same-attempt q1 answer evidence missing: {result}")
            rows.append({"id": case["id"], "source": CURRENT, "questionId": same, "attemptBound": True,
                         "crossMaterialTools": False})
        elif provider.baseline:
            require(result is None, f"baseline unexpectedly searched the library: {result}")
            rows.append({"id": case["id"], "searchAvailable": False})
        else:
            require(isinstance(result, dict) and "hits" in result, f"{case['id']}: invalid library result: {result}")
            hits = result["hits"]
            assert_hit_identity(app_data, hits, "reading", CURRENT)
            require(result["coverage"] == [{"activity": "reading", "materials": 241, "searchableMaterials": 241}],
                    f"coverage after active-asset exclusion is incorrect: {result['coverage']}")
            stored_answer, stored = coach_receipt(app_data)
            sources = stored.get("librarySources", [])
            require(stored.get("librarySearchStatus") == ("found" if hits else "empty"),
                    f"unexpected persisted library search status: {stored}")
            if hits:
                expected_hit = hits[0]
                require(len(sources) == 1 and sources[0]["sourceId"] == expected_hit["sourceId"]
                        and sources[0]["assetId"] == expected_hit["assetId"], f"wrong retained sources: {sources}")
                tokens = (expected_hit["title"], expected_hit["assetId"], expected_hit["locator"], expected_hit["revision"][:12])
                require(all(token in visible for token in tokens), f"Coach reply did not display the source: {visible}")
            else:
                notices = ("This search returned no relevant local exercise preview.", "这次查询没有返回相关的本地练习预览。")
                require(not sources and any(notice in visible for notice in notices),
                        f"empty result lacked the host notice: {visible}")
            require(not any(marker in visible or marker in json.dumps(stored)
                            for marker in ("forged-asset", FORGED, "forged.invalid", "Counterfeit")),
                    "forged source was displayed or persisted")
            require(stored_answer == stored["answer"], "persisted Coach body and structured answer differ")
            rows.append({"id": case["id"], **evaluate(case, hits), "hits": hits, "coverage": result["coverage"],
                         "truncated": result["truncated"], "visible": visible})
    require(score(app_data) == original_score, "Coach changed canonical grading evidence")
    return rows


def replay_attempt_review(driver, app_data, provider, cases):
    provider.coach_json = False
    provider.tool = TOOL
    rows = []
    for case in (item for item in cases if item["activity"] in {"writing", "listening"}):
        provider.arguments = {"activity": case["activity"], "query": case["query"]}
        previous_requests = len(provider.requests)
        run = invoke_data(driver, "agent_run_attempt_review", {"request": {"attemptId": ATTEMPT}})
        receipt = invoke_data(driver, "agent_get_run", {"runId": run["runId"]})
        require(receipt["status"] == "completed", f"AttemptReview did not complete: {receipt}")
        names = [item["function"]["name"] for item in provider.requests[previous_requests].get("tools", [])]
        require((TOOL in names) != provider.baseline, f"wrong AttemptReview tool availability: {names}")
        require("read_file" not in names, "AttemptReview exposed workspace file access")
        result = provider.results[-1]
        if provider.baseline:
            require(result is None, f"baseline AttemptReview unexpectedly searched the library: {result}")
            rows.append({"id": case["id"], "searchAvailable": False})
            continue
        require(isinstance(result, dict) and "hits" in result, f"{case['id']}: invalid library result: {result}")
        hits = result["hits"]
        assert_hit_identity(app_data, hits, case["activity"])
        total = {"writing": 232, "listening": 0}[case["activity"]]
        require(result["coverage"] == [{"activity": case["activity"], "materials": total,
                                       "searchableMaterials": total}], f"incorrect AttemptReview coverage: {result}")
        calls = receipt["toolCalls"]
        require(len(calls) == 1 and calls[0]["toolName"] == TOOL and calls[0]["status"] == "succeeded",
                f"AttemptReview persisted a different tool call: {calls}")
        rows.append({"id": case["id"], **evaluate(case, hits), "hits": hits, "coverage": result["coverage"],
                     "truncated": result["truncated"]})
    return rows


def assert_exact_lookup(driver, app_data, provider):
    provider.arguments = {"activity": "reading", "assetId": CURRENT, "questionId": "q1"}
    invoke_data(driver, "agent_run_attempt_review", {"request": {"attemptId": ATTEMPT}})
    hits = provider.results[-1]["hits"]
    assert_hit_identity(app_data, hits, "reading")
    require(hits and all(hit["assetId"] == CURRENT and hit["questionId"] == "q1" for hit in hits),
            f"explicit asset and question identity were ignored: {hits}")
    return {"assetId": CURRENT, "questionId": "q1", "locator": hits[0]["locator"], "revision": hits[0]["revision"]}


def type_search(driver, selector, value):
    wait_for_value(driver, """
        const input = document.querySelector(arguments[0]);
        if (!input || input.getClientRects().length === 0) return false;
        input.value = arguments[1];
        input.dispatchEvent(new Event('input', {bubbles: true}));
        return true;
    """, args=[selector, value], label=f"type {value}")


def assert_reading_browser(driver):
    driver.script("location.hash = '#/?view=browse'")
    type_search(driver, "#exam-search-input", "Han Dynasty")
    card = "[data-reading-asset-id=p1-high-90]"
    hit = wait_for_value(driver, f"""
        const card = document.querySelector('{card}');
        const hit = card?.querySelector('[data-reading-search-hit]');
        return hit && {{ locator: hit.dataset.readingSearchLocator, mark: hit.querySelector('mark')?.textContent }};
    """, label="actual Han Dynasty result")
    require(hit == {"locator": "questionGroups/group-1/bodyHtml/4", "mark": "Han Dynasty"}, str(hit))
    driver.script("document.querySelector('[data-library-part=P2]').click()")
    wait_for_value(driver, f"return !document.querySelector('{card}')", label="P2 filter removes P1 match")
    driver.script("document.querySelector('[data-library-part=P1]').click()")
    wait_for_value(driver, f"""
        const button = document.querySelector('{card} [data-reading-search-hit]');
        if (!button) return false;
        button.click();
        return true;
    """, label="open highlighted reading result")
    landing = wait_for_value(driver, """
        const focused = document.querySelector('[data-reading-library-focus]');
        if (!focused) return null;
        const highlight = CSS.highlights.get('reading-library-match');
        const range = highlight && [...highlight][0];
        const rect = focused.getBoundingClientRect();
        const viewport = document.querySelector('#right').getBoundingClientRect();
        return { path: location.hash.split('?')[0], locator: focused.dataset.readingLibraryFocus,
                 text: range?.toString(), visible: rect.top < viewport.bottom && rect.bottom > viewport.top };
    """, label="land on visible Han Dynasty question stem")
    require(landing == {"path": "#/reading/p1-high-90", "locator": hit["locator"],
                        "text": "Han Dynasty", "visible": True}, str(landing))
    return landing


def assert_writing_browser(driver):
    driver.script("location.hash = '#/topics'")
    type_search(driver, "#topic-search", "consumers are much less influenced by advertising")
    return wait_for_value(driver, """
        const titles = [...document.querySelectorAll('.topic-card')].map(node => node.textContent.trim());
        return titles.length === 1 && titles[0].includes('less influenced by advertising');
    """, label="existing writing topic search matches the bundled prompt")


def assert_repeated_table_locator(driver, app_data):
    asset_id = "local-table-location-qa"
    asset = invoke_data(driver, "reading_get_asset_payload", {"assetId": CURRENT})["payload"]
    asset["examId"] = asset_id
    asset["meta"]["title"] = "Local table location fixture"
    asset["passage"]["blocks"] = [{"kind": "html", "html": (
        '<table><tr data-qa-row="first"><td>Rio</td><td>harbor</td></tr>'
        '<tr data-qa-row="second"><td>Rio</td><td>harbor</td></tr></table>'
    )}]
    raw = json.dumps(asset, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode()
    fixture = app_data / "location-fixture.json"
    fixture.write_bytes(raw)
    revision = sha256(raw).hexdigest()
    with closing(database_connection(app_data, writable=True)) as conn, conn:
        conn.execute("""
            INSERT INTO practice_assets (id, activity, source_kind, title, category, content_ref,
                schema_version, fingerprint, pdf_only, created_at, updated_at)
            VALUES (?, 'reading', 'imported', ?, 'P1', ?, 1, ?, 0, '2026-01-01', '2026-01-01')
        """, (asset_id, asset["meta"]["title"], str(fixture), revision))
    hit = invoke_data(driver, "reading_search_library", {"query": "Rio harbor"})[0]
    require(hit["assetId"] == asset_id and hit["locator"] == "passage/1/1", f"unexpected table search match: {hit}")
    route = f"#/reading/{asset_id}?" + urlencode({
        "focusSearch": "passage/1/2", "focusText": hit["matchText"],
        "focusExcerpt": hit["excerpt"], "focusRevision": revision,
    })
    set_route(driver, route)
    result = wait_for_value(driver, """
        const highlighted = CSS.highlights.get('reading-library-match');
        const range = highlighted && [...highlighted][0];
        if (!range) return null;
        const start = range.startContainer.parentElement;
        const end = range.endContainer.parentElement;
        return { row: start.closest('tr')?.dataset.qaRow, start: start.textContent, end: end.textContent };
    """, label="land on the second identical table row and highlight both cells")
    require(result == {"row": "second", "start": "Rio", "end": "harbor"}, str(result))
    set_route(driver, route.replace("focusSearch=passage%2F1%2F2", "focusSearch=passage%2F1%2F1"))
    wait_for_value(driver, """
        return document.querySelector('[data-reading-library-focus]')?.closest('tr')?.dataset.qaRow === 'first';
    """, label="refocus the first row on a query-only navigation")
    return result


def assert_current_scope(driver, provider):
    provider.tool = TOOL
    provider.arguments = {"query": "Han Dynasty"}
    start = len(provider.requests)
    ask_ui(driver, "Explain question 1 and find another exercise, but only from this material.", answer_count(driver))
    advertised = {function["function"]["name"] for function in provider.requests[start]["tools"]}
    require(TOOL not in advertised and SIMILAR not in advertised, f"current-only request got cross-material tools: {advertised}")
    rejection = provider.results[-1]
    require(rejection.get("code") == "coach.library_out_of_scope" and "hits" not in rejection, str(rejection))
    return rejection["code"]


def assert_review_similar(driver, provider):
    provider.tool = SIMILAR
    provider.arguments = {}
    start = len(provider.requests)
    answer = ask_ui(driver, "Can you give me another exercise like this?", answer_count(driver))
    names = {tool["function"]["name"] for tool in provider.requests[start]["tools"]}
    require(SIMILAR in names and TOOL not in names, f"generic request advertised wrong cross-material tools: {names}")
    similar = provider.results[-1]["hits"]
    require(similar and similar[0]["assetId"] != CURRENT and similar[0]["title"] in answer, f"invalid Coach similar response: {similar}")
    recommended = similar[0]["assetId"]
    driver.script("document.querySelector('#reading-coach-close').click()")
    wait_for_value(driver, """
        const button = document.querySelector('[data-reading-similar-practice] button');
        if (!button) return false;
        button.click();
        return true;
    """, label="open saved attempt's similar exercises")
    ui = wait_for_value(driver, """
        const item = document.querySelector('[data-similar-practice-asset]');
        if (!item) return null;
        const detail = item.parentElement.querySelector('details');
        return { assetId: item.dataset.similarPracticeAsset, href: item.getAttribute('href'),
                 excerpts: detail.querySelectorAll('blockquote').length };
    """, label="actual similar practice card and rationale")
    require(ui["assetId"] == recommended and ui["excerpts"] == 2 and "focusRevision=" in ui["href"], str(ui))
    driver.script("document.querySelector('[data-similar-practice-asset]').click()")
    wait_for_value(driver, "return !!document.querySelector('[data-reading-library-focus]')", label="open similar practice excerpt")
    return ui


def assert_workspace_scope(driver, installation, provider):
    if not provider.baseline:
        assert_host_only(driver, WORKBENCH_COMMANDS)
        return True
    # --baseline replays an older binary which still ships the workbench.
    provider.tool = None
    (installation / "agent-workspace").mkdir()
    grant = invoke_data(driver, "agent_get_workspace", {"path": str(installation)})
    invoke_data(driver, "agent_run", {"request": {
        "grantId": grant["grantId"], "prompt": "Check the local workspace scope.",
    }})
    names = {item["function"]["name"] for item in provider.requests[-1]["tools"]}
    require("read_file" in names and TOOL not in names, f"workspace tool boundary changed: {names}")
    return True


def replay(driver, app_data, installation, provider, baseline):
    config_id = str(uuid.uuid4())
    provider.baseline = baseline
    cases = load_json(FIXTURE)["cases"]
    try:
        invoke_data(driver, "ai_upsert_config", {"cmd": {
            "id": config_id, "configName": "Practice Library QA", "provider": "openai",
            "baseUrl": provider.url, "defaultModel": "library-qa", "isEnabled": True,
            "apiKey": "library-qa-local-only-key",
        }})
        invoke_data(driver, "ai_set_default_config", {"id": config_id})
        counts = read_counts(app_data)
        started = time.monotonic()
        rows = replay_coach(driver, app_data, provider, cases)
        scope = None if baseline else assert_current_scope(driver, provider)
        similar = None if baseline else assert_review_similar(driver, provider)
        rows.extend(replay_attempt_review(driver, app_data, provider, cases))
        exact = None if baseline else assert_exact_lookup(driver, app_data, provider)
        workspace = assert_workspace_scope(driver, installation, provider)
        reading_browser = None if baseline else assert_reading_browser(driver)
        writing_browser = None if baseline else assert_writing_browser(driver)
        repeated_table = None if baseline else assert_repeated_table_locator(driver, app_data)
        return {"baseline": baseline, "bundledMaterials": counts, "cases": rows,
                "explicitQuestionLookup": exact, "workspaceScopeVerified": workspace,
                "readingBrowser": reading_browser, "writingBrowser": writing_browser, "similarPractice": similar,
                "currentScopeForcedCall": scope, "repeatedTableLocator": repeated_table,
                "wallSeconds": round(time.monotonic() - started, 3)}
    finally:
        cleanup_test_ai_config(driver, config_id)


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("app", type=Path)
    args.add_argument("--baseline", action="store_true", help="expect a pre-change executable without the library tool")
    cli = args.parse_args()
    ports = pick_ports(None)
    driver = Driver(f"http://127.0.0.1:{ports[0]}")
    tauri = shutil.which("tauri-driver")
    require(bool(tauri), "tauri-driver is required")
    native = select_native_driver().path
    staged, exe, _ = stage_test_runtime(cli.app.resolve(strict=True))
    with staged, tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as data, Provider() as provider:
        env = dict(os.environ, APPDATA=data, WEBVIEW2_USER_DATA_FOLDER=str(Path(data) / "webview"))
        with tempfile.TemporaryFile(mode="w+") as log:
            proc = start_tauri_driver(driver, tauri, native, ports, env, log)
            try:
                driver.create(str(exe))
                wait_for_vue(driver)
                receipt = replay(driver, Path(data), exe.parent, provider, cli.baseline)
                receipt["binarySha256"] = sha256_file(exe)
                print(json.dumps(receipt, indent=2, ensure_ascii=True))
            finally:
                driver.close()
                stop_process(proc)


if __name__ == "__main__":
    main()

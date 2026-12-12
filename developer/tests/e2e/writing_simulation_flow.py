#!/usr/bin/env python3
"""Check shared clock, durable drafts and per-task review through real Vue routes."""
from playwright.sync_api import expect, sync_playwright

from design_system_preview import free_tcp_port, start_dev_server, stop_process, wait_for_server


MOCK = r"""
(() => {
  const topics = [
    ['chart', 'task1', 'bar_chart', 'A chart compares rail journeys'],
    ['education', 'task2', 'education', 'Should schools teach practical skills?']
  ].map(([id, taskType, category, title]) => ({
    id, taskType, category, title,
    titleJson: JSON.stringify({ type: 'doc', content: [
      { type: 'paragraph', content: [{ type: 'text', text: title }] }
    ] })
  }));
  const sessions = {};
  const evaluations = {};
  const attempts = {};
  const startIds = {};
  const chart = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=';
  const epoch = Date.parse('2026-05-10T12:00:00.000Z');
  const origin = performance.now();
  let callbackId = 0;
  window.offsetMs = 0;
  window.simSessions = sessions;
  window.simLog = [];
  const now = () => new Date(epoch + window.offsetMs + performance.now() - origin).toISOString();
  window.simNow = now;
  const ok = data => ({ ok: true, data: structuredClone(data) });
  const fail = (code, message) => ({ ok: false, error: { code, message } });
  const taskList = ['task1', 'task2'];
  const deadline = (start) => new Date(Date.parse(start) + 3600000).toISOString();
  function storedSlot(sessionId, taskType, topicId) {
    const topic = topics.find(row => row.id === topicId && row.taskType === taskType);
    if (!topic) throw Error('Mismatched fixture topic');
    const attemptId = sessionId + '-' + taskType;
    const slot = {
      attemptId, taskType, topicId, title: topic.title, promptText: topic.title,
      status: 'active', revision: 0, wordCount: 0, contentText: '', evaluationId: null,
      chartFacts: taskType === 'task1' ? 'A=20' : null,
      chartImage: taskType === 'task1' ? chart : null
    };
    attempts[attemptId] = slot;
    return slot;
  }
  function update(slot, text) {
    if (slot.contentText !== text) slot.revision += 1;
    slot.contentText = text;
    slot.wordCount = (text.match(/\S+/gu) || []).length;
  }
  function freeze(session, reason) {
    if (session.submittedAt) return;
    session.submittedAt = reason === 'timeout' ? session.deadlineAt : now();
    session.submittedBy = reason;
    for (const task of taskList) {
      session[task].status = session[task].wordCount ? 'submitted' : 'unanswered';
    }
  }
  function expose(session) {
    if (now() >= session.deadlineAt) freeze(session, 'timeout');
    return { ...session, serverNow: now() };
  }
  function savedDraftResponse(session) {
    const snapshot = structuredClone(expose(session));
    for (const task of taskList) delete snapshot[task].chartImage;
    return ok(snapshot);
  }
  window.finishTask1 = () => {
    const slot = Object.values(sessions)[0].task1;
    slot.status = 'completed';
    evaluations[slot.attemptId].status = 'completed';
  };
  window.failTask2 = () => {
    const slot = Object.values(sessions)[0].task2;
    slot.status = 'failed';
    slot.evaluationId = 'evaluation-fixture-task2-old';
    evaluations[slot.attemptId] = { id: slot.evaluationId, status: 'failed', taskType: 'task2' };
  };
  window.__TAURI_INTERNALS__ = {
    transformCallback: () => ++callbackId,
    unregisterCallback() {},
    invoke: async (command, args) => {
      if (command === 'list_settings') return ok([]);
      if (command === 'writing_topic_list') {
        const { taskType, category, limit, offset } = args.query;
        const matches = topics.filter(row => row.taskType === taskType && (!category || row.category === category));
        return ok({ items: matches.slice(offset, offset + limit), limit, offset, total: matches.length });
      }
      if (command.startsWith('writing_simulation_') || command === 'writing_start_evaluation') {
        const payload = command === 'writing_start_evaluation' ? { cmd: args.cmd } : args;
        window.simLog.push({ command, args: structuredClone(payload) });
      }
      if (command === 'writing_simulation_list') {
        const all = Object.values(sessions).reverse().map(expose);
        return ok({ items: all.slice(args.offset, args.offset + args.limit), total: all.length });
      }
      if (command === 'writing_simulation_start') {
        const cmd = args.cmd;
        if (startIds[cmd.requestId]) return ok(expose(sessions[startIds[cmd.requestId]]));
        const id = 'simulation-test-' + (Object.keys(sessions).length + 1);
        const startedAt = now();
        sessions[id] = { id, startedAt, deadlineAt: deadline(startedAt), submittedAt: null, submittedBy: null,
          task1: storedSlot(id, 'task1', cmd.task1TopicId),
          task2: storedSlot(id, 'task2', cmd.task2TopicId) };
        startIds[cmd.requestId] = id;
        return ok(expose(sessions[id]));
      }
      if (command === 'writing_simulation_get') return ok(expose(sessions[args.simulationId]));
      if (command === 'writing_simulation_save') {
        const cmd = args.cmd;
        if (window.holdNextSave) {
          window.holdNextSave = false;
          await new Promise(resolve => { window.resumeSave = resolve; });
        }
        const session = sessions[cmd.simulationId];
        expose(session);
        const slot = session[cmd.taskType];
        if (session.submittedAt) return savedDraftResponse(session);
        if (slot.revision !== cmd.expectedRevision) return fail('writing.simulation_revision_conflict', 'Stale revision');
        update(slot, cmd.contentText);
        return savedDraftResponse(session);
      }
      if (command === 'writing_simulation_submit') {
        const session = sessions[args.cmd.simulationId];
        expose(session);
        if (session.submittedAt) return ok(expose(session));
        const finals = args.cmd.finalDrafts;
        for (const task of taskList) {
          if (session[task].revision !== finals[task].expectedRevision) return fail('writing.simulation_revision_conflict', 'Stale final revision');
        }
        for (const task of taskList) update(session[task], finals[task].contentText);
        freeze(session, 'manual');
        return ok(expose(session));
      }
      if (command === 'writing_start_evaluation') {
        const slot = attempts[args.cmd.attemptId];
        if (!slot.wordCount) return fail('writing.error', 'empty essay');
        slot.evaluationId = 'evaluation-' + slot.attemptId + '-started';
        slot.status = 'reviewing';
        evaluations[slot.attemptId] = { id: slot.evaluationId, status: 'running', taskType: slot.taskType };
        return ok({ evaluationId: slot.evaluationId });
      }
      if (command === 'writing_get_draft') return ok({
        ...attempts[args.attemptId], promptSnapshot: attempts[args.attemptId]?.promptText, mode: 'bank'
      });
      if (command === 'writing_get_evaluation') return ok(evaluations[args.attemptId] || null);
      if (command === 'writing_list_evaluation_events') {
        const found = Object.values(evaluations).find(row => row.id === args.evaluationId);
        return ok(found?.status === 'completed' && !args.afterSequence ? [
          { sequence: 1, eventType: 'completed', evaluationId: found.id, payload: { evaluation: found } }
        ] : []);
      }
      if (command === 'get_history_detail') {
        const slot = attempts[args.attemptId];
        return ok({ summary: { id: slot.attemptId, activity: 'writing', taskType: slot.taskType },
          attempt: { id: slot.attemptId, activity: 'writing', taskType: slot.taskType,
            contentText: slot.contentText, promptSnapshot: slot.promptText, scoreValue: 6 },
          evaluation: { schemaVersion: 5, score: { overall: 6 }, feedback: { annotations: [] } }
        });
      }
      if (command === 'writing_feedback_entries_list' || command === 'vocab_list') return ok([]);
      return ok(null);
    }
  };
})();
"""


def choose_topics(page):
    button = page.get_by_role("button", name="开始模拟", exact=True)
    expect(button).to_be_disabled()
    page.get_by_role("button", name="选择 Task 1 题目").click()
    dialog = page.get_by_role("dialog", name="选择题目")
    dialog.locator(".picker-card").filter(has_text="A chart compares rail journeys").click()
    expect(button).to_be_disabled()
    page.get_by_role("button", name="选择 Task 2 题目").click()
    dialog.locator(".picker-card").filter(has_text="Should schools teach practical skills?").click()
    button.click()
    expect(page.get_by_role("textbox", name="Task 1 草稿")).to_be_visible()


def run_cases(page, url):
    page.add_init_script(MOCK)
    page.goto(f"{url}/#/writing")
    page.get_by_role("link", name="写作全套模拟").click()
    choose_topics(page)
    first = page.get_by_role("textbox", name="Task 1 草稿")
    second = page.get_by_role("textbox", name="Task 2 草稿")
    timer = page.get_by_role("timer")
    expect(page.get_by_role("img", name="Task 1 题目图表")).to_be_visible()
    first.fill("Stored first task.")
    expect(page.get_by_text("草稿已保存", exact=False)).to_be_visible()
    expect(page.get_by_role("img", name="Task 1 题目图表")).to_be_visible()
    page.get_by_role("button", name="Task 2", exact=True).click()
    second.fill("Stored second task.")
    page.get_by_role("link", name="返回模拟记录").click()
    page.evaluate("window.offsetMs = 120000")
    page.get_by_role("link", name="继续模拟").click()
    expect(first).to_have_value("Stored first task.")
    assert timer.inner_text().split(":")[0] in {"57", "58"}
    page.get_by_role("button", name="Task 2", exact=True).click()
    expect(second).to_have_value("Stored second task.")
    expect(page.get_by_role("img", name="Task 1 题目图表")).to_have_count(0)

    page.get_by_role("button", name="Task 1", exact=True).click()
    page.evaluate("window.holdNextSave = true")
    first.fill("Old snapshot in flight.")
    page.wait_for_function("typeof window.resumeSave === 'function'")
    first.fill("Final first task.\nTwo lines.")
    page.get_by_role("button", name="Task 2", exact=True).click()
    second.fill("Final second task.")
    page.get_by_role("button", name="交卷", exact=True).click()
    page.get_by_role("dialog").get_by_role("button", name="确认交卷").click()
    page.evaluate("window.resumeSave()")
    expect(page.get_by_role("heading", name="写作已交卷")).to_be_visible()
    submitted = page.evaluate("window.simLog.find(row => row.command === 'writing_simulation_submit').args.cmd.finalDrafts")
    assert submitted["task1"]["contentText"] == "Final first task.\nTwo lines."
    assert submitted["task1"]["expectedRevision"] >= 2
    assert submitted["task2"]["contentText"] == "Final second task."

    page.get_by_role("button", name="Task 1 开始评测").click()
    expect(page.get_by_role("heading", name="作文评测")).to_be_visible()
    assert "writingSimulation=simulation-test-1" in page.url
    page.evaluate("window.finishTask1()")
    expect(page.get_by_role("heading", name="评测结果")).to_be_visible()
    page.get_by_role("link", name="返回模拟", exact=True).click()
    expect(page.get_by_role("button", name="Task 1 查看结果")).to_be_visible()
    page.evaluate("window.failTask2(); window.dispatchEvent(new Event('focus'));")
    page.get_by_role("button", name="Task 2 重试评测").click()
    expect(page.get_by_role("heading", name="作文评测")).to_be_visible()
    attempts = page.evaluate("window.simLog.filter(row => row.command === 'writing_start_evaluation').map(row => row.args.cmd)")
    assert attempts[0]["attemptId"] == "simulation-test-1-task1"
    assert attempts[0]["idempotencyKey"] == "simulation-simulation-test-1-task1"
    assert attempts[1]["retryOf"] == "evaluation-fixture-task2-old"
    page.get_by_role("link", name="返回模拟", exact=True).click()

    page.get_by_role("link", name="返回模拟记录").click()
    choose_topics(page)
    first.fill("Written and saved before time.")
    page.wait_for_function("window.simSessions['simulation-test-2'].task1.wordCount > 0")
    page.get_by_role("button", name="Task 2", exact=True).click()
    page.evaluate("""
      () => {
        const input = document.querySelector('.simulation-textarea');
        input.value = 'Unsaved late words.';
        input.dispatchEvent(new Event('input', { bubbles: true }));
        window.offsetMs += 3601000;
        window.dispatchEvent(new Event('focus'));
      }
    """)
    expect(page.get_by_role("heading", name="写作已交卷")).to_be_visible()
    expect(page.get_by_text("时间已到，已提交到时前保存的两篇草稿。")).to_be_visible()
    expect(page.get_by_role("button", name="Task 2 开始评测")).to_have_count(0)
    assert page.evaluate("window.simSessions['simulation-test-2'].task2.contentText") == ""
    assert page.evaluate("window.simLog.filter(row => row.command === 'writing_simulation_submit').length") == 1


def run_concurrency_cases(page, url):
    page.add_init_script(MOCK)
    page.goto(f"{url}/#/writing")
    page.get_by_role("link", name="写作全套模拟").click()
    choose_topics(page)
    first = page.get_by_role("textbox", name="Task 1 草稿")
    second = page.get_by_role("textbox", name="Task 2 草稿")
    submit = page.get_by_role("button", name="交卷", exact=True)

    page.evaluate("""() => {
      const editor = document.querySelector('.simulation-textarea');
      editor.value = 'Unsaved local Task 1 text';
      editor.dispatchEvent(new Event('input', { bubbles: true }));
      const remote = Object.values(window.simSessions)[0].task1;
      Object.assign(remote, { revision: 1, contentText: 'Saved in the other window', wordCount: 5 });
      window.dispatchEvent(new Event('focus'));
    }""")
    use_saved = page.get_by_role("button", name="使用 Task 1 的已保存草稿")
    expect(use_saved).to_be_visible()
    expect(first).to_have_value("Unsaved local Task 1 text")
    expect(submit).to_be_disabled()
    use_saved.click()
    expect(first).to_have_value("Saved in the other window")
    assert page.evaluate("window.simLog.filter(row => row.command === 'writing_simulation_save').length") == 0

    page.evaluate("window.holdNextSave = true")
    first.fill("Task 1 save in flight")
    page.wait_for_function("typeof window.resumeSave === 'function'")
    page.get_by_role("button", name="Task 2", exact=True).click()
    second.fill("Unsaved local Task 2 text")
    page.evaluate("""() => {
      const remote = Object.values(window.simSessions)[0].task2;
      Object.assign(remote, { revision: 1, contentText: 'Remote Task 2 text', wordCount: 4 });
      window.resumeSave();
    }""")
    save_local = page.get_by_role("button", name="保存 Task 2 的当前输入")
    expect(save_local).to_be_visible()
    expect(second).to_have_value("Unsaved local Task 2 text")
    expect(submit).to_be_disabled()
    expect(page.get_by_text("查看 Task 2 的已保存草稿")).to_be_visible()
    assert page.evaluate("window.simLog.filter(row => row.args?.cmd?.taskType === 'task2').length") == 0
    save_local.click()
    page.wait_for_function("Object.values(window.simSessions)[0].task2.revision === 2")
    assert page.evaluate("Object.values(window.simSessions)[0].task2.contentText") == "Unsaved local Task 2 text"
    assert page.evaluate("window.simLog.find(row => row.args?.cmd?.taskType === 'task2').args.cmd.expectedRevision") == 1

    submit.click()
    expect(page.get_by_role("dialog").get_by_role("button", name="确认交卷")).to_be_visible()
    page.evaluate("""() => {
      const remote = Object.values(window.simSessions)[0].task2;
      Object.assign(remote, { revision: 3, contentText: 'Task 2 changed again remotely', wordCount: 5 });
      const editor = document.querySelector('.simulation-textarea');
      editor.value = 'Conflicting manual submission';
      editor.dispatchEvent(new Event('input', { bubbles: true }));
      document.querySelector('[role="dialog"] .btn-primary').click();
    }""")
    expect(save_local).to_be_visible()
    expect(second).to_have_value("Conflicting manual submission")
    assert page.evaluate("Object.values(window.simSessions)[0].submittedAt") is None
    assert page.evaluate("Object.values(window.simSessions)[0].task2.contentText") == "Task 2 changed again remotely"
    actual = page.evaluate("window.simLog.find(row => row.command === 'writing_simulation_submit').args.cmd.finalDrafts")
    assert actual["task2"]["expectedRevision"] == 2


def run_deadline_save_case(page, url):
    page.add_init_script(MOCK)
    page.goto(f"{url}/#/writing/simulation")
    choose_topics(page)
    page.evaluate("""() => {
      const session = Object.values(window.simSessions)[0];
      window.offsetMs += Date.parse(session.deadlineAt) - Date.parse(window.simNow()) - 950;
      window.dispatchEvent(new Event('focus'));
    }""")
    expect(page.get_by_role("timer")).to_have_text("00:01")
    page.evaluate("""() => {
      const original = window.setTimeout.bind(window);
      window.setTimeout = (fn, delay, ...args) => original(fn, delay === 300 ? 10000 : delay, ...args);
      const editor = document.querySelector('.simulation-textarea');
      editor.value = 'Final edit before the deadline.';
      editor.dispatchEvent(new Event('input', { bubbles: true }));
    }""")
    page.wait_for_function("""Object.values(window.simSessions)[0].task1.contentText === 'Final edit before the deadline.'""")
    expect(page.get_by_role("heading", name="写作已交卷")).to_be_visible()
    assert page.evaluate("Object.values(window.simSessions)[0].submittedBy") == "timeout"


def run_leave_during_save_case(page, url):
    page.add_init_script(MOCK)
    page.goto(f"{url}/#/writing/simulation")
    choose_topics(page)
    editor = page.get_by_role("textbox", name="Task 1 草稿")
    editor.fill("The version I want to keep.")
    page.wait_for_function("""Object.values(window.simSessions)[0].task1.contentText === 'The version I want to keep.'""")
    page.evaluate("window.holdNextSave = true")
    editor.fill("A temporary edit.")
    page.wait_for_function("typeof window.resumeSave === 'function'")
    editor.fill("The version I want to keep.")
    page.get_by_role("link", name="返回模拟记录").click()
    page.evaluate("() => new Promise(resolve => requestAnimationFrame(() => resolve()))")
    expect(editor).to_be_visible()
    page.evaluate("window.resumeSave()")
    expect(page.get_by_role("link", name="继续模拟")).to_be_visible()
    assert page.evaluate("Object.values(window.simSessions)[0].task1.contentText") == "The version I want to keep."


def main():
    port = free_tcp_port()
    url = f"http://127.0.0.1:{port}"
    server = start_dev_server(port)
    try:
        wait_for_server(server, url)
        with sync_playwright() as playwright:
            with playwright.chromium.launch(headless=True) as browser:
                run_cases(browser.new_page(), url)
                run_concurrency_cases(browser.new_page(), url)
                run_deadline_save_case(browser.new_page(), url)
                run_leave_during_save_case(browser.new_page(), url)
    finally:
        stop_process(server)
    print("Two-task writing simulation passed in Compose.")


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Exercise persisted writing notes and revisions against the Vite Tauri fixture."""
from playwright.sync_api import expect, sync_playwright

from writing_result_visual_check import mock_vite


FIRST = "writing-review-task2"
LEGACY = "writing-review-legacy"
ORIGINAL = "Intro 😊  words.\n\nNext sentence."
QUOTE = "😊  words.\n\nNext"

MOCK = """
(() => {
  const first = 'writing-review-task2';
  const original = 'Intro 😊  words.\\n\\nNext sentence.';
  const byAttempt = JSON.parse(sessionStorage.getItem('writing-feedback-fixture') || '{}');
  const persist = () => sessionStorage.setItem('writing-feedback-fixture', JSON.stringify(byAttempt));
  const ok = data => ({ ok: true, data });
  const conflict = { ok: false, error: { code: 'writing.feedback_conflict', message: 'Other edit' } };
  let installed;
  window.feedbackWrites = [];
  window.feedbackDeletes = [];
  window.mockExternalNote = (attemptId, body) => {
    byAttempt[attemptId] = byAttempt[attemptId].flatMap(entry => {
      if (entry.kind !== 'note') return [entry];
      return body === null ? [] : [{ ...entry, body, revision: entry.revision + 1 }];
    });
    persist();
  };
  Object.defineProperty(window, '__TAURI_INTERNALS__', {
    configurable: true,
    get: () => installed,
    set(internals) {
      installed = internals;
      const invoke = internals.invoke.bind(internals);
      internals.invoke = async (command, args) => {
        if (command === 'writing_feedback_entries_list') {
          const entries = structuredClone(byAttempt[args.attemptId] || []);
          if (window.holdList === args.attemptId) {
            window.holdList = '';
            await new Promise(resolve => { window.resumeList = resolve; });
          }
          return ok(entries);
        }
        if (command === 'writing_feedback_entry_save') {
          const cmd = args.cmd;
          window.feedbackWrites.push(structuredClone(cmd));
          const previous = (byAttempt[cmd.attemptId] || []).find(item => item.id === cmd.id);
          if (previous?.body === cmd.body && JSON.stringify(previous.anchor) === JSON.stringify(cmd.anchor)) return ok(previous);
          if (previous?.revision !== cmd.expectedRevision) return conflict;
          const { expectedRevision, ...fields } = cmd;
          const saved = { ...fields, revision: (expectedRevision || 0) + 1,
            createdAt: '2026-12-04T15:30:00Z', updatedAt: '2026-12-04T15:30:00Z' };
          byAttempt[cmd.attemptId] = [saved, ...(byAttempt[cmd.attemptId] || []).filter(item => item.id !== cmd.id)];
          persist();
          if (window.holdSave) {
            window.holdSave = false;
            await new Promise(resolve => { window.resumeSave = resolve; });
          }
          return ok(saved);
        }
        if (command === 'writing_feedback_entry_delete') {
          const previous = byAttempt[args.attemptId] || [];
          const entry = previous.find(item => item.id === args.entryId);
          window.feedbackDeletes.push(structuredClone(args));
          if (entry && args.expectedRevision !== entry.revision) return conflict;
          byAttempt[args.attemptId] = previous.filter(item => item.id !== args.entryId);
          persist();
          return ok(previous.length !== byAttempt[args.attemptId].length);
        }
        const response = await invoke(command, args);
        if (command === 'get_history_detail' && args.attemptId === first && response?.ok) {
          const result = structuredClone(response);
          result.data.attempt.contentText = original;
          result.data.evaluation.feedback.annotations = [{
            id: 1, quote: 'words', start: original.indexOf('words'), end: original.indexOf('words') + 5,
            kind: 'word_choice', polarity: 'issue', note: 'Fixture mark'
          }];
          return result;
        }
        return response;
      };
    }
  });
})();
"""

SELECT_QUOTE = """
([start, end]) => {
  const root = document.querySelector('.annotated-essay');
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const range = document.createRange();
  let offset = 0, foundStart = false;
  while (walker.nextNode()) {
    const node = walker.currentNode;
    const next = offset + node.data.length;
    if (!foundStart && start < next) {
      range.setStart(node, start - offset);
      foundStart = true;
    }
    if (foundStart && end <= next) {
      range.setEnd(node, end - offset);
      const selection = getSelection();
      selection.removeAllRanges();
      selection.addRange(range);
      return range.toString();
    }
    offset = next;
  }
}
"""


def run_cases(page, url):
    page.add_init_script(MOCK)
    page.goto(f"{url}/#/result/{FIRST}")
    panel = page.locator("[data-writing-personal-feedback]")
    save = panel.get_by_role("button", name="保存", exact=True)
    essay = page.locator(".annotated-essay")
    expect(essay.locator(".essay-mark")).to_have_count(1)
    assert essay.text_content() == ORIGINAL
    score = page.locator("[data-writing-score] .score-total")
    original_score = score.text_content()
    count_utf16 = lambda text: len(text.encode("utf-16-le")) // 2
    start = count_utf16("Intro ")
    end = start + count_utf16(QUOTE)
    assert page.evaluate(SELECT_QUOTE, [start, end]) == QUOTE
    panel.get_by_role("button", name="为选区写笔记").click()
    assert panel.locator("form blockquote").text_content() == QUOTE
    body = "  Keep this phrase.\n\nKeep the spacing.  "
    panel.get_by_label("笔记内容").fill(body)
    save.click()
    note = panel.locator('[data-feedback-kind="note"]')
    expect(note).to_have_count(1)
    assert page.evaluate("window.feedbackWrites[0].anchor") == {"start": start, "end": end, "quote": QUOTE}
    assert page.evaluate("window.feedbackWrites[0].body") == body
    assert page.evaluate("'expectedRevision' in window.feedbackWrites[0]") is False

    panel.get_by_role("button", name="用原文起稿").click()
    revision = panel.get_by_label("修订正文")
    expect(revision).to_have_value(ORIGINAL)
    revision.fill("Independent revision.\nSecond line.")
    save.click()
    revision_card = panel.locator('[data-feedback-kind="revision"]')
    revision_card.get_by_role("button", name="对照原稿").click()
    comparison = revision_card.locator(".feedback-compare")
    assert comparison.locator(".feedback-body").all_text_contents() == [ORIGINAL, "Independent revision.\nSecond line."]
    revision_card.get_by_role("button", name="编辑", exact=True).click()
    revision.fill("Revision edited.")
    save.click()
    expect(revision_card).to_contain_text("Revision edited.")
    assert essay.text_content() == ORIGINAL
    assert score.text_content() == original_score
    assert page.evaluate("'anchor' in window.feedbackWrites.at(-1)") is False
    assert page.evaluate("window.feedbackWrites.at(-1).expectedRevision") == 1

    page.reload()
    expect(revision_card).to_contain_text("Revision edited.")
    expect(note).to_have_count(1)
    note.get_by_role("button", name="删除", exact=True).click()
    note.get_by_role("button", name="确认删除").click()
    expect(note).to_have_count(0)

    page.evaluate("(id) => { window.holdList = id; }", LEGACY)
    page.evaluate("(id) => { location.hash = '/result/' + id; }", LEGACY)
    page.wait_for_function("typeof window.resumeList === 'function'")
    page.evaluate("(id) => { location.hash = '/result/' + id; }", FIRST)
    expect(revision_card).to_contain_text("Revision edited.")
    page.evaluate("window.resumeList(); new Promise(requestAnimationFrame)")
    expect(revision_card).to_contain_text("Revision edited.")

    page.evaluate("(id) => { location.hash = '/result/' + id; }", LEGACY)
    expect(revision_card).to_have_count(0)
    panel.get_by_role("button", name="新建笔记", exact=True).click()
    panel.get_by_label("笔记内容").fill(" \n ")
    save.click()
    expect(panel.get_by_role("alert")).to_have_text("请输入笔记内容。")
    panel.get_by_label("笔记内容").fill("字" * 21846)
    save.click()
    expect(panel.get_by_role("alert")).to_contain_text("内容超过 64 KiB")
    panel.get_by_label("笔记内容").fill("Legacy freeform note")
    save.click()
    expect(note).to_contain_text("Legacy freeform note")
    assert page.evaluate("window.feedbackWrites.at(-1).attemptId") == LEGACY
    assert page.evaluate("'anchor' in window.feedbackWrites.at(-1)") is False

    panel.get_by_role("button", name="空白修订").click()
    expect(revision).to_have_value("")
    panel.get_by_role("button", name="取消", exact=True).click()

    page.evaluate("(id) => { location.hash = '/result/' + id; }", FIRST)
    expect(revision_card).to_contain_text("Revision edited.")
    page.evaluate("window.holdSave = true")
    panel.get_by_role("button", name="新建笔记", exact=True).click()
    panel.get_by_label("笔记内容").fill("Late note from the first essay")
    save.click()
    page.wait_for_function("typeof window.resumeSave === 'function'")
    page.evaluate("(id) => { location.hash = '/result/' + id; }", LEGACY)
    expect(note).to_contain_text("Legacy freeform note")
    page.evaluate("window.resumeSave(); new Promise(requestAnimationFrame)")
    expect(note).to_have_count(1)
    expect(note).to_contain_text("Legacy freeform note")

    note.get_by_role("button", name="编辑", exact=True).click()
    pending = panel.get_by_label("笔记内容")
    pending.fill("Unsubmitted local edits.")
    page.evaluate("(id) => window.mockExternalNote(id, 'Newer note from another window.')", LEGACY)
    save.click()
    expect(panel.get_by_role("alert")).to_contain_text("正在编辑的文字仍保留")
    expect(pending).to_have_value("Unsubmitted local edits.")
    expect(note).to_contain_text("Legacy freeform note")
    expect(save).to_be_disabled()
    panel.get_by_role("button", name="重读最新记录").click()
    expect(note).to_contain_text("Newer note from another window.")
    expect(pending).to_have_value("Unsubmitted local edits.")
    save.click()
    expect(note).to_contain_text("Unsubmitted local edits.")
    assert page.evaluate("window.feedbackWrites.at(-1).expectedRevision") == 2

    note.get_by_role("button", name="编辑", exact=True).click()
    pending.fill("Text kept after remote deletion.")
    page.evaluate("(id) => window.mockExternalNote(id, null)", LEGACY)
    save.click()
    expect(panel.get_by_role("alert")).to_contain_text("正在编辑的文字仍保留")
    old_id = page.evaluate("window.feedbackWrites.at(-1).id")
    panel.get_by_role("button", name="重读最新记录").click()
    expect(note).to_have_count(0)
    expect(pending).to_have_value("Text kept after remote deletion.")
    expect(save).to_be_disabled()
    panel.get_by_role("button", name="另存为新笔记").click()
    save.click()
    expect(note).to_contain_text("Text kept after remote deletion.")
    assert page.evaluate("window.feedbackWrites.at(-1).id") != old_id
    assert page.evaluate("'expectedRevision' in window.feedbackWrites.at(-1)") is False

    page.evaluate("(id) => window.mockExternalNote(id, 'New revision before deletion.')", LEGACY)
    note.get_by_role("button", name="删除", exact=True).click()
    note.get_by_role("button", name="确认删除").click()
    expect(panel.get_by_role("alert")).to_contain_text("重读后决定是否删除")
    expect(note).to_contain_text("Text kept after remote deletion.")
    panel.get_by_role("button", name="重读最新记录").click()
    expect(note).to_contain_text("New revision before deletion.")
    note.get_by_role("button", name="删除", exact=True).click()
    note.get_by_role("button", name="确认删除").click()
    expect(note).to_have_count(0)
    assert page.evaluate("window.feedbackDeletes.slice(-2).map(item => item.expectedRevision)") == [1, 2]


def main():
    with mock_vite() as url, sync_playwright() as playwright:
        with playwright.chromium.launch(headless=True) as browser:
            run_cases(browser.new_page(), url)
    print("Writing notes and revisions passed in the result page.")


if __name__ == "__main__":
    main()

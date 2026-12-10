#!/usr/bin/env python3
"""Verify category-scoped writing topic draws through the Compose UI."""
from playwright.sync_api import expect, sync_playwright

from design_system_preview import free_tcp_port, start_dev_server, stop_process, wait_for_server


MOCK_SCRIPT = """
(() => {
  function topic(id, taskType, category, title) {
    return {
      id, taskType, category,
      titleJson: JSON.stringify({ type: 'doc', content: [
        { type: 'paragraph', content: [{ type: 'text', text: title }] }
      ] })
    };
  }
  const topics = Array.from({ length: 503 }, (_, index) =>
    topic('education-' + index, 'task2', 'education', 'Education essay ' + (index + 1)));
  topics.push(topic('technology', 'task2', 'technology', 'Single technology essay'));
  topics.push(topic('bars', 'task1', 'bar_chart', 'The bar chart compares exports'));
  const ok = data => ({ ok: true, data });
  Math.random = () => 0.999999;
  window.drawQueries = [];
  window.__TAURI_INTERNALS__ = {};
  window.__TAURI__ = { core: { invoke: async (command, args) => {
    if (command === 'writing_topic_list') {
      const { taskType, category, search, limit, offset } = args.query;
      const matches = topics.filter(item => item.taskType === taskType
        && (!category || item.category === category)
        && (!search || item.titleJson.toLowerCase().includes(search.toLowerCase())));
      if (limit === 1) {
        window.drawQueries.push(args.query);
        if (window.holdEducation && category === 'education') {
          await new Promise(resolve => { window.releaseEducation = resolve; });
          window.holdEducation = false;
        }
      }
      return ok({ items: matches.slice(offset, offset + limit), total: matches.length, offset, limit });
    }
    if (command === 'list_settings') return ok([]);
    return ok(null);
  } } };
})();
"""


def open_picker(page):
    page.locator("#topic-picker-trigger").click()
    dialog = page.get_by_role("dialog", name="选择题目")
    expect(dialog).to_be_visible()
    return dialog


def run_cases(page, url):
    page.add_init_script(MOCK_SCRIPT)
    page.goto(url + "/#/writing")
    page.get_by_role("button", name="从题库选择", exact=True).click()
    editor = page.locator(".essay-input")
    prompt = page.locator(".prompt-selected .prompt-text")
    editor.fill("Keep this text across topic draws.")
    dialog = open_picker(page)
    draw = dialog.get_by_role("button", name="按分类抽题")
    category = dialog.get_by_role("combobox", name="题目分类")
    expect(draw).to_be_disabled()
    assert page.evaluate("window.drawQueries.length") == 0

    category.select_option("environment")
    draw.click()
    expect(dialog.get_by_text("当前分类下没有可抽取的题目。", exact=True)).to_be_visible()

    category.select_option("education")
    draw.click()
    expect(dialog).not_to_be_visible()
    expect(prompt).to_have_text("Education essay 503")
    assert page.evaluate("window.drawQueries.map(query => query.offset)") == [0, 0, 502]
    expect(editor).to_have_value("Keep this text across topic draws.")

    dialog = open_picker(page)
    dialog.get_by_role("searchbox").fill("no visible cards")
    expect(dialog.get_by_text("没有匹配的题目")).to_be_visible()
    dialog.get_by_role("button", name="按分类抽题").click()
    expect(dialog).not_to_be_visible()
    expect(prompt).to_have_text("Education essay 503")
    assert page.evaluate("window.drawQueries.at(-1)") == {
        "taskType": "task2", "category": "education", "difficulty": None,
        "search": None, "limit": 1, "offset": 502,
    }

    dialog = open_picker(page)
    page.evaluate("window.holdEducation = true")
    dialog.get_by_role("button", name="按分类抽题").click()
    page.wait_for_function("typeof window.releaseEducation === 'function'")
    dialog.get_by_role("combobox", name="题目分类").select_option("technology")
    page.evaluate("window.releaseEducation()")
    expect(dialog.get_by_role("button", name="Single technology essay", exact=False)).to_be_visible()
    dialog.get_by_role("button", name="按分类抽题").click()
    expect(dialog).not_to_be_visible()
    expect(prompt).to_have_text("Single technology essay")
    expect(editor).to_have_value("Keep this text across topic draws.")

    dialog = open_picker(page)
    dialog.get_by_role("combobox", name="题目分类").select_option("education")
    page.evaluate("window.holdEducation = true; window.releaseEducation = undefined")
    dialog.get_by_role("button", name="按分类抽题").click()
    page.wait_for_function("typeof window.releaseEducation === 'function'")
    dialog.get_by_role("button", name="关闭", exact=True).click()
    expect(dialog).not_to_be_visible()
    page.evaluate("window.releaseEducation()")
    expect(prompt).to_have_text("Single technology essay")
    expect(editor).to_have_value("Keep this text across topic draws.")

    page.get_by_role("button", name="Task 1", exact=True).click()
    dialog = open_picker(page)
    dialog.get_by_role("combobox", name="题目分类").select_option("bar_chart")
    dialog.get_by_role("button", name="按分类抽题").click()
    expect(dialog).not_to_be_visible()
    expect(prompt).to_have_text("The bar chart compares exports")
    assert page.evaluate("window.drawQueries.at(-1).taskType") == "task1"


def main():
    port = free_tcp_port()
    url = f"http://127.0.0.1:{port}"
    server = start_dev_server(port)
    try:
        wait_for_server(server, url)
        with sync_playwright() as playwright:
            with playwright.chromium.launch(headless=True) as browser:
                run_cases(browser.new_page(), url)
    finally:
        stop_process(server)
    print("Writing topic draws passed in Compose.")


if __name__ == "__main__":
    main()

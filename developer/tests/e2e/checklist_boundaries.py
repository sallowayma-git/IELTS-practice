"""Checklist transitions against a delayed in-memory IPC implementation."""
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

from design_system_preview import free_tcp_port, start_dev_server, stop_process, wait_for_server
from settings_modal_visual_check import install_tauri_mock


MOCK = (Path(__file__).resolve().parents[1] / "dev-mock" / "checklist.js").read_text(encoding="utf8")
IPC = r"""
(() => {
  const qa = window.checklistQa = { sent: [], hold: '', release: null }
  window.__TAURI_INTERNALS__ = {
    async invoke(command, args) {
      if (command !== 'checklist') return window.__TAURI__.core.invoke(command, args)
      const { createChecklist } = await import('/__checklist_qa.js')
      qa.model ??= createChecklist((code, message) => ({ code, message }))
      const { action } = args
      qa.sent.push(action)
      if (qa.hold === action.kind) {
        qa.hold = ''
        const ok = await new Promise(resolve => { qa.release = resolve })
        qa.release = null
        if (!ok) return { ok: false, error: { code: 'test.failure', message: 'Write failed' } }
      }
      try {
        return { ok: true, data: qa.model.run(args) }
      } catch (error) {
        return { ok: false, error }
      }
    }
  }
})()
"""


def prepare(page, url):
    install_tauri_mock(page)
    page.route("**/__checklist_qa.js", lambda route: route.fulfill(
        content_type="text/javascript", body=MOCK.replace("../../../apps/writing-vue/src/", "/src/")))
    page.add_init_script(IPC)
    page.clock.install()
    page.goto(url + "/#/checklist?view=inbox")
    expect(page.locator("[data-checklist-page] .cl-row").first).to_be_visible()
    page.evaluate("""async () => {
      const { useChecklist } = await import('/src/modules/checklist/useChecklist.js')
      const qa = checklistQa
      qa.store = useChecklist()
      qa.sent = []
      qa.daily = (await qa.store.add({ title: 'Daily', repeat: '1234567' })).createdId
      qa.task = () => qa.store.findTask(qa.daily)
      qa.original = qa.task().occurrence
      qa.requests = kind => qa.sent.filter(action => action.kind === kind)
    }""")


def daily_row(page):
    key = page.evaluate("checklistQa.daily")
    return page.locator(f'.cl-groups [data-study-id="{key}"]')


def expect_one_completion(page):
    page.wait_for_function("checklistQa.task().occurrence !== checklistQa.original")
    assert page.evaluate("""() => {
      const qa = checklistQa
      const next = new Date(qa.store.today + 'T00:00Z')
      next.setUTCDate(next.getUTCDate() + 1)
      return qa.requests('complete').length === 1 && qa.requests('complete')[0].occurrence === qa.original
        && qa.task().dueDate === next.toISOString().slice(0,10) && qa.task().status === 'open'
    }""")


def check_double_click(page):
    row = daily_row(page)
    row.locator(".cl-row__main").click()
    detail = page.locator("[data-task-detail] .cl-check").first
    expect(detail).to_be_enabled()
    page.evaluate("checklistQa.hold = 'complete'")
    row.locator(".cl-check").evaluate("button => { button.click(); button.click() }")
    page.wait_for_function("!!checklistQa.release")
    expect(row.locator(".cl-check")).to_be_disabled()
    expect(row.locator(".cl-more")).to_be_disabled()
    expect(detail).to_be_disabled()
    page.evaluate("checklistQa.release(true)")
    expect(detail).to_be_enabled()
    expect_one_completion(page)


def check_pause_complete_resume(page):
    daily_row(page).locator(".cl-row__main").click()
    page.locator("[data-detail-focus]").click()
    pause = page.locator("[data-focus-pause]")
    expect(pause).to_be_visible()
    page.clock.fast_forward(61000)
    pause.click()
    page.wait_for_function("checklistQa.task().focusSeconds === 60")
    page.evaluate("checklistQa.hold = 'complete'")
    finish = page.locator("[data-focus-complete]")
    finish.click()
    page.wait_for_function("!!checklistQa.release")
    expect(pause).to_be_disabled()
    expect(finish).to_be_disabled()
    page.evaluate("checklistQa.release(true)")
    expect(pause).to_be_enabled()
    expect_one_completion(page)
    pause.click()
    page.clock.fast_forward(61000)
    pause.click()
    page.evaluate("checklistQa.store.load()")
    assert page.evaluate("""() => {
      const qa = checklistQa
      return qa.requests('focus').length === 1 && qa.requests('focus')[0].occurrence === qa.original
        && qa.task().focusSeconds === 0
        && qa.store.tasks.some(task => task.title === 'Daily' && task.status === 'done' && task.focusSeconds === 60)
    }""")


def check_stale_clock(page):
    daily_row(page).locator(".cl-row__main").click()
    page.locator("[data-detail-focus]").click()
    page.locator("[data-focus-pause]").click()
    # Another client moves the task before the old timer submits.
    page.evaluate("""() => {
      const qa = checklistQa
      qa.model.run({ action: { kind: 'skipCycle', id: qa.daily, occurrence: qa.original } })
    }""")
    page.locator("[data-focus-complete]").click()
    expect(page.locator("[data-focus-complete]")).to_have_count(0)
    expect(page.locator(".clock-title b")).to_have_count(0)
    expect_one_completion(page)
    page.locator("[data-focus-end]").click()
    expect(page.locator(".cl-error")).to_be_visible()
    expect(daily_row(page).locator(".cl-check")).to_be_enabled()
    page.locator(".cl-error button").click()
    expect(page.locator(".cl-error")).to_have_count(0)


def main():
    port = free_tcp_port()
    url = f"http://127.0.0.1:{port}"
    server = start_dev_server(port)
    try:
        wait_for_server(server, url)
        with sync_playwright() as pw, pw.chromium.launch() as browser:
            for check in (check_double_click, check_pause_complete_resume, check_stale_clock):
                page = browser.new_page(reduced_motion="reduce", viewport={"width": 1440, "height": 900})
                errors = []
                page.on("pageerror", lambda exc: errors.append(str(exc)))
                try:
                    prepare(page, url)
                    check(page)
                    assert not errors, errors
                finally:
                    page.close()
    finally:
        stop_process(server)


if __name__ == "__main__":
    main()

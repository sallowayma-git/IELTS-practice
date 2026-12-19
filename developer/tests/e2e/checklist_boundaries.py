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


def prepare(page, url, *, real_clock=False):
    install_tauri_mock(page)
    page.route("**/__checklist_qa.js", lambda route: route.fulfill(
        content_type="text/javascript", body=MOCK.replace("../../../apps/writing-vue/src/", "/src/")))
    page.add_init_script(IPC)
    if not real_clock:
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
    # On a fast host the native second click may arrive after the new date is visible.
    detail.evaluate("node => node.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 2 }))")
    page.evaluate("checklistQa.store.load()")
    expect_one_completion(page)
    detail.press("Space")
    page.wait_for_function("checklistQa.requests('complete').length === 2")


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


def remove_row(page, row):
    row.click(button="right")
    page.locator('[data-menu="delete"]').click()
    expect(page.locator("[data-checklist-toast] button")).to_be_visible()
    return page.evaluate("checklistQa.store.removal.token")


def check_undo_boundary(page):
    row = daily_row(page)
    first = remove_row(page, row)
    page.locator("[data-checklist-toast] button").click()
    expect(row).to_be_visible()
    page.clock.fast_forward(5100)
    assert page.evaluate("checklistQa.requests('remove').length === 0")
    page.evaluate("checklistQa.hold = 'remove'")
    second = remove_row(page, row)
    assert not page.evaluate("token => checklistQa.store.undoRemove(token)", first)
    page.clock.fast_forward(5100)
    page.wait_for_function("!!checklistQa.release")
    expect(page.locator("[data-checklist-toast]")).to_have_count(0)
    assert not page.evaluate("token => checklistQa.store.undoRemove(token)", second)
    expect(row).to_have_count(0)
    page.evaluate("checklistQa.release(true)")
    page.evaluate("checklistQa.store.load()")
    expect(row).to_have_count(0)
    assert page.evaluate("checklistQa.requests('remove').length === 1")
    page.evaluate("""() => {
      const qa = checklistQa
      qa.store.remove(qa.store.tasks.find(task => task.listId === 'inbox'))
      window.dispatchEvent(new Event('pagehide'))
      window.dispatchEvent(new Event('pagehide'))
    }""")
    expect(page.locator("[data-checklist-toast]")).to_have_count(0)
    page.clock.fast_forward(5100)
    page.evaluate("checklistQa.store.load()")
    assert page.evaluate("checklistQa.requests('remove').length === 2")


def check_second_delete(page):
    second_id = page.evaluate("async () => (await checklistQa.store.add({ title: 'Second' })).createdId")
    second = page.locator(f'.cl-groups [data-study-id="{second_id}"]')
    page.evaluate("checklistQa.hold = 'remove'")
    first_token = remove_row(page, daily_row(page))
    remove_row(page, second)
    page.wait_for_function("!!checklistQa.release")
    expect(page.locator("[data-checklist-toast]")).to_contain_text("Second")
    assert not page.evaluate("token => checklistQa.store.undoRemove(token)", first_token)
    expect(second).to_have_count(0)
    expect(daily_row(page)).to_have_count(0)
    page.evaluate("checklistQa.release(false)")
    expect(daily_row(page)).to_be_visible()
    expect(page.locator(".cl-error")).to_contain_text("Daily")
    expect(page.locator("[data-checklist-toast]")).to_contain_text("Second")
    page.locator("[data-checklist-toast] button").click()
    page.clock.fast_forward(5100)
    expect(second).to_be_visible()
    assert page.evaluate("checklistQa.requests('remove').length === 1")


def check_calendar_delete_queue(page):
    page.evaluate("""async () => {
      const qa = checklistQa
      qa.second = (await qa.store.add({ title: 'Second', dueDate: qa.store.today })).createdId
      qa.child = (await qa.store.add({ title: 'Part', parentId: qa.daily, dueDate: qa.store.today })).createdId
      qa.hold = 'remove'
      location.hash = '#/checklist?calendar=day'
    }""")
    first, second, child = [
        page.locator(f'[data-cal-item="{key}"]')
        for key in page.evaluate("[checklistQa.daily, checklistQa.second, checklistQa.child]")
    ]
    expect(child).to_be_visible()
    remove_row(page, first)
    expect(child).to_have_count(0)
    remove_row(page, second)
    page.wait_for_function("!!checklistQa.release")
    page.clock.fast_forward(5100)
    expect(page.locator("[data-checklist-toast]")).to_have_count(0)
    expect(second).to_have_count(0)
    page.evaluate("checklistQa.release(false)")
    page.wait_for_function("checklistQa.requests('remove').length === 2")
    expect(first).to_be_visible()
    expect(child).to_be_visible()
    expect(second).to_have_count(0)
    expect(page.locator(".cal-main [role=alert]")).to_contain_text("Daily")
    page.locator(".cal-main [role=alert] button").click()
    expect(page.locator(".cal-main [role=alert]")).to_have_count(0)
    expect(second).to_have_count(0)


def check_folded_drop(page):
    day = page.evaluate("""async () => {
      const qa = checklistQa
      const next = new Date(qa.store.today + 'T00:00Z')
      next.setUTCDate(next.getUTCDate() + 1)
      const dueDate = next.toISOString().slice(0,10)
      qa.destination = (await qa.store.add({ title: 'Destination', dueDate })).createdId
      location.hash = '#/checklist?view=week'
      return dueDate
    }""")
    group = page.locator(f'[data-group="{day}"]')
    toggle = group.locator(".cl-group__toggle")
    toggle.click()
    expect(group.locator(".cl-row")).to_have_count(0)
    start = daily_row(page).locator(".cl-row__main").bounding_box()
    target = toggle.bounding_box()
    x = start["x"] + 32
    page.mouse.move(x, start["y"] + start["height"] / 2)
    page.mouse.down()
    page.mouse.move(x, target["y"] + target["height"] / 2, steps=6)
    page.mouse.up()
    page.wait_for_function("day => checklistQa.task().dueDate === day", arg=day)
    assert page.evaluate("""() => {
      const qa = checklistQa
      const [move] = qa.requests('move')
      return move.anchor.id === qa.destination && move.anchor.after && !qa.task().parentId
    }""")
    expect(group.locator(".cl-row")).to_have_count(0)
    toggle.click()
    expect(daily_row(page)).to_be_visible()


def measure_large_groups(page):
    # Synthetic snapshots exercise the renderer beyond the 500-open production cap.
    for size in (100, 1000, 5000):
        timings = page.evaluate("""async size => {
          const qa = checklistQa
          const paint = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))
          const button = () => document.querySelector('[data-group="open"] .cl-group__toggle')
          if (button().ariaExpanded === 'false') {
            button().click()
            await paint()
          }
          const measurements = []
          let reads = 0
          const measure = async (phase, action) => {
            reads = 0
            const start = performance.now()
            await action()
            await paint()
            measurements.push({
              phase, size, reads, ms: Math.round(performance.now() - start),
              nodes: document.querySelectorAll('.cl-groups *').length,
              rows: document.querySelectorAll('[data-group="open"] .cl-row').length
            })
          }
          const today = qa.store.today
          const lists = qa.store.lists
          const template = { ...qa.store.tasks[0], status: 'open', listId: 'inbox', parentId: null,
            pinned: false, dueDate: null, repeat: null, occurrence: null, closedAt: null }
          const fixture = Array.from({ length: size }, (_, i) => ({
            ...template, id: 'bench-' + size + '-' + i, title: 'Task ' + i, position: i
          }))
          qa.model.run = ({ action }) => {
            if (action.kind === 'complete') {
              const task = fixture.find(row => row.id === action.id)
              task.status = 'done'
              task.closedAt = new Date().toISOString()
            }
            const tasks = fixture.map(row => ({ ...row, get parentId() { reads++; return null } }))
            return { today, lists, tasks }
          }
          await measure('render', () => qa.store.load())
          await measure('complete', () => qa.store.toggle(qa.store.findTask(fixture[0].id)))
          await measure('fold', () => button().click())
          return measurements
        }""", size)
        print(timings)
        render, complete, fold = timings
        assert [row["rows"] for row in timings] == [size, size - 1, 0]
        assert all(row["reads"] < size * 25 for row in timings), timings
        assert fold["nodes"] < render["nodes"] and fold["nodes"] < complete["nodes"]


def main():
    port = free_tcp_port()
    url = f"http://127.0.0.1:{port}"
    server = start_dev_server(port)
    try:
        wait_for_server(server, url)
        with sync_playwright() as pw, pw.chromium.launch() as browser:
            for check in (
                check_double_click, check_pause_complete_resume, check_stale_clock,
                check_undo_boundary, check_second_delete, check_calendar_delete_queue,
                check_folded_drop, measure_large_groups,
            ):
                page = browser.new_page(reduced_motion="reduce", viewport={"width": 1440, "height": 900})
                errors = []
                page.on("pageerror", lambda exc: errors.append(str(exc)))
                try:
                    prepare(page, url, real_clock=check is measure_large_groups)
                    check(page)
                    assert not errors, errors
                finally:
                    page.close()
    finally:
        stop_process(server)


if __name__ == "__main__":
    main()

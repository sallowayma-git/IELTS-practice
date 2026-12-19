"""Exercise draft vetoes, keyboard focus and scroll restoration in the Vue shell."""
from playwright.sync_api import expect, sync_playwright

from design_system_preview import free_tcp_port, start_dev_server, stop_process, wait_for_server
from settings_modal_visual_check import install_tauri_mock


DESKTOP = r"""
(() => {
  sessionStorage.loads = String(Number(sessionStorage.loads || 0) + 1)
  const qa = window.navQa = { decisions: [], saved: [], fail: false, lan: { running: true } }
  const ok = data => ({ ok: true, data })
  const callbacks = new Map()
  let sequence = 0
  let notifyLan
  qa.pair = id => {
    qa.lan = { running: true, pendingPairId: id }
    notifyLan()
  }
  const topics = Array.from({ length: 20 }, (_, i) => ({
    id: 'topic-' + i, titleJson: 'Topic ' + i, taskType: 'task2', category: 'education', difficulty: 3
  }))
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener: (event, id) => callbacks.delete(id)
  }
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main', windowLabel: 'main' } },
    transformCallback(fn) { callbacks.set(++sequence, fn); return sequence },
    unregisterCallback(id) { callbacks.delete(id) },
    async invoke(command, args = {}) {
      if (command === 'plugin:event|listen') {
        if (args.event === 'lan-state') notifyLan = callbacks.get(args.handler)
        return args.handler
      }
      if (command === 'plugin:event|unlisten') return
      if (command === 'lan_status') {
        qa.ready = true
        return ok({ ...qa.lan })
      }
      if (command === 'lan_resolve_pair') {
        qa.decisions.push({
          ...args, route: location.hash, inert: document.querySelector('#app').inert, saved: qa.saved.at(-1)
        })
        qa.lan = { running: true, device: args.approved ? { name: 'iPad', online: true } : null }
        notifyLan()
        return ok({ ...qa.lan })
      }
      if (command === 'lan_disconnect') {
        qa.lan = { running: true }
        notifyLan()
        notifyLan()
        return ok({ ...qa.lan })
      }
      if (command === 'writing_get_draft') {
        if (!location.search.includes('holdDraft')) return ok(null)
        return new Promise(resolve => {
          qa.finishRead = () => resolve(ok({ contentText: 'Older draft', taskType: 'task2' }))
        })
      }
      if (command === 'writing_save_draft') {
        if (qa.fail) return { ok: false, error: { code: 'test.write', message: 'Write failed' } }
        qa.saved.push(args.cmd.contentText)
        return ok({ ...args.cmd })
      }
      if (command === 'writing_topic_list') {
        if (qa.holdTopics) await new Promise(resolve => { qa.releaseTopics = resolve })
        return ok({ items: topics, total: topics.length, limit: 24 })
      }
      return window.__TAURI__.core.invoke(command, args)
    }
  }
})()
"""


def check_skip_link(page):
    state = "() => [location.href, history.length, history.state.position]"
    before = page.evaluate(state)
    page.locator(".nav-shell .brand-block").focus()
    page.keyboard.press("Shift+Tab")
    expect(page.locator(".a11y-skip-link")).to_be_focused()
    page.keyboard.press("Enter")
    expect(page.locator("main#app-main-content")).to_be_focused()
    assert page.evaluate(state) == before


def expect_veto(page, request_id, count, essay):
    page.evaluate("id => navQa.pair(id)", request_id)
    page.wait_for_function("n => navQa.decisions.length === n", arg=count)
    decision = page.evaluate("navQa.decisions.at(-1)")
    assert decision["requestId"] == request_id and not decision["approved"]
    assert decision["route"] == "#/writing" and not decision["inert"]
    expect(page.locator(".essay-input")).to_have_value(essay)
    expect(page.locator(".lan-takeover")).to_have_count(0)
    assert page.evaluate("!navQa.lan.device && sessionStorage.loads === '1'")


def check_unread_and_held_drafts(page, url):
    page.goto(url + "/?holdDraft=1#/writing")
    page.wait_for_function("navQa.ready && !!navQa.finishRead")
    essay = "Written before the old draft was read."
    page.locator(".essay-input").fill(essay)
    check_skip_link(page)
    expect_veto(page, "loading", 1, essay)
    page.evaluate("navQa.finishRead()")
    expect(page.locator(".draft-notification")).to_be_visible()
    expect_veto(page, "choice", 2, essay)
    assert page.evaluate("navQa.saved.length === 0")


def check_failed_save_and_retry(page, url):
    page.goto(url + "/#/writing")
    page.wait_for_function("navQa.ready")
    expect(page.locator(".editor-actions .btn-ghost")).to_be_enabled()
    page.evaluate("navQa.fail = true")
    essay = "Keep these words through a failed save."
    page.locator(".essay-input").fill(essay)
    expect_veto(page, "write-failed", 1, essay)
    page.evaluate("() => { navQa.fail = false; navQa.pair('retry') }")
    expect(page.locator(".lan-takeover")).to_contain_text("iPad")
    decision = page.evaluate("navQa.decisions.at(-1)")
    assert decision["approved"] and decision["requestId"] == "retry"
    assert decision["route"].startswith("#/settings") and decision["inert"]
    assert decision["saved"] == essay
    page.locator(".lan-takeover button").click()
    page.wait_for_function("sessionStorage.loads === '2' && navQa.ready")
    expect(page.locator(".lan-takeover")).to_have_count(0)
    assert page.evaluate("!document.querySelector('#app').inert && sessionStorage.loads === '2'")


def check_long_settings(page, url):
    page.goto(url + "/#/settings", wait_until="networkidle")
    expect(page.locator("#settings-view")).to_be_visible()
    check_skip_link(page)
    page.evaluate("window.scrollTo(0, document.documentElement.scrollHeight)")
    saved = page.evaluate("window.scrollY")
    assert saved > 0
    page.locator('[data-tour="start-nav-history"]').evaluate("node => node.click()")
    expect(page.locator(".history-page")).to_be_visible()
    page.go_back()
    expect(page.locator("#settings-view")).to_be_visible()
    page.wait_for_function("y => Math.abs(window.scrollY - y) <= 2", arg=saved)


def check_delayed_list(page, url):
    page.set_viewport_size({"width": 640, "height": 660})
    page.goto(url + "/#/topics", wait_until="networkidle")
    expect(page.locator(".topic-card")).to_have_count(20)
    page.evaluate("() => { navQa.holdTopics = true; window.scrollTo(0, 1350) }")
    saved = page.evaluate("window.scrollY")
    assert saved > 1000
    page.locator('[data-tour="start-nav-settings"]').evaluate("node => node.click()")
    expect(page.locator("#settings-view")).to_be_visible()
    page.go_back()
    page.wait_for_function("!!navQa.releaseTopics")
    page.evaluate("navQa.releaseTopics()")
    expect(page.locator(".topic-card")).to_have_count(20)
    page.wait_for_function("y => Math.abs(window.scrollY - y) <= 2", arg=saved)


def main():
    port = free_tcp_port()
    url = f"http://127.0.0.1:{port}"
    server = start_dev_server(port)
    try:
        wait_for_server(server, url)
        with sync_playwright() as pw, pw.chromium.launch() as browser:
            for case in (check_unread_and_held_drafts, check_failed_save_and_retry, check_long_settings, check_delayed_list):
                page = browser.new_page(reduced_motion="reduce")
                errors = []
                page.on("pageerror", lambda exc: errors.append(str(exc)))
                try:
                    install_tauri_mock(page)
                    page.add_init_script(DESKTOP)
                    case(page, url)
                    assert not errors, errors
                finally:
                    page.close()
    finally:
        stop_process(server)


if __name__ == "__main__":
    main()

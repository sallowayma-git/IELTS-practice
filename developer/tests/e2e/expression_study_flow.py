"""Expression report paging and bilingual practice, run by language_domains_flow.py."""
import re

from playwright.sync_api import expect


MOCK = r"""
(() => {
  const ok = data => ({ ok: true, data })
  const fixture = window.expressionTest = { calls: [], writes: [], rejectNext: null }
  const delaySession = location.hash === '#/vocabulary?view=words'
  const modes = ['原文定位', '四选一', '限时挑战', '词义判断', 'future-mode']
  const reports = Array.from({length: 1000}, (_, i) => ({
    key: 'round:' + i, mode: modes[i % modes.length], hits: 0, total: 2, elapsed: 20,
    answered: 1, time: 1700000000000 - i
  }))
  const pairs = [['supply', 'provide'], ['help', 'assist'], ['build', 'construct'], ['buy', 'purchase']]
  const invoke = async (command, args = {}) => {
    if (command.startsWith('vocab_expression')) fixture.calls.push([command, args])
    if (command === 'list_settings') {
      if (args.namespace === 'expression-study') fixture.calls.push(['full-history'])
      if (delaySession && args.keys?.some(key => key.startsWith('vocabulary-session:'))) {
        await new Promise(resolve => { fixture.resumeSession = resolve })
      }
      return ok([])
    }
    if (command === 'vocab_expression_history') {
      return ok({items: reports.slice(args.offset, args.offset + args.limit).map(row => ({ ...row })), total: reports.length})
    }
    if (command === 'vocab_expression_results') {
      return ok([{key:'key', title:args.roundKey, from:'centre', to:'hub', correct:false, value:'guess'}])
    }
    if (command === 'vocab_expression_progress') return ok({})
    if (command === 'vocab_expressions') return ok(pairs.map(([term, alternative]) => ({
      term, alternative: args.words ? '' : alternative, gloss: '词义' + term, source: 'reading',
      sourceId: 'fixture', title: 'Test passage', difficulty: '进阶', question: '',
      detail: { passage: 'We ' + alternative + ' it.', kind: '单词替换', meaning: '提示' + term }
    })))
    if (command === 'upsert_setting') {
      const {namespace, key, value} = args.cmd
      if (namespace === 'expression-study' && fixture.rejectNext && key.startsWith(fixture.rejectNext)) {
        fixture.rejectNext = null
        return { ok: false, error: { code: 'fixture.save_failed', message: 'Write refused' } }
      }
      if (namespace === 'expression-study') fixture.writes.push({key, value})
      if (namespace === 'expression-study' && key.startsWith('round:')) {
        const {results, ...summary} = value
        reports.unshift({...summary, key, answered:results.length})
      }
      return ok(args.cmd)
    }
    if (command.startsWith('plugin:event|')) return 1
    if (['jiufen_restore', 'jiufen_is_connected'].includes(command)) return false
    return ok([])
  }
  window.__TAURI_INTERNALS__ = {invoke, transformCallback: () => 1, unregisterCallback() {}}
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = {unregisterListener() {}}
})()
"""


def check_expressions(page, url):
    page.clock.install()
    page.add_init_script(MOCK)
    page.goto(f"{url}/#/expressions?reports=1")
    # The old route redirects into the vocabulary paraphrase mode, records tab.
    expect(page).to_have_url(re.compile(r"#/vocabulary\?.*mode=paraphrase"))
    expect(page).to_have_url(re.compile(r"tab=records"))
    surface = page.locator(".expressions")
    summaries = surface.locator("#paraphrase-panel-records details > summary")
    answers = surface.locator("#paraphrase-panel-records details > p")
    expect(summaries).to_have_count(20)
    expect(answers).to_have_count(0)
    assert page.evaluate("expressionTest.calls") == [["vocab_expression_history", {"limit": 20, "offset": 0}]]
    expect(summaries.first).to_contain_text("原文定位")

    def locale(language):
        page.evaluate("value => import('/src/i18n/index.js').then(m => m.applyUiLocale(value))", language)

    locale("en-US")
    for index, name in enumerate(["Find in passage", "Multiple choice", "Timed challenge", "Word meanings", "future-mode"]):
        expect(summaries.nth(index)).to_contain_text(name)
    summaries.nth(1).click()
    expect(answers).to_have_count(1)
    expect(answers.first).to_contain_text("round:1")
    summaries.nth(1).click()
    expect(answers).to_have_count(0)
    summaries.nth(1).click()
    expect(answers).to_have_count(1)
    assert page.evaluate("expressionTest.calls.length") == 2
    surface.get_by_role("button", name="Next page").click()
    expect(surface.locator("nav")).to_contain_text("2 / 50")
    expect(answers).to_have_count(0)
    assert page.evaluate("expressionTest.calls.at(-1)[1].offset") == 20
    surface.get_by_role("tab", name="Practice").click()
    meanings = surface.get_by_role("button", name="Meanings by passage", exact=True)
    meanings.click()
    expect(meanings).to_have_attribute("aria-pressed", "true")
    expect(surface.get_by_text("Pick the right meaning of the word", exact=False)).to_be_visible()
    expect(surface.get_by_text("means the same", exact=False)).to_have_count(0)
    surface.get_by_role("button", name="Paraphrases").click()
    # The practice range starts closed and says how much it covers.
    scope = surface.locator("details.pp__scope")
    expect(scope).not_to_have_attribute("open", "")
    expect(scope.locator("summary")).to_contain_text("Everything · 4 items")
    level = surface.get_by_role("combobox", name="Passage difficulty")
    level.select_option("advanced")
    locale("zh-CN")
    expect(surface.get_by_role("combobox", name="定位难度")).to_have_value("advanced")
    surface.get_by_role("button", name="四选一").click()
    surface.locator('input[type="number"]').fill("1")
    surface.get_by_role("button", name="开始训练").click()
    options = surface.locator(".options button")
    expect(options).to_have_count(4)
    locale("en-US")
    expect(surface.locator("strong")).to_contain_text("Multiple choice")
    target = {"supply": "provide", "help": "assist", "build": "construct", "buy": "purchase"}[surface.locator("h2").inner_text()]
    options.nth(1 if target in options.first.inner_text() else 0).click()
    expect(surface.locator(".options .right")).to_have_count(1)
    expect(surface.locator(".options .wrong")).to_have_count(1)
    for theme in ("light", "dark"):
        page.evaluate("theme => { document.documentElement.dataset.atlasTheme = theme }", theme)
        for state, token in (("right", "--anth-success-soft"), ("wrong", "--anth-danger-soft")):
            button = surface.locator(".options ." + state)
            colour = button.evaluate("""(element, token) => {
                const sample = document.createElement('span')
                sample.style.backgroundColor = 'var(' + token + ')'
                element.append(sample)
                const value = getComputedStyle(sample).backgroundColor
                sample.remove()
                return value
            }""", token)
            expect(button).to_have_css("background-color", colour)
    surface.get_by_role("button", name="View report").click()
    expect(summaries.first).to_contain_text("Multiple choice")
    expect(answers).to_have_count(1)
    assert page.evaluate("expressionTest.writes.at(-1).value.mode") == "choice"
    assert page.evaluate("expressionTest.writes.at(-1).value.level") == "advanced"
    calls = page.evaluate("expressionTest.calls.map(row => row[0])")
    assert calls.count("vocab_expression_history") == 3
    assert calls.count("vocab_expression_results") == 1
    assert calls.count("vocab_expression_progress") == 1
    assert calls.count("vocab_expressions") == 3
    assert "full-history" not in calls
    check_paraphrase_activity(page, surface)
    check_history_section(page, url)

    # Cold start from the word list. The passage link must work even when
    # restoring the independent review session has not finished.
    page.goto(f"{url}/#/vocabulary?view=words")
    page.reload()
    page.wait_for_function("() => !!window.expressionTest?.resumeSession")
    locale("en-US")
    page.locator(".wordbook-controls > summary").click()
    page.get_by_role("link", name="Practise word meanings by passage").click()
    meanings = surface.get_by_role("button", name="Meanings by passage", exact=True)
    expect(meanings).to_have_attribute("aria-pressed", "true")
    page.evaluate("expressionTest.resumeSession()")
    expect(page.locator('[data-tour="vocabulary-settings"]')).to_be_enabled()
    expect(meanings).to_have_attribute("aria-pressed", "true")


def check_history_section(page, url):
    page.goto(f"{url}/#/history?section=expressions")
    page.evaluate("import('/src/i18n/index.js').then(m => m.applyUiLocale('zh-CN'))")
    tabs = page.locator('[data-tour="history-sections"] [data-history-section]')
    expect(tabs).to_have_count(5)
    assert tabs.evaluate_all("nodes => nodes.map(node => node.dataset.historySection)") == [
        "records", "mistake-book", "review", "expressions", "dashboard"
    ]
    expect(page.locator('[data-history-section="expressions"]')).to_have_attribute("aria-current", "page")
    expect(page.locator(".history-page h1")).to_have_text("专项训练记录")
    expect(page.locator("[data-history-calendar]")).to_be_visible()
    report = page.locator(".expression-reports")
    expect(report.locator("details > summary")).to_have_count(20)
    expect(report.locator("h2")).to_have_count(0)
    page.locator('[data-history-section="records"]').click()
    expect(page).to_have_url(re.compile(r"#/history$"))
    expect(report).to_have_count(0)


def check_paraphrase_activity(page, surface):
    practice = surface.get_by_role("tab", name="Practice")
    records = surface.get_by_role("tab", name="Records")
    words = page.locator('[data-tour="nav-sub-words"]')
    options = surface.locator(".options button")
    paraphrase = page.locator('[data-tour="nav-sub-paraphrase"]')
    summaries = surface.locator("#paraphrase-panel-records details > summary")
    writes = page.evaluate("expressionTest.writes.length")

    practice.click()
    surface.get_by_role("button", name="Timed challenge", exact=True).click()
    surface.locator('input[type="number"]').fill("1")
    surface.get_by_role("button", name="Start practice").click()
    expect(options.first).to_be_enabled()
    records.click()
    expect(options.first).to_be_hidden()
    page.keyboard.press("a")
    page.clock.fast_forward(35_000)
    practice.click()
    expect(options.first).to_be_visible()
    expect(options.first).to_be_enabled()

    page.locator('[data-tour="vocabulary-settings"]').click()
    settings = page.locator("#vocabulary-settings-dialog[open]")
    expect(settings).to_be_visible()
    page.keyboard.press("b")
    page.clock.fast_forward(35_000)
    settings.locator("header button").click()
    expect(options.first).to_be_enabled()

    words.click()
    page.locator(".vwords__search").press_sequentially("abcd")
    page.clock.fast_forward(35_000)
    paraphrase.click()
    expect(options.first).to_be_visible()
    expect(options.first).to_be_enabled()

    # Another mode keeps the round, stops its timer and ignores its keys.
    page.locator('[data-tour="nav-sub-study"]').click()
    expect(page).to_have_url(re.compile(r"mode=review"))
    expect(options.first).to_be_hidden()
    page.keyboard.press("a")
    page.clock.fast_forward(35_000)
    paraphrase.click()
    expect(options.first).to_be_enabled()
    assert page.evaluate("expressionTest.writes.length") == writes

    # A failed answer blocks both same-route navigation and mode changes.
    page.evaluate("expressionTest.rejectNext = 'item:'")
    page.keyboard.press("a")
    retry = surface.get_by_role("button", name="Try saving again")
    expect(retry).to_be_visible()
    for entry in (words, page.locator('[data-tour="nav-sub-dictation"]')):
        entry.click()
        expect(page).to_have_url(re.compile(r"#/vocabulary\?.*mode=paraphrase"))
        expect(paraphrase).to_have_attribute("aria-current", "page")
    retry.click()
    expect(retry).to_have_count(0)
    assert page.evaluate("expressionTest.writes.length") == writes + 1

    # An unsaved preview must never become a persisted entry on reopening.
    page.evaluate("expressionTest.rejectNext = 'round:'")
    surface.get_by_role("button", name="View report").click()
    expect(summaries.first).to_contain_text("Timed challenge")
    surface.get_by_role("button", name="Skip saving").click()
    expect(summaries.first).to_contain_text("Multiple choice")
    practice.click()
    records.click()
    expect(summaries.first).to_contain_text("Multiple choice")
    expect(surface.locator("#paraphrase-panel-records details[open]")).to_have_count(0)
    assert page.evaluate("expressionTest.writes.length") == writes + 1

    words.click()
    page.locator(".wordbook-controls > summary").click()
    page.get_by_role("link", name="Practise word meanings by passage").click()
    expect(surface.get_by_role("button", name="Meanings by passage", exact=True)).to_have_attribute("aria-pressed", "true")

import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'

// Coach panel markup, keyboard/focus contract and styles (static checks; the
// behaviour behind them is covered by readingCoachLifecycle.test.mjs).

const readApp = (path) => readFileSync(new URL(`../../../apps/writing-vue/src/${path}`, import.meta.url), 'utf8')

// --- answer text rendering ---

test('exam answers keep their original question numbers while streaming and on replay', async () => {
  const { parseCoachText } = await import('../../../apps/writing-vue/src/modules/practice-reading/coachText.js')
  const answer = '14. FALSE\n17. TRUE\n\n21) **NOT GIVEN**'
  for (const source of ['14. F', '14. FALSE\n17. T', answer]) {
    const [block] = parseCoachText(source)
    assert.equal(block.type, 'text')
    assert.equal(block.parts.map(part => part.text).join(''), source.replaceAll('**', ''))
  }
  const panel = readApp('modules/practice-reading/components/ReadingCoachPanel.vue')
  assert.match(panel, /<ReadingCoachMessageText\b[^>]*:content="entry.content"/)
  const css = readApp('modules/practice-reading/styles/host-extras.css')
  assert.ok(css.includes('[aria-busy="true"] > .reading-coach-msg__text:last-child::after'))
})

test('coach text splits into text, fenced code, inline code and bold', async () => {
  const { parseCoachText } = await import(new URL('../../../apps/writing-vue/src/modules/practice-reading/coachText.js', import.meta.url))
  const blocks = parseCoachText('先看 `paraphrase` 和 **限定词**\n\n```\nQ7 -> C\n```\n结尾')
  assert.deepEqual(blocks.map((block) => block.type), ['text', 'code', 'text'])
  assert.deepEqual(blocks[0].parts, [
    { kind: 'text', text: '先看 ' }, { kind: 'code', text: 'paraphrase' },
    { kind: 'text', text: ' 和 ' }, { kind: 'strong', text: '限定词' }
  ])
  assert.equal(blocks[1].text, 'Q7 -> C')
  assert.equal(blocks[2].parts[0].text, '结尾')
})

test('an unfinished fence mid-stream is an open code block, and markup stays text', async () => {
  const { parseCoachText } = await import(new URL('../../../apps/writing-vue/src/modules/practice-reading/coachText.js', import.meta.url))
  const open = parseCoachText('intro\n```js\nconst a = 1')
  assert.deepEqual(open.map((block) => block.type), ['text', 'code'])
  assert.equal(open[1].text, 'const a = 1')
  const hostile = parseCoachText('<img src=x onerror=alert(1)> **b**')
  assert.equal(hostile[0].parts[0].text, '<img src=x onerror=alert(1)> ')
  assert.equal(hostile.length, 1)
})

// --- panel and styles ---

test('panel keyboard and focus contract', () => {
  const panel = readApp('modules/practice-reading/components/ReadingCoachPanel.vue')
  assert.ok(panel.includes('<textarea'), 'composer is a textarea so Shift+Enter breaks the line')
  assert.ok(panel.includes('event.isComposing') && panel.includes('229'), 'Enter that confirms an IME candidate must not send')
  assert.ok(panel.includes('event.shiftKey'))
  assert.ok(panel.includes('@keydown.esc.stop'), 'Esc collapses the panel')
  assert.ok(panel.includes(':aria-expanded="readingCoachOpen'), 'the toggle reports its state')
  assert.ok(panel.includes('aria-controls="reading-coach-panel"'))
  assert.ok(!/:disabled="coachLoading"\s*\n\s*@input/.test(panel), 'the box must stay enabled while loading (a disabled field drops focus)')
  assert.ok(!panel.includes('coach-response'), 'the answer is rendered once, from the transcript')
  assert.ok(panel.includes(':aria-busy="coachLoading'), 'the log is busy while a reply streams')
})

test('coach styles follow the Options font size and never use the 44px touch floor', () => {
  const css = readApp('modules/practice-reading/styles/host-extras.css')
  const block = css.slice(css.indexOf('/* ---- AI coach'), css.indexOf('/* ---- results and analysis'))
  assert.ok(block.includes('--coach-px: calc(var(--runified-rem) / 16)'))
  assert.ok(!/min-height:\s*44px/.test(block))
  assert.ok(!/\bfont-size:\s*\d+px/.test(block),
    'coach text sizes scale with --coach-px')
})

test('a context overflow offers a compact retry only when it can shorten something', () => {
  // The Windows runner checks sources out with CRLF.
  const panel = readApp('modules/practice-reading/components/ReadingCoachPanel.vue').replace(/\r\n/g, '\n')
  const buttons = (kind) => [...panel.matchAll(/<button[^>]*?v-if="([^"]*)"[^>]*?data-reading-coach-retry-mode="(\w+)"/gs)]
    .filter(([, condition]) => new Function('coachRetryKind', `return ${condition}`)(kind))
    .map(([, , mode]) => mode)
  assert.deepEqual(buttons('context'), ['compact'], 'a long selection can be clipped: only the compact retry')
  assert.deepEqual(buttons('context_limit'), [], 'nothing left to clip: no retry that would overflow again')
  assert.deepEqual(buttons('truncated'), ['short', 'same'])
  assert.deepEqual(buttons('plain'), ['same'])
  // The compact button is about the selection, since that is all it can shorten.
  assert.ok(!panel.includes('精简上下文后重试'), 'the host does not read the attempt context, so it cannot be "slimmed"')
  // The learner is told why there is no retry, and what would help.
  const note = panel.slice(panel.indexOf('data-reading-coach-retry-note') - 120, panel.indexOf('data-reading-coach-retry-note') + 260)
  assert.ok(note.includes("coachRetryKind === 'context_limit'") && note.includes('换用上下文更大的模型'))
})

test('the coach window has eight resize handles, a reset button and a keyboard-reachable header', () => {
  const panel = readApp('modules/practice-reading/components/ReadingCoachPanel.vue')
  const win = readApp('modules/practice-reading/useCoachWindow.js')
  assert.ok(panel.includes("['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw']"), 'all eight handles are rendered')
  assert.ok(panel.includes('data-reading-coach-handle') && panel.includes('onHandlePointerDown'))
  assert.ok(panel.includes('data-reading-coach-reset') && /aria-label="复位[^"]*"/.test(panel), 'reset button is labelled')
  assert.ok(/<header[^>]*:tabindex="coachWindow\.wide\.value \? 0 : -1"/s.test(panel), 'the drag handle is focusable for arrow-key moves')
  assert.ok(panel.includes('@dblclick="coachWindow.onHeaderDoubleClick"'), 'double-click resets')
  assert.ok(win.includes("'readingCoach.window'") && win.includes('setPointerCapture'))
  assert.ok(win.includes('requestAnimationFrame') && readApp('modules/practice-reading/coachWindowGeometry.js').includes('COACH_WINDOW_STEP = 16'))
  const css = readApp('modules/practice-reading/styles/host-extras.css')
  for (const dir of ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw']) {
    assert.ok(css.includes(`.reading-coach-panel__handle.is-${dir}`), `handle ${dir} is styled`)
  }
  assert.ok(css.includes('--coach-edge: 10px'), 'edge hit area is 10px')
})

test('a thinking placeholder and breathing indicators respect reduced motion', () => {
  const panel = readApp('modules/practice-reading/components/ReadingCoachPanel.vue')
  const css = readApp('modules/practice-reading/styles/host-extras.css')
  assert.ok(panel.includes('data-reading-coach-thinking') && panel.includes('showThinking'))
  assert.ok(panel.includes('thinking: showThinking.value') && panel.includes('retry: retryEntryId.value'), 'the follow watcher reacts to the placeholder and retry row')
  assert.ok(panel.includes('data-reading-coach-streaming-badge'))
  assert.ok(css.includes('@keyframes reading-coach-breathe') && css.includes('@keyframes reading-coach-shimmer'))
  const reduced = css.slice(css.indexOf('@media (prefers-reduced-motion: reduce)', css.indexOf('/* ---- AI coach')))
  const reducedBlock = reduced.slice(0, reduced.search(/\r?\n\}\r?\n/))
  assert.ok(reducedBlock.includes('.reading-coach-shimmer::after') && reducedBlock.includes('display: none'), 'shimmer is switched off inside the reduced-motion block')
  assert.ok(!css.includes('reading-coach-pulse'), 'the dead pulse keyframe is gone')
})

test('clampRect and resizeRect keep the window inside the viewport', async () => {
  const { clampRect, resizeRect, COACH_WINDOW_MIN } = await import(new URL('../../../apps/writing-vue/src/modules/practice-reading/coachWindowGeometry.js', import.meta.url))
  const vp = { w: 1200, h: 800 }

  const placed = clampRect({ x: -50, y: 900, w: 5000, h: 100 }, vp)
  assert.equal(placed.w, 1200 - 16)
  assert.equal(placed.h, COACH_WINDOW_MIN.h)
  assert.ok(placed.x >= 8 && placed.x + placed.w <= 1200 - 8)
  assert.ok(placed.y >= 8 && placed.y + placed.h <= 800 - 8)

  const start = { x: 400, y: 200, w: 500, h: 500 }
  const west = resizeRect(start, 'w', -60, 0, vp)
  assert.equal(west.x + west.w, start.x + start.w, 'west resize keeps the east edge pinned')
  assert.equal(west.w, 560)
  const squeezed = resizeRect(start, 'w', 900, 0, vp)
  assert.equal(squeezed.w, COACH_WINDOW_MIN.w, 'minimum width is respected')
  assert.equal(squeezed.x + squeezed.w, start.x + start.w)
  const north = resizeRect(start, 'n', 0, 900, vp)
  assert.equal(north.h, COACH_WINDOW_MIN.h)
  assert.equal(north.y + north.h, start.y + start.h, 'north resize keeps the south edge pinned')
  const east = resizeRect(start, 'e', 5000, 0, vp)
  assert.equal(east.x, start.x)
  assert.equal(east.x + east.w, 1200 - 8, 'east resize stops at the viewport margin')

  // A window already below the minimum is not yanked larger by the gesture itself.
  const small = { x: 100, y: 100, w: 280, h: 300 }
  assert.equal(resizeRect(small, 'n', 0, 0, vp).h, 300)
})

test('a tiny viewport never produces negative or zero sizes', async () => {
  const { clampRect, resizeRect } = await import(new URL('../../../apps/writing-vue/src/modules/practice-reading/coachWindowGeometry.js', import.meta.url))
  const vp = { w: 120, h: 90 }
  const rect = clampRect({ x: 500, y: 500, w: 400, h: 400 }, vp)
  assert.ok(rect.w > 0 && rect.h > 0)
  assert.ok(rect.x >= 0 && rect.y >= 0)
  for (const dir of ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw']) {
    const next = resizeRect(rect, dir, -400, 400, vp)
    assert.ok(next.w > 0 && next.h > 0, `${dir} keeps a positive size`)
  }
})

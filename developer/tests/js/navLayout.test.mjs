import assert from 'node:assert/strict'
import { test } from 'node:test'
import { NAV_ITEMS } from '../../../apps/writing-vue/src/config/nav-items.js'
import { orderNavItems, resolveNavLayout, toNavPref } from '../../../apps/writing-vue/src/config/nav-layout.js'

const catalog = [
  { key: 'overview', label: '总览', pinned: true },
  { key: 'browse', label: '题库' },
  { key: 'notebook', label: '札记' },
  { key: 'vocabulary', label: '生词' },
  { key: 'settings', label: '设置', pinned: true }
]
const keysOf = (items) => items.map((item) => item.key)

test('no preference keeps catalog order and shows everything', () => {
  assert.deepEqual(keysOf(resolveNavLayout(catalog, null)), ['overview', 'browse', 'notebook', 'vocabulary', 'settings'])
  assert.deepEqual(keysOf(resolveNavLayout(catalog, {})), keysOf(catalog))
})

test('order is applied and missing keys are appended in catalog order', () => {
  const pref = { order: ['vocabulary', 'settings', 'notebook'] }
  assert.deepEqual(keysOf(resolveNavLayout(catalog, pref)), ['vocabulary', 'settings', 'notebook', 'overview', 'browse'])
})

test('unknown and duplicate keys are ignored', () => {
  const pref = { order: ['ghost', 'notebook', 'notebook', 'browse'], hidden: ['nope'] }
  assert.deepEqual(keysOf(resolveNavLayout(catalog, pref)), ['notebook', 'browse', 'overview', 'vocabulary', 'settings'])
})

test('hidden items disappear and pinned items are never hidden', () => {
  const pref = { order: [], hidden: ['browse', 'overview', 'settings'] }
  const visible = keysOf(resolveNavLayout(catalog, pref))
  assert.deepEqual(visible, ['overview', 'notebook', 'vocabulary', 'settings'])
  const rows = orderNavItems(catalog, pref)
  assert.equal(rows.find((row) => row.key === 'overview').hidden, false)
  assert.equal(rows.find((row) => row.key === 'browse').hidden, true)
})

test('toNavPref drops pinned keys from hidden and keeps the full order', () => {
  const pref = toNavPref(orderNavItems(catalog, { order: ['notebook'], hidden: ['settings', 'browse'] }))
  assert.deepEqual(pref, {
    order: ['notebook', 'overview', 'browse', 'vocabulary', 'settings'],
    hidden: ['browse']
  })
})

test('the real catalog pins overview and settings', () => {
  const pinned = NAV_ITEMS.filter((item) => item.pinned).map((item) => item.key)
  assert.deepEqual(pinned, ['overview', 'settings'])
  const visible = keysOf(resolveNavLayout(NAV_ITEMS, { hidden: ['overview', 'settings', 'history'] }))
  assert.ok(visible.includes('overview') && visible.includes('settings'))
  assert.ok(!visible.includes('history'))
})

test('the vocabulary sub-nav gives each mode its own address', () => {
  const sub = NAV_ITEMS.find(item => item.key === 'vocabulary').sub
  assert.deepEqual(keysOf(sub), ['study', 'dictation', 'paraphrase', 'words'])
  assert.deepEqual(sub.map(item => item.to.query), [
    { mode: 'review' }, { mode: 'dictation' }, { mode: 'paraphrase' }, { view: 'words' }
  ])
  assert.deepEqual(sub.map(item => item.mode), ['review', 'dictation', 'paraphrase', undefined])
  assert.deepEqual(sub.map(item => item.view), ['', '', '', 'words'])
})

test('the default bar shows the coach and question bank as separate entries in order', () => {
  const keys = keysOf(resolveNavLayout(NAV_ITEMS, null)).filter(key => key !== 'learner')
  assert.deepEqual(keys, ['overview', 'checklist', 'coach', 'browse', 'vocabulary', 'notebook', 'history', 'more', 'settings'])
  assert.equal(NAV_ITEMS.find(item => item.key === 'coach').to, '/coach')
  assert.deepEqual(NAV_ITEMS.find(item => item.key === 'browse').to, { path: '/', query: { view: 'browse' } })
  assert.ok(!keysOf(resolveNavLayout(NAV_ITEMS, { hidden: ['coach'] })).includes('coach'))
})

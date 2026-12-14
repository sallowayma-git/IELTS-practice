import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { syncMessages } from '../../../apps/writing-vue/src/i18n/messages/sync.js'
import { countNotes, itemActions, savedDate, titleOf, typeKey } from '../../../apps/writing-vue/src/modules/settings/syncReview.js'

const root = new URL('../../../', import.meta.url)
const read = path => readFileSync(new URL(path, root), 'utf8')
const card = read('apps/writing-vue/src/modules/settings/DeviceSyncCard.vue')
const helper = read('apps/writing-vue/src/modules/settings/syncReview.js')
const hostMod = read('src-tauri/src/device_sync/mod.rs')

// Every phase the host can report.
const PHASES = ['off', 'starting', 'pair', 'connecting', 'verify', 'waiting', 'preview', 'backup', 'backupFailed',
  'syncing', 'done', 'pending', 'offline', 'reset', 'expired', 'stopping', 'unavailable']
const OPTIONS = ['ai', 'files', 'secondary']
const FAMILIES = ['sync.type.', 'sync.row.', 'sync.act.', 'sync.n.']
// What `kind_name` in revisions.rs can return: the kinds in entities.rs plus four fixed names.
const KINDS = [...read('crates/ielts-db/src/device_sync/entities.rs').matchAll(/^\s*Spec\("(\w+)"/gm)].map(m => m[1])
  .concat(['removal', 'practice', 'favorite', 'document'])

test('every message has Chinese and English text', () => {
  for (const [key, pair] of Object.entries(syncMessages)) {
    assert.equal(pair.length, 2, key)
    assert.ok(pair.every(text => typeof text === 'string' && text.trim()), key)
  }
})

test('every kind the host can name has a readable name', () => {
  assert.ok(KINDS.length > 30)
  for (const kind of KINDS) assert.ok(syncMessages[`sync.type.${kind}`], kind)
})

test('every phase the host reports has a message, and the list is complete', () => {
  for (const phase of PHASES) assert.ok(syncMessages[`sync.${phase}`], phase)
  const named = [...hostMod.matchAll(/phase(?:\(|: | = )"(\w+)"/g)].map(m => m[1])
  for (const phase of named) assert.ok(PHASES.includes(phase), phase)
})

test('every key the card uses exists, and no key is left over', () => {
  const used = [...(card + helper).matchAll(/\bt\('(sync\.[\w.]+)'/g)].map(m => m[1])
    .concat([...helper.matchAll(/'(sync\.noRestore)'/g)].map(m => m[1]))
  // A key ending in a dot is the start of a family, built at run time.
  for (const key of used.filter(key => !key.endsWith('.'))) assert.ok(syncMessages[key], key)
  const dynamic = new Set([...PHASES.map(p => `sync.${p}`), ...OPTIONS.map(o => `sync.${o}`)])
  for (const key of Object.keys(syncMessages)) {
    const covered = dynamic.has(key) || FAMILIES.some(prefix => key.startsWith(prefix))
    assert.ok(covered || (card + helper).includes(`'${key}'`), `unused: ${key}`)
  }
})

test('the dynamic names the card builds all exist', () => {
  const items = [
    { kind: 'request', restore: 'none', type: 'removal', key: 'x:a:1' },
    { kind: 'copy', restore: 'live', type: 'list', key: 'v:list:1' },
    { kind: 'copy', restore: 'text', type: 'draft', key: 'v:draft:1' },
    { kind: 'copy', restore: 'none', type: 'practice', key: 'a:1' },
    { kind: 'removed', restore: 'none', type: 'practice', key: 'a:1' }
  ]
  for (const item of items) {
    assert.ok(syncMessages[`sync.row.${item.kind}`], item.kind)
    assert.ok(syncMessages[typeKey(item)], typeKey(item))
    const { actions, note } = itemActions(item)
    for (const action of actions) assert.ok(syncMessages[`sync.act.${action}`], action)
    if (note) assert.ok(syncMessages[note], note)
  }
  for (const { id } of countNotes({ requests: 1, copies: 1, drafts: 1 })) {
    assert.ok(syncMessages[`sync.n.${id}`] && syncMessages[`sync.n.${id}Help`], id)
  }
})

test('rows map to buttons by kind and restore', () => {
  const row = (kind, restore) => itemActions({ kind, restore }).actions
  assert.deepEqual(row('request', 'none'), ['delete', 'keep'])
  assert.deepEqual(row('removed', 'none'), ['request'])
  assert.deepEqual(row('copy', 'live'), ['restore'])
  assert.deepEqual(row('copy', 'text'), ['text'])
  assert.deepEqual(itemActions({ kind: 'copy', restore: 'none' }), { actions: [], note: 'sync.noRestore' })
})

test('the card stays quiet until something waits, and drafts have no button', () => {
  assert.deepEqual(countNotes({ requests: 0, copies: 0, drafts: 0 }), [])
  assert.deepEqual(countNotes(undefined), [])
  assert.deepEqual(countNotes({ requests: 2, copies: 0, drafts: 3 }), [
    { id: 'requests', n: 2, review: true },
    { id: 'drafts', n: 3, review: false }
  ])
})

test('a deletion request is named after what it would delete', () => {
  assert.equal(typeKey({ type: 'removal', key: 'x:a:7' }), 'sync.type.practice')
  assert.equal(typeKey({ type: 'removal', key: 'x:f:reading:7' }), 'sync.type.favorite')
  assert.equal(typeKey({ type: 'task', key: 'v:task:1' }), 'sync.type.task')
})

test('titles and dates hide what the host could not name', () => {
  assert.equal(titleOf({ key: 'v:list:1', title: 'v:list:1' }), '')
  assert.equal(titleOf({ key: 'v:list:1', title: 'Week plan' }), 'Week plan')
  assert.equal(savedDate(''), '')
  assert.equal(savedDate('garbage'), '')
  assert.ok(savedDate('2026-12-01 08:30:00').length > 0)
})

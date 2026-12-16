import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { syncMessages } from '../../../apps/writing-vue/src/i18n/messages/sync.js'
import { countNotes, itemActions, savedDate, titleOf, typeKey } from '../../../apps/writing-vue/src/modules/settings/syncReview.js'

const root = new URL('../../../', import.meta.url)
const read = path => readFileSync(new URL(path, root), 'utf8')
const card = read('apps/writing-vue/src/modules/settings/DeviceSyncCard.vue')
const helper = ['DeviceSyncDialog.vue', 'DeviceNameEditor.vue', 'syncReview.js']
  .map(file => read('apps/writing-vue/src/modules/settings/' + file)).join('\n')
const hostMod = read('src-tauri/src/device_sync/mod.rs')

// Every phase the host can report.
const PHASES = ['off', 'starting', 'pair', 'connecting', 'verify', 'waiting', 'preview', 'awaitingApproval', 'cancelling', 'backup', 'backupFailed',
  'syncing', 'done', 'pending', 'partial', 'catchingUp', 'unconfirmed', 'invalid', 'offline', 'reset', 'expired', 'stopping', 'unavailable']
const OPTIONS = ['ai', 'files', 'secondary']
const FAMILIES = ['sync.peer.', 'sync.section.', 'sync.type.', 'sync.row.', 'sync.act.', 'sync.n.']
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
  for (const { id } of countNotes({ requests: 1, copies: 1, drafts: 1, removed: 1, submissions: 1 })) {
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

test('music names follow the certificate across address and ordering changes', async () => {
  const { deviceName, validDeviceName } = await import('../../../apps/writing-vue/src/modules/settings/deviceName.js')
  const { createDeviceSync } = await import('../dev-mock/device-sync.js')
  const invoke = createDeviceSync('many')
  const state = invoke({ action: 'status' })
  const names = () => state.members.map(m => deviceName(state, m))
  const original = names()
  assert.deepEqual(original, ['Etude', 'Prelude', 'Nocturne', 'Aria', 'Concerto', 'Symphony'])
  state.members.reverse()
  state.members[0].target = '10.0.0.35'
  assert.deepEqual(names(), original.reverse())
  assert.ok(validDeviceName('🎵'.repeat(32)))
  for (const value of ['\u200d', '\u200b', '\u00ad', '\u2800', '\u3164', '  ', 'a\nb', 'a\u202eb', '😀'.repeat(33)]) {
    assert.equal(validDeviceName(value), false)
  }
  assert.equal(invoke({ action: 'rename', value: '  练习机 🎧  ' }).names.local, '练习机 🎧')
  assert.equal(invoke({ action: 'rename', value: '' }).failed, true)
  assert.equal(invoke({ action: 'status' }).names.local, '练习机 🎧')
  const shuffled = invoke({ action: 'shuffle' })
  assert.ok(!original.includes(shuffled.names.local))
  assert.notEqual(shuffled.names.local, invoke({ action: 'shuffle' }).names.local)
  assert.deepEqual(shuffled.names.peers, state.names.peers)
  assert.equal(invoke({ action: 'stop' }).names.local, invoke({ action: 'start' }).names.local)
  assert.deepEqual(invoke({ action: 'status' }).names.peers, {})
})

test('storage slices exclude reusable pages and operational bytes already inside the database', async () => {
  const { storageChart, formatBytes } = await import('../../../apps/writing-vue/src/modules/settings/storageUsage.js')
  const result = storageChart({ database: 40, snapshots: 50, attachments: 10, wal: 0, free: 20, operational: 5 })
  assert.equal(result.total, 100)
  assert.deepEqual(result.rows.map(row => row.percent), ['40%', '50%', '10%', '0%'])
  const empty = storageChart({ database: 0, snapshots: 0, attachments: 0, wal: 0 })
  assert.equal(empty.total, 0)
  assert.ok(empty.rows.every(row => row.percent === '0%'))
  assert.equal(formatBytes(0), '0 B')
  assert.equal(formatBytes(2 ** 30), '1.0 GiB')
})

test('a private IP stays attached to the device through pairing and removal', async () => {
  const { createDeviceSync } = await import('../dev-mock/device-sync.js')
  const invoke = createDeviceSync('off')
  assert.equal(invoke({ action: 'start' }).phase, 'pair')
  const verify = invoke({ action: 'join', value: '192.168.10.20' })
  assert.equal(verify.phase, 'verify')
  const preview = invoke({ action: 'trust', value: verify.code })
  assert.equal(preview.phase, 'preview')
  const { members } = invoke({ action: 'merge', value: preview.token })
  assert.equal(members[0].target, '192.168.10.20')
  assert.equal(invoke({ action: 'revoke', value: members[0].id }).phase, 'off')
})

test('the device dialog keeps removals and earlier versions in their own queues', async () => {
  const { createDeviceSync } = await import('../dev-mock/device-sync.js')
  assert.equal(createDeviceSync('many')({ action: 'status' }).members.length, 6)
  assert.deepEqual(countNotes({ removed: 2 }), [{ id: 'removed', n: 2, review: true }])
  const invoke = createDeviceSync('busy')
  const review = (section) => invoke({ action: 'review', value: JSON.stringify({ section }) }).review.items
  for (const [section, kind] of [['requests', 'request'], ['copies', 'copy'], ['removed', 'removed']]) {
    const items = review(section)
    assert.ok(items.length > 0 && items.every(row => row.kind === kind))
    assert.ok(syncMessages['sync.section.' + section])
  }
  const [row] = review('requests')
  invoke({ action: 'resolve', value: JSON.stringify({ ...row, choice: 'keep', section: 'requests' }) })
  assert.equal(review('requests').length, 1)
  assert.equal(review('copies').length, 4)
  for (const phase of ['done', 'offline', 'pending', 'invalid', 'catchingUp', 'unconfirmed']) {
    assert.ok(syncMessages['sync.peer.' + phase])
  }
})

test('cancelling a new invitation preserves existing device identities and stops a first invitation', async () => {
  const { createDeviceSync } = await import('../dev-mock/device-sync.js')
  const start = createDeviceSync('off')
  start({ action: 'start' })
  assert.equal(start({ action: 'cancel' }).phase, 'off')
  const invoke = createDeviceSync('quiet')
  const before = invoke({ action: 'status' })
  invoke({ action: 'add' })
  const verify = invoke({ action: 'join', value: '10.0.0.4' })
  invoke({ action: 'trust', value: verify.code })
  const after = invoke({ action: 'cancel' })
  assert.equal(after.paired, true)
  assert.equal(after.localId, before.localId)
  assert.deepEqual(after.members, before.members)
  assert.equal(after.phase, 'done')
})

// The `device_sync` command for the browser preview. `?mockSync=` picks a scene:
// off | quiet | many | busy (requests, copies, waiting drafts, a review list) | pending.
import { validDeviceName } from '../../../apps/writing-vue/src/modules/settings/deviceName.js'

const SAMPLE_NAMES = ['Etude', 'Prelude', 'Nocturne', 'Aria', 'Concerto', 'Symphony', 'Coda', 'Trance', 'House']
const MEMBERS = [{ id: 'a'.repeat(64), target: '192.168.1.20', signer: 'b'.repeat(64), last: Date.now() - 90_000 }]
const OPTIONS = { ai: false, files: true, secondary: false }
const COUNTS = { requests: 0, copies: 0, drafts: 0 }
const PREVIEW = { incoming: 0, outgoing: 0, same: 124, skipped: 3, waiting: 0 }

const ITEMS = [
  { key: 'x:a:att-1', revision: 'r1', kind: 'request', restore: 'none', type: 'removal', title: 'Task 2: cities and transport', savedAt: '2026-12-13 09:12:00' },
  { key: 'x:f:reading:p3', revision: 'r2', kind: 'request', restore: 'none', type: 'removal', title: 'Reading Passage 3', savedAt: '2026-12-13 08:40:00' },
  { key: 'v:task:t1', revision: 'r3', kind: 'copy', restore: 'live', type: 'task', title: '整理 Section 3 的笔记缩写', comparison: { current: '整理 Section 4 的笔记缩写', earlier: '整理 Section 3 的笔记缩写' }, savedAt: '2026-12-12 21:05:00' },
  { key: 'v:note:vocabulary-custom-lists', revision: 'r4', kind: 'copy', restore: 'live', type: 'note', title: 'Travel, Environment', savedAt: '2026-12-12 20:30:00' },
  { key: 'a:att-2', revision: 'r5', kind: 'copy', restore: 'text', type: 'practice', title: 'Some people think museums should be free', savedAt: '2026-12-11 18:00:00' },
  { key: 'v:aiCoach:m1', revision: 'r6', kind: 'copy', restore: 'none', type: 'aiCoach', title: 'v:aiCoach:m1', savedAt: '2026-12-10 11:00:00' },
  { key: 'a:att-3', revision: '-', kind: 'removed', restore: 'none', type: 'practice', title: 'Listening Section 2', savedAt: '' }
]
const TEXT = 'Museums preserve what a city remembers. Admission fees keep them open, but a free day each week lets everyone in.\n\nIn my view, both sides are right.'

export function createDeviceSync(scene = 'quiet') {
  let phase = scene === 'off' ? 'off' : scene === 'pending' ? 'pending' : 'done'
  let members = scene === 'many' ? Array.from({ length: 6 }, (_, i) => ({
    id: String(i).repeat(64), last: Date.now() - 90000 * (i + 1), target: i ? '192.168.1.' + (20 + i) : null
  })) : scene === 'off' ? [] : [...MEMBERS]
  let local = 'Groove'
  const labels = new Map(members.map((m, i) => [m.id, SAMPLE_NAMES[i]]))
  const nextLabel = () => SAMPLE_NAMES.find(name => ![local, ...labels.values()].some(s => name.toLowerCase() === s.toLowerCase()))
  let target = null
  const code = '72560183'
  const token = 'preview-1'
  const options = { ...OPTIONS }
  const busy = scene === 'busy'
  let items = busy ? ITEMS.map(item => ({ ...item })) : []
  const view = () => ({
    phase,
    localId: phase === 'off' ? '' : '7'.repeat(64),
    names: { local, peers: Object.fromEntries(labels) },
    addresses: ['192.168.1.10'], found: [], code, token,
    preview: { ...PREVIEW, waiting: scene === 'pending' ? 2 : 0 },
    last: members[0]?.last ?? null, paired: members.length > 0 && ['done', 'pending'].includes(phase),
    members: [...members], options: { ...options },
    peers: Object.fromEntries(members.map((m, index) => [m.id, {
      address: m.target, phase: index % 3 === 2 ? 'offline' : 'done', changed: m.last, sent: 2, received: 4
    }])),
    counts: busy ? {
      requests: items.filter(row => row.kind === 'request').length, copies: items.filter(row => row.kind === 'copy').length,
      drafts: 1, removed: items.filter(row => row.kind === 'removed').length, submissions: 1
    } : COUNTS,
    review: null, text: null, failed: false
  })
  return ({ action, value } = {}) => {
    if (action === 'rename') {
      if (!validDeviceName(value ?? '')) return { ...view(), failed: true }
      local = value.trim()
    }
    if (action === 'shuffle') local = nextLabel()
    if (action === 'start' || action === 'add') phase = 'pair'
    if (action === 'cancel' && ['pair', 'verify', 'preview'].includes(phase)) {
      phase = members.length ? 'done' : 'off'
      target = null
    }
    if (action === 'join' && phase === 'pair') {
      target = value
      phase = 'verify'
    }
    if (action === 'trust' && phase === 'verify' && value === code) phase = 'preview'
    if (action === 'merge' && phase === 'preview' && value === token) {
      const id = crypto.randomUUID().replaceAll('-', '').repeat(2)
      labels.set(id, nextLabel())
      members.push({ id, target, last: Date.now() })
      phase = 'done'
    }
    if (action === 'options') {
      const [key, checked] = JSON.parse(value)
      options[key] = checked
    }
    if (action === 'revoke' || action === 'stop') {
      if (action === 'stop') labels.clear()
      else labels.delete(value)
      members = action === 'stop' ? [] : members.filter(member => member.id !== value)
      phase = members.length ? 'done' : 'off'
    }
    if (['resolve', 'restore'].includes(action)) {
      const request = JSON.parse(value)
      items = items.filter(row => row.key !== request.key || row.revision !== request.revision)
    }
    const status = view()
    if (['review', 'text', 'resolve', 'restore'].includes(action)) {
      const request = JSON.parse(value)
      const kind = { requests: 'request', copies: 'copy', removed: 'removed' }[request.section]
      status.review = { items: items.filter(item => !kind || item.kind === kind), more: false, waiting: 1 }
      if (action === 'text' && request.key === 'a:att-2') status.text = TEXT
    }
    return status
  }
}

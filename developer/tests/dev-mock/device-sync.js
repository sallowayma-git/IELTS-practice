// The `device_sync` command for the browser preview. `?mockSync=` picks a scene:
// off | quiet | busy (requests, copies, waiting drafts, a review list) | pending.
const MEMBERS = [{ id: 'a'.repeat(64), target: '192.168.1.20', signer: 'b'.repeat(64), last: Date.now() - 90_000 }]
const OPTIONS = { ai: false, files: true, secondary: false }
const COUNTS = { requests: 0, copies: 0, drafts: 0 }
const PREVIEW = { incoming: 0, outgoing: 0, same: 124, skipped: 3, waiting: 0 }

const ITEMS = [
  { key: 'x:a:att-1', revision: 'r1', kind: 'request', restore: 'none', type: 'removal', title: 'Task 2: cities and transport', savedAt: '2026-12-13 09:12:00' },
  { key: 'x:f:reading:p3', revision: 'r2', kind: 'request', restore: 'none', type: 'removal', title: 'Reading Passage 3', savedAt: '2026-12-13 08:40:00' },
  { key: 'v:task:t1', revision: 'r3', kind: 'copy', restore: 'live', type: 'task', title: '整理 Section 3 的笔记缩写', savedAt: '2026-12-12 21:05:00' },
  { key: 'v:note:vocabulary-custom-lists', revision: 'r4', kind: 'copy', restore: 'live', type: 'note', title: 'Travel, Environment', savedAt: '2026-12-12 20:30:00' },
  { key: 'a:att-2', revision: 'r5', kind: 'copy', restore: 'text', type: 'practice', title: 'Some people think museums should be free', savedAt: '2026-12-11 18:00:00' },
  { key: 'v:aiCoach:m1', revision: 'r6', kind: 'copy', restore: 'none', type: 'aiCoach', title: 'v:aiCoach:m1', savedAt: '2026-12-10 11:00:00' },
  { key: 'a:att-3', revision: '-', kind: 'removed', restore: 'none', type: 'practice', title: 'Listening Section 2', savedAt: '' }
]
const TEXT = 'Museums preserve what a city remembers. Admission fees keep them open, but a free day each week lets everyone in.\n\nIn my view, both sides are right.'

export function createDeviceSync(scene = 'quiet') {
  const paired = scene !== 'off'
  const busy = scene === 'busy'
  const view = () => ({
    phase: scene === 'off' ? 'off' : scene === 'pending' ? 'pending' : 'done',
    addresses: ['192.168.1.10'], found: [], code: '', token: '',
    preview: { ...PREVIEW, waiting: scene === 'pending' ? 2 : 0 },
    last: paired ? Date.now() - 20_000 : null, paired,
    members: paired ? MEMBERS : [], options: OPTIONS,
    counts: busy ? { requests: 2, copies: 4, drafts: 1 } : COUNTS,
    review: null, text: null, failed: false
  })
  return ({ action, value } = {}) => {
    const request = value ? JSON.parse(value) : {}
    const status = view()
    if (['review', 'text', 'resolve', 'restore'].includes(action)) {
      status.review = { items: ITEMS, more: false, waiting: 1 }
      if (action === 'text' && request.key === 'a:att-2') status.text = TEXT
    }
    return status
  }
}

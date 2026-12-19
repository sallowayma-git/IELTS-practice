// Text typed in ComposePage before the stored draft has been read: written once
// the read finishes, unless a meaningful stored draft waits behind the recover
// banner, in which case it is held until the learner chooses.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'

const root = new URL('../../../apps/writing-vue/src/', import.meta.url)
const { useDraftSaveQueue } = await import(new URL('modules/reading-unified/composables/useDraftSaveQueue.js', root))
const wait = (ms) => new Promise(resolve => setTimeout(resolve, ms))

function load(storedDraft, persist = async payload => ({ ...payload, updatedAt: 'now' })) {
  const writes = []
  let release
  const gate = new Promise(resolve => { release = resolve })
  const source = readFileSync(new URL('composables/useDraft.js', root), 'utf8')
    .replace(/^import [^\n]*\n/gm, '').replace('export function useDraft', 'function useDraft')
  const useDraft = new Function('deps', `
    const { onBeforeUnmount, getDraft, persistDraft, newIdempotencyKey, writingTopicModeToAttemptMode, useActiveTime, useDraftSaveQueue } = deps
    ${source}
    return useDraft
  `)({
    onBeforeUnmount: () => {},
    getDraft: async () => { await gate; return { draft: storedDraft } },
    persistDraft: async (payload) => { writes.push(payload.contentText); return { draft: await persist(payload) } },
    newIdempotencyKey: () => 'key',
    writingTopicModeToAttemptMode: () => 'freeform',
    useActiveTime: () => ({ reset() {}, read: () => 0 }),
    useDraftSaveQueue
  })
  const editor = { content: '' }
  const draft = useDraft('compose-essay', () => ({ task_type: 'task2', topic_mode: 'free', topic_text: 'topic', content: editor.content }))
  return { draft, editor, writes, finishRead: release }
}

const stored = { contentText: 'older saved essay', taskType: 'task2', mode: 'freeform', promptSnapshot: '{"topic_text":"topic"}' }

test('submitted cleanup only clears a matching saved version and leaves newer edits recoverable', async () => {
  for (const later of ['unchanged', 'pending', 'saved', 'before watcher']) {
    const payloads = []
    const { draft, editor, writes, finishRead } = load(null, async payload => {
      payloads.push(payload)
      return { contentText: payload.contentText, updatedAt: String(payloads.length) }
    })
    finishRead()
    await draft.loadDraft()
    editor.content = 'A'
    const revision = await draft.prepareSubmission()
    assert.equal(revision.contentText, 'A')
    if (later !== 'unchanged') editor.content = 'A B'
    if (later === 'pending' || later === 'saved') draft.scheduleSave()
    if (later === 'saved') await draft.flushScheduled()
    await draft.clearSubmittedDraft(revision)
    assert.equal(await draft.flushScheduled(), true)
    assert.deepEqual(writes, ['A', later === 'unchanged' ? '' : 'A B'])
    if (later === 'unchanged') assert.equal(payloads[1].expectedDraft, revision)
  }
})

test('submission waits for an in-flight autosave and aborts on failed persistence', async () => {
  let finish
  const gate = new Promise(resolve => { finish = resolve })
  const { draft, editor, finishRead, writes } = load(null, async payload => {
    if (payload.contentText === 'older') await gate
    if (payload.contentText === 'failed') throw new Error('offline')
    return { contentText: payload.contentText }
  })
  finishRead()
  await draft.loadDraft()
  editor.content = 'older'
  draft.scheduleSave()
  const inFlight = draft.flushScheduled()
  await Promise.resolve()
  editor.content = 'latest'
  const preparing = draft.prepareSubmission()
  assert.deepEqual(writes, ['older'])
  finish()
  await inFlight
  assert.equal((await preparing).contentText, 'latest')
  assert.deepEqual(writes, ['older', 'latest'])
  editor.content = 'failed'
  assert.equal(await draft.prepareSubmission(), null)
  assert.equal(draft.saveError.value, 'offline')
})

test('text typed before the stored-draft read finishes is saved once it finishes (nothing stored)', async () => {
  const { draft, editor, writes, finishRead } = load(null)
  const reading = draft.hasDraft({ hold: true })
  editor.content = 'typed early'
  draft.scheduleSave()
  await wait(700)
  assert.deepEqual(writes, [], 'nothing may be written before the stored draft was read')
  finishRead()
  assert.equal(await reading, false)
  await wait(900)
  assert.deepEqual(writes, ['typed early'])
})

test('text typed early does not overwrite a stored draft that awaits recover or discard', async () => {
  const { draft, editor, writes, finishRead } = load(stored)
  const reading = draft.hasDraft({ hold: true })
  editor.content = 'typed early'
  draft.scheduleSave()
  finishRead()
  assert.equal(await reading, true)
  editor.content = 'typed early, more'
  draft.scheduleSave()
  await wait(900)
  assert.deepEqual(writes, [], 'the older draft was overwritten behind the banner')
  assert.equal(await draft.flushScheduled(), false, 'leaving must not claim the typed text is saved')
})

test('choosing a stored draft releases the held text', async () => {
  const { draft, editor, writes, finishRead } = load(stored)
  const reading = draft.hasDraft({ hold: true })
  editor.content = 'typed early'
  draft.scheduleSave()
  finishRead()
  await reading
  draft.releaseAutoSave() // discard path: the typed text becomes the draft
  await wait(900)
  assert.deepEqual(writes, ['typed early'])
})

test('a blank stored draft is not protected', async () => {
  const { draft, editor, writes, finishRead } = load({ contentText: '', taskType: 'task2', mode: 'freeform', promptSnapshot: '' })
  const reading = draft.hasDraft({ hold: true })
  editor.content = 'typed early'
  draft.scheduleSave()
  finishRead()
  assert.equal(await reading, false)
  await wait(900)
  assert.deepEqual(writes, ['typed early'])
})

test('ComposePage lets the learner type while the draft is read and keeps the banner rule', () => {
  const page = readFileSync(new URL('views/ComposePage.vue', root), 'utf8')
  const inert = page.match(/:inert="([^"]+)"/)[1]
  assert.match(inert, /showDraftNotification/, 'the shell stays inert behind the banner')
  assert.doesNotMatch(inert.replace(/\(!draftReady && !!draftLoadError\)/, ''), /draftReady/, 'the editor must accept text while the draft is read')
  assert.match(page, /:disabled="!draftReady" @click="scheduleSave\(\)"/, 'the save button must not look pressable before saving is possible')
  assert.match(page, /hasDraft\(\{ hold: true \}\)/)
  assert.equal((page.match(/releaseAutoSave\(\)/g) || []).length, 2, 'recover + discard')
})

import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import {
  requireWritingAttemptMode,
  writingTopicModeToAttemptMode
} from '../../../apps/writing-vue/src/api/writing-mode.js'

assert.equal(writingTopicModeToAttemptMode('free'), 'freeform')
assert.equal(writingTopicModeToAttemptMode('bank'), 'bank')
assert.equal(requireWritingAttemptMode('freeform'), 'freeform')
assert.equal(requireWritingAttemptMode('bank'), 'bank')
assert.throws(() => writingTopicModeToAttemptMode(''), /free or bank/)
assert.throws(() => requireWritingAttemptMode(undefined), /freeform or bank/)
assert.throws(() => requireWritingAttemptMode('single'), /freeform or bank/)

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..', '..')
const clientSource = fs.readFileSync(path.join(repoRoot, 'apps/writing-vue/src/api/client.js'), 'utf8')
const composeSource = fs.readFileSync(path.join(repoRoot, 'apps/writing-vue/src/views/ComposePage.vue'), 'utf8')
const retrySource = fs.readFileSync(path.join(repoRoot, 'apps/writing-vue/src/views/EvaluatingPage.vue'), 'utf8')
const initialStartSource = clientSource.slice(
  clientSource.indexOf('async start(payload)'),
  clientSource.indexOf('async cancel(sessionId)')
)
assert.match(clientSource, /const mode = requireWritingAttemptMode\(payload\.mode\)/)
assert.doesNotMatch(clientSource, /mode:\s*payload\.mode\s*\|\|\s*['"]bank['"]/)
assert.match(composeSource, /mode:\s*attemptMode/)
assert.match(clientSource, /async function startSubmittedEvaluation\(payload\)/)
assert.match(clientSource, /async retry\(payload\)\s*\{\s*return startSubmittedEvaluation\(payload\)/)
assert.ok(retrySource.includes('evaluate.retry({'))
assert.doesNotMatch(retrySource, /mode:\s*retryPayload\.mode/)
assert.ok(
  initialStartSource.indexOf('await submitAttempt') < initialStartSource.indexOf('return await startSubmittedEvaluation'),
  'writing must persist submit before the provider boundary'
)
assert.match(initialStartSource, /error\.attemptId = attemptId/)
assert.match(composeSource, /if \(err\?\.attemptId\)/)
assert.match(retrySource, /function retryTaskType\(\)/)
assert.doesNotMatch(retrySource, /function buildRetryPayload\(\)/)

console.log('writing mode: ok')

// P0: the "保存草稿" button must not hand its MouseEvent to scheduleSave as a
// draft override (that persisted a blank essay), and a failed scratch-draft
// cleanup after a successful submit must not strand the user on a page where
// retry starts a second billed evaluation.
const draftSource = fs.readFileSync(path.join(repoRoot, 'apps/writing-vue/src/composables/useDraft.js'), 'utf8')
assert.doesNotMatch(composeSource, /@click="scheduleSave"/)
assert.match(draftSource, /function isDraftOverride\(value\)/)
// Inert behind the recover banner and after a failed draft read; typing while the read is pending is
// allowed (writingDraftHydration.test.mjs: held until the read finishes, never over a stored draft).
assert.match(composeSource, /:inert="showDraftNotification \|\| \(!draftReady && !!draftLoadError\) \|\| isSubmitting"/)
assert.match(draftSource, /if \(isDraftOverride\(override\)\) return normalizeDraft\(override\)/)
const submitSource = composeSource.slice(composeSource.indexOf('async function submitEssay()'))
assert.match(submitSource, /await clearSubmittedDraft\(submittedDraft\)\.catch\(/)

// Exercise the actual submit and navigation handlers while both writes are held.
{
  const guard = composeSource.slice(composeSource.indexOf('function blockedDuringSubmission('), composeSource.indexOf('const categoryOptions'))
  const submit = submitSource.slice(0, submitSource.indexOf('</script>'))
  let finishSave, finishEvaluation, leave, update
  const saved = new Promise(resolve => { finishSave = resolve })
  const started = new Promise(resolve => { finishEvaluation = resolve })
  const submitted = []
  const routes = []
  const cleaned = []
  const revision = { contentText: 'A' }
  const handlers = new Function('deps', `
    const { useDraftLeaveGuard, prepareSubmission, evaluate, router, clearSubmittedDraft } = deps
    const isSubmitting = { value: false }, canSubmit = { get value() { return !isSubmitting.value } }
    const document = {}, nextTick = async () => {}, flushScheduled = async () => true
    const error = {}, restoreNotice = {}, getSubmitBlockReason = () => '', resumeAttemptId = null
    const content = { value: 'A' }, customTopicText = { value: 'topic' }, topicMode = { value: 'free' }
    const taskType = { value: 'task2' }, wordCount = { value: 1 }, activeTime = { read: () => 0 }
    const writingTopicModeToAttemptMode = () => 'freeform'
    let evaluationTarget = null
    ${guard}
    ${submit}
    return { submitEssay, isSubmitting }
  `)({
    useDraftLeaveGuard: (onLeave, onUpdate) => { leave = onLeave; update = onUpdate },
    prepareSubmission: () => saved,
    evaluate: { start: async payload => { submitted.push(payload); return started } },
    clearSubmittedDraft: async draft => { cleaned.push(draft) },
    router: { push: async route => { routes.push(route); return leave(route) } }
  })
  const pending = handlers.submitEssay()
  assert.equal(handlers.isSubmitting.value, true)
  assert.equal(await leave(), false, 'window close must wait')
  assert.equal(update({ query: {} }, { query: {} }), true, 'same-page route update must run the guard')
  assert.equal(await leave({ name: 'PracticeLibrary' }), false)
  assert.equal(submitted.length, 0)
  finishSave(revision)
  await new Promise(resolve => setImmediate(resolve))
  await handlers.submitEssay()
  assert.deepEqual(submitted.map(payload => payload.content), ['A'])
  assert.equal(await leave({ name: 'Evaluating', params: { sessionId: 'another' } }), false)
  finishEvaluation({ sessionId: 'attempt-1' })
  await pending
  assert.equal(handlers.isSubmitting.value, false)
  assert.deepEqual(cleaned, [revision])
  assert.deepEqual(routes, [{ name: 'Evaluating', params: { sessionId: 'attempt-1' } }])
  await handlers.submitEssay()
  assert.equal(submitted.length, 1, 'retrying navigation must not submit twice')
  assert.equal(routes.length, 2)
}

const dataModule = source => `data:text/javascript;base64,${Buffer.from(source).toString('base64')}`
const queueModuleSource = fs.readFileSync(
  path.join(repoRoot, 'apps/writing-vue/src/modules/reading-unified/composables/useDraftSaveQueue.js'), 'utf8'
)
  .replace(/import \{ t \} from '[^']+'/, 'const t = key => key')
  .replace("import { ref } from 'vue'", 'const ref = value => ({ value })')
const draftModuleSource = draftSource
  .replace("import { onBeforeUnmount } from 'vue'", 'const onBeforeUnmount = () => {}')
  .replace(
    /import \{ getDraft, newIdempotencyKey, saveDraft as persistDraft \} from '[^']+'/,
    `let draft
    export const writes = []
    export function setDraft(value) { draft = value }
    const getDraft = async () => ({ draft })
    const newIdempotencyKey = () => 'draft-test'
    const persistDraft = async (payload) => { writes.push(payload); return { draft: payload } }`
  )
  .replace(
    '@/api/writing-mode.js',
    pathToFileURL(path.join(repoRoot, 'apps/writing-vue/src/api/writing-mode.js')).href
  )
  .replace('@/modules/reading-unified/composables/useDraftSaveQueue.js', dataModule(queueModuleSource))
  .replace("import { useActiveTime } from './useActiveTime.js'", 'let spent = 0\nconst useActiveTime = () => ({ read: () => spent, reset: (ms = 0) => { spent = ms || 0 } })')
const { useDraft, setDraft, writes } = await import(dataModule(draftModuleSource))
const resumed = useDraft('compose-essay', null, { attemptId: 'attempt-clone-example' })
const chartFacts = 'Train usage: 20% in 2000.'
setDraft({
  attemptId: 'attempt-clone-example',
  taskType: 'task1',
  mode: 'bank',
  assetId: 'topic-chart',
  promptSnapshot: 'Summarise the chart.',
  contentText: 'The chart shows train usage.',
  chartFacts,
})
const bankClone = await resumed.loadDraft()
assert.equal(bankClone.task_type, 'task1')
assert.equal(bankClone.topic_mode, 'bank')
assert.equal(bankClone.topic_id, 'topic-chart')
assert.equal(bankClone.topic_text, 'Summarise the chart.')
assert.equal(bankClone.chart_facts, chartFacts)

setDraft({
  task_type: 'task1',
  mode: 'freeform',
  prompt_snapshot: 'Summarise the table.',
  chart_facts: chartFacts,
})
const freeClone = await resumed.loadDraft()
assert.equal(freeClone.task_type, 'task1')
assert.equal(freeClone.topic_mode, 'free')
assert.equal(freeClone.topic_id, null)
assert.equal(freeClone.topic_text, 'Summarise the table.')
assert.equal(freeClone.chart_facts, chartFacts)

setDraft({
  promptSnapshot: JSON.stringify({
    task_type: 'task1', topic_mode: 'bank', topic_id: 'topic-autosave', topic_text: 'Summarise the graph.',
  }),
})
const autosave = await resumed.loadDraft()
assert.equal(autosave.task_type, 'task1')
assert.equal(autosave.topic_mode, 'bank')
assert.equal(autosave.topic_id, 'topic-autosave')
assert.equal(autosave.topic_text, 'Summarise the graph.')

setDraft(null)
const closingDraft = useDraft('close-test', () => ({ content: 'latest edit' }))
closingDraft.scheduleSave()
assert.equal(await closingDraft.flushScheduled(), false)
assert.equal(writes.length, 0)
await closingDraft.loadDraft()
assert.equal(await closingDraft.flushScheduled(), true)
assert.deepEqual(writes.map(write => write.contentText), ['latest edit'])
assert.equal(await closingDraft.flushScheduled(), true)
assert.equal(writes.length, 1)

// Writing time belongs to the essay: kept with the draft, dropped with an unwritten topic.
setDraft({ attemptId: 'timed', mode: 'freeform', contentText: '', promptSnapshot: JSON.stringify({ topic_mode: 'free', topic_text: 'A' }), durationMs: 60000 })
const timed = useDraft('timed')
await timed.loadDraft()
assert.equal(timed.activeTime.read(), 60000)
writes.length = 0
timed.scheduleSave({ topic_mode: 'free', topic_text: 'A', content: 'First idea.' })
await timed.flushScheduled()
assert.equal(writes.at(-1).durationMs, 60000, 'the first words keep the planning time')
timed.scheduleSave({ topic_mode: 'free', topic_text: 'A', content: '' })
await timed.flushScheduled()
timed.scheduleSave({ topic_mode: 'free', topic_text: 'B', content: '' })
await timed.flushScheduled()
assert.equal(writes.at(-1).durationMs, 0, 'another topic starts from nothing')

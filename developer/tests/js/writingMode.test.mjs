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
// Hydration gate: autosave (timer and unmount flush) must not write before the
// stored draft was read successfully, or a failed load lets an empty editor
// overwrite the saved draft.
assert.match(draftSource, /let hydrated = false/)
assert.match(draftSource, /generation !== saveGeneration \|\| !hydrated/)
assert.match(draftSource, /await getDraft\(attemptId\)\s+hydrated = true/)
assert.match(draftSource, /if \(hydrated && lastSnapshot && signature\(lastSnapshot\)/)
assert.match(draftSource, /if \(isDraftOverride\(override\)\) return normalizeDraft\(override\)/)
const submitSource = composeSource.slice(composeSource.indexOf('async function submitEssay()'))
assert.match(submitSource, /await discardDraft\(\)\.catch\(/)

const draftModuleSource = draftSource
  .replace("import { onBeforeUnmount } from 'vue'", 'const onBeforeUnmount = () => {}')
  .replace(
    /import \{ getDraft, newIdempotencyKey, saveDraft as persistDraft \} from '[^']+'/,
    `let draft
    export function setDraft(value) { draft = value }
    const getDraft = async () => ({ draft })
    const newIdempotencyKey = () => 'draft-test'
    const persistDraft = async (payload) => ({ draft: payload })`
  )
  .replace(
    '@/api/writing-mode.js',
    pathToFileURL(path.join(repoRoot, 'apps/writing-vue/src/api/writing-mode.js')).href
  )
const { useDraft, setDraft } = await import(`data:text/javascript;base64,${Buffer.from(draftModuleSource).toString('base64')}`)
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

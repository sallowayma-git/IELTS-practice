import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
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

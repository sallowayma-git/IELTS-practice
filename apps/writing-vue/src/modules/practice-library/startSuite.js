import { suiteWorkflow } from '../../api/commands.js'

const EXAM_ROUTES = { reading: 'PracticeReading', listening: 'PracticeListening' }

function firstPart(suite, repeated) {
  return {
    name: EXAM_ROUTES[suite.activity || 'reading'], params: { assetId: suite.sequence[0].assetId },
    query: { suiteSessionId: suite.sessionId, suiteStart: '1', suiteRepeated: repeated?.join(',') || undefined }
  }
}

export async function restartSuite(suite, idempotencyKey, mode = suite.flowMode, pending = {}) {
  const flowMode = ['simulation', 'classic', 'stationary'].includes(mode) ? mode : 'classic'
  if (suite.restartSource) {
    return prepareAndStart(pending, { activity: suite.activity, flowMode, idempotencyKey, ...suite.restartSource })
  }
  const next = await suiteWorkflow.restart({ suiteId: suite.sessionId, flowMode, idempotencyKey })
  return firstPart(next)
}

/**
 * Compose, preview, start and open a suite, for either subject and any source.
 * `pending` is the caller's object: it keeps the composed set, so a retry after a
 * lost reply asks for the same suite instead of another one.
 */
export async function startSuite(pending, { router, onStarted, ...options }) {
  const target = await prepareAndStart(pending, options)
  onStarted?.()
  const failure = await router.push(target)
  if (failure instanceof Error) throw failure
  pending.identity = null
}

async function prepareAndStart(pending, {
  activity, flowMode, frequencyScope = 'all', sourceScope = 'all',
  selections = [], randomProvider = 'local', legacySuiteId, completedCopies, idempotencyKey
}) {
  const selectionMode = selections.length ? 'custom' : 'random'
  const useJiufen = selections.length ? selections.some(item => item.provider === 'jiufen') : randomProvider === 'jiufen'
  const identity = JSON.stringify({ activity, flowMode, frequencyScope, sourceScope, selections, useJiufen, legacySuiteId })
  try {
    if (pending.identity !== identity) {
      const source = useJiufen || legacySuiteId ? { activity, selectionMode, selections, ...(legacySuiteId ? { legacySuiteId } : {}) } : undefined
      const sequence = source ? [] : selections.map(({ assetId }) => ({ assetId }))
      const prepared = await suiteWorkflow.prepare({ sequence, frequencyScope, sourceScope }, source, completedCopies)
      const repeated = prepared.repeatedCategories
      Object.assign(pending, { identity, prepared, repeated, key: idempotencyKey || `suite-start-${crypto.randomUUID()}` })
    }
    const { prepared, repeated, key } = pending
    const suite = await suiteWorkflow.start({
      flowMode, frequencyScope, sourceScope, selectionMode,
      sequence: prepared.sequence,
      fingerprints: Object.fromEntries(prepared.passages.map(passage => [passage.assetId, passage.fingerprint])),
      idempotencyKey: key
    })
    return firstPart(suite, repeated)
  } catch (failure) {
    if (failure?.code === 'modes.error') pending.identity = null
    throw failure
  }
}

import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import * as routing from '../../../apps/writing-vue/src/modules/practice-reading/coachTurnRouting.js'
import * as coreTranscript from '../../../apps/writing-vue/src/modules/coach-core/coachTranscript.js'

// Coach panel lifecycle: what the learner sees while a request runs, how a
// failure leaves a way forward, and that drafts/threads never bleed together.

const appRequire = createRequire(new URL('../../../apps/writing-vue/package.json', import.meta.url))
const ts = appRequire('typescript')
const readApp = (path) => readFileSync(new URL(`../../../apps/writing-vue/src/${path}`, import.meta.url), 'utf8')
const compiled = ts.transpileModule(readApp('modules/practice-reading/useReadingCoach.ts'), {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 }
}).outputText

const settle = () => new Promise((resolve) => setImmediate(resolve))
const failure = (code, message = code) => Object.assign(new Error(message), { code })
test('the next coach action sees a new passage selection before focus clears it', () => {
  const selectionModule = ts.transpileModule(readApp('modules/practice-reading/selectionContext.js'), {
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 }
  }).outputText
  const doc = new EventTarget()
  const passage = { closest: selector => selector === '.passage-panel, .question-panel' ? passage : null }
  let text = ''
  const browser = { getSelection: () => ({ anchorNode: passage, toString: () => text }) }
  const api = {}
  new Function('require', 'exports', 'document', 'window', selectionModule)(
    () => ({ normalizeQuestionId: value => value }), api, doc, browser
  )
  let captured
  const stop = api.watchSelectionContext(value => value, context => { captured = context.text })
  const select = value => {
    text = value
    doc.dispatchEvent(new Event('selectionchange'))
  }

  select('First selection')
  select('Second selection')
  select('')
  assert.equal(captured, 'Second selection')
  stop()
  select('After cleanup')
  assert.equal(captured, 'Second selection')
})

const userRow = (id, content) => ({ id, role: 'user', status: 'completed', content })
const answerRow = (id, content = 'answer') => ({ id, role: 'assistant', status: 'completed', content })

test('suite display numbers never replace canonical AI question identity', async () => {
  let sent
  const module=createModule({query:async payload=>{sent=payload;return {answer:'explanation'}}})
  const coach=module.useReadingCoach({
    submissionSource:()=>({sessionId:'child',examId:'p2',answerComparison:{q1:{questionId:'q1'},q2:{questionId:'q2'}}}),
    readActiveQuestionId:()=> 'q2',
    getDisplayLabel:id=>id==='q2'?'15':'14'
  })
  await coach.runCoachQuickAction('hint')
  assert.deepEqual(sent.focusQuestionNumbers,['15'])
  assert.deepEqual(sent.focusQuestionIds,['q2'])
})

// One composable instance per call, sharing the module (and its draft store)
// the way two page instances in one app do. `state.submission` is swappable.
function createModule(api) {
  const vue = {
    ref: (value) => ({ value }),
    computed: (getter) => ({ get value() { return getter() } }),
    unref: (value) => value?.value ?? value
  }
  const module = { exports: {} }
  new Function('require', 'module', 'exports', compiled)(
    (name) => name === 'vue' ? vue : name === './api' ? { readingCoachApi: api, readingSessionApi: {} } : name === './coachTurnRouting.js' ? routing : name === '../coach-core/coachTranscript.js' ? coreTranscript : appRequire(name),
    module, module.exports
  )
  return module.exports
}

function harness({ query, listMessages, selected = null, activeQuestion = '' } = {}) {
  const state = { submission: { sessionId: 'attempt-1', examId: 'exam-1' }, activeQuestion }
  const api = {
    query: query || (async () => ({ threadId: 't1', answer: 'answer', messages: [userRow('u1', 'q'), answerRow('a1')] })),
    listMessages: listMessages || (async () => ({ threadId: 't1', messages: [] })),
    listFeedback: async () => []
  }
  const exports = createModule(api)
  const coach = exports.useReadingCoach({
    submissionSource: () => state.submission,
    readSelectedContext: () => selected,
    readActiveQuestionId: () => state.activeQuestion
  })
  coach.refreshSelectedContext() // the live selection watcher's capture
  return { coach, state, exports }
}

test('current-question actions follow review navigation instead of the first wrong questions', async () => {
  const payloads = []
  const { coach, state } = harness({
    activeQuestion: 'q2',
    query: async payload => { payloads.push(payload); return { answer: 'explanation' } }
  })
  state.submission.coachContext = { wrongQuestions: ['10', '11', '12'] }
  await coach.runCoachQuickAction('hint')
  assert.deepEqual(payloads[0].focusQuestionNumbers, ['2'])
  assert.equal(payloads[0].content, '给我一点提示（Q2）', 'the learner sees the short display text')
  assert.match(payloads[0].taskInstructions, /重点看 Q2/, 'the template travels hidden')
  state.activeQuestion = 'q27'
  await coach.runCoachQuickAction('similar')
  assert.deepEqual(payloads[1].focusQuestionNumbers, ['27'])
  state.activeQuestion = ''
  await coach.runCoachQuickAction('hint')
  assert.deepEqual(payloads[2].focusQuestionNumbers, ['10', '11', '12'])
})

test('an explicit text selection takes precedence over the review navigation focus', async () => {
  let sent
  const { coach } = harness({
    activeQuestion: 'q2',
    selected: { scope: 'question', text: 'Selected question', questionNumbers: ['7'] },
    query: async payload => { sent = payload; return { answer: 'explanation' } }
  })
  await coach.runCoachQuickAction('hint')
  assert.deepEqual(sent.focusQuestionNumbers, ['7'])
})

test('the question shows as soon as it is sent, and the stored rows replace it', async () => {
  let release
  const { coach } = harness({
    query: async () => {
      await new Promise((resolve) => { release = resolve })
      return { threadId: 't1', answer: 'answer', messages: [userRow('u1', 'Why?'), answerRow('a1')] }
    }
  })
  coach.coachQuery.value = 'Why?'
  const pending = coach.askCoach()
  assert.deepEqual(coach.coachTranscript.value.map((entry) => [entry.role, entry.content, entry.persisted]), [['user', 'Why?', false]])
  assert.equal(coach.coachQuery.value, '', 'the box is emptied on send')
  release()
  await pending
  assert.deepEqual(coach.coachTranscript.value.map((entry) => entry.id), ['u1', 'a1'])
})

test('a failed question goes back in the box and offers a retry, not a dead end', async () => {
  let attempts = 0
  const { coach } = harness({
    query: async () => {
      attempts += 1
      if (attempts === 1) throw failure('coach.provider_failed', 'provider timeout')
      return { threadId: 't1', answer: 'answer', messages: [userRow('u1', 'Why?'), answerRow('a1')] }
    }
  })
  coach.coachQuery.value = 'Why?'
  await coach.askCoach()
  assert.equal(coach.coachQuery.value, 'Why?')
  assert.equal(coach.coachRetryKind.value, 'plain')
  assert.equal(coach.coachTranscript.value.at(-1).isError, true)

  await coach.retryCoachQuery('same')
  assert.equal(attempts, 2)
  assert.equal(coach.coachQuery.value, '', 'retrying consumes the restored draft')
  assert.equal(coach.coachRetryKind.value, '')
  assert.deepEqual(coach.coachTranscript.value.map((entry) => entry.id), ['u1', 'a1'])
})

test('a typed draft is not overwritten by a failed send', async () => {
  const { coach } = harness({ query: async () => { throw failure('coach.provider_failed') } })
  coach.coachQuery.value = 'first'
  const pending = coach.askCoach()
  coach.coachQuery.value = 'second thought'
  await pending
  assert.equal(coach.coachQuery.value, 'second thought')
})

test('truncated output offers a short retry that asks for a brief answer once', async () => {
  const queries = []
  const { coach } = harness({
    query: async (payload) => {
      queries.push([payload.content, payload.taskInstructions])
      throw failure('coach.output_truncated')
    }
  })
  coach.coachQuery.value = 'Explain Q7'
  await coach.askCoach()
  assert.equal(coach.coachRetryKind.value, 'truncated')
  await coach.retryCoachQuery('short')
  await coach.retryCoachQuery('short')
  const hint = '（请用不超过 5 句话简要回答）'
  // The ask for brevity is a hidden instruction: the learner's words never change.
  assert.deepEqual(queries, [['Explain Q7', ''], ['Explain Q7', hint], ['Explain Q7', hint]])
})

test('context overflow offers a compact retry only because it clips a long selection', async () => {
  const payloads = []
  const selected = { text: 'x'.repeat(900), scope: 'passage', questionNumbers: ['7'] }
  const { coach } = harness({
    selected,
    query: async (payload) => {
      payloads.push(payload)
      throw failure('coach.context_exceeded')
    }
  })
  coach.coachQuery.value = 'Why?'
  await coach.askCoach()
  assert.equal(coach.coachRetryKind.value, 'context', 'a 900-character selection can be shortened')
  await coach.retryCoachQuery('compact')

  const [full, compact] = payloads
  assert.equal(full.selectedText.length, 900)
  assert.equal(compact.selectedText.length, 200, 'the selection is clipped; that is what compaction changes')
  // Nothing is left to clip: the same request would overflow again, so no retry is offered.
  assert.equal(coach.coachRetryKind.value, 'context_limit')
})

test('a context overflow with nothing to clip offers no retry that cannot help', async () => {
  const payloads = []
  const { coach } = harness({
    query: async (payload) => {
      payloads.push(payload)
      throw failure('coach.context_exceeded')
    }
  })
  coach.coachQuery.value = 'Why?'
  await coach.askCoach()
  assert.equal(payloads.length, 1)
  assert.equal(payloads[0].selectedText, '')
  // The host rebuilds the passage, questions and answers itself and does not read
  // the client's attempt context, so no compact resend would send the model less.
  assert.equal(coach.coachRetryKind.value, 'context_limit')
})

test('a failed review offers a retry that re-runs the review', async () => {
  const actions = []
  const { coach } = harness({
    query: async (payload) => {
      actions.push(payload.action)
      if (actions.length === 1) throw failure('coach.provider_failed')
      return { threadId: 't1', answer: 'review', assistantMessage: { content: 'review' }, messages: [answerRow('a1', 'review')] }
    }
  })
  await coach.runCoachQuickAction('review')
  assert.equal(coach.llmReviewStatus.value, 'failed')
  assert.equal(coach.coachRetryKind.value, 'plain')
  await coach.retryCoachQuery('same')
  assert.deepEqual(actions, ['review_set', 'review_set'])
  assert.equal(coach.llmReviewStatus.value, 'success')
})

test('a running review blocks a second request instead of racing it on the same thread', async () => {
  let release
  const queries = []
  const { coach } = harness({
    query: async (payload) => {
      queries.push(payload.action)
      await new Promise((resolve) => { release = resolve })
      return { threadId: 't1', answer: 'ok', assistantMessage: { content: 'ok' }, messages: [answerRow('a1', 'ok')] }
    }
  })
  const review = coach.runCoachQuickAction('review')
  assert.equal(coach.coachLoading.value, true)
  coach.coachQuery.value = 'Why?'
  assert.equal(coach.canAskCoach.value, false)
  await coach.runCoachQuickAction('hint')
  await coach.askCoach()
  assert.deepEqual(queries, ['review_set'])
  release()
  await review
  assert.equal(coach.coachLoading.value, false)
})

test('a question sent while the history loads keeps its pending bubble', async () => {
  let finishHistory
  let finishQuery
  const { coach, state } = harness({
    listMessages: () => new Promise((resolve) => { finishHistory = () => resolve({ threadId: 't1', messages: [userRow('old-u', 'earlier'), answerRow('old-a', 'earlier answer')] }) }),
    query: () => new Promise((resolve) => { finishQuery = () => resolve({ threadId: 't1', answer: 'new', messages: [userRow('old-u', 'earlier'), answerRow('old-a', 'earlier answer'), userRow('u2', 'Why?'), answerRow('a2', 'new')] }) })
  })
  coach.hydrateReadingCoachFromSubmission(state.submission)
  coach.coachQuery.value = 'Why?'
  const pending = coach.askCoach()
  finishHistory()
  await settle()
  assert.deepEqual(coach.coachTranscript.value.map((entry) => entry.content), ['earlier', 'earlier answer', 'Why?'])
  finishQuery()
  await pending
  assert.deepEqual(coach.coachTranscript.value.map((entry) => entry.id), ['old-u', 'old-a', 'u2', 'a2'])
})

test('drafts belong to their thread: no leak across attempts, restored on return', () => {
  const { coach, state } = harness()
  coach.hydrateReadingCoachFromSubmission(state.submission)
  coach.coachQuery.value = 'draft for A'

  coach.resetReadingCoachState()
  assert.equal(coach.coachQuery.value, '', 'reset leaves no draft behind')
  state.submission = { sessionId: 'attempt-2' }
  coach.hydrateReadingCoachFromSubmission(state.submission)
  assert.equal(coach.coachQuery.value, '', 'attempt B does not see the draft of A')
  coach.coachQuery.value = 'draft for B'

  coach.resetReadingCoachState()
  state.submission = { sessionId: 'attempt-1' }
  coach.hydrateReadingCoachFromSubmission(state.submission)
  assert.equal(coach.coachQuery.value, 'draft for A')
})

test('drafts survive the page being rebuilt for another route', () => {
  const api = { listMessages: async () => ({ messages: [] }), listFeedback: async () => [], query: async () => ({}) }
  const exports = createModule(api)
  const submission = { sessionId: 'attempt-1' }
  const first = exports.useReadingCoach({ submissionSource: () => submission })
  first.hydrateReadingCoachFromSubmission(submission)
  first.coachQuery.value = 'kept'
  first.resetReadingCoachState() // what the page does when it unmounts

  const second = exports.useReadingCoach({ submissionSource: () => submission })
  second.hydrateReadingCoachFromSubmission(submission)
  assert.equal(second.coachQuery.value, 'kept')
})

test('a history load failure is shown with a way to reload, and reloading clears it', async () => {
  let fail = true
  const { coach, state } = harness({
    listMessages: async () => {
      if (fail) throw failure('db.error', 'database is locked')
      return { threadId: 't1', messages: [userRow('u1', 'q'), answerRow('a1')] }
    }
  })
  coach.hydrateReadingCoachFromSubmission(state.submission)
  await settle()
  assert.equal(coach.coachHistoryFailed.value, true)
  assert.match(coach.coachNotice.value, /对话记录加载失败/)
  fail = false
  coach.reloadCoachHistory()
  await settle()
  assert.equal(coach.coachHistoryFailed.value, false)
  assert.equal(coach.coachNotice.value, '')
  assert.equal(coach.coachTranscript.value.length, 2)
})

test('asking about a selection with nothing selected says so', async () => {
  const { coach } = harness()
  await coach.runCoachSelectionAction('explain_selection')
  assert.equal(coach.coachNotice.value, '请先选中题干或原文片段。')
})

test('leaving the page (reset) drops the open stream and any pending bubble', async () => {
  let streamed
  let release
  const { coach } = harness({
    query: async (_payload, _sessionId, options) => {
      streamed = options.onDelta
      options.onDelta('half')
      await new Promise((resolve) => { release = resolve })
      return { threadId: 't1', answer: 'late', messages: [userRow('u1', 'Why?'), answerRow('a1', 'late')] }
    }
  })
  coach.coachQuery.value = 'Why?'
  const pending = coach.askCoach()
  coach.resetReadingCoachState()
  streamed('more')
  release()
  await pending
  assert.deepEqual(coach.coachTranscript.value, [])
  assert.equal(coach.coachLoading.value, false)
})

// The whole-attempt review is retried like an ordinary question: the mode the
// panel offers (short answer, slim context) has to reach the review payload.

test('a truncated whole-attempt review offers a short retry that really asks for a brief review', async () => {
  const payloads = []
  const { coach } = harness({
    query: async (payload) => {
      payloads.push(payload)
      throw failure('coach.output_truncated')
    }
  })
  await coach.runAutomaticReviewCoach()
  assert.equal(coach.coachRetryKind.value, 'truncated')
  await coach.retryCoachQuery('short')

  const hint = '（请用不超过 5 句话简要回答）'
  const [first, retry] = payloads
  assert.equal(first.action, 'review_set')
  assert.ok(!first.taskInstructions.includes(hint), 'the first review does not ask for brevity')
  assert.equal(retry.action, 'review_set', 'still the whole-attempt review')
  assert.equal(retry.content, first.content, 'the learner-visible text never changes')
  assert.equal(retry.taskInstructions, `${first.taskInstructions}
${hint}`)
  // Retrying again must not stack the hint.
  await coach.retryCoachQuery('short')
  assert.equal(payloads[2].taskInstructions, retry.taskInstructions)
})

test('a whole-attempt review that overflowed the context with no selection offers no compact retry', async () => {
  const payloads = []
  const { coach, state } = harness({
    query: async (payload) => {
      payloads.push(payload)
      throw failure('coach.context_exceeded')
    }
  })
  state.submission = {
    sessionId: 'attempt-1',
    answerComparison: { q7: { questionId: 'q7', displayLabel: '7', isCorrect: false, userAnswer: 'A' } },
    questionTimelineLite: [{ q: 7, ms: 1000 }],
    markedQuestions: ['q7']
  }
  await coach.runAutomaticReviewCoach()
  assert.equal(payloads.length, 1)
  assert.equal(payloads[0].action, 'review_set')
  assert.equal(payloads[0].selectedText, '')
  // Nothing the client sends changes what the host puts in the prompt.
  assert.equal(coach.coachRetryKind.value, 'context_limit')
})

test('a whole-attempt review with a long selection is retried with the selection clipped', async () => {
  const payloads = []
  const selected = { text: 'x'.repeat(900), scope: 'passage', questionNumbers: ['7'] }
  const { coach } = harness({
    selected,
    query: async (payload) => {
      payloads.push(payload)
      throw failure('coach.context_exceeded')
    }
  })
  await coach.runAutomaticReviewCoach()
  assert.equal(coach.coachRetryKind.value, 'context')
  await coach.retryCoachQuery('compact')

  const [full, compact] = payloads
  assert.equal(compact.action, 'review_set', 'still the whole-attempt review')
  assert.equal(compact.content, full.content, 'compact keeps the question as it was')
  assert.equal(full.selectedText.length, 900)
  assert.equal(compact.selectedText.length, 200)
  assert.equal(coach.coachRetryKind.value, 'context_limit', 'nothing is left to clip')
})

test('retrying a whole-attempt review as it was resends it unchanged', async () => {
  const payloads = []
  const { coach } = harness({
    query: async (payload) => {
      payloads.push(payload)
      if (payloads.length === 1) throw failure('coach.provider_failed', 'provider timeout')
      return { threadId: 't1', answer: 'review', messages: [answerRow('a1', 'review')] }
    }
  })
  await coach.runAutomaticReviewCoach()
  assert.equal(coach.coachRetryKind.value, 'plain')
  await coach.retryCoachQuery('same')
  assert.equal(payloads.length, 2)
  assert.equal(payloads[1].content, payloads[0].content)
  assert.deepEqual(payloads[1].attemptContext, payloads[0].attemptContext)
})

// Task instructions are ephemeral: the display text is what the learner sees and
// what the host stores; the template rides in `taskInstructions` for one call.
const SELECTED = { text: 'The results were, however, inconclusive.', scope: 'passage', questionNumbers: [], paragraphLabels: [] }

test('a selection action shows a short display text and hides the template', async () => {
  const payloads = []
  const { coach } = harness({ selected: SELECTED, query: async (payload) => { payloads.push(payload); return { answer: 'ok' } } })
  await coach.runCoachSelectionAction('explain_selection')
  const [sent] = payloads
  assert.equal(sent.content, '请你帮我讲解：「The results were, however, inconclusive.」')
  assert.equal(sent.promptKind, 'preset')
  assert.equal(sent.isolated, true)
  assert.match(sent.taskInstructions, /不要输出句子结构树或结构标注/)
  assert.match(sent.taskInstructions, /选中的原文：The results were/)
  assert.equal(sent.selectedText, SELECTED.text, 'the selection still travels as context')
})

test('hint and explain_selection ask for a tutor walk-through, not a report', async () => {
  const payloads = []
  const { coach } = harness({ activeQuestion: 'q2', selected: SELECTED, query: async (payload) => { payloads.push(payload); return { answer: 'ok' } } })
  await coach.runCoachQuickAction('hint')
  await coach.runCoachSelectionAction('explain_selection')
  const [hint, selection] = payloads.map((payload) => payload.taskInstructions)
  for (const rule of ['不要揭示答案', '不要说出答案', '“答案：”行', '小问题', '120 字']) {
    assert.ok(hint.includes(rule), `hint: ${rule}`)
  }
  assert.ok(hint.split(/\r?\n/)[0].includes('不要揭示答案'))
  for (const step of ['为什么难', '主干一句话', '大白话意思', '不要逐词翻译', '作用', '不要推断段落作用', '虚构']) {
    assert.ok(selection.includes(step), `explain_selection: ${step}`)
  }
})

test('the long sentence analysis keeps its template, paragraph and tree out of the display text', async () => {
  const payloads = []
  const { coach } = harness({ query: async (payload) => { payloads.push(payload); return { answer: 'ok' } } })
  const sentence = 'Although the committee, which had met twice, delayed its ruling, the policy that it eventually adopted was widely praised.'
  await coach.runCoachSelectionAction('sentence_analysis', {
    text: sentence, scope: 'passage', paragraphLabels: [], questionNumbers: [],
    sentenceText: sentence, paragraphText: 'FULL PARAGRAPH TEXT', analysis: { tree: 'ROOT' }
  }, 'selection_bar')
  const [sent] = payloads
  assert.equal(sent.action, 'sentence_analysis')
  assert.equal(sent.content, `请帮我深度解析这句：「${sentence.slice(0, 60)}…」`)
  assert.equal(sent.isolated, true)
  assert.match(sent.taskInstructions, /用 Markdown 按以下顺序输出/)
  assert.match(sent.taskInstructions, /原句：Although the committee/)
  assert.match(sent.taskInstructions, /所在段落：FULL PARAGRAPH TEXT/)
  assert.match(sent.taskInstructions, /本地结构树 JSON.*"ROOT"/)
  assert.ok(sent.taskInstructions.length <= 12000)
  assert.equal(sent.content.includes('FULL PARAGRAPH TEXT'), false)
  assert.equal(sent.selectedContext.sentenceText, undefined, 'the bulky fields leave the selection context')
})

test('a repeat of the same structured action within the window keeps history and shrinks the template', async () => {
  const payloads = []
  const { coach } = harness({ selected: SELECTED, query: async (payload) => { payloads.push(payload); return { answer: 'ok' } } })
  await coach.runCoachSelectionAction('explain_selection')
  await coach.runCoachSelectionAction('explain_selection')
  const [first, second] = payloads
  assert.equal(first.isolated, true)
  assert.equal(second.isolated, false)
  assert.equal(second.content, '继续讲解：「The results were, however, inconclusive.」')
  assert.match(second.taskInstructions, /^沿用上一轮讲解方式，不要输出结构树/)
  assert.doesNotMatch(second.taskInstructions, /不要输出句子结构树/)
  assert.match(second.taskInstructions, /选中的原文：The results were/)
  // A different structured action starts clean again.
  await coach.runCoachSelectionAction('locate_evidence')
  assert.equal(payloads[2].isolated, true)
})

test('a failed structured request does not become the last structured turn', async () => {
  const payloads = []
  const { coach } = harness({
    selected: SELECTED,
    query: async (payload) => {
      payloads.push(payload)
      if (payloads.length === 1) throw failure('coach.provider_failed')
      return { answer: 'ok' }
    }
  })
  await coach.runCoachSelectionAction('explain_selection')
  await coach.runCoachSelectionAction('explain_selection')
  assert.equal(payloads[1].isolated, true)
  assert.equal(payloads[1].content.startsWith('请你帮我讲解'), true)
})

test('typed questions and follow-ups continue the conversation: no isolation, no instructions', async () => {
  const payloads = []
  const { coach } = harness({ query: async (payload) => { payloads.push(payload); return { threadId: 't1', answer: 'ok', messages: [userRow('u1', 'Why?'), answerRow('a1')] } } })
  coach.coachQuery.value = 'Why?'
  await coach.askCoach()
  await coach.askCoachFollowUp('And then?')
  for (const sent of payloads) {
    assert.equal(sent.isolated, false)
    assert.equal(sent.taskInstructions, '')
  }
})

test('the review is isolated, shows a short display and streams its answer', async () => {
  const payloads = []
  let sawStreaming = false
  const { coach } = harness({
    query: async (payload, _sessionId, options) => {
      payloads.push(payload)
      options.onDelta('复盘中')
      sawStreaming = coach.coachTranscript.value.some((entry) => entry.status === 'streaming' && entry.content === '复盘中')
      return { threadId: 't1', answer: 'review', messages: [answerRow('a1', 'review')] }
    }
  })
  await coach.runAutomaticReviewCoach()
  assert.equal(payloads[0].action, 'review_set')
  assert.equal(payloads[0].isolated, true)
  assert.equal(payloads[0].content, '请复盘我本次错题')
  assert.match(payloads[0].taskInstructions, /归成 1-3 类/)
  assert.match(payloads[0].taskInstructions, /最该先练的方向/)
  assert.match(payloads[0].taskInstructions, /不要逐题罗列/)
  assert.equal(sawStreaming, true)
  assert.equal(coach.coachTranscript.value.some((entry) => entry.status === 'streaming'), false)
})

test('hydration reads the last structured turn back from the stored rows', async () => {
  const payloads = []
  const recent = new Date(Date.now() - 60_000).toISOString()
  const { coach, state } = harness({
    selected: SELECTED,
    listMessages: async () => ({
      threadId: 't1',
      messages: [
        { id: 'u1', role: 'user', status: 'completed', content: '请你帮我讲解：「…」', createdAt: recent, structuredPayload: { action: 'explain_selection', isolated: true } },
        answerRow('a1')
      ]
    }),
    query: async (payload) => { payloads.push(payload); return { answer: 'ok' } }
  })
  coach.hydrateReadingCoachFromSubmission(state.submission)
  await settle()
  await coach.runCoachSelectionAction('explain_selection')
  assert.equal(payloads[0].isolated, false)
  assert.match(payloads[0].taskInstructions, /^沿用上一轮/)
  coach.resetReadingCoachState()
  coach.refreshSelectedContext()
  await coach.runCoachSelectionAction('explain_selection')
  assert.equal(payloads[1].isolated, true, 'a reset forgets the last structured turn')
})

test('each action keeps its own invariant and verb when it goes compact', async () => {
  const payloads = []
  const { coach, state } = harness({ activeQuestion: 'q2', query: async (payload) => { payloads.push(payload); return { answer: 'ok' } } })
  state.submission.coachContext = { wrongQuestions: [] }
  await coach.runCoachQuickAction('hint')
  await coach.runCoachQuickAction('hint')
  assert.equal(payloads[1].content, '继续给提示（Q2）')
  assert.match(payloads[1].taskInstructions, /^沿用上一轮的提示方式，不要直接给答案/)
  const sentence = { text: 'A b c.', scope: 'passage', paragraphLabels: [], questionNumbers: [], sentenceText: 'A b c.', paragraphText: 'P', analysis: null }
  await coach.runCoachSelectionAction('sentence_analysis', sentence, 'selection_bar')
  await coach.runCoachSelectionAction('sentence_analysis', { ...sentence }, 'selection_bar')
  assert.equal(payloads[3].content, '继续深度解析：「A b c.」')
  assert.match(payloads[3].taskInstructions, /^沿用上一轮长难句解析/)
})

test('clipping is by code point and the short-answer suffix survives it', async () => {
  const payloads = []
  const { coach } = harness({
    selected: { text: 'x', scope: 'passage', questionNumbers: [], paragraphLabels: [] },
    query: async (payload) => {
      payloads.push(payload)
      if (payloads.length === 1) throw failure('coach.output_truncated')
      return { answer: 'ok' }
    }
  })
  const sentence = '𠮷'.repeat(13000)
  await coach.runCoachSelectionAction('sentence_analysis', {
    text: 'x', scope: 'passage', paragraphLabels: [], questionNumbers: [],
    sentenceText: sentence, paragraphText: '', analysis: null
  }, 'selection_bar')
  assert.equal([...payloads[0].taskInstructions].length, 12000)
  assert.doesNotMatch(payloads[0].taskInstructions, /[\ud800-\udbff](?![\udc00-\udfff])/)
  await coach.retryCoachQuery('short')
  const retried = payloads[1].taskInstructions
  assert.ok(retried.endsWith('（请用不超过 5 句话简要回答）'))
  assert.ok([...retried].length <= 12000)
  assert.doesNotMatch(retried, /[\ud800-\udbff](?![\udc00-\udfff])/)
})

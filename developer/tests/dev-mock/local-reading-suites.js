const categories = ['P1', 'P2', 'P3']
const modes = ['simulation', 'classic', 'stationary']

export function mockTimerElapsedMs(timer, nowMs = Date.now()) {
  const end = timer?.running === false ? Math.min(nowMs, timer.pausedAtMs ?? nowMs) : nowMs
  return Math.max(0, end - (timer?.anchorMs ?? nowMs) - (timer?.pausedOffsetMs ?? 0))
}

export function mockLocalReadingSuites(state, { clone, fail, idFrom, readingDraftRecord, readingQuestionWeight, recordReadingSubmission }) {
  const sessions = new Map()
  const starts = new Map()
  const submissions = new Map()
  const diagnoses = new Map()
  const stamp = () => new Date().toISOString()
  const error = message => fail('modes.error', message)
  const passageAttemptId = (session, entry) => `reading-${session.sessionId}-p${entry.index + 1}`
  const orderedAssets = session => session.sequence.map(entry => entry.assetId).join('/')

  function get(suiteId) {
    const session = sessions.get(suiteId)
    if (!session) throw error('找不到这套阅读练习。')
    return session
  }

  function entryFor(session, assetId) {
    const entry = session.sequence.find(passage => passage.assetId === assetId)
    if (!entry) throw error('题目不属于这套练习。')
    return entry
  }

  function requireCurrent(session, entry) {
    if (session.status !== 'active') throw error('这套练习已结束。')
    if (session.flowMode !== 'simulation' && entry.index !== session.currentIndex) throw error('请先完成当前篇。')
  }

  function prepare({ sequence = [], frequencyScope = 'all', sourceScope = 'all' } = {}) {
    const frequencies = frequencyScope === 'high' ? ['high'] : frequencyScope === 'high_medium' ? ['high', 'medium'] : null
    const available = state.reading.assets.filter(asset => !asset.pdfOnly && state.reading.payloads[asset.id]?.payload
      && (sourceScope === 'all' || asset.sourceKind === sourceScope)
      && (!frequencies || frequencies.includes(asset.frequency)))
    const completed = new Set([
      ...state.history.items.filter(item => item.activity === 'reading' && item.status === 'completed').map(item => item.assetId),
      ...Object.values(state.history.details).filter(({ attempt }) => attempt?.activity === 'reading' && attempt.status === 'completed').map(({ attempt }) => attempt.assetId)
    ])
    const repeatedCategories = []
    if (sequence.length && sequence.length !== categories.length) throw error('请选择 P1、P2、P3 各一篇。')
    let offset = 0
    const passages = categories.map((category, index) => {
      const pool = available.filter(asset => asset.category === category)
      const fresh = pool.filter(asset => !completed.has(asset.id))
      const choices = fresh.length ? fresh : pool
      const asset = sequence.length
        ? pool.find(item => item.id === (sequence[index].assetId || sequence[index]))
        : choices[Math.floor(Math.random() * choices.length)]
      if (!asset) throw error(`${category} 没有符合条件的可作答题目。`)
      if (completed.has(asset.id)) repeatedCategories.push(category)
      const { payload } = state.reading.payloads[asset.id]
      const questions = payload.questionOrder || Object.keys(payload.answerKey || {})
      const first = offset
      const displayMap = Object.fromEntries(questions.map(questionId => {
        const start = offset + 1
        offset += readingQuestionWeight(payload, questionId)
        return [questionId, offset === start ? String(start) : `${start}-${offset}`]
      }))
      return {
        assetId: asset.id, title: asset.title, category, sourceKind: asset.sourceKind,
        fingerprint: asset.fingerprint, questionCount: offset - first, displayMap,
        durationMs: 0, answeredCount: 0, position: null
      }
    })
    return { sequence: passages.map(({ assetId, title, category }) => ({ assetId, title, category })), passages, repeatedCategories }
  }

  function updateHistory(session) {
    const { sessionId: id, status, aggregate } = session
    session.updatedAt = stamp()
    const summary = {
      id, sessionId: id, suiteId: id, activity: 'reading', taskType: 'reading', mode: 'suite', status,
      title: `阅读套题 · ${session.sequence.map(entry => entry.title).join(' / ')}`,
      submittedAt: session.completedAt || session.updatedAt, durationMs: session.workflow.elapsedMs,
      suiteProgress: aggregate.submittedPassages, scoreScale: 'ratio', scoreLabel: '正确率',
      scoreValue: status === 'completed' ? aggregate.accuracy : null,
      scoreDisplay: status === 'completed' ? `${aggregate.percentage}%` : '—',
      questionCount: aggregate.totalQuestions, correctCount: aggregate.correct
    }
    const index = state.history.items.findIndex(item => item.id === id)
    if (index >= 0) state.history.items[index] = summary
    else state.history.items.unshift(summary)
  }

  function start(cmd, { prepared = null, parentSuiteId = null } = {}) {
    const { flowMode = 'simulation', frequencyScope = 'all', sourceScope = 'all', selectionMode = 'random', idempotencyKey } = cmd
    if (idempotencyKey && starts.has(idempotencyKey)) return clone(get(starts.get(idempotencyKey)))
    if (!modes.includes(flowMode) || !['random', 'custom'].includes(selectionMode)) throw error('请选择组卷方式和练习模式。')
    if (!prepared) {
      if (!idempotencyKey || cmd.sequence?.length !== categories.length) throw error('请先确认三篇题目。')
      prepared = prepare(cmd)
      if (prepared.passages.some(passage => cmd.fingerprints?.[passage.assetId] !== passage.fingerprint)) {
        throw error('题目版本已变化，请重新确认组卷。')
      }
    }
    const now = Date.now()
    const sessionId = idFrom('suite')
    const countdown = flowMode === 'simulation'
    const session = {
      sessionId, activity: 'reading', practiceMode: 'suite', status: 'active', flowMode, frequencyScope,
      timer: { source: 'suite', anchorMs: now, effectiveStartTimeMs: now, mode: countdown ? 'countdown' : 'elapsed',
        limitSeconds: countdown ? 3600 : null, pausedOffsetMs: 0, pausedAtMs: null, running: true },
      currentIndex: 0, totalPassages: categories.length,
      sequence: prepared.sequence.map((entry, index) => ({ ...entry, index, examId: entry.assetId, status: index ? 'pending' : 'active' })),
      aggregate: { submittedPassages: 0, totalPassages: categories.length, correct: 0, totalQuestions: 0, accuracy: 0, percentage: 0, duration: 0 },
      workflow: { version: 2, selectionMode, sourceScope, elapsedMs: 0, passages: prepared.passages, parentSuiteId },
      createdAt: new Date(now).toISOString()
    }
    sessions.set(sessionId, session)
    if (idempotencyKey) starts.set(idempotencyKey, sessionId)
    updateHistory(session)
    return clone(session)
  }

  function checkpoint(session, entry, timer) {
    if (!timer) return
    if (timer.mode !== session.timer.mode || timer.limitSeconds !== session.timer.limitSeconds) throw error('练习中的计时策略不能改变。')
    const { anchorMs } = session.timer
    session.timer = { ...timer, source: 'suite', anchorMs, effectiveStartTimeMs: anchorMs }
    const delta = Math.max(0, mockTimerElapsedMs(session.timer) - session.workflow.elapsedMs)
    session.workflow.passages[entry.index].durationMs += delta
    session.workflow.elapsedMs += delta
  }

  function progress(cmd) {
    const session = get(cmd.suiteId)
    if (session.status !== 'active') return clone(session)
    const entry = entryFor(session, cmd.assetId)
    const nextIndex = cmd.nextIndex ?? session.currentIndex
    if (!session.sequence[nextIndex] || (session.flowMode !== 'simulation' && nextIndex !== session.currentIndex)) {
      throw error('当前模式不能跳到该篇。')
    }
    // Stationary review saves the previous passage's scroll position while
    // opening the new active passage. Only timing requires the current part.
    if (entry.status !== 'submitted') {
      requireCurrent(session, entry)
      checkpoint(session, entry, cmd.timerSnapshot)
    }
    session.workflow.passages[entry.index].position = cmd.position ?? null
    session.currentIndex = nextIndex
    updateHistory(session)
    return clone(session)
  }

  function saveDraft(cmd) {
    const session = get(cmd.suiteId)
    const entry = entryFor(session, cmd.assetId)
    requireCurrent(session, entry)
    if (entry.status === 'submitted') throw error('本篇已提交。')
    const attemptId = passageAttemptId(session, entry)
    checkpoint(session, entry, cmd.timerSnapshot)
    const draft = { ...cmd, attemptId, startedAt: state.reading.drafts[attemptId]?.startedAt || stamp() }
    state.reading.drafts[attemptId] = draft
    Object.assign(entry, { attemptId, sessionId: attemptId, status: 'active' })
    session.workflow.passages[entry.index].answeredCount = Object.values(cmd.answers || {})
      .filter(answer => Array.isArray(answer) ? answer.some(Boolean) : String(answer ?? '').trim()).length
    updateHistory(session)
    return clone({ suiteSession: session, attempt: readingDraftRecord(draft) })
  }

  function pause(session) {
    if (session.timer.running) Object.assign(session.timer, { running: false, pausedAtMs: Date.now() })
  }

  function scorePassage(session, entry, answers) {
    const attemptId = passageAttemptId(session, entry)
    const { durationMs } = session.workflow.passages[entry.index]
    const submission = recordReadingSubmission(state, { ...answers, attemptId, assetId: entry.assetId, durationMs }, session.sessionId)
    const scoreInfo = { ...submission.score, totalQuestions: submission.score.total, duration: Math.floor(durationMs / 1000) }
    Object.assign(entry, { status: 'submitted', attemptId, sessionId: attemptId, submittedAt: submission.attempt.submittedAt, scoreInfo })
    submissions.set(attemptId, submission)
    return submission
  }

  function settle(session) {
    const scores = session.sequence.flatMap(entry => entry.scoreInfo ? [entry.scoreInfo] : [])
    const correct = scores.reduce((sum, score) => sum + score.correct, 0)
    const totalQuestions = scores.reduce((sum, score) => sum + score.totalQuestions, 0)
    const accuracy = totalQuestions ? correct / totalQuestions : 0
    const next = session.sequence.find(entry => entry.status !== 'submitted')
    session.aggregate = {
      submittedPassages: scores.length, totalPassages: session.totalPassages, correct, totalQuestions, accuracy,
      percentage: Math.round(accuracy * 100), duration: scores.reduce((sum, score) => sum + score.duration, 0)
    }
    if (next) {
      next.status = 'active'
      session.currentIndex = next.index
    } else {
      session.currentIndex = session.sequence.length - 1
      session.status = 'completed'
      session.completedAt = stamp()
    }
    pause(session)
    updateHistory(session)
  }

  function submitPassage(cmd) {
    const session = get(cmd.suiteId)
    const entry = entryFor(session, cmd.assetId)
    const saved = submissions.get(passageAttemptId(session, entry))
    if (saved) return clone({ suiteSession: session, submission: { ...saved, idempotentReplay: true } })
    requireCurrent(session, entry)
    if (session.flowMode === 'simulation') throw error('模拟套题请整套交卷。')
    checkpoint(session, entry, cmd.timerSnapshot)
    const submission = scorePassage(session, entry, cmd)
    settle(session)
    return clone({ suiteSession: session, submission })
  }

  function submitAll(suiteId) {
    const session = get(suiteId)
    if (session.status === 'completed') return clone(session)
    if (session.status !== 'active' || session.flowMode !== 'simulation') throw error('只有进行中的模拟套题可以整套交卷。')
    checkpoint(session, session.sequence[session.currentIndex], session.timer)
    for (const entry of session.sequence) scorePassage(session, entry, state.reading.drafts[passageAttemptId(session, entry)])
    settle(session)
    return clone(session)
  }

  function review(suiteId) {
    const suite = get(suiteId)
    return clone({ suite, passages: suite.sequence.map((entry, index) => ({
      entry, detail: entry.status === 'submitted' ? state.history.details[entry.attemptId] || null : null,
      displayMap: suite.workflow.passages[index].displayMap, resourceAvailable: true, resourceMessage: ''
    })) })
  }

  function compare(suiteId) {
    const key = orderedAssets(get(suiteId))
    const attempts = [...sessions.values()].filter(session => session.status === 'completed' && orderedAssets(session) === key)
      .sort((a, b) => b.completedAt.localeCompare(a.completedAt))
      .map(({ sessionId, completedAt, aggregate, sequence }) => ({ suiteId: sessionId, completedAt, aggregate, passages: sequence }))
    return clone({ attempts, repeatFamiliarityWarning: true })
  }

  function restart(cmd) {
    const original = get(cmd.suiteId)
    if (original.status !== 'completed' || !cmd.idempotencyKey) throw error('完成整套练习后才可以重做。')
    const prepared = prepare({ sequence: original.sequence })
    return start({ flowMode: cmd.flowMode || original.flowMode, frequencyScope: original.frequencyScope,
      sourceScope: original.workflow.sourceScope, selectionMode: original.workflow.selectionMode,
      idempotencyKey: `restart:${cmd.idempotencyKey}` }, { prepared, parentSuiteId: original.sessionId })
  }

  function aiReview(suiteId, generate = false) {
    const session = get(suiteId)
    if (generate && session.status === 'completed' && !diagnoses.has(suiteId)) {
      const { correct, totalQuestions } = session.aggregate
      diagnoses.set(suiteId, [{ id: `${suiteId}-diagnosis`, role: 'assistant', status: 'completed',
        content: `模拟复盘：整套答对 ${correct}/${totalQuestions} 题。可按篇查看答案与解析，并复查未作答和答错的题目。` }])
    }
    return clone({ thread: { id: `${suiteId}-thread` }, messages: diagnoses.get(suiteId) || [] })
  }

  function cancel(suiteId) {
    const session = get(suiteId)
    if (session.status === 'active') {
      session.status = 'cancelled'
      pause(session)
      updateHistory(session)
    }
    return clone(session)
  }

  function remove(suiteId) {
    const session = sessions.get(suiteId)
    if (!session) return
    for (const entry of session.sequence) {
      const attemptId = passageAttemptId(session, entry)
      delete state.reading.drafts[attemptId]
      delete state.history.details[attemptId]
      submissions.delete(attemptId)
    }
    sessions.delete(suiteId)
    diagnoses.delete(suiteId)
    for (const [key, id] of starts) if (id === suiteId) starts.delete(key)
  }

  return {
    prepare, start, progress, saveDraft, submitPassage, submitAll, review, compare, restart, aiReview, cancel, remove,
    create: (cmd = {}) => start(cmd, { prepared: prepare(cmd) }),
    get: suiteId => clone(get(suiteId)),
    active: () => clone([...sessions.values()].filter(session => session.status === 'active')),
    draft: ({ suiteId, assetId, attemptId }) => {
      const session = get(suiteId)
      const entry = entryFor(session, assetId)
      const id = passageAttemptId(session, entry)
      const draft = state.reading.drafts[id]
      return draft && (!attemptId || id === attemptId) ? clone({ attempt: readingDraftRecord(draft), timer: null }) : null
    }
  }
}

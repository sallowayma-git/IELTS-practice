const categoriesFor = activity => activity === 'listening' ? ['P1', 'P2', 'P3', 'P4'] : ['P1', 'P2', 'P3']
const modes = ['simulation', 'classic', 'stationary']

export function mockTimerElapsedMs(timer, nowMs = Date.now()) {
  const end = timer?.running === false ? Math.min(nowMs, timer.pausedAtMs ?? nowMs) : nowMs
  return Math.max(0, end - (timer?.anchorMs ?? nowMs) - (timer?.pausedOffsetMs ?? 0))
}

// Despite the file name, sets of source papers use these too: reading or listening.
export function mockLocalReadingSuites(state, { clone, fail, idFrom, readingDraftRecord, readingQuestionWeight, recordReadingSubmission,
  listeningDraftRecord, recordListeningSubmission }) {
  const sessions = new Map()
  const starts = new Map()
  const diagnoses = new Map()
  // Listening keeps draft records in the state, so the submitted commands are kept here.
  const listeningDrafts = new Map()
  const stamp = () => new Date().toISOString()
  const error = message => fail('modes.error', message)
  const passageAttemptId = (session, entry) => `${session.activity}-${session.sessionId}-p${entry.index + 1}`
  const draftOf = (session, id) => session.activity === 'listening' ? listeningDrafts.get(id) : state.reading.drafts[id]
  const orderedAssets = session => session.sequence.map(entry => entry.assetId).join('/')

  function get(suiteId, expectedUpdatedAt) {
    const session = sessions.get(suiteId)
    if (!session) throw error('找不到这套练习。')
    if (expectedUpdatedAt != null && session.updatedAt !== expectedUpdatedAt) {
      throw fail('modes.error', '套题已变更，请刷新后核对答案', 'conflict')
    }
    return session
  }

  function entryFor(session, assetId) {
    const entry = session.sequence.find(passage => passage.assetId === assetId)
    if (!entry) throw error('题目不属于这套练习。')
    return entry
  }

  function requireCurrent(session, entry) {
    if (session.status !== 'active') throw error('这套练习已结束。')
    if (session.flowMode === 'stationary' && entry.index !== session.currentIndex) throw error('请先完成当前篇。')
  }

  function prepare({ sequence = [], completedCopies = [], frequencyScope = 'all', sourceScope = 'all' } = {}) {
    const frequencies = frequencyScope === 'high' ? ['high'] : frequencyScope === 'high_medium' ? ['high', 'medium'] : null
    const first = sequence[0]?.assetId || sequence[0]
    const activity = state.listening.payloads[first] ? 'listening' : 'reading'
    const categories = categoriesFor(activity)
    const available = state.reading.assets.filter(asset => !asset.pdfOnly && state.reading.payloads[asset.id]?.payload
      && (sourceScope === 'all' || asset.sourceKind === sourceScope)
      && (!frequencies || frequencies.includes(asset.frequency)))
    const completed = new Set([
      ...completedCopies,
      ...state.history.items.filter(item => item.activity === 'reading' && item.status === 'completed').map(item => item.assetId),
      ...Object.values(state.history.details).filter(({ attempt }) => attempt?.activity === 'reading' && attempt.status === 'completed').map(({ attempt }) => attempt.assetId)
    ])
    const repeatedCategories = []
    if (sequence.length && sequence.length !== categories.length) throw error('请每部分各选一篇。')
    let offset = 0
    const passages = categories.map((category, index) => {
      const pool = available.filter(asset => asset.category === category)
      const fresh = pool.filter(asset => !completed.has(asset.id))
      const choices = fresh.length ? fresh : pool
      const wanted = sequence[index]?.assetId || sequence[index]
      // Source papers are held by payload only, never listed in the local library.
      const asset = sequence.length
        ? pool.find(item => item.id === wanted) || state[activity].payloads[wanted]?.asset
        : choices[Math.floor(Math.random() * choices.length)]
      if (!asset) throw error(`${category} 没有符合条件的可作答题目。`)
      if (completed.has(asset.id)) repeatedCategories.push(category)
      const { payload } = state[activity].payloads[asset.id]
      const questions = payload.questionOrder || Object.keys(payload.answerKey || {})
      const before = offset
      const displayMap = Object.fromEntries(questions.map(questionId => {
        const start = offset + 1
        offset += readingQuestionWeight(payload, questionId)
        return [questionId, offset === start ? String(start) : `${start}-${offset}`]
      }))
      return {
        assetId: asset.id, title: asset.title, category, sourceKind: asset.sourceKind,
        fingerprint: asset.fingerprint, questionCount: offset - before, displayMap,
        durationMs: 0, answeredCount: 0, position: null
      }
    })
    return { activity, sequence: passages.map(({ assetId, title, category }) => ({ assetId, title, category })), passages, repeatedCategories }
  }

  function updateHistory(session) {
    const { sessionId: id, status, aggregate } = session
    session.updatedAt = new Date(Math.max(Date.now(), (Date.parse(session.updatedAt) || 0) + 1)).toISOString()
    const summary = {
      id, sessionId: id, suiteId: id, activity: session.activity, taskType: session.activity, mode: 'suite', status,
      title: `${session.activity === 'listening' ? '听力' : '阅读'}套题 · ${session.sequence.map(entry => entry.title).join(' / ')}`,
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
      if (!idempotencyKey || ![3, 4].includes(cmd.sequence?.length)) throw error('请先确认整套题目。')
      prepared = prepare(cmd)
      if (prepared.passages.some(passage => cmd.fingerprints?.[passage.assetId] !== passage.fingerprint)) {
        throw error('题目版本已变化，请重新确认组卷。')
      }
    }
    const now = Date.now()
    const sessionId = idFrom('suite')
    const countdown = flowMode === 'simulation'
    const session = {
      sessionId, activity: prepared.activity, practiceMode: 'suite', status: 'active', flowMode, frequencyScope,
      timer: { source: 'suite', anchorMs: now, effectiveStartTimeMs: now, mode: countdown ? 'countdown' : 'elapsed',
        limitSeconds: countdown ? (prepared.activity === 'listening' ? 1920 : 3600) : null, pausedOffsetMs: 0, pausedAtMs: null, running: true },
      currentIndex: 0, totalPassages: prepared.sequence.length,
      sequence: prepared.sequence.map((entry, index) => ({ ...entry, index, examId: entry.assetId, status: index ? 'pending' : 'active' })),
      aggregate: { submittedPassages: 0, totalPassages: prepared.sequence.length, correct: 0, totalQuestions: 0, accuracy: 0, percentage: 0, duration: 0 },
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

  function savePosition(session, entry, position) {
    const passage = session.workflow.passages[entry.index]
    if (position == null) return
    if (session.activity === 'listening' && session.flowMode === 'simulation') {
      const audioPositionMs = Math.max(passage.position?.audioPositionMs || 0, position.audioPositionMs || 0)
      passage.position = { ...position, audioPositionMs }
    } else {
      passage.position = position
    }
  }

  function progress(cmd, expectedUpdatedAt) {
    const session = get(cmd.suiteId, expectedUpdatedAt)
    if (session.status !== 'active') return clone(session)
    const entry = entryFor(session, cmd.assetId)
    const nextIndex = cmd.nextIndex ?? session.currentIndex
    if (!session.sequence[nextIndex] || (session.flowMode === 'stationary' && nextIndex !== session.currentIndex)) {
      throw error('当前模式不能跳到该篇。')
    }
    const sent = session.sentAssetIds || []
    const frozen = session.flowMode === 'simulation' ? sent.length : sent.includes(entry.assetId)
    if (!frozen && entry.status !== 'submitted') {
      requireCurrent(session, entry)
      checkpoint(session, entry, cmd.timerSnapshot)
    }
    if (!frozen) savePosition(session, entry, cmd.position)
    session.currentIndex = nextIndex
    updateHistory(session)
    return clone(session)
  }

  function saveDraft(cmd, expectedUpdatedAt) {
    const session = get(cmd.suiteId, expectedUpdatedAt)
    const entry = entryFor(session, cmd.assetId)
    requireCurrent(session, entry)
    if (entry.status === 'submitted') throw error('本篇已提交。')
    const sent = session.sentAssetIds || []
    if (session.flowMode === 'simulation' ? sent.length : sent.includes(entry.assetId)) throw error('答案已送交判分，不能再修改。')
    const attemptId = passageAttemptId(session, entry)
    checkpoint(session, entry, cmd.timerSnapshot)
    savePosition(session, entry, cmd.position)
    const draft = { ...cmd, attemptId, startedAt: draftOf(session, attemptId)?.startedAt || stamp() }
    let attempt
    if (session.activity === 'listening') {
      attempt = { ...listeningDraftRecord(state, draft), mode: 'suite', suiteId: session.sessionId }
      listeningDrafts.set(attemptId, draft)
      state.listening.drafts[attemptId] = attempt
    } else {
      state.reading.drafts[attemptId] = draft
      attempt = readingDraftRecord(draft)
    }
    Object.assign(entry, { attemptId, sessionId: attemptId, status: 'active' })
    session.workflow.passages[entry.index].answeredCount = Object.values(cmd.answers || {})
      .filter(answer => Array.isArray(answer) ? answer.some(Boolean) : String(answer ?? '').trim()).length
    updateHistory(session)
    return clone({ suiteSession: session, attempt })
  }

  function pause(session) {
    if (session.timer.running) Object.assign(session.timer, { running: false, pausedAtMs: Date.now() })
  }

  function scorePassage(session, entry, answers) {
    const attemptId = passageAttemptId(session, entry)
    const { durationMs } = session.workflow.passages[entry.index]
    const cmd = { ...answers, attemptId, assetId: entry.assetId, durationMs }
    const listening = session.activity === 'listening'
    const submission = listening
      ? recordListeningSubmission(state, cmd, session.sessionId)
      : recordReadingSubmission(state, cmd, session.sessionId)
    const { correctCount: correct, questionCount: total, scoreValue: accuracy } = submission
    const score = listening ? { correct, total, accuracy, percentage: Math.round(accuracy * 100) } : submission.score
    const scoreInfo = { ...score, totalQuestions: score.total, duration: Math.floor(durationMs / 1000) }
    Object.assign(entry, { status: 'submitted', attemptId, sessionId: attemptId, submittedAt: submission.attempt.submittedAt, scoreInfo })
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

  // suite_submit: one part, or every open part of a simulation. Every part
  // is graded before any is booked; what the source already holds stays frozen.
  function submit(suiteId, assetId, fails, expectedUpdatedAt) {
    const session = get(suiteId)
    const simulation = session.flowMode === 'simulation'
    if (simulation === Boolean(assetId)) throw error(simulation ? '模拟模式请整套交卷' : '当前练习模式请逐篇交卷')
    const targets = assetId ? [entryFor(session, assetId)] : session.sequence
    if (targets.some(item => item.status !== 'submitted') && session.updatedAt !== expectedUpdatedAt) {
      throw error('套题已变更，请刷新后核对答案再交卷')
    }
    const sent = new Set(session.sentAssetIds || [])
    const graded = []
    let failed = null
    for (const entry of targets) {
      if (entry.status === 'submitted') continue
      requireCurrent(session, entry)
      if (!sent.has(entry.assetId) && fails(entry)) {
        failed = { assetId: entry.assetId, category: entry.category, message: '模拟的题源交卷失败' }
        break
      }
      graded.push(entry)
    }
    for (const entry of graded) {
      if (!failed) {
        sent.delete(entry.assetId)
        scorePassage(session, entry, draftOf(session, passageAttemptId(session, entry)))
      } else if (entry.assetId.startsWith('jiufen-native-')) sent.add(entry.assetId)
    }
    session.sentAssetIds = [...sent]
    if (!failed && graded.length) settle(session)
    const submitted = targets.filter(entry => entry.status === 'submitted')
      .map(entry => ({ assetId: entry.assetId, attemptId: entry.attemptId }))
    return clone({ suite: session, submitted, failed })
  }

  function review(suiteId) {
    const suite = get(suiteId)
    if (suite.status === 'active' && suite.flowMode === 'simulation') throw error('模拟套题全部交卷后才能查看复盘')
    const canAiReview = suite.status === 'completed' && suite.activity === 'reading'
      && !suite.sequence.some(entry => entry.assetId.startsWith('jiufen-native-'))
    return clone({ suite, canAiReview, passages: suite.sequence.map((entry, index) => ({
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

  // `unsettled` stands for results the source will not give back.
  function cancel(suiteId, force = false, unsettled = false, { expectedUpdatedAt, expectedSentAssetIds } = {}) {
    const session = get(suiteId)
    if (session.status === 'active') {
      const sent = session.sentAssetIds || []
      if ((expectedUpdatedAt != null && expectedUpdatedAt !== session.updatedAt)
          || (expectedSentAssetIds && JSON.stringify(expectedSentAssetIds) !== JSON.stringify(sent))) {
        throw fail('modes.error', '套题已变更，请刷新后再确认结束', 'conflict')
      }
      if (sent.length && unsettled && !force) throw fail('modes.suite_unsettled', '有题目已送交九分学长判分，结果还没取回。')
      if (!unsettled) {
        for (const id of sent) {
          const entry = entryFor(session, id)
          scorePassage(session, entry, draftOf(session, passageAttemptId(session, entry)))
        }
        if (sent.length) settle(session)
        session.sentAssetIds = []
      }
      // A forced cancel keeps listing the parts it had to skip.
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
      delete state[session.activity].drafts[attemptId]
      delete state.history.details[attemptId]
      listeningDrafts.delete(attemptId)
    }
    sessions.delete(suiteId)
    diagnoses.delete(suiteId)
    for (const [key, id] of starts) if (id === suiteId) starts.delete(key)
  }

  return {
    prepare, start, progress, saveDraft, submit, review, compare, restart, aiReview, cancel, remove,
    get: suiteId => {
      const suite = clone(get(suiteId))
      if (suite.status === 'active') {
        suite.timer.running = false
        suite.timer.pausedAtMs = suite.timer.anchorMs + suite.timer.pausedOffsetMs + suite.workflow.elapsedMs
      }
      return suite
    },
    active: () => clone([...sessions.values()].filter(session => session.status === 'active')),
    draft: ({ suiteId, assetId, attemptId }) => {
      const session = get(suiteId)
      const entry = entryFor(session, assetId)
      const id = passageAttemptId(session, entry)
      const draft = draftOf(session, id)
      if (!draft || (attemptId && id !== attemptId)) return null
      return clone(session.activity === 'listening' ? state.listening.drafts[id] : { attempt: readingDraftRecord(draft), timer: null })
    }
  }
}
